//! Region-specific, reproducible vector card faces. No GUI or network access.
use serde_json::Value;
use std::{fmt::Write, path::PathBuf};

/// Use the complete localized printing ID, including its case and leading zeroes.
pub fn art_seed(region: &str, printing: &str) -> u32 {
    region
        .bytes()
        .chain(std::iter::once(b':'))
        .chain(printing.bytes())
        .fold(0x811c9dc5, |h, b| {
            (h ^ u32::from(b)).wrapping_mul(0x01000193)
        })
}

/// A file is addressed by region and collector ID (e.g. en / JTG-30).
/// Resolve a source alias to its display number before calling this function.
pub fn image_path(region: &str, printing: &str) -> Result<PathBuf, String> {
    if !matches!(region, "en" | "zh-CN") {
        return Err(format!("unknown image region {region}"));
    }
    let (set, number) = printing.rsplit_once('-').ok_or("incomplete printing ID")?;
    if !crate::library::valid_code(set)
        || number.is_empty()
        || !number.bytes().all(|b| b.is_ascii_alphanumeric())
    {
        return Err(format!("invalid printing ID {printing}"));
    }
    // This relative path is also serialized into the portable art index
    // and the JSONL client. Keep its spelling independent of the host OS.
    Ok(PathBuf::from(format!(
        "data/art/{region}/{set}/{printing}.svg"
    )))
}

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub ink: u32,
    pub mid: u32,
    pub light: u32,
    pub paper: u32,
}

pub fn palette(kind: &str) -> Palette {
    let (ink, mid, light, paper) = match kind {
        "火" | "Fire" => (0x9d311e, 0xeb5429, 0xffbc57, 0xffe0c4),
        "水" | "Water" => (0x164886, 0x2079d4, 0x60dbea, 0xd4edff),
        "草" | "Grass" => (0x1e623b, 0x3a9952, 0xb3de56, 0xe3f4cc),
        "雷" | "Lightning" => (0x84400d, 0xe5880c, 0xffe445, 0xffefb2),
        "超" | "Psychic" => (0x753594, 0xb450ce, 0xff93d7, 0xf3defc),
        "斗" | "Fighting" => (0x813b21, 0xb95429, 0xf3a861, 0xffe0cb),
        "恶" | "Darkness" => (0x132940, 0x234566, 0x36afae, 0xd0e5e8),
        "钢" | "Metal" => (0x30445e, 0x5b7c92, 0xa5d1de, 0xe1e9ee),
        "龙" | "Dragon" => (0x73511e, 0xc29330, 0xf9db87, 0xffefc5),
        "无色" | "Colorless" => (0x3a4e75, 0x7389b0, 0xc5d6f6, 0xe7edf8),
        "物品" | "Item" => (0x124981, 0x356ac3, 0x75c0fc, 0xe0eafe),
        "支援者" | "Supporter" => (0x8d304b, 0xc64f71, 0xffaf91, 0xffe2e1),
        "道具" | "宝可梦道具" | "Pokémon Tool" => (0x543994, 0x8057c9, 0xc2a9ff, 0xe8e1fc),
        k if k.starts_with("竞技场") || k == "Stadium" => {
            (0x105c57, 0x168577, 0x74d6a7, 0xd6f4e5)
        }
        _ => (0x663c94, 0x9567c7, 0x79d5ee, 0xeae3fb),
    };
    Palette {
        ink,
        mid,
        light,
        paper,
    }
}

