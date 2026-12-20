//! Local deck library and search. Deck files use the engine's ordinary ID/count JSON.
use crate::{
    cards::{Element, Kind, StadiumHalf},
    library::compare_numbers,
    Catalog, Deck,
};
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

#[derive(Clone, Debug)]
pub struct DeckEntry {
    pub name: String,
    pub deck: Deck,
    pub custom: bool,
    pub group: String,
}

/// A selection belongs to a seat, not to the shared preset. Two players may
/// choose the same preset and independently change their finishes.
pub struct Library<'a> {
    pub region: &'static str,
    pub c: &'a Catalog,
    pub index: CardIndex,
    pub entries: Vec<DeckEntry>,
    pub custom_groups: Vec<String>,
    pub selected: [usize; 2],
    pub lineups: [Deck; 2],
}

pub const DEFAULT_GROUPS: &[&str] = &[
    "新手预组",
    "示例卡组",
    "福州赛事",
    "Las Vegas 赛事",
    "未分组",
    "自定义 · 未分组",
];

fn initial_pair(c: &Catalog, entries: &[DeckEntry]) -> Result<[usize; 2], String> {
    // Keep the two example indices stable for clients that select by number.
    // Alternate prints of the same list do not constitute a second opponent.
    let mut event = entries
        .iter()
        .enumerate()
        .skip(2)
        .take_while(|(_, e)| !e.custom);
    if let Some((first, entry)) = event.next() {
        let deck = c.normalize_deck(&entry.deck)?;
        for (other, entry) in event {
            if c.normalize_deck(&entry.deck)? != deck {
                return Ok([first, other]);
            }
        }
    }
    Ok([0, 1])
}

impl<'a> Library<'a> {
    pub fn open(root: &Path, region: &str, c: &'a Catalog) -> Result<Self, String> {
        let region = checked_region(c, region)?;
        let entries = load(root, region, c)?;
        let selected = initial_pair(c, &entries)?;
        let lineups = selected.map(|i| entries[i].deck.clone());
        let mut custom_groups = load_custom_groups(root)
            .remove(region)
            .unwrap_or_default();
        for e in &entries {
            if e.custom
                && e.group != "未分组"
                && !DEFAULT_GROUPS.contains(&e.group.as_str())
                && !custom_groups.contains(&e.group)
            {
                custom_groups.push(e.group.clone());
            }
        }
        custom_groups.retain(|g| {
            !g.trim().is_empty()
                && !DEFAULT_GROUPS.contains(&g.as_str())
                && !entries.iter().any(|e| !e.custom && e.group == *g)
        });
        custom_groups.sort();
        custom_groups.dedup();
        Ok(Self {
            region,
            c,
            index: CardIndex::new(c),
            entries,
            custom_groups,
            selected,
            lineups,
        })
    }
    /// Desktop presets replace the two legacy CLI examples in the same slots.
    /// Event indices and custom lists stay independent of the number of presets.
    pub fn desktop(root: &Path, region: &str, c: &'a Catalog) -> Result<Self, String> {
        #[derive(serde::Deserialize)]
        struct Starter {
            name: String,
            deck: Deck,
        }
        let mut lib = Self::open(root, region, c)?;
        let bytes = fs::read(root.join(format!("decks/starters/{}.json", lib.region)))
            .map_err(|e| e.to_string())?;
        let starters: Vec<Starter> = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        if starters.len() < 2 {
            return Err("Missing starter decks".into());
        }
        let is_preview = c.environment().preview == Some(crate::environment::Preview::Subway20);
        for (i, s) in starters.into_iter().enumerate() {
            let deck = match c.printed_deck(&s.deck).and_then(|d| {
                validate(c, &d)?;
                Ok(d)
            }) {
                Ok(d) => d,
                Err(_) if is_preview => continue,
                Err(e) => return Err(format!("{} · {e}", s.name)),
            };
            let entry = DeckEntry {
                name: s.name,
                deck,
                custom: false,
                group: "新手预组".into(),
            };
            if i < 2 && !is_preview {
                lib.entries[i] = entry
            } else {
                let end = lib
                    .entries
                    .iter()
                    .position(|e| e.custom)
                    .unwrap_or(lib.entries.len());
                lib.entries.insert(end, entry);
            }
        }
        if is_preview && lib.entries.len() >= 2 {
            lib.selected = initial_pair(c, &lib.entries)?;
        }
        lib.lineups = lib.selected.map(|i| lib.entries[i].deck.clone());
        Ok(lib)
    }

    /// Only named placements 01..32 of the selected regional tournament qualify.
    /// In the 20.0 preview environment, the random pool is always the entire
    /// 20.0 community deck pool (not just regional tournament placements).
    pub fn tournament_pool(&self) -> impl Iterator<Item = &DeckEntry> {
        let is_preview =
            self.c.environment().preview == Some(crate::environment::Preview::Subway20);
        let prefix = if self.region == "en" {
            "Las Vegas "
        } else {
            "福州 "
        };
        let has_event = !is_preview
            && self
                .entries
                .iter()
                .filter(|e| {
                    !e.custom
                        && e.name
                            .strip_prefix(prefix)
                            .and_then(|v| v.split_once(" · "))
                            .and_then(|(rank, _)| rank.parse::<usize>().ok())
                            .is_some_and(|n| (1..=32).contains(&n))
                })
                .count()
                >= 2;
        self.entries.iter().filter(move |e| {
            if is_preview {
                !e.custom
                    && !matches!(
                        e.group.as_str(),
                        "新手预组" | "示例卡组" | "福州赛事" | "Las Vegas 赛事"
                    )
            } else if has_event {
                !e.custom
                    && e.name
                        .strip_prefix(prefix)
                        .and_then(|v| v.split_once(" · "))
                        .and_then(|(rank, _)| rank.parse::<usize>().ok())
                        .is_some_and(|n| (1..=32).contains(&n))
            } else {
                !e.custom && !matches!(e.group.as_str(), "新手预组" | "示例卡组")
            }
        })
    }

