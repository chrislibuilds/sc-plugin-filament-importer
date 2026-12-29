//! The docked panel's data: a status line, the search results and the library.

use filament_core::{search, Filament, Finish};

use crate::library::Entry;

pub const PANEL: &str = "filaments";
pub const SEARCH_ROWS: usize = 50;
/// Starts the row ids of the library table, to tell them from the search results' catalog keys.
pub const LIBRARY_ROW: &str = "lib/";
pub const ATTRIBUTION: &str = "Filament data from filamentcolors.xyz (CC BY 4.0). \
    Filament data from Open Filament Database (https://openfilamentdatabase.org)";
pub const GROUPINGS: [&str; 3] = ["Group", "Material", "Manufacturer"];

/// What the user typed and chose in the panel, kept in user-storage: every run starts afresh.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UiState {
    pub query: String,
    pub filter: String,
    pub group_by: String,
}

pub type Cells = Vec<(String, Cell)>;

#[derive(Debug, Clone, PartialEq)]
pub enum Cell {
    Text(String),
    Integer(i64),
}

fn text(cells: &mut Cells, path: String, value: impl Into<String>) {
    cells.push((path, Cell::Text(value.into())));
}

fn finish_label(f: Finish) -> &'static str {
    f.as_str()
}

/// Entries matching every word of `filter`.
pub fn filtered<'a>(entries: &'a [Entry], filter: &str) -> Vec<&'a Entry> {
    let words: Vec<String> = filter.split_whitespace().map(str::to_lowercase).collect();
    entries
        .iter()
        .filter(|e| {
            let hay = format!(
                "{} {} {} {} {} {} {}",
                e.group,
                e.manufacturer,
                e.name,
                e.material,
                finish_label(e.finish),
                e.hex,
                e.notes
            )
            .to_lowercase();
            words.iter().all(|w| hay.contains(w.as_str()))
        })
        .collect()
}

pub fn group_of(e: &Entry, group_by: &str) -> String {
    let value = match group_by {
        "Material" => &e.material,
        "Manufacturer" => &e.manufacturer,
        _ => &e.group,
    };
    if value.is_empty() {
        match group_by {
            "Material" => "(no material)".into(),
            "Manufacturer" => "(no manufacturer)".into(),
            _ => "(ungrouped)".into(),
        }
    } else {
        value.clone()
    }
}

/// `(heading, entries)` in display order.
pub fn grouped<'a>(entries: &[&'a Entry], group_by: &str) -> Vec<(String, Vec<&'a Entry>)> {
    let mut sorted: Vec<&Entry> = entries.to_vec();
    sorted.sort_by_cached_key(|e| {
        (
            group_of(e, group_by).to_lowercase(),
            e.manufacturer.to_lowercase(),
            e.name.to_lowercase(),
            e.id.clone(),
        )
    });
    let mut out: Vec<(String, Vec<&Entry>)> = Vec::new();
    for e in sorted {
        let heading = group_of(e, group_by);
        match out.last_mut() {
            Some((h, list)) if h.to_lowercase() == heading.to_lowercase() => list.push(e),
            _ => out.push((heading, vec![e])),
        }
    }
    out
}

/// A table row without a filament: a hint or a heading.
fn note_row(cells: &mut Cells, bind: &str, index: usize, id: &str, colour: &str) {
    let base = format!("{bind}/{index}");
    text(cells, format!("{base}/id"), id);
    text(cells, format!("{base}/colour"), colour);
}

