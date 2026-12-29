//! The saved filaments and their compact encoding in user-storage.

use filament_core::{normalize_hex, Filament, Finish};

/// user-storage holds 64 KiB of compact JSON for all keys together.
pub const STORAGE_CAP: usize = 65_536;
/// Kept free for the other key (panel state) and JSON punctuation.
const RESERVE: usize = 1_536;
pub const LIBRARY_BUDGET: usize = STORAGE_CAP - RESERVE;

pub const MAX_NAME: usize = 80;
pub const MAX_GROUP: usize = 40;
pub const MAX_MATERIAL: usize = 20;
pub const MAX_NOTES: usize = 200;
pub const MAX_ID: usize = 80;

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// `source:source_id`, or `manual:<n>`.
    pub id: String,
    pub group: String,
    pub manufacturer: String,
    pub name: String,
    pub material: String,
    pub finish: Finish,
    pub hex: String,
    /// Replaces the finish's roughness when set.
    pub roughness: Option<f64>,
    pub notes: String,
}

/// One line of text, cut to `max` bytes on a character boundary.
pub fn clip(s: &str, max: usize) -> String {
    let s: String = s
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    truncate(s.trim(), max).trim_end().to_string()
}

pub fn truncate(s: &str, max: usize) -> &str {
    let mut end = s.len().min(max);
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

/// 0 (or less) means automatic.
pub fn roughness_override(value: f64) -> Option<f64> {
    (value > 0.0).then(|| value.clamp(0.045, 1.0))
}

impl Entry {
    pub fn from_filament(f: &Filament, group: &str) -> Entry {
        Entry {
            id: clip(&f.key(), MAX_ID),
            group: clip(group, MAX_GROUP),
            manufacturer: clip(&f.manufacturer, MAX_NAME),
            name: clip(&f.name, MAX_NAME),
            material: clip(&f.material, MAX_MATERIAL),
            finish: f.finish,
            hex: f.hex.clone(),
            roughness: None,
            notes: String::new(),
        }
    }

    fn to_line(&self) -> String {
        let finish = Finish::ALL
            .iter()
            .position(|f| *f == self.finish)
            .unwrap_or(0)
            .to_string();
        let rough = self.roughness.map(|r| r.to_string()).unwrap_or_default();
        [
            &self.id,
            &self.group,
            &self.manufacturer,
            &self.name,
            &self.material,
            &finish,
            self.hex.trim_start_matches('#'),
            &rough,
            &self.notes,
        ]
        .join("\t")
    }

    fn from_line(line: &str) -> Option<Entry> {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() != 9 {
            return None;
        }
        Some(Entry {
            id: f[0].into(),
            group: f[1].into(),
            manufacturer: f[2].into(),
            name: f[3].into(),
            material: f[4].into(),
            finish: *Finish::ALL.get(f[5].parse::<usize>().ok()?)?,
            hex: normalize_hex(f[6])?,
            roughness: match f[7] {
                "" => None,
                r => Some(r.parse().ok()?),
            },
            notes: f[8].into(),
        })
    }
}

/// `None` when any line cannot be read: saving what is left would lose the others.
pub fn decode(text: &str) -> Option<Vec<Entry>> {
    text.lines().map(Entry::from_line).collect()
}

pub fn encode(entries: &[Entry]) -> String {
    entries
        .iter()
        .map(Entry::to_line)
        .collect::<Vec<_>>()
        .join("\n")
}

/// Bytes the encoded library takes in the stored JSON map.
pub fn stored_size(encoded: &str) -> usize {
    serde_json::to_string(encoded)
        .map(|s| s.len())
        .unwrap_or(usize::MAX)
}

pub fn next_manual_id(entries: &[Entry]) -> String {
    let highest = entries
        .iter()
        .filter_map(|e| e.id.strip_prefix("manual:")?.parse::<u64>().ok())
        .max()
        .unwrap_or(0);
    format!("manual:{}", highest + 1)
}

fn finish_suffix(finish: Finish) -> String {
    match finish {
        Finish::Standard => String::new(),
        other => format!(" {}", other.as_str()),
    }
}

/// The design material's name, at most 128 bytes: "Maker Colour (PLA matte) [source:7]". Applying
/// updates the design material of this name, so it carries the id: makers have several filaments of
/// one name, and the library may no longer hold the one a design already uses.
pub fn material_name(entry: &Entry) -> String {
    let title = format!("{} {}", entry.manufacturer, entry.name);
    let suffix = format!(
        " ({}{}) [{}]",
        entry.material,
        finish_suffix(entry.finish),
        truncate(&entry.id, 40)
    );
    format!(
        "{}{suffix}",
        truncate(title.trim(), 128 - suffix.len()).trim_end()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn entry(id: &str, name: &str) -> Entry {
        Entry {
            id: id.into(),
            group: "Shelf".into(),
            manufacturer: "Bambu Lab".into(),
            name: name.into(),
            material: "PLA".into(),
            finish: Finish::Matte,
            hex: "#222222".into(),
            roughness: None,
            notes: "n".into(),
        }
    }

    #[test]
    fn round_trip_keeps_empty_fields() {
        let mut a = entry("filamentcolors:1", "Charcoal");
        a.group.clear();
        a.notes.clear();
        let mut b = entry("manual:1", "Ivory");
        b.roughness = Some(0.5);
        let list = vec![a, b];
        assert_eq!(decode(&encode(&list)), Some(list.clone()));
        assert_eq!(decode(""), Some(vec![]));
        assert_eq!(decode(&format!("{}\nfuture\tformat", encode(&list))), None);
        assert_eq!(next_manual_id(&list), "manual:2");
    }

    #[test]
    fn names_are_bounded_and_distinct() {
        assert_eq!(
            material_name(&entry("x:2", "Black")),
            "Bambu Lab Black (PLA matte) [x:2]"
        );
        let long = entry("x:3", &"ü".repeat(100));
        let name = material_name(&long);
        assert!(
            name.len() <= 128 && name.ends_with("(PLA matte) [x:3]"),
            "{name}"
        );
    }

    #[test]
    fn capacity_is_several_hundred_entries() {
        let list: Vec<Entry> = (0..600)
            .map(|i| entry(&format!("filamentcolors:{i}"), "Signal Orange"))
            .collect();
        assert!(stored_size(&encode(&list)) < LIBRARY_BUDGET);
    }
}
