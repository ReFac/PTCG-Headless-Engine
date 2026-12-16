//! Rebuild or verify all localized printing faces, including archival releases.
use cardlab::{
    card_art::{art_seed, image_path, render},
    library::{compare_numbers, project_root, read_snapshot},
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Deserialize, Serialize)]
struct Print {
    region: String,
    set_code: String,
    number: String,
    number_kind: String,
    official_id: String,
    id: String,
    record: String,
    regulation_mark: String,
}

fn checksum(bytes: &[u8]) -> String {
    // Same FNV-1a checksum used by the offline catalog.
    let hash = bytes.iter().fold(0xcbf29ce484222325_u64, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
    });
    format!("{hash:016x}")
}

fn checked(path: &Path, expected: &Value) -> Result<String> {
    let content = fs::read_to_string(path)?;
    if expected != &checksum(content.as_bytes()) {
        return Err(format!("{} changed, rebuild tools/catalog.py first", path.display()).into());
    }
    Ok(content)
}

// Check existing files byte for byte and leave matching files (including their
// modification times) alone. An interrupted run can be safely resumed.
fn publish(path: &Path, content: &[u8], check: bool) -> Result<bool> {
    match path.symlink_metadata() {
        Ok(meta) if !meta.is_file() => return Err(format!("not a file: {}", path.display()).into()),
        Ok(_) => {
            let old = fs::read(path)?;
            if content == old {
                return Ok(false);
            }
            if check {
                return Err(format!("outdated: {}", path.display()).into());
            }
            if path.extension().is_some_and(|ext| ext == "svg")
                && !old.starts_with(b"<!-- PTCG-headless ")
            {
                return Err(
                    format!("refusing to replace an unmanaged SVG: {}", path.display()).into(),
                );
            }
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {
            if check {
                return Err(format!("missing: {}", path.display()).into());
            }
        }
        Err(e) => return Err(e.into()),
    }
    let tmp = path.with_extension(format!("{}.tmp", rand::random::<u64>()));
    let mut file = fs::File::create_new(&tmp)?;
    let written = file.write_all(content);
    drop(file);
    let result = written.and_then(|_| fs::rename(&tmp, path));
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result?;
    Ok(true)
}

fn directory(path: &Path, check: bool) -> Result<()> {
    if !check {
        match fs::create_dir(path) {
            Err(e) if e.kind() != ErrorKind::AlreadyExists => return Err(e.into()),
            _ => {}
        }
    }
    if !path.symlink_metadata()?.is_dir() {
        return Err(format!("expected a directory: {}", path.display()).into());
    }
    Ok(())
}

// Reject obsolete and extra SVGs during verification. Never delete user files.
fn check_files(folder: &Path, expected: &HashSet<PathBuf>) -> Result<()> {
    for entry in fs::read_dir(folder)? {
        let file = entry?;
        let path = file.path();
        if file.file_type()?.is_dir() {
            check_files(&path, expected)?;
        } else if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("svg"))
            && !expected.contains(&path)
        {
            return Err(format!("unregistered SVG: {}", path.display()).into());
        }
    }
    Ok(())
}