    pub fn choose(&mut self, seat: usize, index: usize) -> Result<(), String> {
        let deck = &self.entries.get(index).ok_or("卡组不存在")?.deck;
        *self.lineups.get_mut(seat).ok_or("无效座位")? = deck.clone();
        self.selected[seat] = index;
        Ok(())
    }

    /// Refresh selected copies only after the file was successfully published.
    /// Saving a new entry leaves both seats on their existing selections.
    pub fn save(
        &mut self,
        root: &Path,
        name: &str,
        deck: &Deck,
        overwrite: bool,
    ) -> Result<usize, String> {
        let mut entry = save(root, self.region, name, deck, self.c, overwrite)?;
        if let Some(index) = self
            .entries
            .iter()
            .position(|e| e.custom && name_matches(&e.name, &entry.name))
        {
            entry.group = self.entries[index].group.clone();
            for (lineup, selected) in self.lineups.iter_mut().zip(self.selected) {
                if selected == index {
                    lineup.clone_from(&entry.deck);
                }
            }
            self.entries[index] = entry;
            Ok(index)
        } else {
            self.entries.push(entry);
            Ok(self.entries.len() - 1)
        }
    }

    pub fn is_default_group(&self, name: &str) -> bool {
        DEFAULT_GROUPS.contains(&name) || self.entries.iter().any(|e| !e.custom && e.group == name)
    }

    pub fn create_group(&mut self, root: &Path, name: &str) -> Result<String, String> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 24 || name.chars().any(char::is_control) {
            return Err("请输入 1 到 24 个字符的有效分组名称".into());
        }
        if self.is_default_group(name) {
            return Err("默认分组名称不可新建或覆盖".into());
        }
        if self.custom_groups.iter().any(|g| g == name) {
            return Err(format!("分组「{name}」已存在"));
        }
        let mut all = load_custom_groups(root);
        let list = all.entry(self.region.to_owned()).or_default();
        if !list.iter().any(|g| g == name) {
            list.push(name.to_owned());
            list.sort();
        }
        save_custom_groups(root, &all)?;
        self.custom_groups.push(name.to_owned());
        self.custom_groups.sort();
        self.custom_groups.dedup();
        Ok(name.to_owned())
    }

    pub fn delete_group(&mut self, root: &Path, name: &str) -> Result<usize, String> {
        let name = name.trim();
        if self.is_default_group(name) {
            return Err("默认分组不能删除或修改".into());
        }
        let Some(pos) = self.custom_groups.iter().position(|g| g == name) else {
            return Err("分组不存在".into());
        };
        let mut all_names = load_custom_groups(root);
        if let Some(list) = all_names.get_mut(self.region) {
            list.retain(|g| g != name);
        }
        save_custom_groups(root, &all_names)?;

        let mut all_decks = load_groups(root);
        if let Some(map) = all_decks.get_mut(self.region) {
            map.retain(|_, v| v != name);
        }
        save_groups(root, &all_decks)?;

        self.custom_groups.remove(pos);
        let mut moved = 0usize;
        for entry in &mut self.entries {
            if entry.custom && entry.group == name {
                entry.group = "未分组".into();
                moved += 1;
            }
        }
        Ok(moved)
    }

    pub fn set_deck_group(&mut self, root: &Path, name: &str, group: &str) -> Result<String, String> {
        let group = group.trim();
        if group.chars().count() > 24 || group.chars().any(char::is_control) {
            return Err("分组名称最多 24 个字符，且不能包含控制字符".into());
        }
        let label = if group.is_empty() {
            "未分组".to_owned()
        } else {
            group.to_owned()
        };
        if label != "未分组" && self.is_default_group(&label) {
            return Err("不能将自定义卡组移入默认分组".into());
        }
        let Some(entry) = self
            .entries
            .iter_mut()
            .find(|e| e.custom && name_matches(&e.name, name))
        else {
            return Err("仅自定义卡组可以设置分组".into());
        };
        let mut all = load_groups(root);
        let region_map = all.entry(self.region.to_owned()).or_default();
        if label == "未分组" {
            region_map.remove(&entry.name);
        } else {
            region_map.insert(entry.name.clone(), label.clone());
            let mut all_names = load_custom_groups(root);
            let list = all_names.entry(self.region.to_owned()).or_default();
            if !list.iter().any(|g| g == &label) {
                list.push(label.clone());
                list.sort();
                save_custom_groups(root, &all_names)?;
            }
            if !self.custom_groups.iter().any(|g| g == &label) {
                self.custom_groups.push(label.clone());
                self.custom_groups.sort();
            }
        }
        save_groups(root, &all)?;
        entry.group = label.clone();
        Ok(label)
    }
}

/// Change the artwork of one or more copies without transferring between
/// different rules records, regardless of how similar the names are.
pub fn replace_print(
    c: &Catalog,
    deck: &mut Deck,
    from: usize,
    to: usize,
    n: usize,
) -> Result<(), String> {
    if n == 0 || !c.versions(from).contains(&to) {
        return Err("只能换为当前环境中同一张卡的其他印刷".into());
    }
    let mut next = c.printed_deck(deck)?;
    let key = c.deck_key(from);
    let count = next.get(key).copied().unwrap_or(0);
    if count < n {
        return Err("原版本数量不足".into());
    }
    if count == n {
        next.remove(key);
    } else {
        next.insert(key.into(), count - n);
    }
    *next.entry(c.deck_key(to).to_string()).or_default() += n;
    *deck = next;
    Ok(())
}

