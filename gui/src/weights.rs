//! User weights are separate from the read-only model bundle. A match owns
//! its policies, so changing a selection only affects the next deal.
use super::*;
use cardlab::{
    client::{Battle, Computer},
    neural::Master,
    policy::Policy,
};
use gpui::Div;
use std::{fs, io, path::Path, sync::Arc};

const ROLES: [&str; 3] = ["Computer", "Computer I", "Computer II"];
const FILE: &str = "file:";
const LIMIT: u64 = 128 * 1024 * 1024;

fn slot(mode: Mode, seat: usize) -> usize {
    if mode == Mode::Watch { 1 + seat } else { 0 }
}
fn format_index(region: &str) -> usize {
    usize::from(region == "en")
}

fn directory(root: &Path) -> PathBuf {
    cardlab::library::user_root(root).join("mods/weights")
}
fn valid_name(name: &str) -> bool {
    !name.starts_with('.')
        && !name.contains(['/', '\\', ':'])
        && !name.chars().any(char::is_control)
        && Path::new(name)
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.eq_ignore_ascii_case("bin") || s.eq_ignore_ascii_case("json"))
}
fn regular(path: &Path) -> Result<fs::Metadata, String> {
    let m = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if !m.is_file() || m.len() == 0 || m.len() > LIMIT {
        return Err(tr("请选择不超过 128 MiB 的有效权重文件").into());
    }
    Ok(m)
}
fn check_dir(dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    if dir.is_symlink() || !dir.is_dir() {
        return Err(tr("无效的权重目录").into());
    }
    Ok(())
}

#[derive(Clone)]
struct Bot {
    policy: Policy,
    search: Option<Arc<Master>>,
    computer: Option<Arc<Computer>>,
}
impl Bot {
    fn plain(policy: Policy) -> Self {
        Self {
            policy,
            search: None,
            computer: None,
        }
    }
    fn search(m: Master) -> Self {
        Self {
            policy: Policy::Greedy,
            search: Some(Arc::new(m)),
            computer: None,
        }
    }
}

#[derive(serde::Deserialize)]
struct Header {
    format: Option<String>,
    region: Option<String>,
    registered: Option<serde::de::IgnoredAny>,
    tokens: Option<Vec<Option<(String, usize)>>>,
}

fn load_file(root: &Path, c: &Catalog, region: &str, path: &Path) -> Result<Bot, String> {
    regular(path)?;
    if path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("bin"))
    {
        let m =
            Master::load(path, c).or_else(|err| Master::load_transfer(path, c).map_err(|_| err))?;
        return Ok(Bot::search(m));
    }
    let h: Header = serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    if let Some(r) = &h.region
        && r != region
    {
        return Err(ui_format!(
            "权重适用于 {}，请先切换环境",
            "Switch to the {} format first",
            r
        ));
    }
    Ok(match h.format.as_deref() {
        None => Bot::plain(Policy::Trained(cardlab::learned::Weights::load(path)?)),
        Some("neural-puct-v1") => {
            // The teacher stores card vectors by catalog position. Do not
            // bootstrap a search model from a different ordering or region.
            let tokens = h
                .tokens
                .ok_or_else(|| tr("权重与当前卡池不兼容").to_owned())?;
            if tokens.iter().enumerate().any(|(i, t)| {
                t.as_ref()
                    .is_some_and(|(id, _)| c.cards.get(i).is_none_or(|card| card.id != *id))
            }) {
                return Err(tr("权重与当前卡池不兼容").into());
            }
            let teacher = cardlab::neural::Model::load(path)?;
            Bot::search(Master::bootstrap(&teacher, c, &[c])?)
        }
        Some("zero-v1") => Bot::plain(Policy::Zero(cardlab::zero::Weights::load(path)?)),
        Some("league-v1" | "league-experts-v1" | "league-planning-v1") => {
            let mut models = root.join("models");
            if h.registered.is_some() {
                models.push("registered");
            }
            let hand = if h.region.is_some() {
                format!("hand-{region}.json")
            } else {
                "hand.json".into()
            };
            Bot::search(Master::load_league(
                c,
                &models.join("transfer.bin"),
                path,
                &models.join(hand),
            )?)
        }
        _ => return Err(tr("不支持此权重格式").into()),
    })
}