fn generate(root: &Path, check: bool) -> Result<()> {
    let data = root.join("data");
    let art = data.join("art");
    let manifest: Value =
        serde_json::from_str(&fs::read_to_string(data.join("catalog/manifest.json"))?)?;
    let corrections: Value = serde_json::from_str(&checked(
        &data.join("errata.json"),
        &manifest["inputs"]["errata.json"],
    )?)?;
    let source = checked(
        &data.join("catalog/printings.jsonl"),
        &manifest["checksums"]["printings"],
    )?;
    let mut prints = source
        .lines()
        .map(serde_json::from_str)
        .collect::<std::result::Result<Vec<Print>, _>>()?;
    if manifest["printings"] != prints.len() {
        return Err("unexpected printing count".into());
    }
    prints.sort_by(|a, b| {
        a.region
            .cmp(&b.region)
            .then_with(|| compare_numbers(&a.set_code, &b.set_code))
            .then_with(|| compare_numbers(&a.number, &b.number))
    });
    directory(&art, check)?;
    let mut expected = HashSet::new();
    let mut names = HashSet::new();
    let mut sets = HashSet::new();
    let mut changed = 0;
    for region in ["en", "zh-CN"] {
        directory(&art.join(region), check)?;
        let index_path = format!("sets/{region}/index.json");
        checked(&data.join(&index_path), &manifest["inputs"][&index_path])?;
        let mut cards = HashMap::new();
        let mut owners = HashMap::new();
        for line in read_snapshot(data.join(format!("{region}.jsonl")))?.lines() {
            let mut card: Value = serde_json::from_str(line)?;
            let id = card["id"].as_str().ok_or("missing source ID")?.to_owned();
            for pid in card["printings"].as_array().ok_or("missing printings")? {
                if owners
                    .insert(
                        pid.as_str().ok_or("invalid printing ID")?.to_owned(),
                        id.clone(),
                    )
                    .is_some()
                {
                    return Err(format!("duplicate {region} printing {pid}").into());
                }
            }
            if let Some(fields) = corrections[&id]["fields"].as_object() {
                for (key, value) in fields {
                    card[key] = value.clone();
                }
            }
            cards.insert(id, card);
        }
        let mut index = Vec::new();
        let before = expected.len();
        for p in prints.iter().filter(|p| p.region == region) {
            let id = &p.official_id;
            let relative = image_path(region, id)?;
            let path = root.join(&relative);
            if id != &format!("{}-{}", p.set_code, p.number)
                || owners.remove(&p.id).as_ref() != Some(&p.record)
                || !names.insert((region, id.to_ascii_lowercase()))
                || !expected.insert(path.clone())
            {
                return Err(format!("invalid or duplicate printing {region}/{id}").into());
            }
            if sets.insert((region, &p.set_code)) {
                directory(&art.join(region).join(&p.set_code), check)?;
            }
            let svg = render(region, id, &p.regulation_mark, &cards[&p.record])?;
            changed += usize::from(publish(&path, svg.as_bytes(), check)?);
            let mut row = json!(p);
            row["path"] = json!(relative);
            row["seed"] = json!(art_seed(region, id));
            row["checksum"] = json!(checksum(svg.as_bytes()));
            serde_json::to_writer(&mut index, &row)?;
            index.push(b'\n');
        }
        let n = expected.len() - before;
        if !owners.is_empty() || manifest["sources"][region]["printings"] != n {
            return Err(format!("{region}: incomplete printing index").into());
        }
        publish(&art.join(region).join("index.jsonl"), &index, check)?;
        println!("{region}: {n} images");
    }
    if expected.len() != prints.len() {
        return Err("unknown printing region".into());
    }
    check_files(&art, &expected)?;
    println!(
        "{} sets, {} images, {} updated",
        sets.len(),
        expected.len(),
        changed
    );
    Ok(())
}

fn main() -> ExitCode {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let check = match args.as_slice() {
        [] => false,
        [flag] if flag == "--check" => true,
        _ => {
            eprintln!("Usage: card-images [--check]");
            return ExitCode::from(2);
        }
    };
    match generate(&project_root(), check) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("card-images: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_does_not_repair_or_delete_missing_extra_or_modified_files() -> Result<()> {
        let folder =
            std::env::temp_dir().join(format!("card-images-{:016x}", rand::random::<u64>()));
        fs::create_dir(&folder)?;
        let file = folder.join("SVE-1.svg");
        let svg = b"<!-- PTCG-headless generated card -->\n<svg/>";
        assert!(publish(&file, svg, true).is_err());
        assert!(!file.exists());
        assert!(publish(&file, svg, false)?);
        assert!(!publish(&file, svg, true)?);
        assert!(!publish(&file, svg, false)?);
        let updated = b"<!-- PTCG-headless generated card -->\n<svg>new</svg>";
        assert!(publish(&file, updated, false)?);
        assert!(!publish(&file, updated, true)?);
        assert!(check_files(&folder, &HashSet::new()).is_err());
        check_files(&folder, &HashSet::from([file.clone()]))?;
        fs::write(&file, "custom")?;
        assert!(publish(&file, svg, true).is_err());
        assert!(publish(&file, svg, false).is_err());
        assert_eq!(fs::read_to_string(&file)?, "custom");
        fs::remove_file(file)?;
        fs::remove_dir(folder)?;
        Ok(())
    }
}