fn deck_error(message: String) -> String {
    if let Some(n) = message.strip_prefix("expected 60 cards, got ") {
        format!("套牌需要 60 张卡，当前有 {n} 张")
    } else if let Some(name) = message.strip_prefix("more than four copies of ") {
        format!("「{name}」同名卡最多 4 张")
    } else if message == "missing Basic Pokémon" {
        "至少加入 1 张基础宝可梦".into()
    } else if message == "at most one ACE SPEC" {
        "每副套牌最多 1 张 ACE SPEC".into()
    } else {
        format!("套牌不符合当前赛制（{message}）")
    }
}

pub fn validate(c: &Catalog, deck: &Deck) -> Result<(), String> {
    c.validate(deck).map_err(deck_error)
}

/// While editing, allow incomplete lists. The engine checks the final deck on save.
pub fn add(c: &Catalog, deck: &mut Deck, i: usize) -> Result<(), String> {
    let card = c.cards.get(i).ok_or("请选择卡牌")?;
    if deck.values().sum::<usize>() >= 60 {
        return Err("套牌已满，请先移除一张卡".into());
    }
    let mut copies = 0;
    let mut total_for_rule = 0;
    for (id, count) in deck.iter() {
        let other = &c.cards[c.deck_index(id).ok_or("套牌中有当前环境不可用的卡牌")?];
        if card.id == other.id {
            total_for_rule += count;
        }
        if card.ace() && other.ace() {
            return Err("每副套牌最多 1 张 ACE SPEC".into());
        }
        if other.name == card.name {
            copies += count;
        }
    }
    if copies >= 4 && !matches!(card.kind, Kind::Energy(_)) {
        return Err(format!("「{}」同名卡最多 4 张", card.name));
    }
    let key = c.deck_key(i);
    let current = deck.get(key).copied().unwrap_or(0);
    if let Some(&max) = c
        .environment()
        .limits
        .get(&card.id)
        .filter(|&&max| total_for_rule >= max)
    {
        return Err(format!("当前环境限用「{}」{max} 张", card.name));
    }
    deck.insert(key.into(), current + 1);
    Ok(())
}

pub fn remove(c: &Catalog, deck: &mut Deck, i: usize) -> bool {
    if i >= c.cards.len() {
        return false;
    }
    let key = c.deck_key(i);
    // Library::open already normalized its entries. Direct Rust clients can
    // also pass a legacy ID/count map, with aliases for the same printing.
    if !deck.contains_key(key) {
        let Ok(normalized) = c.printed_deck(deck) else {
            return false;
        };
        if !normalized.contains_key(key) {
            return false;
        }
        *deck = normalized;
    }
    let count = deck.get_mut(key).expect("key checked above");
    if *count <= 1 {
        deck.remove(key);
    } else {
        *count -= 1;
    }
    true
}

fn checked_region(c: &Catalog, region: &str) -> Result<&'static str, String> {
    let region = crate::library::region_name(region)?;
    if c.scope()["region"].as_str().is_some_and(|r| r != region) {
        return Err("套牌地区和卡库不匹配".into());
    }
    Ok(region)
}

fn custom_dir(root: &Path, region: &str, create: bool) -> Result<PathBuf, String> {
    let mut dir = crate::library::user_root(root);
    if create && dir != root {
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    }
    for part in ["decks", "custom", region] {
        dir.push(part);
        if create {
            match fs::create_dir(&dir) {
                Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e.to_string()),
                _ => {}
            }
        }
        match dir.symlink_metadata() {
            Ok(meta) if !meta.is_dir() => {
                return Err(format!("不是普通套牌目录：{}", dir.display()));
            }
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.to_string()),
            _ => {}
        }
    }
    Ok(dir)
}

fn groups_file(root: &Path) -> PathBuf {
    crate::library::user_root(root)
        .join("decks")
        .join("custom")
        .join("groups.json")
}

fn load_groups(root: &Path) -> BTreeMap<String, BTreeMap<String, String>> {
    fs::read(groups_file(root))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn custom_groups_file(root: &Path) -> PathBuf {
    crate::library::user_root(root)
        .join("decks")
        .join("custom")
        .join("custom_groups.json")
}

fn load_custom_groups(root: &Path) -> BTreeMap<String, Vec<String>> {
    fs::read(custom_groups_file(root))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn save_custom_groups(
    root: &Path,
    map: &BTreeMap<String, Vec<String>>,
) -> Result<(), String> {
    let path = custom_groups_file(root);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension(format!("{:016x}.tmp", rand::random::<u64>()));
    let bytes = serde_json::to_vec_pretty(map).map_err(|e| e.to_string())?;
    fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
    fs::rename(&tmp, &path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        e.to_string()
    })
}

fn save_groups(root: &Path, map: &BTreeMap<String, BTreeMap<String, String>>) -> Result<(), String> {
    let path = groups_file(root);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension(format!("{:016x}.tmp", rand::random::<u64>()));
    let bytes = serde_json::to_vec_pretty(map).map_err(|e| e.to_string())?;
    fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
    fs::rename(&tmp, &path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        e.to_string()
    })
}

fn read_deck(c: &Catalog, file: &Path) -> Result<Deck, String> {
    let bytes = fs::read(file).map_err(|e| e.to_string())?;
    let deck: Deck = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    let deck = c.printed_deck(&deck).map_err(deck_error)?;
    validate(c, &deck)?;
    Ok(deck)
}

