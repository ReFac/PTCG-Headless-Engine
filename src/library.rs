//! Join localized source records through a checked, chronological printing index.
//! Only the requested region supplies rules to the compiler.
mod editions;
mod subway;
pub use editions::Printing;
mod sets;
pub use sets::{compare_numbers, read_snapshot};
pub(crate) use sets::{regional_rows, unpack, valid_code};

use crate::{Catalog, Deck, Environment};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
};

/// Windows treats these as devices even when followed by a file extension.
pub(crate) fn reserved_windows_name(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || stem
        .strip_prefix("COM")
        .or_else(|| stem.strip_prefix("LPT"))
        .is_some_and(|n| n.chars().count() == 1 && "123456789¹²³".contains(n))
}

/// Resolve only the engine's data and model files. Caller-supplied paths
/// (decks, custom snapshots, configuration) always use the caller's cwd.
pub fn project_root() -> PathBuf {
    if let Some(root) = std::env::var_os("PTCG_HEADLESS_ROOT").filter(|p| !p.is_empty()) {
        return PathBuf::from(root);
    }
    let manifest = "data/catalog/manifest.json";
    #[cfg(target_os = "macos")]
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|exe| bundle_resources(&exe))
    {
        return dir;
    }
    let local = PathBuf::from(".");
    if local.join(manifest).is_file() {
        return local;
    }
    // Standard Cargo layouts include target/{debug,release} and
    // target/<triple>/{debug,release}/examples. Nested desktop and server
    // test executables can also live in <crate>/target/debug/build/<pkg>/out/
    if let Ok(exe) = std::env::current_exe() {
        if let Some(root) = exe
            .ancestors()
            .skip(1)
            .take(8)
            .find(|p| p.join(manifest).is_file())
        {
            return root.to_owned();
        }
    }
    local
}

#[cfg(any(target_os = "macos", test))]
fn bundle_resources(exe: &Path) -> Option<PathBuf> {
    let bin = exe.parent()?;
    let contents = bin.parent()?;
    let resources = contents.join("Resources");
    (bin.ends_with("Contents/MacOS")
        && contents.join("Info.plist").is_file()
        && resources.join("data/catalog/manifest.json").is_file())
    .then_some(resources)
}

/// Installed macOS bundles are sealed. Keep per-user state across upgrades,
/// while source trees and portable installs retain their original layout.
pub fn user_root(root: &Path) -> PathBuf {
    #[cfg(target_os = "macos")]
    if root.ends_with("Contents/Resources") && root.with_file_name("Info.plist").is_file() {
        if let Some(home) = std::env::var_os("HOME").filter(|p| !p.is_empty()) {
            return PathBuf::from(home).join("Library/Application Support/PTCG");
        }
    }
    root.to_owned()
}