fn resolve(root: &Path, c: &Catalog, region: &str, key: &str) -> Result<Bot, String> {
    if let Some(name) = key.strip_prefix(FILE).filter(|s| valid_name(s)) {
        let folder = directory(root);
        check_dir(&folder)?;
        return load_file(root, c, region, &folder.join(name))
            .map_err(|e| format!("{} · {name} · {e}", tr("无法加载权重")));
    }
    match key {
        "v27" if region == "zh-CN" => Ok(Bot {
            computer: Some(Arc::new(Computer::load(root, c, key)?)),
            ..Bot::plain(Policy::Greedy)
        }),
        "greedy" => Ok(Bot::plain(Policy::Greedy)),
        _ => Err(tr("不支持此权重格式").into()),
    }
}

fn import(root: &Path, c: &Catalog, region: &str, src: &Path) -> Result<String, String> {
    let name = src
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| valid_name(s))
        .ok_or_else(|| tr("不支持此权重格式").to_owned())?;
    regular(src)?;
    let dir = directory(root);
    check_dir(&dir)?;
    let dest = dir.join(name);
    let staging = dir.join(format!(
        ".import-{:016x}.{}",
        rand::random::<u64>(),
        src.extension().unwrap().to_string_lossy()
    ));
    // Only publish validated bytes, without replacing another import.
    let mut file = fs::File::create_new(&staging).map_err(|e| e.to_string())?;
    let result = (|| {
        use io::Read;
        fs::File::open(src)
            .and_then(|f| io::copy(&mut f.take(LIMIT + 1), &mut file))
            .map_err(|e| e.to_string())?;
        drop(file);
        load_file(root, c, region, &staging)
            .map_err(|e| format!("{} · {e}", tr("无法加载权重")))?;
        fs::hard_link(&staging, dest).map_err(|e| {
            if e.kind() == io::ErrorKind::AlreadyExists {
                tr("同名权重已存在，请更名后导入").to_owned()
            } else {
                e.to_string()
            }
        })?;
        Ok(name.to_owned())
    })();
    let _ = fs::remove_file(staging);
    result
}

#[derive(Default)]
pub(super) struct Manager {
    target: usize,
    files: Vec<(String, u64)>,
    removing: Option<usize>,
}
impl Manager {
    pub fn refresh(&mut self, root: &Path) -> Result<(), String> {
        self.removing = None;
        self.files.clear();
        let folder = directory(root);
        check_dir(&folder)?;
        for entry in fs::read_dir(folder).map_err(|e| e.to_string())?.flatten() {
            if let Ok(name) = entry.file_name().into_string()
                && valid_name(&name)
                && let Ok(m) = entry.path().symlink_metadata()
                && m.is_file()
            {
                self.files.push((name, m.len()));
            }
        }
        self.files.sort();
        Ok(())
    }
    fn name(&self, i: usize) -> Result<&str, String> {
        self.files
            .get(i)
            .map(|s| s.0.as_str())
            .ok_or_else(|| tr("请刷新后重新选择").into())
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) enum Command {
    Target(usize),
    Quick(usize, usize),
    Builtin(usize),
    Choose(usize),
    Import,
    Folder,
    Remove(usize),
    Cancel,
}

fn available(c: &Catalog, key: &str) -> bool {
    key == "greedy"
        || (key == "v27" && c.environment().preview == Some(cardlab::environment::Preview::Subway20))
}
fn title<'a>(_region: &str, key: &'a str) -> &'a str {
    MODELS
        .iter()
        .find(|(s, _)| *s == key)
        .map(|p| tr(p.1))
        .unwrap_or_else(|| key.strip_prefix(FILE).unwrap_or(key))
}

impl Desktop {
    fn selections(&self) -> &[String; 3] {
        &self.prefs.strategies[format_index(self.lib.region)]
    }

