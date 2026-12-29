//! Shared by the plugin (wasm) and the sync tool (native): the catalog format,
//! finish detection and the looks. No dependencies.
//!
//! The catalog is UTF-8 text, one filament per line, so the plugin can filter it
//! without parsing all of it. SolidCraft limits one file read to 1 MiB, so it is
//! split at line ends into `catalog.tsv`, `catalog-2.tsv`, ...; the first name
//! that is missing ends it.

pub const CATALOG_FILE: &str = "catalog.tsv";
/// Bytes per part, under SolidCraft's 1 MiB.
pub const CATALOG_PART_BYTES: usize = 1_000_000;
/// Bounds what the plugin reads; the sync tool refuses to write more.
pub const CATALOG_PARTS: usize = 12;

/// The file name of part `n`, counted from 1, of a catalog called `first`.
pub fn catalog_part(first: &str, n: usize) -> String {
    if n <= 1 {
        return first.into();
    }
    match first.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => format!("{stem}-{n}.{ext}"),
        _ => format!("{first}-{n}"),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Finish {
    Standard,
    Matte,
    Silk,
    Sparkle,
    Translucent,
}

impl Finish {
    pub const ALL: [Finish; 5] = [
        Finish::Standard,
        Finish::Matte,
        Finish::Silk,
        Finish::Sparkle,
        Finish::Translucent,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Finish::Standard => "standard",
            Finish::Matte => "matte",
            Finish::Silk => "silk",
            Finish::Sparkle => "sparkle",
            Finish::Translucent => "translucent",
        }
    }

    pub fn parse(s: &str) -> Option<Finish> {
        Finish::ALL.into_iter().find(|f| f.as_str() == s)
    }

    /// Guess from the type and colour names; sources such as filamentcolors.xyz
    /// have no finish field.
    pub fn detect(type_name: &str, color_name: &str, translucent: bool) -> Finish {
        let text = format!("{type_name} {color_name}").to_lowercase();
        let has = |words: &[&str]| words.iter().any(|w| text.contains(w));
        // As the start of a word: "Nuclear Red" is not clear, "Clearly Natural" is.
        let clear = text
            .split(|c: char| !c.is_alphanumeric())
            .any(|w| w.starts_with("clear"));
        let matt = text
            .split(|c: char| !c.is_alphanumeric())
            .any(|w| w == "matt");
        if translucent || clear || has(&["translucent", "transparent", "seethrough", "see-through"])
        {
            Finish::Translucent
        } else if has(&["sparkl", "glitter", "galaxy"]) {
            Finish::Sparkle
        } else if has(&["silk"]) {
            Finish::Silk
        } else if matt || has(&["matte"]) {
            Finish::Matte
        } else {
            Finish::Standard
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Filament {
    /// Where it came from, e.g. `filamentcolors`.
    pub source: String,
    pub source_id: String,
    pub manufacturer: String,
    /// Colour name.
    pub name: String,
    /// Base polymer: PLA, PETG, ABS, ...
    pub material: String,
    pub finish: Finish,
    /// `#rrggbb`, lower case.
    pub hex: String,
    /// Page of this filament at the source, for attribution.
    pub url: String,
}

/// Accepts `rrggbb` or `#rrggbb`; returns `#rrggbb` lower case.
pub fn normalize_hex(s: &str) -> Option<String> {
    let h = s.trim().trim_start_matches('#');
    (h.len() == 6 && h.chars().all(|c| c.is_ascii_hexdigit()))
        .then(|| format!("#{}", h.to_ascii_lowercase()))
}

fn clean(s: &str) -> String {
    s.replace(['\t', '\n', '\r'], " ").trim().to_string()
}

impl Filament {
    pub fn to_line(&self) -> String {
        [
            &clean(&self.source),
            &clean(&self.source_id),
            &clean(&self.manufacturer),
            &clean(&self.name),
            &clean(&self.material),
            self.finish.as_str(),
            &clean(&self.hex),
            &clean(&self.url),
        ]
        .join("\t")
    }

    pub fn from_line(line: &str) -> Option<Filament> {
        let f: Vec<&str> = line.trim_end_matches(['\r', '\n']).split('\t').collect();
        if f.len() != 8 {
            return None;
        }
        Some(Filament {
            source: f[0].into(),
            source_id: f[1].into(),
            manufacturer: f[2].into(),
            name: f[3].into(),
            material: f[4].into(),
            finish: Finish::parse(f[5])?,
            hex: normalize_hex(f[6])?,
            url: f[7].into(),
        })
    }

    /// Unique key across sources.
    pub fn key(&self) -> String {
        format!("{}:{}", self.source, self.source_id)
    }
}

/// Lines matching every word of `query` (case-insensitive) against
/// manufacturer, colour name, material, finish and hex.
pub fn search(catalog: &str, query: &str, limit: usize) -> Vec<Filament> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    // One buffer for every line: this runs on each keystroke over the whole catalog.
    let mut hay = String::new();
    catalog
        .lines()
        .filter(|line| {
            hay.clear();
            for col in line.split('\t').skip(2).take(5) {
                if col.is_ascii() {
                    let start = hay.len();
                    hay.push_str(col);
                    hay[start..].make_ascii_lowercase();
                } else {
                    hay.extend(col.chars().flat_map(char::to_lowercase));
                }
                hay.push(' ');
            }
            words.iter().all(|w| hay.contains(w.as_str()))
        })
        .filter_map(Filament::from_line)
        .take(limit)
        .collect()
}

/// How a surface looks: SolidCraft's `color`, `opacity` and `pbr`.
#[derive(Debug, Clone, PartialEq)]
pub struct Look {
    pub opacity: f64,
    pub metallic: f64,
    pub roughness: f64,
    pub ior: f64,
}

impl Look {
    /// SolidCraft takes `pbr` only on opaque looks.
    pub fn has_pbr(&self) -> bool {
        self.opacity >= 1.0
    }
}

pub fn look(material: &str, finish: Finish) -> Look {
    let m = material.to_ascii_uppercase();
    let (mut roughness, ior) = if m.contains("PETG") || m.contains("PCTG") {
        (0.14, 1.57)
    } else if m.contains("PLA") {
        (0.38, 1.46)
    } else if m.contains("ABS") || m.contains("ASA") {
        (0.45, 1.53)
    } else if m.contains("TPU") {
        (0.55, 1.5)
    } else {
        (0.4, 1.5)
    };
    let (mut metallic, mut opacity) = (0.0, 1.0);
    match finish {
        Finish::Standard => {}
        Finish::Matte => roughness = 0.9,
        Finish::Silk => (metallic, roughness) = (0.35, 0.25),
        Finish::Sparkle => (metallic, roughness) = (0.5, 0.45),
        Finish::Translucent => opacity = 0.55,
    }
    Look {
        opacity,
        metallic,
        roughness,
        ior,
    }
}

/// g/cm³, typical values.
pub fn density(material: &str) -> f64 {
    let m = material.to_ascii_uppercase();
    if m.contains("PETG") || m.contains("PCTG") {
        1.27
    } else if m.contains("PLA") {
        1.24
    } else if m.contains("ABS") {
        1.04
    } else if m.contains("ASA") {
        1.07
    } else if m.contains("TPU") {
        1.21
    } else if m.contains("PC") {
        1.2
    } else if m.contains("PA") || m.contains("NYLON") {
        1.14
    } else {
        1.2
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Filament {
        Filament {
            source: "filamentcolors".into(),
            source_id: "7".into(),
            manufacturer: "Bambu\tLab".into(),
            name: "Charcoal".into(),
            material: "PLA".into(),
            finish: Finish::Matte,
            hex: "#222222".into(),
            url: "https://filamentcolors.xyz/swatch/7".into(),
        }
    }

    #[test]
    fn line_round_trip_and_search() {
        let line = sample().to_line();
        let back = Filament::from_line(&line).unwrap();
        assert_eq!(back.manufacturer, "Bambu Lab");
        assert_eq!(search(&line, "bambu matte", 10), vec![back]);
        assert!(search(&line, "petg", 10).is_empty());
        // The source and URL columns are not searched.
        assert!(search(&line, "filamentcolors", 10).is_empty());
    }

    #[test]
    fn part_names() {
        assert_eq!(catalog_part(CATALOG_FILE, 1), "catalog.tsv");
        assert_eq!(catalog_part(CATALOG_FILE, 3), "catalog-3.tsv");
        assert_eq!(catalog_part("catalog", 2), "catalog-2");
    }

    #[test]
    fn finishes_and_looks() {
        assert_eq!(Finish::detect("PLA Matte", "Red", false), Finish::Matte);
        assert_eq!(Finish::detect("PLA", "Silky Red", false), Finish::Silk);
        assert_eq!(Finish::detect("PETG", "Blue", true), Finish::Translucent);
        assert!(look("PLA", Finish::Matte).roughness > look("PETG", Finish::Standard).roughness);
        assert_eq!(
            Finish::detect("PETG", "Seethrough Blue", false),
            Finish::Translucent
        );
        for (name, finish) in [
            ("Nuclear Red", Finish::Standard),
            ("Clear/Natural", Finish::Translucent),
            ("Black Matt", Finish::Matte),
        ] {
            assert_eq!(Finish::detect("PLA", name, false), finish, "{name}");
        }
        assert!(!look("PETG", Finish::Translucent).has_pbr());
        assert_eq!(normalize_hex("699DB9").as_deref(), Some("#699db9"));
    }
}