pub fn region_name(s: &str) -> Result<&'static str, String> {
    match s.trim().replace('_', "-").to_ascii_lowercase().as_str() {
        "zh-cn" | "zh" | "cn" | "chinese" | "zh-hans" | "zh-hans-cn" | "中文" | "简中"
        | "简体中文" | "简体" | "中国大陆" => Ok("zh-CN"),
        "en" | "en-us" | "english" | "英文" | "英语" => Ok("en"),
        _ => Err(format!("unsupported region {s}")),
    }
}
fn valid_date(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 10
        || !b.iter().enumerate().all(|(i, c)| {
            if i == 4 || i == 7 {
                *c == b'-'
            } else {
                c.is_ascii_digit()
            }
        })
    {
        return false;
    }
    let year = s[..4].parse::<usize>().unwrap();
    let month = s[5..7].parse::<usize>().unwrap();
    let day = s[8..].parse::<usize>().unwrap();
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = [
        0,
        31,
        28 + usize::from(leap),
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    year > 0 && day > 0 && month <= 12 && day <= days[month]
}
fn checked(path: &Path, expected: &str) -> Result<String, String> {
    let content = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let h = content.bytes().fold(0xcbf29ce484222325u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
    });
    if format!("{h:016x}") != expected {
        return Err(format!(
            "{} changed. Rebuild with python3 tools/catalog.py",
            path.display()
        ));
    }
    Ok(content)
}
fn field<'a>(v: &'a Value, key: &str) -> Result<&'a str, String> {
    v[key]
        .as_str()
        .ok_or_else(|| format!("missing {key} in catalog"))
}
fn records(path: &Path, expected: &str) -> Result<Vec<Value>, String> {
    checked(path, expected)?
        .lines()
        .enumerate()
        .map(|(n, s)| {
            serde_json::from_str(s).map_err(|e| format!("{}:{}: {e}", path.display(), n + 1))
        })
        .collect()
}
#[derive(Deserialize)]
struct Source {
    as_of: String,
    marks: Vec<String>,
    checksum: String,
    records: usize,
}
#[derive(Deserialize)]
struct Manifest {
    version: u32,
    sources: HashMap<String, Source>,
    checksums: HashMap<String, String>,
    inputs: HashMap<String, String>,
    identities: usize,
    printings: usize,
}
pub(crate) struct Library {
    region: &'static str,
    as_of: String,
    cards: HashMap<String, Value>,
    aliases: HashMap<String, String>,
    originals: HashMap<String, Value>,
    printings: HashMap<String, Vec<Value>>,
    unavailable_prints: HashSet<String>,
    foreign_records: HashSet<String>,
    editions: Option<editions::Editions>,
    pub(crate) preview_rules: HashMap<String, crate::cards::Kind>,
}
impl Library {
    fn uid(&self, id: &str) -> Option<&str> {
        self.aliases.get(id).map(String::as_str)
    }
    fn local(&self, id: &str) -> Option<&str> {
        self.cards.get(self.uid(id)?)?["versions"][self.region][0].as_str()
    }
    fn alias(&mut self, key: String, uid: &str) -> Result<(), String> {
        if let Some(previous) = self.aliases.insert(key.clone(), uid.to_owned()) {
            if previous != uid {
                return Err(format!("ambiguous catalog alias {key}"));
            }
        }
        Ok(())
    }
    fn normalize_env(&self, env: &mut Environment) -> Result<(), String> {
        let translate = |s: String| {
            self.local(&s)
                .map(str::to_owned)
                .ok_or_else(|| format!("unknown environment card {s}"))
        };
        env.banned_ids = std::mem::take(&mut env.banned_ids)
            .into_iter()
            .map(translate)
            .collect::<Result<_, _>>()?;
        for (id, size) in std::mem::take(&mut env.limits) {
            let id = translate(id)?;
            if env.limits.insert(id.clone(), size).is_some() {
                return Err(format!("duplicate environment limit for {id}"));
            }
        }
        for (id, when) in std::mem::take(&mut env.ability_gates) {
            let id = translate(id)?;
            if env.ability_gates.insert(id.clone(), when).is_some() {
                return Err(format!("duplicate ability gate for {id}"));
            }
        }
        let requirements = env
            .ability_gates
            .values_mut()
            .flatten()
            .chain(env.modifiers.iter_mut().flat_map(|m| &mut m.when));
        for count in requirements.map(|q| &mut q.count) {
            count.filter.ids = std::mem::take(&mut count.filter.ids)
                .into_iter()
                .map(translate)
                .collect::<Result<_, _>>()?;
        }
        for count in env.modifiers.iter_mut().filter_map(|m| m.per.as_mut()) {
            count.filter.ids = std::mem::take(&mut count.filter.ids)
                .into_iter()
                .map(translate)
                .collect::<Result<_, _>>()?;
        }
        Ok(())
    }
}
fn allowed(p: &Value, origin: &Value, env: &Environment, source: &Source, date: &str) -> bool {
    let basic = origin["category"] == "energy"
        && origin["subtypes"]
            .as_array()
            .is_some_and(|tags| tags.iter().any(|v| v == "Basic" || v == "基本能量"));
    let mark = p["regulation_mark"].as_str().unwrap_or("");
    if !basic
        && (!source.marks.iter().any(|m| m == mark)
            || !env.marks.is_empty() && !env.marks.contains(mark))
    {
        return false;
    }
    let released = p["release_date"].as_str();
    if released.is_some_and(|d| d > date) {
        return false;
    }
    if let Some(legal) = p["legal_from"].as_str() {
        return legal <= date;
    }
    if basic {
        return released.is_some();
    }
    // The English snapshot includes approved promos with no documented
    // first legal day. This provides evidence only for the snapshot itself.
    p["region"] == "en" && date == source.as_of
}
impl Catalog {
    pub(crate) fn standard_region(&self) -> Option<&'static str> {
        self.library.as_ref().map(|lib| lib.region)
    }

    pub fn standard(region: &str, env: Environment) -> Result<Self, String> {
        Self::from_library(project_root().join("data"), region, env)
    }
    pub fn from_library(
        root: impl AsRef<Path>,
        region: &str,
        mut env: Environment,
    ) -> Result<Self, String> {
        let region = region_name(region)?;
        if let Some(name) = &env.region {
            if region_name(name)? != region {
                return Err("scenario region mismatch".into());
            }
            env.region = Some(region.to_owned());
        }
        let root = root.as_ref();
        let index = root.join("catalog");
        let manifest: Manifest = serde_json::from_slice(
            &fs::read(index.join("manifest.json"))
                .map_err(|e| format!("catalog manifest: {e}. Run python3 tools/catalog.py"))?,
        )
        .map_err(|e| e.to_string())?;
        if !matches!(manifest.version, 1 | 2) {
            return Err("unsupported catalog version".into());
        }
        for path in [
            "reviewed-links.json",
            "errata.json",
            "en.meta.json",
            "zh-CN.meta.json",
            "releases/en.json",
            "releases/zh-CN.json",
        ] {
            checked(
                &root.join(path),
                manifest
                    .inputs
                    .get(path)
                    .ok_or("incomplete catalog manifest")?,
            )?;
        }
        let source = manifest.sources.get(region).ok_or("missing region")?;
        let as_of = env.as_of.clone().unwrap_or_else(|| source.as_of.clone());
        if !valid_date(&as_of) || as_of > source.as_of {
            return Err(format!(
                "expected YYYY-MM-DD no later than {}",
                source.as_of
            ));
        }
        let mut lib = Box::new(Library {
            region,
            as_of,
            cards: HashMap::new(),
            aliases: HashMap::new(),
            originals: HashMap::new(),
            printings: HashMap::new(),
            unavailable_prints: HashSet::new(),
            foreign_records: HashSet::new(),
            editions: None,
            preview_rules: HashMap::new(),
        });
        let mut order = vec![];
        for lang in ["zh-CN", "en"] {
            let meta = manifest
                .sources
                .get(lang)
                .ok_or("missing regional source")?;
            let folder = root.join("sets").join(lang);
            let rows = match manifest.inputs.get(&format!("sets/{lang}/index.json")) {
                Some(hash) if manifest.version == 2 => sets::load(&folder, lang, Some(hash))?,
                None if !folder.is_dir() => {
                    records(&root.join(format!("{lang}.jsonl")), &meta.checksum)?
                }
                _ => {
                    return Err(format!(
                        "stale set manifest for {lang}, run python3 tools/catalog.py"
                    ))
                }
            };
            if rows.len() != meta.records {
                return Err(format!("wrong record count for {lang}"));
            }
            for row in rows {
                let id = field(&row, "id")?.to_owned();
                if lang == region {
                    order.push(id.clone())
                } else {
                    lib.foreign_records.insert(id.clone());
                }
                if lib.originals.insert(id, row).is_some() {
                    return Err("duplicate source record".into());
                }
            }
        }
        let read = |name: &str| {
            records(
                &index.join(format!("{name}.jsonl")),
                manifest
                    .checksums
                    .get(name)
                    .ok_or("missing index checksum")?,
            )
        };
        for card in read("cards")? {
            let uid = field(&card, "id")?.to_owned();
            lib.alias(uid.clone(), &uid)?;
            for ids in card["versions"]
                .as_object()
                .ok_or("missing versions")?
                .values()
            {
                for record in ids.as_array().ok_or("malformed versions")? {
                    let id = record.as_str().ok_or("malformed record ID")?;
                    if !lib.originals.contains_key(id) {
                        return Err(format!("unknown catalog source {id}"));
                    }
                    lib.alias(id.to_owned(), &uid)?;
                }
            }
            lib.cards.insert(uid, card);
        }
        if lib.cards.len() != manifest.identities
            || lib.originals.keys().any(|id| !lib.aliases.contains_key(id))
        {
            return Err("incomplete identity index".into());
        }
        let prints = read("printings")?;
        if prints.len() != manifest.printings {
            return Err("incomplete printing index".into());
        }
        // Install local collector numbers before any unqualified foreign
        // printing aliases. SVP-105, for example, is a different card in
        // each language. The explicit regional keys always remain distinct.
        for p in &prints {
            let uid = field(p, "canonical_id")?;
            let pid = field(p, "id")?;
            let lang = field(p, "region")?;
            lib.alias(format!("{lang}:{pid}"), uid)?;
            if lang == region {
                lib.alias(pid.into(), uid)?;
            }
            if let Some(official) = p["official_id"].as_str() {
                lib.alias(format!("{lang}:{official}"), uid)?;
                if lang == region && official != pid {
                    lib.alias(official.into(), uid)?;
                }
            }
        }
        // Keep foreign-only aliases for catalog queries, never deck entries.
        // An alias already assigned above is a local print or a source record.
        for p in prints.iter().filter(|p| p["region"] != region) {
            let pid = field(p, "id")?;
            if !lib.aliases.contains_key(pid) {
                lib.alias(pid.into(), field(p, "canonical_id")?)?;
                lib.unavailable_prints.insert(pid.into());
            }
        }
        if let Some(crate::environment::Preview::Subway20) = env.preview {
            subway::install(&mut lib, root, &mut order, &mut env)?;
        }
        lib.normalize_env(&mut env)?;
        for (n, mut p) in prints.into_iter().enumerate() {
            let uid = field(&p, "canonical_id")?.to_owned();
            let rid = field(&p, "record")?;
            if lib.uid(rid) != Some(&uid) || p["sequence"] != n + 1 {
                return Err(format!("broken printing link {rid}"));
            }
            let pid = field(&p, "id")?;
            let lang = field(&p, "region")?;
            let active = lang == region
                && !env
                    .banned_ids
                    .contains(lib.local(rid).ok_or("no local record")?)
                && allowed(&p, &lib.originals[rid], &env, source, &lib.as_of);
            if !active {
                lib.unavailable_prints.insert(format!("{lang}:{pid}"));
                if let Some(official) = p["official_id"].as_str() {
                    lib.unavailable_prints.insert(format!("{lang}:{official}"));
                    if lang == region && !lib.originals.contains_key(official) {
                        lib.unavailable_prints.insert(official.to_owned());
                    }
                }
                // IDs shared with an English source record denote that record.
                // Use the explicit en: prefix for one particular printing.
                if lang == region && !lib.originals.contains_key(pid) {
                    lib.unavailable_prints.insert(pid.into());
                }
            }
            p["eligible"] = json!(active);
            lib.printings.entry(uid).or_default().push(p);
        }
        let mut rows = vec![];
        for id in order {
            if lib.local(&id) != Some(&id) {
                continue;
            }
            let mut row = lib.originals[&id].clone();
            let identity = &lib.cards[lib.uid(&id).unwrap()];
            if let Some(fields) = identity["corrections"][&id]["fields"].as_object() {
                for (field, entry) in fields {
                    row[field] = entry.clone();
                }
            }
            let prints = lib
                .printings
                .get(lib.uid(&id).unwrap())
                .ok_or("missing printing")?;
            let eligible: Vec<_> = prints.iter().filter(|p| p["eligible"] == true).collect();
            if let Some(p) = eligible
                .iter()
                .find(|p| p["regulation_mark"] == row["regulation_mark"])
                .or(eligible.first())
            {
                row["regulation_mark"] = p["regulation_mark"].clone();
            }
            row["printings"] = Value::Array(eligible.iter().map(|p| p["id"].clone()).collect());
            rows.push(row);
        }
        let mut catalog = Self::assemble(rows, env, Some(lib))?;
        if let Some(crate::environment::Preview::Subway20) = catalog.env.preview {
            subway::apply_stats(&mut catalog)?;
        }
        Ok(catalog)
    }
    pub fn canonical_id(&self, id: &str) -> Option<&str> {
        self.library.as_ref()?.uid(id)
    }
    pub fn identity(&self, id: &str) -> Option<&Value> {
        let lib = self.library.as_ref()?;
        lib.cards.get(lib.uid(id)?)
    }
    pub fn localized(&self, id: &str) -> Option<Value> {
        let lib = self.library.as_ref()?;
        let uid = lib.uid(id)?;
        let card = &lib.cards[uid];
        let originals: BTreeMap<_, _> = card["versions"]
            .as_object()?
            .iter()
            .map(|(r, ids)| {
                let sources: Vec<_> = ids
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| &lib.originals[v.as_str().unwrap()])
                    .collect();
                (r, sources)
            })
            .collect();
        Some(json!({"identity":card,"sources":originals,"printings":lib.printings.get(uid)}))
    }
    pub(crate) fn local_id<'a>(&'a self, id: &'a str) -> Option<&'a str> {
        match &self.library {
            None => Some(id),
            Some(lib) => lib.local(id),
        }
    }
    pub fn scope(&self) -> Value {
        match &self.library {
            Some(l) => json!({"region":l.region,"as_of":l.as_of,"mode":"standard"}),
            None => json!({"mode":"raw"}),
        }
    }
    pub(crate) fn unavailable_print(&self, id: &str) -> bool {
        self.library
            .as_ref()
            .is_some_and(|lib| lib.unavailable_prints.contains(id))
    }
    pub fn normalize_deck(&self, deck: &Deck) -> Result<Deck, String> {
        let mut result = Deck::new();
        for (key, &n) in deck {
            // Translation is for reference lookup only. A foreign source
            // record must never become a playable local card by aliasing.
            if self
                .library
                .as_ref()
                .is_some_and(|lib| lib.foreign_records.contains(key))
            {
                return Err(format!("foreign card in local deck: {key}"));
            }
            if !(1..=60).contains(&n) {
                return Err(format!("invalid count for {key}"));
            }
            if self.unavailable_print(key) {
                return Err(format!("printing outside environment: {key}"));
            }
            let id = self.local_id(key).ok_or_else(|| {
                format!(
                    "unknown or unsupported card: {key} ({})",
                    self.exclusion(key).unwrap_or("unknown_id")
                )
            })?;
            let count = result.entry(id.to_owned()).or_default();
            *count += n;
            if *count > 60 {
                return Err(format!("invalid count for {key}"));
            }
        }
        Ok(result)
    }
}

#[cfg(test)]
#[test]
fn mac_bundle_finds_resources_independently_of_working_directory() {
    let contents = std::env::temp_dir()
        .join(format!("ptcg-bundle-{}", rand::random::<u64>()))
        .join("PTCG.app/Contents");
    let exe = contents.join("MacOS/ptcg-desktop");
    let root = contents.join("Resources");
    fs::create_dir_all(root.join("data/catalog")).unwrap();
    fs::write(contents.join("Info.plist"), b"test").unwrap();
    assert_eq!(bundle_resources(&exe), None);
    fs::write(root.join("data/catalog/manifest.json"), b"{}").unwrap();
    assert_eq!(bundle_resources(&exe).as_deref(), Some(root.as_path()));
    assert_eq!(bundle_resources(&root.join("ptcg-desktop")), None);
    fs::remove_dir_all(contents.parent().unwrap().parent().unwrap()).unwrap();
}