    pub(super) fn weighted_battle(
        &self,
        decks: [&Deck; 2],
        seed: u64,
    ) -> Result<Battle<'static>, String> {
        let mut bots: [Option<Bot>; 2] = [None, None];
        let mut loaded = std::collections::HashMap::new();
        for (seat, bot) in bots.iter_mut().enumerate() {
            if seat == 0 && self.mode.human() {
                continue;
            }
            let raw = self.selections()[slot(self.mode, seat)].as_str();
            let key = if raw == "v27" && !available(self.lib.c, raw) {
                "greedy"
            } else {
                raw
            };
            let entry = loaded.entry(key);
            let value = match entry {
                std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
                std::collections::hash_map::Entry::Vacant(e) => {
                    e.insert(resolve(&self.root, self.lib.c, self.lib.region, key)?)
                }
            };
            *bot = Some(value.clone());
        }
        let policies = bots.each_ref().map(|b| b.as_ref().map(|x| x.policy));
        let mut battle = Battle::new(self.lib.c, decks, policies, seed)?;
        for (seat, bot) in bots.into_iter().enumerate() {
            let Some(bot) = bot else { continue };
            if let Some(computer) = bot.computer {
                battle = battle.with_computer(seat, computer)?;
            } else if let Some(search) = bot.search {
                battle = battle.with_search(seat, search)?;
            }
        }
        Ok(battle)
    }

    fn select_weight(&mut self, target: usize, key: String) -> Result<(), String> {
        let mut prefs = self.prefs.clone();
        prefs.strategies[format_index(self.lib.region)][target] = key;
        prefs.save(&self.root)?;
        self.prefs = prefs;
        Ok(())
    }

    pub(super) fn current_strategy(&self, side: usize) -> &str {
        let raw = self.selections()[slot(self.mode, side)].as_str();
        let key = if raw == "v27" && !available(self.lib.c, raw) {
            "greedy"
        } else {
            raw
        };
        title(self.lib.region, key)
    }

    pub(super) fn manage_weights(
        &mut self,
        cmd: Command,
        _win: &mut Window,
        cx: &mut Cx,
    ) -> Result<(), String> {
        use Command::*;
        let target = self.weights.target;
        let removing = self.weights.removing.take();
        match cmd {
            Target(n) => self.weights.target = n,
            Quick(side, i) => {
                self.select_weight(slot(self.mode, side), MODELS[i].0.into())?;
                self.modal = None;
            }
            Builtin(i) => self.select_weight(target, MODELS[i].0.into())?,
            Choose(i) => {
                let key = format!("{FILE}{}", self.weights.name(i)?);
                resolve(&self.root, self.lib.c, self.lib.region, &key)?;
                self.select_weight(target, key)?;
                self.notice = Some((true, tr("权重已校验，下局生效").into()));
            }
            Folder => {
                let path = directory(&self.root);
                check_dir(&path)?;
                cx.open_with_system(&path);
            }
            Import => {
                let pick = cx.prompt_for_paths(gpui::PathPromptOptions {
                    files: true,
                    directories: false,
                    multiple: false,
                    prompt: Some(tr("导入权重").to_owned().into()),
                });
                let (root, c, region) = (self.root.clone(), self.lib.c, self.lib.region);
                let english = self.prefs.english;
                cx.spawn(async move |this, cx| {
                    let result = match pick.await {
                        Ok(Ok(Some(paths))) if !paths.is_empty() => {
                            cx.background_executor()
                                .spawn(async move {
                                    let old = i18n::english();
                                    i18n::set(english);
                                    let res = import(&root, c, region, &paths[0]);
                                    i18n::set(old);
                                    res
                                })
                                .await
                        }
                        Ok(Err(e)) => Err(e.to_string()),
                        _ => return,
                    };
                    let _ = this.update(cx, |app, cx| {
                        let outcome = result.and_then(|name| {
                            app.weights.refresh(&app.root)?;
                            Ok(ui_format!(
                                "已导入 {}，请选择席位并启用",
                                "Imported {}. Choose a seat and press Use.",
                                name
                            ))
                        });
                        app.notice = Some(match outcome {
                            Ok(msg) => (true, msg),
                            Err(e) => (false, e),
                        });
                        cx.notify();
                    });
                })
                .detach();
            }
            Remove(i) if removing == Some(i) => {
                let name = self.weights.name(i)?.to_owned();
                let dir = directory(&self.root);
                check_dir(&dir)?;
                let archive = dir.join("disabled");
                check_dir(&archive)?;
                let src = dir.join(&name);
                let dest = archive.join(format!("{:016x}-{name}", rand::random::<u64>()));
                fs::rename(&src, &dest).map_err(|e| e.to_string())?;
                let mut prefs = self.prefs.clone();
                let key = format!("{FILE}{name}");
                for (v, fallback) in prefs
                    .strategies
                    .iter_mut()
                    .flatten()
                    .zip(Prefs::default().strategies.into_iter().flatten())
                {
                    if v == &key {
                        *v = fallback;
                    }
                }
                if let Err(e) = prefs.save(&self.root) {
                    let _ = fs::rename(dest, src);
                    return Err(e);
                }
                self.prefs = prefs;
                self.weights.refresh(&self.root)?;
                self.notice = Some((true, tr("已移至 disabled 文件夹，可重新导入").into()));
            }
            Remove(i) => self.weights.removing = Some(i),
            Cancel => {}
        }
        Ok(())
    }

    pub(super) fn strategies(&self, side: usize, cx: &mut Cx) -> Div {
        let mut body = col().px_5().pb_5().gap(px(6.));
        let selected = self.selections()[slot(self.mode, side)].as_str();
        let selected = if selected == "v27" && !available(self.lib.c, selected) {
            "greedy"
        } else {
            selected
        };
        for (i, (key, _)) in MODELS.iter().enumerate() {
            if !available(self.lib.c, key) {
                continue;
            }
            body = body.child(
                option(
                    cx,
                    title(self.lib.region, key),
                    Cmd::Weights(Command::Quick(side, i)),
                    selected == *key,
                )
                .h(px(41.)),
            );
        }
        body
    }

    pub(super) fn weights_panel(&self, cx: &mut Cx) -> Div {
        use Command::*;
        let target = self.weights.target;
        let region = self.lib.region;
        let raw_selected = &self.selections()[target];
        let selected = if raw_selected == "v27" && !available(self.lib.c, raw_selected) {
            "greedy"
        } else {
            raw_selected.as_str()
        };
        let mut seats = row().gap_2();
        for (i, who) in ROLES.iter().enumerate() {
            let on = target == i;
            seats = seats.child(
                hit(cx, Cmd::Weights(Target(i)))
                    .flex_1()
                    .min_w_0()
                    .rounded(px(8.))
                    .px_3()
                    .py_2()
                    .border_1()
                    .border_color(rgb(if on { skin().teal } else { skin().edge }))
                    .bg(rgb(if on { skin().mint } else { skin().raised }))
                    .hover(|d| d.opacity(0.84))
                    .child(bold(who, 14., if on { skin().teal } else { skin().ink }))
                    .child(
                        label(
                            {
                                let raw = self.selections()[i].as_str();
                                let key = if raw == "v27" && !available(self.lib.c, raw) {
                                    "greedy"
                                } else {
                                    raw
                                };
                                title(region, key)
                            },
                            12.,
                            skin().slate,
                        )
                        .truncate(),
                    ),
            );
        }

        let mut list = scroll("weight-files").gap_2();
        let missing = selected
            .strip_prefix(FILE)
            .is_some_and(|name| !self.weights.files.iter().any(|(s, _)| s == name));
        if missing {
            list = list.child(label(
                "找不到已选权重，请重新导入或改用内置策略",
                13.,
                skin().danger,
            ));
        }
        for (i, (name, bytes)) in self.weights.files.iter().enumerate() {
            let active = selected.strip_prefix(FILE) == Some(name.as_str());
            let confirm = self.weights.removing == Some(i);
            let mut item = row()
                .flex_shrink_0()
                .gap_2()
                .px_3()
                .h(px(51.))
                .rounded(px(8.))
                .bg(rgb(skin().raised))
                .child(bold(name, 14., skin().ink).truncate().flex_1().min_w_0());
            if confirm {
                item = item
                    .child(label("移出后相关席位恢复默认", 12., skin().gold))
                    .child(button(cx, "取消", Cmd::Weights(Cancel), Tone::Plain))
                    .child(button(cx, "确认移出", Cmd::Weights(Remove(i)), Tone::Red));
            } else {
                let size = if *bytes < 1048576 {
                    format!("{} KB", bytes.div_ceil(1024))
                } else {
                    format!("{:.1} MB", *bytes as f64 / 1048576.)
                };
                item = item
                    .child(label(size, 12., skin().muted))
                    .child(option(
                        cx,
                        if active { "已启用" } else { "启用" },
                        Cmd::Weights(Choose(i)),
                        active,
                    ))
                    .child(button(cx, "移出", Cmd::Weights(Remove(i)), Tone::Plain));
            }
            list = list.child(item);
        }
        list = list.child(bold("内置策略", 14., skin().slate).mt_1());
        {
            let mut group = row().gap_2().flex_shrink_0();
            for (i, &(key, _)) in MODELS.iter().enumerate() {
                if !available(self.lib.c, key) {
                    continue;
                }
                group = group.child(
                    option(
                        cx,
                        title(region, key),
                        Cmd::Weights(Builtin(i)),
                        selected == key,
                    )
                    .flex_1()
                    .h(px(37.)),
                );
            }
            list = list.child(group);
        }
        col()
            .flex_1()
            .px_5()
            .pb_4()
            .gap_3()
            .child(
                row()
                    .gap_2()
                    .child(bold("权重管理", 18., skin().ink))
                    .child(tag(format_label(self.format_key), skin().teal, skin().mint))
                    .child(spacer())
                    .child(button(cx, "打开目录", Cmd::Weights(Folder), Tone::Dark))
                    .child(button(
                        cx,
                        "刷新",
                        Cmd::Set(Setting::Tab(Section::Weights)),
                        Tone::Dark,
                    ))
                    .child(button(cx, "导入权重", Cmd::Weights(Import), Tone::Primary)),
            )
            .child(seats)
            .child(label(
                "先选择席位，再启用权重。支持 .bin 和 .json，下一局生效。",
                13.,
                skin().muted,
            ))
            .child(list)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_and_seat_selections_are_independent_on_disk() {
        let root = std::env::temp_dir().join(format!("ptcg-slots-{:016x}", rand::random::<u64>()));
        let mut p = Prefs::default();
        p.strategies[format_index("zh-CN")][slot(Mode::Human, 1)] = "zero".into();
        p.strategies[format_index("zh-CN")][slot(Mode::Watch, 0)] = "file:新模型.bin".into();
        p.strategies[format_index("en")][slot(Mode::Watch, 1)] = "event".into();
        p.save(&root).unwrap();
        let r = Prefs::load(&root);
        assert_eq!(r.strategies[0], ["v27", "file:新模型.bin", "v27"]);
        assert_eq!(r.strategies[1], ["greedy"; 3]);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn import_rejects_invalid_duplicate_or_unsafe_files_without_replacing_anything() {
        let root = std::env::temp_dir().join(format!("ptcg-import-{:016x}", rand::random::<u64>()));
        let c = catalog("zh-CN").unwrap();
        fs::create_dir_all(&root).unwrap();
        let src = root.join("test.json");
        fs::write(
            &src,
            serde_json::json!({"weights":cardlab::learned::PRIOR}).to_string(),
        )
        .unwrap();
        let name = import(&root, c, "zh-CN", &src).unwrap();
        assert_eq!(name, "test.json");
        let copy = directory(&root).join(&name);
        let bytes = fs::read(&src).unwrap();
        assert_eq!(fs::read(&copy).unwrap(), bytes);
        assert!(import(&root, c, "zh-CN", &src).is_err());
        assert!(matches!(
            resolve(&root, c, "zh-CN", "file:test.json").unwrap().policy,
            Policy::Trained(_)
        ));
        fs::write(root.join("bad.bin"), b"invalid").unwrap();
        fs::write(root.join("bad.json"), b"{}").unwrap();
        for f in ["bad.bin", "bad.json"] {
            assert!(import(&root, c, "zh-CN", &root.join(f)).is_err());
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(&src, directory(&root).join("link.json")).unwrap();
        for key in [
            "file:../../zero.json",
            "file:/tmp/zero.json",
            "file:link.json",
            "file:nested/x.bin",
            "file:missing.bin",
        ] {
            assert!(resolve(&root, c, "zh-CN", key).is_err());
        }
        let mut list = Manager::default();
        list.refresh(&root).unwrap();
        assert_eq!(list.files, [(name, bytes.len() as u64)]);
        assert_eq!(fs::read(copy).unwrap(), bytes);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn project_checkpoints_use_engine_validation_and_the_correct_region() {
        let root = cardlab::library::project_root();
        let c = catalog("zh-CN").unwrap();
        let read = |file: &str| load_file(&root, c, "zh-CN", &root.join("models").join(file));
        assert!(
            read("registered/planning-zh-CN.json")
                .unwrap()
                .search
                .is_some()
        );
        assert!(read("registered/hand-zh-CN.json").is_err());
        let en = catalog("en").unwrap();
        let preview = catalog("zh-CN-20.0").unwrap();
        assert!(resolve(&root, preview, "zh-CN", "v27").unwrap().computer.is_some());
        assert!(resolve(&root, c, "zh-CN", "v27").is_err());
        assert!(resolve(&root, en, "en", "v27").is_err());
        for key in ["v20", "v21", "leader", "zero", "random", "event", "trained"] {
            assert!(resolve(&root, c, "zh-CN", key).is_err());
        }
        assert!(matches!(
            resolve(&root, en, "en", "greedy").unwrap().policy,
            Policy::Greedy
        ));
    }
}