pub fn load(root: &Path, region: &str, c: &Catalog) -> Result<Vec<DeckEntry>, String> {
    let region = checked_region(c, region)?;
    let is_preview = c.environment().preview == Some(crate::environment::Preview::Subway20);
    let folder = root.join("decks");
    let mut decks = Vec::new();
    let mut builtin = |name: String, group: &str, path: PathBuf| -> Result<(), String> {
        let deck = match read_deck(c, &path) {
            Ok(d) => d,
            Err(_) if is_preview => return Ok(()),
            Err(e) => return Err(format!("无法加载 {name} · {e}")),
        };
        decks.push(DeckEntry {
            name,
            deck,
            custom: false,
            group: group.to_owned(),
        });
        Ok(())
    };
    for (key, title) in [("fire", "火系示例"), ("water", "水系示例")] {
        builtin(
            title.to_owned(),
            "示例卡组",
            folder.join(format!("{region}-{key}.json")),
        )?;
    }
    let (label, registrations, directory, tourney_group) = if region == "zh-CN" {
        ("福州", "data/recent/decks.jsonl", "fuzhou", "福州赛事")
    } else {
        (
            "Las Vegas",
            "data/recent/en/decks.jsonl",
            "en-event",
            "Las Vegas 赛事",
        )
    };
    if root
        .join(registrations)
        .try_exists()
        .map_err(|e| e.to_string())?
        && folder
            .join(directory)
            .try_exists()
            .map_err(|e| e.to_string())?
    {
        #[derive(serde::Deserialize)]
        struct Placement {
            rank: usize,
            archetype: String,
        }
        let event = fs::read_to_string(root.join(registrations))
            .map_err(|e| format!("无法读取赛事牌表 · {e}"))?;
        for line in event.lines() {
            let Placement { rank, archetype } =
                serde_json::from_str(line).map_err(|e| format!("赛事牌表格式错误 · {e}"))?;
            builtin(
                format!("{label} {rank:02} · {archetype}"),
                tourney_group,
                folder.join(directory).join(format!("{rank:02}.json")),
            )?;
        }
    }

    if is_preview {
        let path = root.join("data/environments/zh-CN/20.0/subway.jsonl");
        if path.is_file() {
            #[derive(serde::Deserialize)]
            struct SubwayRow {
                archetype: String,
                deck: Deck,
            }
            let text =
                fs::read_to_string(&path).map_err(|e| format!("无法读取 20.0 套牌 · {e}"))?;
            let mut counts: HashMap<String, usize> = HashMap::new();
            for line in text.lines() {
                if line.trim().is_empty() {
                    continue;
                }
                let row: SubwayRow =
                    serde_json::from_str(line).map_err(|e| format!("20.0 套牌格式错误 · {e}"))?;
                let deck = c
                    .printed_deck(&row.deck)
                    .map_err(|e| format!("20.0 套牌 {} · {e}", row.archetype))?;
                validate(c, &deck).map_err(|e| format!("20.0 套牌 {} · {e}", row.archetype))?;
                let idx = counts.entry(row.archetype.clone()).or_default();
                *idx += 1;
                decks.push(DeckEntry {
                    name: format!("{} · {:02}", row.archetype, *idx),
                    deck,
                    custom: false,
                    group: row.archetype,
                });
            }
        }
    }

    // One broken or outdated user file must not disable every other deck.
    let saved_groups = load_groups(root);
    let region_groups = saved_groups.get(region);
    let dir = custom_dir(root, region, false)?;
    if dir.is_dir() {
        let mut paths = fs::read_dir(dir)
            .map_err(|e| e.to_string())?
            .filter_map(Result::ok)
            .filter(|f| f.file_type().is_ok_and(|t| t.is_file()))
            .map(|f| f.path())
            .filter(|p| p.extension().is_some_and(|s| s == "json"))
            .collect::<Vec<_>>();
        paths.sort();
        for file in paths {
            let Some(name) = file.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            match read_deck(c, &file) {
                Ok(deck) => decks.push(DeckEntry {
                    name: name.to_owned(),
                    deck,
                    custom: true,
                    group: region_groups
                        .and_then(|m| m.get(name))
                        .cloned()
                        .unwrap_or_else(|| "未分组".into()),
                }),
                Err(e) => eprintln!("跳过自定义套牌 {} · {e}", file.display()),
            }
        }
    }
    Ok(decks)
}

/// Use the same comparison in the overwrite dialog and the live library.
/// A Windows save with a different spelling must not add a duplicate row.
pub fn name_matches(existing: &str, requested: &str) -> bool {
    existing == requested || (cfg!(windows) && existing.to_uppercase() == requested.to_uppercase())
}

pub fn save(
    root: &Path,
    region: &str,
    name: &str,
    deck: &Deck,
    c: &Catalog,
    overwrite: bool,
) -> Result<DeckEntry, String> {
    let region = checked_region(c, region)?;
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 48 {
        return Err("请输入 1 到 48 个字符的套牌名称".into());
    }
    if name.starts_with('.')
        || name.contains(['/', '\\', ':'])
        || name.chars().any(char::is_control)
    {
        return Err("套牌名称不能以点开头或包含路径分隔符、冒号或控制字符".into());
    }
    if cfg!(windows)
        && (name.contains(['<', '>', '"', '|', '?', '*'])
            || crate::library::reserved_windows_name(name))
    {
        return Err("请避开 Windows 保留的设备名称和文件名字符".into());
    }
    let deck = c.printed_deck(deck).map_err(deck_error)?;
    validate(c, &deck)?;
    let dir = custom_dir(root, region, true)?;
    let path = dir.join(format!("{name}.json"));
    let tmp = dir.join(format!(".{:016x}.tmp", rand::random::<u64>()));
    let mut file = fs::File::create_new(&tmp).map_err(|e| format!("无法新建套牌 · {e}"))?;
    let result = (|| -> io::Result<()> {
        // Use the same natural collector order as the library. Serializing
        // the plain map would place SVE-10 before SVE-2.
        let mut entries = deck.iter().collect::<Vec<_>>();
        entries.sort_by(|a, b| crate::library::compare_numbers(a.0, b.0));
        serde::Serializer::collect_map(&mut serde_json::Serializer::pretty(&mut file), entries)?;
        file.write_all(b"\n")?;
        file.sync_all()?;
        drop(file);
        // Only publish a fully written file. A new name must never replace a
        // file created concurrently or accidentally overwrite an existing deck.
        if overwrite {
            fs::rename(&tmp, &path)
        } else {
            fs::hard_link(&tmp, &path)
        }
    })();
    let _ = fs::remove_file(&tmp);
    result.map_err(|e| match e.kind() {
        io::ErrorKind::AlreadyExists => "已有同名套牌，请更换名称或覆盖原套牌".to_owned(),
        _ => format!("无法保存套牌 · {e}"),
    })?;
    Ok(DeckEntry {
        name: name.to_owned(),
        deck,
        custom: true,
        group: "未分组".into(),
    })
}

