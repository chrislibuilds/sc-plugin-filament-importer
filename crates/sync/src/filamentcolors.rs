//! https://filamentcolors.xyz. Limits there: 100 requests/min, 3600/hour. The
//! maintainer pays for the hosting, so stay well below them.

use std::collections::BTreeMap;

use filament_core::{normalize_hex, Filament, Finish};
use serde_json::Value;

use crate::http::Client;
use crate::source::{Fetched, Source};

const SITE: &str = "https://filamentcolors.xyz";
/// Stops a `next` that never ends.
const MAX_PAGES: usize = 500;

pub struct FilamentColors {
    client: Client,
}

impl FilamentColors {
    pub fn new() -> Self {
        Self {
            client: Client::new(),
        }
    }
}

/// The source groups everything unusual under "Exotics", and a few types have
/// no group at all: take the polymer from the type name then. `look()` and
/// `density()` match on these names. An unknown type keeps its own name.
fn material(parent: Option<&str>, type_name: &str) -> String {
    if let Some(p) = parent.filter(|p| *p != "Exotics") {
        return p.into();
    }
    let upper = type_name.to_ascii_uppercase();
    let words: Vec<&str> = upper.split(|c: char| !c.is_ascii_alphanumeric()).collect();
    let has = |w: &str| words.contains(&w);
    let nylon = ["NYLON", "NYLEX", "AMIDE"]
        .iter()
        .any(|w| upper.contains(w))
        || words.iter().any(|w| {
            matches!(*w, "PA" | "PAHT" | "PAHP" | "EPA" | "NEXPA" | "COPA")
                || w.strip_prefix("PA")
                    .is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()))
        });
    let name = if has("PCTG") {
        "PCTG"
    } else if has("PCTPE") {
        "PCTPE"
    } else if nylon {
        "Nylon (PA)"
    } else if has("PC") && has("ABS") {
        "PC-ABS"
    } else if has("PC") && has("PBT") {
        "PC-PBT"
    } else if has("PC") {
        "PC"
    } else if has("POLYPROPYLENE") || has("PP") {
        "PP"
    } else if has("POLYETHYLENE") {
        "PE"
    } else if has("PET") || has("HTPET") {
        "PET"
    } else if has("GENPHA") {
        "PHA"
    } else if has("COPOLYESTER") || upper == "COLORFABB_HT" {
        "Copolyester"
    } else if has("OLEFIN") {
        "OBC"
    } else if let Some(w) = [
        "PLA", "PETG", "ABS", "ASA", "TPU", "CPE", "HIPS", "PMMA", "PVB", "PVA", "PCL", "POM",
        "OBC", "SEBS",
    ]
    .into_iter()
    .find(|w| has(w))
    {
        w
    } else if upper.chars().any(|c| c.is_ascii_alphanumeric()) {
        type_name
    } else {
        "Other"
    };
    name.into()
}

/// `None` for a record without the fields the catalog needs.
fn parse_swatch(v: &Value) -> Option<Filament> {
    let text = |p: &str| {
        v.pointer(p)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
    };
    let id = v.get("id")?.as_u64()?;
    let name = text("/color_name")?;
    let type_name = text("/filament_type/name")?;
    let translucent = ["/color_parent", "/alt_color_parent"]
        .iter()
        .any(|p| text(p) == Some("TRN"));
    // The slug goes into a URL, so only accept what a slug can be.
    let slug = text("/slug")
        .filter(|s| {
            s.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        })
        .map_or_else(|| id.to_string(), str::to_string);
    Some(Filament {
        source: "filamentcolors".into(),
        source_id: id.to_string(),
        manufacturer: text("/manufacturer/name")?.into(),
        name: name.into(),
        material: material(text("/filament_type/parent_type/name"), type_name),
        finish: Finish::detect(type_name, name, translucent),
        hex: normalize_hex(text("/hex_color")?)?,
        url: format!("{SITE}/swatch/{slug}/"),
    })
}

/// Adds one page to `by_id`; returns whether another page follows.
fn parse_page(
    page: &Value,
    by_id: &mut BTreeMap<String, Filament>,
    skipped: &mut usize,
) -> Result<bool, String> {
    let results = page["results"].as_array().ok_or("page without results")?;
    for record in results {
        match parse_swatch(record) {
            // A swatch published during the sync shifts the pages: keep one.
            Some(f) => drop(by_id.insert(f.source_id.clone(), f)),
            None => {
                eprintln!("skipped malformed record id={}", record["id"]);
                *skipped += 1;
            }
        }
    }
    Ok(!page["next"].is_null())
}