fn escape(s: &str) -> String {
    // Localized names and effect text can contain XML syntax.
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

// Estimated hundredths of an em in the fallback sans fonts. Keep line breaks
// in the source and wrap words where possible. CJK can also break between glyphs.
fn advance(c: char) -> usize {
    match c {
        ' ' | 'i' | 'l' | 'I' | '.' | ',' | '!' | '\'' => 34,
        'm' | 'M' | 'w' | 'W' | '%' | '@' => 96,
        'A'..='Z' => 75,
        _ if c.is_ascii() => 61,
        _ => 100,
    }
}

fn wrap(text: &str, size: usize) -> Vec<&str> {
    let mut lines = Vec::new();
    for p in text.lines() {
        let mut rest = p.trim();
        while !rest.is_empty() {
            let mut width = 0;
            let mut boundary = 0;
            let mut end = rest.len();
            for (i, c) in rest.char_indices() {
                width += advance(c) * size;
                if c == ' ' || !c.is_ascii() && !"。！？，、）】」".contains(c) {
                    boundary = i;
                }
                if width > 53800 {
                    end = if boundary > 0 { boundary } else { i };
                    break;
                }
            }
            lines.push(rest[..end].trim_end());
            rest = rest[end..].trim_start();
        }
    }
    lines
}

fn summary(card: &Value, chinese: bool) -> String {
    let modifier = |field: &str| {
        let value = &card[field][0];
        value["type"].as_str().map_or_else(
            || "—".to_owned(),
            |kind| format!("{kind}{}", value["value"].as_str().unwrap_or_default()),
        )
    };
    let [weak, resist, retreat] = if chinese {
        ["弱点", "抵抗力", "撤退"]
    } else {
        ["Weak", "Resist", "Retreat"]
    };
    let cost = card["retreat"]
        .as_u64()
        .map_or_else(|| "—".to_owned(), |n| n.to_string());
    format!(
        "{weak} {}　·　{resist} {}　·　{retreat} {cost}",
        modifier("weaknesses"),
        modifier("resistances")
    )
}

/// Geometry depends on the localized collector ID, never on a card's position
/// in an expansion. This keeps existing reprints stable after a catalog update.
pub fn stripe_layout(seed: u32) -> (u32, u32) {
    (23 + seed % 133, 53 + (seed / 133) % 43)
}

/// Center and radius of the highlights in 630 × 880 card coordinates.
pub fn highlights(seed: u32) -> [(u32, u32, u32); 12] {
    let mut r = seed;
    std::array::from_fn(|i| {
        r = r.wrapping_mul(1664525).wrapping_add(1013904223);
        let x = 56 + (r & 255) * 147 / 255;
        let x = if i % 2 == 0 { x } else { 630 - x };
        let y = 151 + ((r >> 8) & 255) * 184 / 255;
        let d = if i < 3 { 14 } else { 6 };
        (x, y, d)
    })
}

fn ornament(seed: u32) -> String {
    let mut path = String::new();
    for (x, y, d) in highlights(seed) {
        let _ = write!(path, "M{x} {}l{d} {d}-{d} {d}-{d}-{d}z", y - d);
    }
    path
}

fn font_size(text: &str, width: usize, max: usize) -> usize {
    max.min(100 * width / text.chars().map(advance).sum::<usize>().max(1))
}

// Reserve separate headings for abilities and attacks, keeping the attack
// damage on the right. Fit complete rules rather than clipping long cards.
fn write_rules(
    svg: &mut String,
    card: &Value,
    effect: &str,
    cn: bool,
    ink: u32,
) -> Result<(), String> {
    let mut sections = Vec::new();
    if card["category"] == "pokemon" {
        for ability in card["abilities"].as_array().into_iter().flatten() {
            let label = if cn { "特性" } else { "Ability" };
            let name = ability["name"].as_str().ok_or("missing ability name")?;
            sections.push((
                format!("{label} · {name}"),
                "",
                ability["text"].as_str().unwrap_or(""),
            ));
        }
        for attack in card["attacks"].as_array().into_iter().flatten() {
            let mut heading = String::new();
            for cost in attack["cost"].as_array().into_iter().flatten() {
                let kind = cost.as_str().ok_or("invalid attack cost")?;
                if cn {
                    write!(heading, "【{kind}】").unwrap()
                } else {
                    write!(heading, "[{kind}]").unwrap()
                }
            }
            if !heading.is_empty() {
                heading.push(' ');
            }
            heading.push_str(attack["name"].as_str().ok_or("missing attack name")?);
            sections.push((
                heading,
                attack["damage"].as_str().unwrap_or(""),
                attack["text"].as_str().unwrap_or(""),
            ));
        }
    }
    if sections.is_empty() {
        sections.push((String::new(), "", effect));
    } else {
        for rule in card["rules"].as_array().into_iter().flatten() {
            sections.push((String::new(), "", rule.as_str().ok_or("invalid rule")?));
        }
    }
    let overhead =
        sections.iter().filter(|(h, _, _)| !h.is_empty()).count() * 36 + (sections.len() - 1) * 10;
    let (size, lines) = (1..=24)
        .rev()
        .map(|n| {
            let lines = sections
                .iter()
                .map(|(_, _, body)| wrap(body, n))
                .collect::<Vec<_>>();
            (n, lines)
        })
        .find(|(n, lines)| {
            overhead + lines.iter().map(Vec::len).sum::<usize>() * (n * 13 / 10 + 1) <= 366
        })
        .ok_or("effect text exceeds card height")?;
    let mut y = 385;
    writeln!(svg, r#"<g font-size="{size}">"#).unwrap();
    for ((title, damage, _), lines) in sections.into_iter().zip(lines) {
        if !title.is_empty() {
            let pt = font_size(&title, if damage.is_empty() { 541 } else { 458 }, 26);
            writeln!(svg, r##"<g fill="#{ink:06x}" font-weight="bold"><text x="38" y="{0}" font-size="{pt}">{1}</text><text x="590" y="{0}" font-size="26" text-anchor="end">{2}</text></g>"##,
                y+26,escape(&title),escape(damage)).unwrap();
            y += 36;
        }
        for line in lines {
            writeln!(
                svg,
                r#"<text x="38" y="{}">{}</text>"#,
                y + size,
                escape(line)
            )
            .unwrap();
            y += size * 13 / 10 + 1;
        }
        y += 10;
    }
    svg.push_str("</g>\n");
    Ok(())
}

/// Render a full stand-alone 63:88 SVG using a single language's checked
/// source row. Pass the regulation mark of this print, not its first edition.
pub fn render(region: &str, printing: &str, mark: &str, card: &Value) -> Result<String, String> {
    image_path(region, printing)?;
    let cn = region == "zh-CN";
    let field = |key: &str| {
        card[key]
            .as_str()
            .ok_or_else(|| format!("{printing}: missing {key}"))
    };
    let name = field("name")?;
    let category = field("category")?;
    let effect = field("text")?;
    let tags: Vec<_> = card["subtypes"]
        .as_array()
        .ok_or("missing card subtypes")?
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let kind = card["types"][0]
        .as_str()
        .or_else(|| tags.first().copied())
        .unwrap_or("");
    let Palette {
        ink,
        mid,
        light,
        paper,
    } = palette(kind);
    let group = match (category, cn) {
        ("pokemon", true) => "宝可梦",
        ("pokemon", false) => "POKÉMON",
        ("trainer", true) => "训练家",
        ("trainer", false) => "TRAINER",
        ("energy", true) => "能量",
        ("energy", false) => "ENERGY",
        _ => return Err(format!("unknown category {category}")),
    };
    let hp = card["hp"]
        .as_u64()
        .map_or_else(String::new, |hp| format!("HP {hp}"));
    let name_size = font_size(name, if hp.is_empty() { 535 } else { 397 }, 39);
    let name = escape(name);
    let badge_size = font_size(kind, 156, 43);
    let kind = escape(kind);
    let tags = escape(&tags.join("  ·  "));
    let mark = escape(mark);
    let seed = art_seed(region, printing);
    let (angle, pitch) = stripe_layout(seed);
    let glints = ornament(seed);
    let mut svg = format!(
        r##"<!-- PTCG-headless generated card -->
<svg xmlns="http://www.w3.org/2000/svg" width="630" height="880" viewBox="0 0 630 880" xml:lang="{region}" font-family="Noto Sans CJK SC,PingFang SC,Microsoft YaHei UI,Microsoft YaHei,SimSun,Arial,sans-serif" fill="#182b40">
<title>{name} · {printing}</title>
<defs>
<linearGradient id="paper" x2=".3" y2="1"><stop stop-color="#{paper:06x}"/><stop offset="1" stop-color="white"/></linearGradient>
<linearGradient id="foil" x2="1" y2=".7"><stop stop-color="#{light:06x}"/><stop offset=".63" stop-color="#{mid:06x}"/><stop offset="1" stop-color="#{ink:06x}"/></linearGradient>
<pattern id="bars" width="{pitch}" height="1" patternUnits="userSpaceOnUse" patternTransform="rotate({angle})"><path fill="white" fill-opacity=".2" d="M0 0h19v1H0zM24 0h3v1h-3z"/></pattern>
</defs>
<rect x="2" y="2" width="626" height="876" rx="24" fill="#dbe0e6" stroke="#{ink:06x}" stroke-width="4"/>
<rect x="11" y="11" width="608" height="858" rx="17" fill="url(#paper)"/>
<g fill="#{ink:06x}" font-size="17" font-weight="bold">
<text x="37" y="47">{tags}</text><text x="592" y="47" text-anchor="end">{group}</text>
<text x="592" y="95" text-anchor="end" font-size="31">{hp}</text></g>
<text x="35" y="95" font-size="{name_size}" font-weight="bold">{name}</text>
<rect x="35" y="119" width="560" height="250" rx="9" fill="url(#foil)" stroke="#9ea8b6" stroke-width="4"/>
<rect x="35" y="119" width="560" height="250" rx="9" fill="url(#bars)"/>
<path d="{glints}" fill="white" fill-opacity=".78"/>
<g stroke="white" fill="none"><circle cx="315" cy="244" r="113" stroke-opacity=".43"/><circle cx="315" cy="244" r="101" stroke-width="2" stroke-opacity=".7"/><circle cx="315" cy="244" r="93" stroke-width="3" fill="#{ink:06x}"/></g>
<text x="315" y="{}" text-anchor="middle" fill="white" font-weight="bold" font-size="{badge_size}">{kind}</text>
"##,
        244 + badge_size * 34 / 100
    );
    write_rules(&mut svg, card, effect, cn, ink).map_err(|e| format!("{printing}: {e}"))?;
    if category == "pokemon" {
        let stats = summary(card, cn);
        let size = font_size(&stats, 528, 19);
        writeln!(svg,r##"<rect x="35" y="760" width="560" height="45" rx="9" fill="#{paper:06x}"/><text x="315" y="789" text-anchor="middle" font-size="{size}" font-weight="bold">{}</text>"##,escape(&stats)).unwrap();
    }
    writeln!(svg,r##"<g font-size="20" fill="#{ink:06x}" font-weight="bold">
<text x="36" y="844">{printing}</text><text x="592" y="844" text-anchor="end">{region}　{mark}</text></g></svg>"##).unwrap();
    Ok(svg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_identity_retains_language_internal_hyphens_and_leading_zeroes() {
        assert_eq!(
            image_path("zh-CN", "PROMO22-SV-P-Y1148").unwrap(),
            PathBuf::from("data/art/zh-CN/PROMO22-SV-P/PROMO22-SV-P-Y1148.svg")
        );
        assert_eq!(
            serde_json::json!(image_path("zh-CN", "CSV9.5C-001").unwrap()),
            "data/art/zh-CN/CSV9.5C/CSV9.5C-001.svg"
        );
        assert_ne!(image_path("en", "SVP-150"), image_path("zh-CN", "SVP-150"));
        assert_ne!(art_seed("en", "SVP-150"), art_seed("zh-CN", "SVP-150"));
        for bad in [
            "",
            "../bad-1",
            "/tmp/foo-3",
            "..-001",
            "SVP-",
            "A-3/4",
            "B-2#",
            "CON-2",
            "lpt9.test-001",
            "bad.-30",
        ] {
            assert!(image_path("en", bad).is_err());
        }
        assert!(image_path("../bad", "SVP-1").is_err());
    }

    #[test]
    fn rendering_is_offline_deterministic_and_escapes_local_text() {
        let row = serde_json::json!({"name":"A & B","category":"pokemon","hp":120,
            "subtypes":["Basic"],"types":["Grass"],"text":"Ability: Example",
            "abilities":[{"name":"Example","text":"<script> & more"}],
            "attacks":[{"name":"Test","cost":["Grass"],"damage":"90","text":"Body"}]});
        let svg = render("en", "TEF-1", "H", &row).unwrap();
        assert_eq!(svg, render("en", "TEF-1", "H", &row).unwrap());
        assert_ne!(
            ornament(art_seed("en", "TEF-1")),
            ornament(art_seed("en", "TEF-2"))
        );
        for expected in [
            "A &amp; B",
            "&lt;script&gt;",
            "TEF-1",
            "[Grass] Test",
            "HP 120",
            ">90<",
        ] {
            assert!(svg.contains(expected));
        }
        for forbidden in ["<script>", "<image", "href="] {
            assert!(!svg.contains(forbidden));
        }
    }
}