#[derive(
    Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, serde::Deserialize, serde::Serialize,
)]
#[serde(rename_all = "lowercase")]
pub enum Group {
    Pokemon,
    Trainer,
    Energy,
}

impl Group {
    pub fn name(self) -> &'static str {
        match self {
            Self::Pokemon => "宝可梦",
            Self::Trainer => "训练家",
            Self::Energy => "能量",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Arrangement {
    #[default]
    Category,
    Element,
    Set,
}

#[derive(Debug, Eq, PartialEq)]
pub struct DeckGroup<'a> {
    pub name: &'a str,
    pub cards: Vec<(usize, usize)>,
}

struct Row {
    group: Group,
    subtype: &'static str,
    element: &'static str,
    printing: String,
    source_id: Option<String>,
    rank: usize,
    names: String,
    terms: String,
}

impl Row {
    fn matches_subtype(&self, filter: &str) -> bool {
        self.subtype == filter
            || self
                .subtype
                .split_once('·')
                .is_some_and(|(base, _)| base == filter)
    }

    fn matches_printing(&self, number: &str) -> bool {
        self.printing.eq_ignore_ascii_case(number)
            || self
                .source_id
                .as_ref()
                .is_some_and(|id| id.eq_ignore_ascii_case(number))
    }
}

pub struct CardIndex {
    rows: Vec<Row>,
    ids: HashMap<String, usize>,
}

fn element_name(element: Element) -> &'static str {
    match element {
        Element::Grass => "草",
        Element::Fire => "火",
        Element::Water => "水",
        Element::Lightning => "雷",
        Element::Psychic => "超",
        Element::Fighting => "斗",
        Element::Darkness => "恶",
        Element::Metal => "钢",
        Element::Dragon => "龙",
        Element::Colorless => "无色",
    }
}

fn fold(s: &str) -> String {
    s.to_lowercase().replace('é', "e").replace('’', "'")
}