impl Source for FilamentColors {
    fn id(&self) -> &'static str {
        "filamentcolors"
    }

    fn notice(&self) -> &'static str {
        "Filament data from filamentcolors.xyz (https://filamentcolors.xyz), licensed CC BY 4.0\n\
         (https://creativecommons.org/licenses/by/4.0/). Changed here: reduced to maker, colour\n\
         name, material, finish (guessed from the names), hex colour and page address.\n"
    }

    fn version(&self) -> Result<Option<String>, String> {
        let v = self.client.get_json(&format!("{SITE}/api/version/"))?;
        Ok(v["db_last_modified"].as_u64().map(|t| t.to_string()))
    }

    fn fetch(&self) -> Result<Fetched, String> {
        let mut by_id = BTreeMap::new();
        let mut skipped = 0;
        for n in 1..=MAX_PAGES {
            let page = self.client.get_json(&format!(
                "{SITE}/api/swatch/?page={n}&page_size=100&show_unavailable=true"
            ))?;
            let more = parse_page(&page, &mut by_id, &mut skipped)?;
            eprintln!("page {n}: {} of {}", by_id.len(), page["count"]);
            if !more {
                // Too few means something is wrong: keep the old catalog.
                let expected = page["count"].as_u64().unwrap_or(0) as usize;
                let got = by_id.len() + skipped;
                if by_id.is_empty() || got * 100 < expected * 95 {
                    return Err(format!("only {got} of {expected} records"));
                }
                return Ok(Fetched {
                    filaments: by_id.into_values().collect(),
                    skipped,
                });
            }
        }
        Err(format!("more than {MAX_PAGES} pages"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use filament_core::{density, look};

    #[test]
    fn parses_fixture() {
        let page: Value = serde_json::from_str(include_str!("../tests/swatches.json")).unwrap();
        let (mut by_id, mut skipped) = (BTreeMap::new(), 0);
        assert!(parse_page(&page, &mut by_id, &mut skipped).unwrap());
        assert_eq!(skipped, 1); // no hex colour
        assert_eq!(by_id.len(), 3);
        assert_eq!(by_id["4"].material, "PCTG"); // no parent type

        let matte = &by_id["1"];
        assert_eq!(matte.manufacturer, "Acme");
        assert_eq!(matte.material, "PLA");
        assert_eq!(matte.finish, Finish::Matte);
        assert_eq!(matte.hex, "#aabbcc");
        assert_eq!(
            matte.url,
            "https://filamentcolors.xyz/swatch/acme-red-pla-1/"
        );

        // TRN marks translucent; an unusable slug falls back to the id.
        let clear = &by_id["2"];
        assert_eq!(clear.finish, Finish::Translucent);
        assert_eq!(clear.url, "https://filamentcolors.xyz/swatch/2/");
    }

    #[test]
    fn names_exotic_polymers() {
        for (type_name, expected) in [
            ("PCTG", "PCTG"),
            ("PCTPE", "PCTPE"),
            ("PolyMax PC", "PC"),
            ("PC-ABS", "PC-ABS"),
            ("PA6-CF", "Nylon (PA)"),
            ("aeCoating NexPA-CF25", "Nylon (PA)"),
            ("NylonX", "Nylon (PA)"),
            ("CPE HG100", "CPE"),
            ("PET-CF", "PET"),
            ("Rapid PLA+", "PLA"),
            ("Durabio", "Durabio"),
            ("???", "Other"),
        ] {
            assert_eq!(
                material(Some("Exotics"), type_name),
                expected,
                "{type_name}"
            );
        }
        assert_eq!(material(None, "PLA Economy"), "PLA");
        assert_eq!(material(Some("PETG"), "colorFabb_XT"), "PETG");

        // The names mean something to the plugin.
        let pctg = look("PCTG", Finish::Standard);
        assert_eq!(pctg, look("PETG", Finish::Standard));
        assert_eq!(density("PCTG"), density("PETG"));
        assert_eq!(density("Nylon (PA)"), density("PA"));
        assert_eq!(density("PC"), 1.2);
    }

    #[test]
    fn rejects_a_page_without_results() {
        let page = serde_json::json!({"detail": "nope"});
        assert!(parse_page(&page, &mut BTreeMap::new(), &mut 0).is_err());
    }
}
