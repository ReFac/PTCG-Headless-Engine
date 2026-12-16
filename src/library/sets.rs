//! Each expansion is a standalone JSONL snapshot. Reunite local printing
//! lists in the original order so adding partitions never renumbers cards.
use super::{checked, field, records};
use serde::Deserialize;
use serde_json::Value;
use std::{
    cmp::Ordering,
    collections::{hash_map::Entry, BTreeMap, HashMap, HashSet},
    fs,
    path::Path,
};

/// Collector numbers use ASCII letters and decimal runs. Compare numeric
/// values without integer conversion and break ties by the original spelling.
pub fn compare_numbers(a: &str, b: &str) -> Ordering {
    let (mut left, mut right) = (a.as_bytes(), b.as_bytes());
    let digits = |s: &[u8]| s.iter().take_while(|b| b.is_ascii_digit()).count();
    while let (Some(x), Some(y)) = (left.first(), right.first()) {
        let order = if x.is_ascii_digit() && y.is_ascii_digit() {
            let (m, n) = (digits(left), digits(right));
            let lhs = &left[..m];
            let rhs = &right[..n];
            let lhs = &lhs[lhs.iter().take_while(|&&b| b == b'0').count()..];
            let rhs = &rhs[rhs.iter().take_while(|&&b| b == b'0').count()..];
            left = &left[m..];
            right = &right[n..];
            lhs.len().cmp(&rhs.len()).then_with(|| lhs.cmp(rhs))
        } else {
            left = &left[1..];
            right = &right[1..];
            x.to_ascii_lowercase().cmp(&y.to_ascii_lowercase())
        };
        if order != Ordering::Equal {
            return order;
        }
    }
    left.len().cmp(&right.len()).then_with(|| a.cmp(b))
}

#[derive(Deserialize)]
struct SetInfo {
    set_code: String,
    checksum: String,
    records: usize,
    printings: usize,
}

#[derive(Deserialize)]
struct Index {
    version: u32,
    region: String,
    sets: BTreeMap<String, SetInfo>,
    order: Vec<(String, Vec<String>)>,
}

fn number_kind(region: &str, code: &str, number: &str) -> &'static str {
    if region == "zh-CN" {
        if code.ends_with("-SV-P")
            && number
                .strip_prefix('Y')
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        {
            return "unprinted";
        }
        if matches!(
            number,
            "GRA" | "FIR" | "WAT" | "LIG" | "PSY" | "FIG" | "DAR" | "MET"
        ) {
            return "energy_code";
        }
    }
    "collector"
}