impl CardIndex {
    pub fn new(c: &Catalog) -> Self {
        let mut ids = HashMap::new();
        let mut rows = Vec::with_capacity(c.cards.len());
        let region = c.scope()["region"].as_str().unwrap_or("").to_owned();
        for (i, card) in c.cards.iter().enumerate() {
            let (group, subtype, element) = match &card.kind {
                Kind::Pokemon(p) => {
                    let stage = if p.printed_basic {
                        "基础"
                    } else if p.stage2 {
                        "2 阶"
                    } else {
                        "1 阶"
                    };
                    (Group::Pokemon, stage, element_name(p.element))
                }
                Kind::Stadium(_) => (
                    Group::Trainer,
                    match card.stadium_half {
                        Some(StadiumHalf::Left) => "竞技场·左",
                        Some(StadiumHalf::Right) => "竞技场·右",
                        None => "竞技场",
                    },
                    "",
                ),
                Kind::Tool(_) => (Group::Trainer, "道具", ""),
                Kind::Trainer(t) if t.supporter() => (Group::Trainer, "支援者", ""),
                Kind::Trainer(_) => (Group::Trainer, "物品", ""),
                Kind::Energy(e) => (Group::Energy, "基本能量", element_name(*e)),
                Kind::Special(_) => (Group::Energy, "特殊能量", ""),
            };
            let raw = c.source(&card.id).expect("compiled card has a source");
            let identity = c.identity(&card.id).unwrap_or(&Value::Null);
            let mut names = vec![card.name.as_str()];
            for key in [
                &raw["name_en"],
                &raw["en_id"],
                &identity["names"]["en"],
                &identity["names"]["zh-CN"],
            ] {
                if let Some(alias) = key.as_str() {
                    names.push(alias);
                }
            }
            let mut aliases = Vec::new();
            let printing = if let Some(print) = c.printing(i) {
                aliases.extend([print.official_id.as_str(), print.source_id.as_str()]);
                print.official_id.as_str()
            } else {
                aliases.extend(c.official_ids(&card.id));
                aliases.extend(
                    raw["printings"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str),
                );
                aliases.first().copied().unwrap_or(&card.id)
            };
            let qualified: Vec<_> = aliases.iter().map(|id| format!("{region}:{id}")).collect();
            aliases.extend(qualified.iter().map(String::as_str));
            if c.printing(i).is_none_or(|p| p.rules_index == i) {
                aliases.push(card.id.as_str());
                if let Some(uid) = c.canonical_id(&card.id) {
                    aliases.push(uid);
                }
                aliases.extend(
                    identity["versions"][&region]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str),
                );
            }
            for alias in aliases {
                ids.insert(alias.to_owned(), i);
                names.push(alias);
            }
            // Names such as "厄诡椪 水井面具ex" should also match input without spaces.
            names.sort_unstable();
            names.dedup();
            let names = fold(&names.join("\n")).replace(' ', "");
            let category = match group {
                Group::Pokemon => "宝可梦 Pokemon",
                Group::Trainer => "训练家 Trainer",
                Group::Energy => "能量 Energy",
            };
            let terms = fold(&format!(
                "{category} {subtype} {element} {} {} {} {}",
                raw["text"].as_str().unwrap_or(""),
                raw["subtypes"],
                raw["types"],
                raw["stage"].as_str().unwrap_or("")
            ));
            rows.push(Row {
                group,
                subtype,
                element,
                printing: printing.to_owned(),
                source_id: c.printing(i).and_then(|p| {
                    (!p.source_id.eq_ignore_ascii_case(printing)).then(|| p.source_id.clone())
                }),
                rank: i,
                names,
                terms,
            });
        }
        if c.printing(0).is_some() {
            let mut order: Vec<_> = (0..rows.len()).collect();
            order.sort_by(|&a, &b| c.printing(a).unwrap().compare(c.printing(b).unwrap()));
            for (rank, i) in order.into_iter().enumerate() {
                rows[i].rank = rank;
            }
        }
        Self { rows, ids }
    }

    pub fn search(&self, query: &str, group: Option<Group>, element: Option<&str>) -> Vec<usize> {
        self.search_filtered(query, group, element, None)
    }

    /// The parent subtype (e.g. 竞技场) includes its variants (竞技场·左 and
    /// 竞技场·右). Selecting a variant restricts results to that exact half.
    pub fn search_filtered(
        &self,
        query: &str,
        group: Option<Group>,
        element: Option<&str>,
        subtype: Option<&str>,
    ) -> Vec<usize> {
        let query = fold(query);
        let words: Vec<_> = query.split_whitespace().collect();
        let phrase = words.concat();
        let mut found = Vec::new();
        for (i, row) in self.rows.iter().enumerate() {
            if group.is_some_and(|g| g != row.group)
                || element.is_some_and(|e| e != row.element)
                || subtype.is_some_and(|s| !row.matches_subtype(s))
            {
                continue;
            }
            // Local collector numbers outrank a translated card's foreign ID
            // and the logical ID shared by other printings of the same card.
            if row.matches_printing(&phrase) {
                found.push((0, i));
            } else if words.iter().all(|w| row.names.contains(w)) {
                let exact = !phrase.is_empty() && row.names.lines().any(|name| name == phrase);
                found.push((if exact { 1 } else { 2 }, i));
            } else if words
                .iter()
                .all(|w| row.names.contains(w) || row.terms.contains(w))
            {
                found.push((3, i));
            }
        }
        found.sort_by_key(|&(priority, i)| (priority, self.rows[i].rank));
        found.into_iter().map(|(_, i)| i).collect()
    }

    pub fn entries(&self, deck: &Deck) -> Vec<(usize, usize)> {
        let mut cards: Vec<_> = deck
            .iter()
            .filter_map(|(k, &n)| Some((self.id(k)?, n)))
            .collect();
        cards.sort_by_key(|&(i, _)| self.rows[i].rank);
        // A deck may mix legacy IDs and collector numbers for the same print.
        // Different physical prints and different rules keep distinct rows.
        cards.dedup_by(|next, first| {
            if next.0 != first.0 {
                return false;
            }
            first.1 += next.1;
            true
        });
        cards
    }

    /// The physical order inside each group is the same as in the catalog.
    /// Grouping never changes a deck's counts or its shuffle order.
    pub fn groups(&self, deck: &Deck, order: Arrangement) -> Vec<DeckGroup<'_>> {
        let mut buckets = BTreeMap::new();
        for (i, count) in self.entries(deck) {
            let row = &self.rows[i];
            let key = match order {
                Arrangement::Category => (row.group as usize, row.group.name()),
                Arrangement::Element if row.element.is_empty() => (1, row.subtype),
                Arrangement::Element => (0, row.element),
                Arrangement::Set => {
                    let id = row.printing.as_str();
                    (0, id.rsplit_once('-').map_or(id, |(set, _)| set))
                }
            };
            buckets.entry(key).or_insert_with(Vec::new).push((i, count));
        }
        let mut groups: Vec<_> = buckets
            .into_iter()
            .map(|((_, name), cards)| DeckGroup { name, cards })
            .collect();
        if order == Arrangement::Set {
            groups.sort_by(|a, b| compare_numbers(a.name, b.name));
        }
        groups
    }

    pub fn totals(&self, deck: &Deck) -> [usize; 3] {
        let mut counts = [0; 3];
        for (i, n) in self.entries(deck) {
            counts[self.group(i) as usize] += n;
        }
        counts
    }
    pub fn group(&self, i: usize) -> Group {
        self.rows[i].group
    }
    pub fn element(&self, i: usize) -> &str {
        self.rows[i].element
    }
    pub fn subtype(&self, i: usize) -> &str {
        self.rows[i].subtype
    }
    pub fn printing(&self, i: usize) -> &str {
        &self.rows[i].printing
    }
    pub fn id(&self, key: &str) -> Option<usize> {
        self.ids.get(key).copied()
    }
    pub fn find_exact_name(&self, name: &str) -> Option<usize> {
        let key = fold(name).replace(' ', "");
        if key.is_empty() {
            return None;
        }
        self.rows
            .iter()
            .enumerate()
            .filter(|(_, row)| row.names.lines().any(|n| n == key))
            .min_by_key(|(_, row)| row.rank)
            .map(|(i, _)| i)
    }
}

#[derive(Clone, Debug, Default)]
pub struct ParsedDeck {
    pub deck: Deck,
    pub total: usize,
    pub missing: Vec<String>,
    pub warnings: Vec<String>,
}

fn basic_energy_element(name: &str) -> Option<Element> {
    let lower = fold(name);
    let compact = lower
        .replace("basic ", "")
        .replace("基本", "")
        .replace(" energy", "")
        .replace("能量", "")
        .replace('{', "")
        .replace('}', "")
        .trim()
        .to_owned();
    match compact.as_str() {
        "grass" | "g" | "草" => Some(Element::Grass),
        "fire" | "r" | "火" => Some(Element::Fire),
        "water" | "w" | "水" => Some(Element::Water),
        "lightning" | "l" | "electric" | "雷" => Some(Element::Lightning),
        "psychic" | "p" | "超" => Some(Element::Psychic),
        "fighting" | "f" | "斗" => Some(Element::Fighting),
        "darkness" | "dark" | "d" | "恶" => Some(Element::Darkness),
        "metal" | "steel" | "m" | "钢" => Some(Element::Metal),
        _ => None,
    }
}

