//! Open Filament Database, <https://openfilamentdatabase.org> (MIT). The whole
//! database is one gzipped JSON file of `brands`, `materials`, `filaments` and
//! colour `variants`, joined by `id`.

use std::collections::{BTreeMap, HashMap};
use std::io::Read;

use filament_core::{normalize_hex, Filament, Finish};
use serde_json::Value;

use crate::http::Client;
use crate::source::{Fetched, Source};

const API: &str = "https://api.openfilamentdatabase.org";
const SITE: &str = "https://openfilamentdatabase.org";
/// The plugin cuts colour names to this many bytes.
const MAX_NAME: usize = 80;
const MAX_JSON: u64 = 256 * 1024 * 1024;

pub struct OpenFilament {
    client: Client,
}

impl OpenFilament {
    pub fn new() -> Self {
        Self {
            client: Client::new(),
        }
    }
}

fn text<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v[key].as_str().map(str::trim).filter(|s| !s.is_empty())
}

fn by_id<'a>(data: &'a Value, key: &str) -> Result<HashMap<&'a str, &'a Value>, String> {
    let list = data[key]
        .as_array()
        .ok_or_else(|| format!("no `{key}` in the database"))?;
    Ok(list
        .iter()
        .filter_map(|v| Some((v["id"].as_str()?, v)))
        .collect())
}

/// The names the other source uses, so grouping, `look()` and `density()` agree.
fn material(polymer: &str) -> &str {
    match polymer {
        "ABS" | "ASA" => "ABS / ASA",
        "TPU" | "TPE" => "TPU / TPE",
        p if p
            .strip_prefix("PA")
            .is_some_and(|r| r.chars().all(|c| c.is_ascii_digit())) =>
        {
            "Nylon (PA)"
        }
        other => other,
    }
}

/// A variant's traits, and those its whole filament line has.
fn finish(variant: &Value, filament: &Value, line: &str, colour: &str) -> Finish {
    let has = |t: &str| variant["traits"][t] == true || filament["traits"][t] == true;
    if has("translucent") || has("transparent") {
        Finish::Translucent
    } else if has("glitter") {
        Finish::Sparkle
    } else if has("silk") {
        Finish::Silk
    } else if has("matte") {
        Finish::Matte
    } else {
        Finish::detect(line, colour, false)
    }
}

/// "<product line> <colour>": colour names such as "Black" repeat within a maker.
/// The line gives way when it is too long, never the colour.
fn name(brand: &str, line: &str, colour: &str) -> String {
    let line = match line.get(..brand.len()) {
        Some(start) if start.eq_ignore_ascii_case(brand) => {
            let rest = &line[brand.len()..];
            if rest.starts_with([' ', '-']) {
                rest.trim_start_matches([' ', '-'])
            } else {
                line
            }
        }
        _ => line,
    };
    // "PLA Matte" + "Matte Red": say "Matte" once.
    let first = colour.split(' ').next().unwrap_or_default();
    let line = match line.rsplit_once(' ') {
        Some((head, last)) if last.eq_ignore_ascii_case(first) => head,
        _ => line,
    };
    // Whole words only: "Platinum" does not already say "PLA".
    if let Some(rest) = colour.to_lowercase().strip_prefix(&line.to_lowercase()) {
        if !rest.starts_with(char::is_alphanumeric) || line.is_empty() {
            return colour.into();
        }
    }
    let mut end = MAX_NAME.saturating_sub(colour.len() + 1).min(line.len());
    while !line.is_char_boundary(end) {
        end -= 1;
    }
    format!("{} {colour}", line[..end].trim_end())
        .trim_start()
        .into()
}

/// The page of a colour on the website, which uses the folder names (slugs).
fn page(parts: [&Value; 4]) -> String {
    let slugs: Option<Vec<&str>> = parts
        .iter()
        .map(|p| {
            text(p, "slug").filter(|s| {
                s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "_-+".contains(c))
            })
        })
        .collect();
    match slugs {
        Some(s) => format!("{SITE}/brands/{}", s.join("/")),
        None => SITE.into(),
    }
}

/// The database's `uuid` survives renames (its `id` is derived from the names).
/// 64 bits of it keep the plugin's key short.
fn short_id(uuid: &str) -> Option<String> {
    let hex: String = uuid.chars().filter(char::is_ascii_hexdigit).collect();
    (hex.len() == 32).then(|| hex[..16].to_ascii_lowercase())
}