/// `catalog`: `None` when it was not read, `Some(None)` when the file is missing.
pub fn search_rows(cells: &mut Cells, query: &str, catalog: Option<Option<&str>>) -> String {
    let found: Vec<Filament> = match catalog {
        None if !query.trim().is_empty() => {
            let hint = "Press Refresh to search again";
            note_row(cells, "/search", 0, "note:hint", hint);
            return hint.into();
        }
        None => {
            note_row(cells, "/search", 0, "note:hint", "Type to search");
            return "Type a maker, colour, material or finish to search".into();
        }
        Some(None) => {
            note_row(cells, "/search", 0, "note:missing", "No catalog");
            return MISSING_CATALOG.into();
        }
        Some(Some(c)) => search(c, query, SEARCH_ROWS + 1),
    };
    for (i, f) in found.iter().take(SEARCH_ROWS).enumerate() {
        let base = format!("/search/{i}");
        text(cells, format!("{base}/id"), f.key());
        text(cells, format!("{base}/maker"), &f.manufacturer);
        text(cells, format!("{base}/colour"), &f.name);
        text(cells, format!("{base}/material"), &f.material);
        text(cells, format!("{base}/finish"), finish_label(f.finish));
        text(cells, format!("{base}/hex"), &f.hex);
        text(cells, format!("{base}/source"), &f.source);
    }
    match found.len() {
        0 => {
            note_row(cells, "/search", 0, "note:none", "No matches");
            format!("No filament matches \"{query}\"")
        }
        n if n > SEARCH_ROWS => format!("First {SEARCH_ROWS} matches; add words to narrow down"),
        n => format!("{n} matches"),
    }
}

pub const MISSING_CATALOG: &str =
    "catalog.tsv not found: run ./sync.sh, then approve its folder as \"catalog\" when installing";

pub fn library_rows(cells: &mut Cells, entries: &[Entry], state: &UiState) {
    let shown = filtered(entries, &state.filter);
    let mut row = 0;
    if shown.is_empty() {
        let hint = if entries.is_empty() {
            "Library is empty"
        } else {
            "Nothing matches the filter"
        };
        note_row(cells, "/library", 0, "note:empty", hint);
        return;
    }
    for (heading, list) in grouped(&shown, &state.group_by) {
        note_row(
            cells,
            "/library",
            row,
            &format!("note:{row}"),
            &format!("{heading} ({})", list.len()),
        );
        row += 1;
        for e in list {
            let base = format!("/library/{row}");
            text(
                cells,
                format!("{base}/id"),
                format!("{LIBRARY_ROW}{}", e.id),
            );
            text(cells, format!("{base}/colour"), &e.name);
            text(cells, format!("{base}/maker"), &e.manufacturer);
            text(cells, format!("{base}/material"), &e.material);
            text(cells, format!("{base}/finish"), finish_label(e.finish));
            text(cells, format!("{base}/hex"), &e.hex);
            text(cells, format!("{base}/group"), &e.group);
            cells.push((format!("{base}/indent"), Cell::Integer(1)));
            row += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(id: &str, group: &str, maker: &str, material: &str) -> Entry {
        Entry {
            id: id.into(),
            group: group.into(),
            manufacturer: maker.into(),
            name: "Red".into(),
            material: material.into(),
            finish: Finish::Silk,
            hex: "#ff0000".into(),
            roughness: None,
            notes: String::new(),
        }
    }

    #[test]
    fn grouping_and_filtering() {
        let list = [
            e("a", "", "Zeta", "PLA"),
            e("b", "Toys", "Acme", "PETG"),
            e("c", "toys", "Beta", "PLA"),
        ];
        let all = filtered(&list, "");
        let by_group: Vec<_> = grouped(&all, "Group")
            .into_iter()
            .map(|(h, l)| (h, l.len()))
            .collect();
        assert_eq!(
            by_group,
            [("(ungrouped)".to_string(), 1), ("Toys".to_string(), 2)]
        );
        assert_eq!(grouped(&all, "Material").len(), 2);
        assert_eq!(grouped(&all, "Manufacturer")[0].0, "Acme");
        assert_eq!(filtered(&list, "toys pla").len(), 1);
    }

    #[test]
    fn search_is_capped_at_fifty() {
        let catalog: String = (0..80)
            .map(|i| format!("s\t{i}\tMaker\tRed\tPLA\tmatte\t#ff0000\turl\n"))
            .collect();
        let mut cells = Vec::new();
        let status = search_rows(&mut cells, "red", Some(Some(&catalog)));
        assert!(status.starts_with("First 50"));
        assert_eq!(cells.iter().filter(|(p, _)| p.ends_with("/id")).count(), 50);
    }
}