fn is_deck_header(line: &str) -> bool {
    let lower = fold(line);
    let trimmed = lower.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("//") {
        return true;
    }
    if let Some((label, rest)) = trimmed.split_once(':') {
        let label = label.trim();
        let rest = rest.trim();
        if (rest.is_empty() || rest.chars().all(|c| c.is_ascii_digit()))
            && matches!(
                label,
                "pokemon"
                    | "trainer"
                    | "trainers"
                    | "energy"
                    | "total cards"
                    | "total"
                    | "宝可梦"
                    | "训练家"
                    | "能量"
                    | "总计"
                    | "合计"
            )
        {
            return true;
        }
    }
    false
}

/// Parse PTCGL / Limitless style deck list text (e.g. `4 Dreepy ASC 158`)
/// against the currently loaded catalog. Unmatched lines are reported instead
/// of silently dropped.
pub fn parse_deck_text(c: &Catalog, idx: &CardIndex, text: &str) -> ParsedDeck {
    let mut result = ParsedDeck::default();
    let find_basic_energy = |el: Element| -> Option<usize> {
        c.cards
            .iter()
            .position(|card| matches!(card.kind, Kind::Energy(e) if e == el))
    };
    for raw in text.lines() {
        let line = raw
            .trim()
            .trim_start_matches(|ch: char| ch == '*' || ch == '-' || ch == '•')
            .trim();
        if is_deck_header(line) {
            continue;
        }
        let tokens: Vec<&str> = line.split_whitespace().collect();
        if tokens.len() < 2 {
            result.missing.push(line.to_owned());
            continue;
        }
        let count_str = tokens[0].trim_end_matches('x').trim_end_matches('X');
        let Ok(count) = count_str.parse::<usize>() else {
            result.missing.push(line.to_owned());
            continue;
        };
        if count == 0 || count > 60 {
            result.missing.push(line.to_owned());
            continue;
        }
        let rest = &tokens[1..];
        let mut matched: Option<usize> = None;

        // 1. Try trailing "<SET> <NUM>" exact printing IDs first.
        if rest.len() >= 3 {
            let set = rest[rest.len() - 2];
            let num = rest[rest.len() - 1];
            let num_stripped = num.trim_start_matches('0');
            let num_stripped = if num_stripped.is_empty() { "0" } else { num_stripped };
            let candidates = [
                format!("{set}-{num}"),
                format!("{set}-{num_stripped}"),
                format!("{}-{num}", set.to_ascii_lowercase()),
                format!("{}-{num_stripped}", set.to_ascii_lowercase()),
                format!("{}-{num}", set.to_ascii_uppercase()),
                format!("{}-{num_stripped}", set.to_ascii_uppercase()),
                format!("{}-{:0>3}", set.to_ascii_uppercase(), num_stripped),
            ];
            for cand in &candidates {
                if let Some(i) = idx.id(cand) {
                    matched = Some(i);
                    break;
                }
            }
            if matched.is_none() {
                let name = rest[..rest.len() - 2].join(" ");
                matched = idx
                    .find_exact_name(&name)
                    .or_else(|| basic_energy_element(&name).and_then(find_basic_energy));
            }
        }

        // 2. Try full rest as a card name or basic energy shorthand.
        if matched.is_none() {
            let full_name = rest.join(" ");
            matched = idx
                .find_exact_name(&full_name)
                .or_else(|| basic_energy_element(&full_name).and_then(find_basic_energy));
        }

        // 3. Last resort: strip a trailing single token if it looks like a set-number (e.g. `SVE-5`).
        if matched.is_none() && rest.len() >= 2 {
            let last = rest[rest.len() - 1];
            if last.contains('-') {
                matched = idx.id(last).or_else(|| idx.id(&last.to_ascii_lowercase()));
            }
            if matched.is_none() {
                let name = rest[..rest.len() - 1].join(" ");
                matched = idx
                    .find_exact_name(&name)
                    .or_else(|| basic_energy_element(&name).and_then(find_basic_energy));
            }
        }

        if let Some(i) = matched {
            let mut added = 0usize;
            for _ in 0..count {
                match add(c, &mut result.deck, i) {
                    Ok(()) => {
                        added += 1;
                        result.total += 1;
                    }
                    Err(e) => {
                        result.warnings.push(format!("{line} · {e}"));
                        break;
                    }
                }
            }
            if added == 0 && result.warnings.last().is_none_or(|w| !w.starts_with(line)) {
                result.missing.push(line.to_owned());
            }
        } else {
            result.missing.push(line.to_owned());
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::fixtures::{library, root};

    // GPUI dependencies can enable serde_json/preserve_order. All eligible
    // cards must still pass the engine's revision and effect checks.
    #[test]
    fn desktop_features_preserve_full_card_coverage() {
        for region in ["zh-CN", "en"] {
            let report = library(region).c.coverage();
            assert_eq!(report["complete"], true, "{region}: {}", report["reasons"]);
            assert_eq!(report["playable"], report["eligible"]);
        }
    }

    #[test]
    fn bundled_decks_come_first_and_play_in_their_own_region() {
        for region in ["en", "zh-CN"] {
            let lib = library(region);
            let c = lib.c;
            let decks = &lib.entries;
            assert_eq!(decks.iter().take_while(|d| !d.custom).count(), 34);
            assert_eq!(decks[0].name, "火系示例");
            assert_eq!(decks[1].name, "水系示例");
            assert_eq!(lib.selected, [2, 3]);
            assert_eq!(lib.lineups, [decks[2].deck.clone(), decks[3].deck.clone()]);
            assert_ne!(lib.lineups[0], lib.lineups[1]);
            for entry in decks {
                assert!(entry.deck.keys().all(|k| c.lookup(k).unwrap().id == *k));
                validate(c, &entry.deck).unwrap();
            }
        }
    }

    #[test]
    fn initial_pair_skips_duplicate_registrations_and_custom_entries() {
        let lib = library("en");
        let mut entries = lib.entries[..4].to_vec();
        entries.insert(3, entries[2].clone());
        assert_eq!(initial_pair(lib.c, &entries).unwrap(), [2, 4]);
        entries[4].custom = true;
        assert_eq!(initial_pair(lib.c, &entries).unwrap(), [0, 1]);
    }

    #[test]
    fn search_by_translation_printing_effect_type_and_group() {
        let index = &library("zh-CN").index;
        let i = index.id("cn-001381e4696d1629").unwrap();
        assert_eq!(index.id("CSVH4pC-001"), Some(i));
        assert_eq!(index.id("zh-CN:CSV1C-008"), Some(i));
        assert_eq!(index.subtype(i), "2 阶");
        assert_eq!(index.group(i), Group::Pokemon);
        assert_eq!(index.element(i), "草");
        assert!(!index.printing(i).is_empty());
        for query in [
            "狙射树枭",
            "DECiDUEye ex",
            "csvh4pc-001",
            "狩猎之矢",
            "无拘无束 草",
        ] {
            assert!(index
                .search(query, Some(Group::Pokemon), Some("草"))
                .contains(&i));
        }
        assert!(!index.search("狙射树枭", None, Some("火")).contains(&i));
        assert!(!index
            .search("狙射树枭", Some(Group::Trainer), None)
            .contains(&i));
        assert!(!index.search("厄诡椪水井面具", None, None).is_empty());
        let en = &library("en").index;
        assert_eq!(
            en.search("sv5-1", None, None).first().copied(),
            en.id("sv5-1")
        );
        let p = en.id("card:sv8pt5-28").unwrap();
        assert_eq!(en.id("cn-91c01398bb186f79"), None);
        assert!(en.search("皮卡丘", None, Some("雷")).contains(&p));
        assert!(en.search("pikachu thunder", None, None).contains(&p));
        assert_eq!(en.search("", Some(Group::Energy), Some("草")).len(), 1);
    }

    #[test]
    fn copy_and_ace_limits_apply_while_editing_but_energy_can_repeat() {
        let lib = library("en");
        let c = lib.c;
        let idx = &lib.index;
        let mut deck = Deck::new();
        let basic = idx.id("sv5-44").unwrap();
        for _ in 0..4 {
            add(c, &mut deck, basic).unwrap();
        }
        assert!(add(c, &mut deck, idx.id("me4-19").unwrap()).is_err());
        let aces: Vec<_> = c
            .cards
            .iter()
            .enumerate()
            .filter(|(_, card)| card.ace())
            .map(|(i, _)| i)
            .collect();
        add(c, &mut deck, aces[0]).unwrap();
        assert!(add(c, &mut deck, aces[1]).is_err());
        assert!(remove(c, &mut deck, aces[0]));
        assert!(!remove(c, &mut deck, aces[0]));
        for _ in 0..56 {
            add(c, &mut deck, idx.id("sve-3").unwrap()).unwrap();
        }
        validate(c, &deck).unwrap();
        assert!(add(c, &mut deck, idx.id("sve-3").unwrap()).is_err());
        assert!(validate(c, &Deck::from([("sve-3".into(), 60)]))
            .unwrap_err()
            .contains("基础宝可梦"));
    }

    #[test]
    fn deck_names_distinguish_devices_from_ordinary_words() {
        for name in [
            "cOn",
            "Prn.v1",
            "LPT1",
            "nUl .test",
            "com²",
            "Aux",
            "CONOUT$",
        ] {
            assert!(crate::library::reserved_windows_name(name), "{name}");
        }
        for name in ["Console", "LPT10", "COMBO.9", "火系 · 1", "Deck.CON"] {
            assert!(!crate::library::reserved_windows_name(name), "{name}");
        }
        assert_eq!(name_matches("My Deck", "my deck"), cfg!(windows));
    }

    #[test]
    fn safe_custom_save_reload_and_explicit_overwrite() {
        let c = library("en").c;
        let dir = std::env::temp_dir().join(format!("ptcg-deck-{:016x}", rand::random::<u64>()));
        fs::create_dir(&dir).unwrap();
        let examples = dir.join("decks");
        fs::create_dir(&examples).unwrap();
        for file in ["en-fire.json", "en-water.json"] {
            fs::copy(root().join("decks").join(file), examples.join(file)).unwrap();
        }
        let decks = load(&dir, "en", c).unwrap();
        let a = &decks[0].deck;
        let b = &decks[1].deck;
        for invalid in ["", ".", "../en-fire", "/a", "a\\b", "x\ny"] {
            assert!(save(&dir, "en", invalid, a, c, false).is_err());
        }
        assert!(save(&dir, "zh-CN", "x", a, c, false).is_err());
        assert!(save(&dir, "en", "x", &Deck::new(), c, false).is_err());
        let name = "实验 01";
        let entry = save(&dir, "en", name, a, c, false).unwrap();
        assert!(entry.custom);
        assert_eq!(entry.name, name);
        assert!(save(&dir, "en", name, b, c, false).is_err());
        assert_eq!(load(&dir, "en", c).unwrap()[2].deck, *a);
        save(&dir, "en", name, b, c, true).unwrap();
        fs::write(examples.join("custom/en/broken.json"), "invalid").unwrap();
        let restored = load(&dir, "en", c).unwrap();
        assert_eq!(restored.len(), 3);
        assert_eq!(restored[2].deck, *b);
        assert_eq!(restored[0].deck, *a);
        assert_eq!(Library::open(&dir, "en", c).unwrap().selected, [0, 1]);
        fs::remove_dir_all(dir).unwrap();
    }
}