fn parse(data: &Value) -> Result<Fetched, String> {
    let brands = by_id(data, "brands")?;
    let materials = by_id(data, "materials")?;
    let filaments = by_id(data, "filaments")?;
    let variants = data["variants"]
        .as_array()
        .ok_or("no `variants` in the database")?;

    let parse_one = |v: &Value| -> Option<Filament> {
        let filament = filaments.get(v["filament_id"].as_str()?)?;
        let brand = brands.get(filament["brand_id"].as_str()?)?;
        let group = materials.get(filament["material_id"].as_str()?)?;
        let line = text(filament, "name")?;
        let colour = text(v, "name")?;
        let manufacturer = text(brand, "name")?;
        Some(Filament {
            source: "openfilament".into(),
            source_id: short_id(v["uuid"].as_str()?)?,
            manufacturer: manufacturer.into(),
            name: name(manufacturer, line, colour),
            material: material(text(filament, "material")?).into(),
            finish: finish(v, filament, line, colour),
            hex: normalize_hex(text(v, "color_hex")?)?,
            url: page([brand, group, filament, v]),
        })
    };

    let mut found = BTreeMap::new();
    let mut skipped = 0;
    for v in variants {
        match parse_one(v) {
            Some(f) => {
                let id = f.source_id.clone();
                if found.insert(id.clone(), f).is_some() {
                    return Err(format!("two variants with the id {id}"));
                }
            }
            None => skipped += 1,
        }
    }
    // Too many unreadable records means the format changed: keep the old catalog.
    if found.is_empty() || found.len() * 100 < variants.len() * 95 {
        return Err(format!(
            "only {} of {} variants readable",
            found.len(),
            variants.len()
        ));
    }
    Ok(Fetched {
        filaments: found.into_values().collect(),
        skipped,
    })
}

impl Source for OpenFilament {
    fn id(&self) -> &'static str {
        "openfilament"
    }

    fn notice(&self) -> &'static str {
        include_str!("openfilament-notice.txt")
    }

    fn version(&self) -> Result<Option<String>, String> {
        let v = self.client.get_json(&format!("{API}/api/v1/index.json"))?;
        Ok(text(&v, "commit")
            .or_else(|| text(&v, "version"))
            .map(str::to_string))
    }

    fn fetch(&self) -> Result<Fetched, String> {
        let url = format!("{API}/json/all.json.gz");
        let packed = self.client.get(&url)?;
        let mut json = Vec::new();
        flate2::read::GzDecoder::new(packed.as_slice())
            .take(MAX_JSON)
            .read_to_end(&mut json)
            .map_err(|e| format!("{url}: {e}"))?;
        let data = serde_json::from_slice(&json).map_err(|e| format!("{url}: bad JSON: {e}"))?;
        parse(&data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_fixture() {
        let data: Value = serde_json::from_str(include_str!("../tests/openfilament.json")).unwrap();
        // One of the twenty-one variants has no usable colour.
        let got = parse(&data).unwrap();
        assert_eq!(got.skipped, 1);
        assert_eq!(got.filaments.len(), 20);
        let first = got
            .filaments
            .iter()
            .find(|f| f.source_id == "0000000000004000")
            .unwrap();
        assert_eq!(first.manufacturer, "Acme");
        assert_eq!(first.name, "Basic Black");
        assert_eq!(first.material, "Nylon (PA)");
        assert_eq!(first.finish, Finish::Matte);
        assert_eq!(first.hex, "#000000");
        assert_eq!(
            first.url,
            "https://openfilamentdatabase.org/brands/acme/PA12/acme_basic/black"
        );
    }

    #[test]
    fn rejects_a_mostly_unreadable_database() {
        let data = serde_json::json!({
            "brands": [], "materials": [], "filaments": [], "variants": [{"name": "x"}]
        });
        assert!(parse(&data).is_err());
        assert!(parse(&serde_json::json!({})).is_err());
    }

    #[test]
    fn names_materials_and_finishes() {
        assert_eq!(name("Acme", "PLA", "PLA Red"), "PLA Red");
        assert_eq!(name("Acme", "PLA", "Platinum"), "PLA Platinum");
        assert_eq!(name("Acme", "Acme", "Red"), "Acme Red");
        assert_eq!(name("Acme", "PLA Matte", "Matte Red"), "PLA Matte Red");
        assert_eq!(name("Acme", "Acmex PLA", "Red"), "Acmex PLA Red");
        let long = name("Acme", &"ü".repeat(60), "Signal Red");
        assert!(
            long.len() <= MAX_NAME && long.ends_with(" Signal Red"),
            "{long}"
        );
        for (polymer, expected) in [
            ("ASA", "ABS / ASA"),
            ("TPE", "TPU / TPE"),
            ("PA6", "Nylon (PA)"),
            ("PAHT", "PAHT"),
            ("PCTG", "PCTG"),
        ] {
            assert_eq!(material(polymer), expected);
        }
        let v = serde_json::json!({"traits": {"glitter": true, "matte": true}});
        let none = Value::Null;
        assert_eq!(finish(&v, &none, "PLA", "Red"), Finish::Sparkle);
        assert_eq!(finish(&none, &v, "PLA", "Red"), Finish::Sparkle);
        assert_eq!(finish(&none, &none, "Silk PLA", "Red"), Finish::Silk);
    }
}