pub(crate) fn valid_code(code: &str) -> bool {
    !code.ends_with('.')
        && !super::reserved_windows_name(code)
        && code
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
        && code
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

/// A set can be copied out of the library and still be compiled by itself.
/// The first printing determines each logical card's place in this local view.
fn unpack_set(
    rows: Vec<Value>,
    region: &str,
    code: &str,
    set_code: &str,
) -> Result<Vec<Value>, String> {
    if !matches!(region, "zh-CN" | "en")
        || !valid_code(code)
        || !valid_code(set_code)
        || (region == "zh-CN" && set_code != code)
    {
        return Err(format!("invalid set {region}/{code} ({set_code})"));
    }
    let mut previous = String::new();
    let mut numbers = HashSet::with_capacity(rows.len());
    let mut cards: Vec<(Value, Vec<Value>)> = Vec::new();
    let mut offsets = HashMap::new();
    for mut row in rows {
        let id = field(&row, "id")?;
        let pid = field(&row, "printing_id")?;
        let number = field(&row, "number")?;
        if id.is_empty()
            || id.starts_with("cn-") != (region == "zh-CN")
            || row.get("printings").is_some()
            || row["region"] != region
            || row["set"] != code
            || row["set_code"] != set_code
            || number.is_empty()
            || !number.bytes().all(|b| b.is_ascii_alphanumeric())
            || pid != format!("{code}-{number}")
            || row["official_id"] != format!("{set_code}-{number}")
            || row["number_kind"] != number_kind(region, code, number)
        {
            return Err(format!("invalid printing {pid} in {region}/{code}"));
        }
        // Case variants would name the same local file on common macOS volumes.
        if !numbers.insert(number.to_ascii_lowercase())
            || compare_numbers(&previous, number) != Ordering::Less
        {
            return Err(format!(
                "duplicate or out-of-order printing {pid} in {code}"
            ));
        }
        previous = number.to_owned();
        let offset = *offsets.entry(id.to_owned()).or_insert(cards.len());
        let data = row.as_object_mut().ok_or("expected a printing record")?;
        let printing = data.remove("printing_id").ok_or("missing printing id")?;
        for k in [
            "number",
            "set_code",
            "official_id",
            "number_kind",
            "region",
            "set",
        ] {
            data.remove(k);
        }
        if let Some((original, prints)) = cards.get_mut(offset) {
            if original != &row {
                return Err(format!("conflicting reprint {printing} in {code}"));
            }
            prints.push(printing);
        } else {
            cards.push((row, vec![printing]));
        }
    }
    Ok(cards
        .into_iter()
        .map(|(mut card, prints)| {
            card["printings"] = Value::Array(prints);
            card
        })
        .collect())
}

pub(crate) fn unpack(rows: Vec<Value>) -> Result<Vec<Value>, String> {
    let Some(first) = rows.first() else {
        return Ok(rows);
    };
    if !rows.iter().any(|r| r.get("printing_id").is_some()) {
        return Ok(rows);
    }
    let region = field(first, "region")?.to_owned();
    let code = field(first, "set")?.to_owned();
    let set_code = field(first, "set_code")?.to_owned();
    unpack_set(rows, &region, &code, &set_code)
}

pub(super) fn load(
    folder: &Path,
    region: &str,
    checksum: Option<&str>,
) -> Result<Vec<Value>, String> {
    let path = folder.join("index.json");
    let data = match checksum {
        Some(expected) => checked(&path, expected)?,
        None => fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?,
    };
    let index: Index =
        serde_json::from_str(&data).map_err(|e| format!("{}: {e}", path.display()))?;
    if index.version != 2 || index.region != region || index.sets.is_empty() {
        return Err(format!("invalid set index for {region}"));
    }
    // Comparing directory entries also prevents using index keys as arbitrary paths.
    let mut files = HashSet::new();
    for item in fs::read_dir(folder).map_err(|e| e.to_string())? {
        let path = item.map_err(|e| e.to_string())?.path();
        if path.extension().is_some_and(|ext| ext == "jsonl") {
            files.insert(path.file_name().unwrap().to_owned());
        }
    }
    let mut cards = HashMap::with_capacity(index.order.len());
    let mut owners = HashMap::new();
    let mut codes = HashSet::new();
    for (code, info) in index.sets {
        let name = format!("{}.jsonl", info.set_code);
        if !files.remove(std::ffi::OsStr::new(&name)) {
            return Err(format!("missing set {region}/{name}"));
        }
        if !codes.insert(info.set_code.to_ascii_lowercase()) {
            return Err(format!("duplicate set code {} in {region}", info.set_code));
        }
        let rows = records(&folder.join(&name), &info.checksum)?;
        if rows.is_empty() || rows.len() != info.printings {
            return Err(format!("invalid set printing count for {name}"));
        }
        let local = unpack_set(rows, region, &code, &info.set_code)?;
        if local.len() != info.records {
            return Err(format!("invalid set record count for {name}"));
        }
        for mut row in local {
            let id = field(&row, "id")?.to_owned();
            let prints = row["printings"].take();
            for pid in prints.as_array().ok_or("missing printing list")? {
                owners.insert(
                    pid.as_str().ok_or("invalid printing")?.to_owned(),
                    id.clone(),
                );
            }
            match cards.entry(id) {
                Entry::Vacant(e) => {
                    e.insert(row);
                }
                Entry::Occupied(e) if e.get() != &row => {
                    return Err(format!("conflicting reprint {} in {name}", e.key()));
                }
                _ => {}
            }
        }
    }
    if !files.is_empty() {
        return Err(format!("unexpected sets in {region}: {files:?}"));
    }
    let mut rows = Vec::with_capacity(index.order.len());
    for (id, ids) in index.order {
        let mut card = cards
            .remove(&id)
            .ok_or_else(|| format!("invalid record order for {id}"))?;
        if ids.is_empty() || ids.iter().any(|p| owners.remove(p).as_ref() != Some(&id)) {
            return Err(format!("invalid printing order for {id}"));
        }
        card["printings"] = Value::Array(ids.into_iter().map(Value::String).collect());
        rows.push(card);
    }
    if !cards.is_empty() || !owners.is_empty() {
        return Err(format!("incomplete set order for {region}"));
    }
    Ok(rows)
}

/// Preserve the parsed rows for the compiler. Only text consumers need JSONL.
pub(crate) fn regional_rows(path: &Path) -> Result<Option<Vec<Value>>, String> {
    let region = match path.file_name().and_then(|s| s.to_str()) {
        Some("zh-CN.jsonl") => "zh-CN",
        Some("en.jsonl") => "en",
        _ => return Ok(None),
    };
    let folder = path.with_file_name("sets").join(region);
    folder
        .is_dir()
        .then(|| load(&folder, region, None))
        .transpose()
}

/// Read a standalone file or resolve a legacy regional name (e.g. data/en.jsonl)
/// to the corresponding set directory. JSON object key ordering may differ.
pub fn read_snapshot(path: impl AsRef<Path>) -> Result<String, String> {
    let path = path.as_ref();
    let rows = if let Some(rows) = regional_rows(path)? {
        rows
    } else {
        let raw = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        if !raw.contains(r#""printing_id""#) {
            return Ok(raw);
        }
        unpack(
            raw.lines()
                .map(serde_json::from_str)
                .collect::<Result<_, _>>()
                .map_err(|e| format!("{}: {e}", path.display()))?,
        )?
    };
    let mut data = Vec::new();
    for row in rows {
        serde_json::to_writer(&mut data, &row).map_err(|e| e.to_string())?;
        data.push(b'\n');
    }
    String::from_utf8(data).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn numeric_runs_sort_by_value_and_ties_keep_their_spelling() {
        let mut n = ["10", "Y108", "B", "2b", "2", "2A", "001", "Y9", "002"];
        n.sort_by(|a, b| compare_numbers(a, b));
        assert_eq!(n, ["001", "002", "2", "2A", "2b", "10", "B", "Y9", "Y108"]);
        assert!(compare_numbers("9", "22222222222222222222222222").is_lt());
    }

    #[test]
    fn raw_expansion_checks_order_identity_and_region_before_merging() {
        let row = |number| {
            json!({
                "region": "en", "set": "sv5", "set_code": "TEF",
                "number": number, "number_kind": "collector",
                "official_id": format!("TEF-{number}"),
                "printing_id": format!("sv5-{number}"), "id": "sv5-2", "name": "Example"
            })
        };
        assert_eq!(
            unpack(vec![row("2"), row("10")]).unwrap(),
            [json!({"id":"sv5-2","name":"Example","printings":["sv5-2","sv5-10"]})]
        );
        assert!(unpack(vec![row("10"), row("2")]).is_err());
        assert!(unpack(vec![row("2"), row("2")]).is_err());
        assert!(unpack(vec![row("2A"), row("2a")]).is_err());
        for (key, value) in [
            ("id", "cn-test"),
            ("region", "zh-CN"),
            ("name", "Changed"),
            ("number", "010"),
            ("official_id", "TWM-10"),
            ("number_kind", "unprinted"),
        ] {
            let mut wrong = row("10");
            wrong[key] = json!(value);
            assert!(unpack(vec![row("2"), wrong]).is_err(), "{key}");
        }
    }
}
