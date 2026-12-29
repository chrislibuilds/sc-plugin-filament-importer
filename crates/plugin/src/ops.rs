//! What each entry does. Everything outside the plugin goes through [`Host`].

use filament_core::{
    catalog_part, density, look, normalize_hex, search, Filament, Finish, CATALOG_FILE,
    CATALOG_PARTS,
};
use serde_json::{json, Map, Value};

use crate::library::{self, clip, Entry};
use crate::panel::{self, Cells, UiState, ATTRIBUTION};

#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    Input {
        field: String,
        reason: String,
    },
    /// An error the host returned; `guest` passes it back unchanged.
    Host {
        kind: &'static str,
        subject: String,
        reason: String,
    },
}

pub type Result<T> = std::result::Result<T, Error>;

fn input(field: &str, reason: impl ToString) -> Error {
    Error::Input {
        field: field.into(),
        reason: reason.to_string(),
    }
}

pub trait Host {
    /// A SolidCraft command.
    fn run(&mut self, command: &str, args: Value) -> Result<Value>;
    fn storage_get(&mut self, key: &str) -> Result<Option<Value>>;
    fn storage_set(&mut self, key: &str, value: &Value) -> Result<()>;
    /// `None` when the granted folder has no catalog.
    fn read_catalog(&mut self) -> Result<Option<String>>;
    /// Replace the panel's data.
    fn panel(&mut self, cells: Cells) -> Result<()>;
    fn show_panel(&mut self) -> Result<()>;
    fn open_form(&mut self, entry: &str, params: &Value) -> Result<()>;
}

/// The catalog's parts, in order until one is missing. `read` gives `None` for a
/// missing file.
pub fn read_parts(mut read: impl FnMut(&str) -> Result<Option<String>>) -> Result<Option<String>> {
    let mut all: Option<String> = None;
    for n in 1..=CATALOG_PARTS {
        let Some(part) = read(&catalog_part(CATALOG_FILE, n))? else {
            break;
        };
        match &mut all {
            None => all = Some(part),
            Some(all) => {
                if !all.ends_with('\n') {
                    all.push('\n');
                }
                all.push_str(&part);
            }
        }
    }
    Ok(all)
}

const LIB_KEY: &str = "lib";
const UI_KEY: &str = "ui";
const MAX_QUERY: usize = 100;

fn load(host: &mut dyn Host) -> Result<Vec<Entry>> {
    let Some(stored) = host.storage_get(LIB_KEY)? else {
        return Ok(Vec::new());
    };
    // Carrying on without the unreadable part would drop it at the next save.
    stored.as_str().and_then(library::decode).ok_or_else(|| {
        input(
            "library",
            "the saved library is damaged or from a newer version; nothing was changed \
             (plugin-user-data/filament-library.json in SolidCraft's settings folder)",
        )
    })
}

fn save(host: &mut dyn Host, entries: &[Entry]) -> Result<()> {
    let encoded = library::encode(entries);
    let size = library::stored_size(&encoded);
    if size > library::LIBRARY_BUDGET {
        return Err(input(
            "library",
            format!(
                "the library is full ({size} of {} bytes of plugin storage): delete filaments or shorten notes",
                library::LIBRARY_BUDGET
            ),
        ));
    }
    host.storage_set(LIB_KEY, &Value::String(encoded))
}

fn load_ui(host: &mut dyn Host) -> Result<UiState> {
    let v = host.storage_get(UI_KEY)?.unwrap_or(Value::Null);
    let field = |k: &str| v[k].as_str().unwrap_or_default().to_string();
    let mut state = UiState {
        query: field("q"),
        filter: field("f"),
        group_by: field("g"),
    };
    if !panel::GROUPINGS.contains(&state.group_by.as_str()) {
        state.group_by = panel::GROUPINGS[0].into();
    }
    Ok(state)
}

fn save_ui(host: &mut dyn Host, state: &UiState) -> Result<()> {
    host.storage_set(
        UI_KEY,
        &json!({"q": state.query, "f": state.filter, "g": state.group_by}),
    )
}

/// Rewrite the whole panel. The catalog is read only for a `search` with something to look for:
/// SolidCraft fails the whole run when the folder is not granted, even if the error is handled.
fn render(
    host: &mut dyn Host,
    entries: &[Entry],
    state: &UiState,
    message: &str,
    search: bool,
) -> Result<()> {
    let catalog = if !search || state.query.trim().is_empty() {
        None
    } else {
        Some(host.read_catalog()?)
    };
    let mut cells = Cells::new();
    let found = panel::search_rows(
        &mut cells,
        &state.query,
        catalog.as_ref().map(Option::as_deref),
    );
    panel::library_rows(&mut cells, entries, state);
    let used = library::stored_size(&library::encode(entries)) * 100 / library::LIBRARY_BUDGET;
    let status = if message.is_empty() {
        format!(
            "{found} | library: {} filaments, {used}% full",
            entries.len()
        )
    } else {
        message.to_string()
    };
    for (path, value) in [
        ("/status/message", status),
        ("/q/query", state.query.clone()),
        ("/f/filter", state.filter.clone()),
        ("/f/group_by", state.group_by.clone()),
    ] {
        cells.push((path.into(), panel::Cell::Text(value)));
    }
    host.panel(cells)
}

fn refresh(host: &mut dyn Host, entries: &[Entry], message: &str) -> Result<()> {
    let state = load_ui(host)?;
    render(host, entries, &state, message, true)
}

fn str_param<'a>(params: &'a Value, key: &str) -> Option<&'a str> {
    params.get(key).and_then(Value::as_str)
}

fn required<'a>(params: &'a Value, key: &str) -> Result<&'a str> {
    str_param(params, key)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| input(key, "is required"))
}

fn find<'a>(entries: &'a [Entry], id: &str) -> Result<&'a Entry> {
    entries
        .iter()
        .find(|e| e.id == id)
        .ok_or_else(|| input("id", format!("no filament `{id}` in the library")))
}

fn entry_json(e: &Entry) -> Value {
    json!({
        "id": e.id, "group": e.group, "manufacturer": e.manufacturer, "name": e.name,
        "material": e.material, "finish": e.finish.as_str(), "hex": e.hex,
        "roughness": e.roughness, "notes": e.notes,
        "material_name": library::material_name(e),
    })
}

fn filament_json(f: &Filament) -> Value {
    json!({
        "key": f.key(), "manufacturer": f.manufacturer, "name": f.name, "material": f.material,
        "finish": f.finish.as_str(), "hex": f.hex, "url": f.url,
    })
}

fn catalog_or_fail(host: &mut dyn Host) -> Result<String> {
    host.read_catalog()?
        .ok_or_else(|| input("catalog", panel::MISSING_CATALOG))
}

fn catalog_find(catalog: &str, key: &str) -> Option<Filament> {
    let (source, id) = key.split_once(':')?;
    catalog
        .lines()
        .filter(|line| {
            let mut cols = line.split('\t');
            cols.next() == Some(source) && cols.next() == Some(id)
        })
        .find_map(Filament::from_line)
}

fn add_from_catalog(
    host: &mut dyn Host,
    key: &str,
    group: &str,
) -> Result<(Vec<Entry>, Entry, bool)> {
    let mut entries = load(host)?;
    let key = clip(key, library::MAX_ID);
    if let Some(found) = entries.iter().find(|e| e.id == key).cloned() {
        return Ok((entries, found, true));
    }
    let catalog = catalog_or_fail(host)?;
    let filament = catalog_find(&catalog, &key)
        .ok_or_else(|| input("key", format!("no filament `{key}` in the catalog")))?;
    let entry = Entry::from_filament(&filament, group);
    entries.push(entry.clone());
    save(host, &entries)?;
    Ok((entries, entry, false))
}

/// The values of `params` laid over `entry`; a key that is absent leaves its value as it was.
fn overlay(entry: &mut Entry, params: &Value) -> Result<()> {
    let non_empty = |key: &str| str_param(params, key).filter(|s| !s.trim().is_empty());
    if let Some(v) = non_empty("name") {
        entry.name = clip(v, library::MAX_NAME);
    }
    if let Some(v) = str_param(params, "manufacturer") {
        entry.manufacturer = clip(v, library::MAX_NAME);
    }
    if let Some(v) = str_param(params, "group") {
        entry.group = clip(v, library::MAX_GROUP);
    }
    if let Some(v) = non_empty("material") {
        entry.material = clip(v, library::MAX_MATERIAL);
    }
    if let Some(v) = non_empty("finish") {
        entry.finish =
            Finish::parse(v).ok_or_else(|| input("finish", format!("unknown finish `{v}`")))?;
    }
    if let Some(v) = non_empty("hex") {
        entry.hex = normalize_hex(v)
            .ok_or_else(|| input("hex", format!("`{v}` is not a #rrggbb colour")))?;
    }
    if let Some(v) = params.get("roughness").and_then(Value::as_f64) {
        entry.roughness = library::roughness_override(v);
    }
    if let Some(v) = str_param(params, "notes") {
        entry.notes = clip(v, library::MAX_NOTES);
    }
    Ok(())
}

/// Bodies named in `params`, else the bodies of what is selected.
fn bodies(host: &mut dyn Host, params: &Value) -> Result<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    let mut push = |name: &str| {
        if !name.is_empty() && !out.iter().any(|n| n == name) {
            out.push(name.to_string());
        }
    };
    match params.get("bodies").and_then(Value::as_array) {
        Some(list) if !list.is_empty() => {
            for b in list {
                push(
                    b.as_str()
                        .or_else(|| b["name"].as_str())
                        .ok_or_else(|| input("bodies", "body names expected"))?,
                );
            }
        }
        _ => {
            let selection = host.run("selection.get", json!({}))?;
            for item in selection["items"].as_array().into_iter().flatten() {
                if item["type"] == "body" {
                    push(item["name"].as_str().unwrap_or_default());
                } else {
                    push(item["body"].as_str().unwrap_or_default());
                }
                for b in item["bodies"].as_array().into_iter().flatten() {
                    push(b.as_str().unwrap_or_default());
                }
            }
        }
    }
    if out.is_empty() {
        return Err(input("bodies", "select one or more bodies first"));
    }
    Ok(out)
}

/// The optical part of `material.create`, `material.edit` and `appearance.assign`.
fn optics(hex: &str, opacity: f64, metallic: f64, roughness: f64, ior: f64) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("color".into(), json!(hex));
    m.insert("opacity".into(), json!(opacity));
    // SolidCraft takes `pbr` on opaque looks only.
    let pbr = (opacity >= 1.0)
        .then(|| json!({"metallic": metallic, "roughness": roughness, "dielectric_ior": ior}));
    m.insert("pbr".into(), pbr.unwrap_or(Value::Null));
    m
}

/// Create or update the filament's design material, assign it and clear appearance overrides.
fn apply(host: &mut dyn Host, entry: &Entry, targets: &[String]) -> Result<Value> {
    let name = library::material_name(entry);
    let mut l = look(&entry.material, entry.finish);
    if let Some(r) = entry.roughness {
        l.roughness = r;
    }
    let mut args = optics(&entry.hex, l.opacity, l.metallic, l.roughness, l.ior);
    args.insert("density_g_cm3".into(), json!(density(&entry.material)));
    let materials = host.run("material.list", json!({}))?;
    let existing = materials["materials"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|m| {
            m["user"] == true
                && m["name"]
                    .as_str()
                    .is_some_and(|n| n.to_lowercase() == name.to_lowercase())
        });
    if let Some(existing) = existing {
        args.insert("material".into(), existing["name"].clone());
        host.run("material.edit", Value::Object(args))?;
    } else {
        args.insert("name".into(), json!(name));
        host.run("material.create", Value::Object(args))?;
    }
    host.run(
        "material.assign",
        json!({"bodies": targets, "material": name}),
    )?;
    host.run("appearance.assign", json!({"bodies": targets}))?;
    Ok(json!({"material": name, "bodies": targets}))
}

/// SolidCraft draws a selected body in the highlight colour, which hides what a button just did to
/// it: deselect, and say in the panel what happened.
fn show_result(
    host: &mut dyn Host,
    entries: &[Entry],
    done: &str,
    targets: &[String],
) -> Result<()> {
    host.run("select.clear", json!({}))?;
    refresh(host, entries, &format!("{done}: {}", targets.join(", ")))
}

/// The library filament a panel button or double-click is about. A button gets the row picked last
/// in any table of the panel, so a row of the search results is no answer here.
fn library_row(params: &Value) -> Option<&str> {
    str_param(params, "row")?.strip_prefix(panel::LIBRARY_ROW)
}

fn selected(params: &Value) -> Result<&str> {
    library_row(params).ok_or_else(|| input("row", "select a filament in the Library table first"))
}

/// The search result **Add to library** is about.
fn found_row(params: &Value) -> Result<&str> {
    str_param(params, "row")
        .filter(|r| !r.is_empty() && !r.starts_with("note:") && !r.starts_with(panel::LIBRARY_ROW))
        .ok_or_else(|| input("row", "select a filament in the search results first"))
}

/// The text a panel form field sends.
fn changed(params: &Value) -> &str {
    params["value"]["text"].as_str().unwrap_or_default()
}

pub fn execute(host: &mut dyn Host, entry: &str, params: &Value) -> Result<Value> {
    match entry {
        "search" => {
            let query = str_param(params, "query").unwrap_or_default();
            let limit = params["limit"].as_u64().unwrap_or(50).clamp(1, 200) as usize;
            let catalog = catalog_or_fail(host)?;
            let mut found = search(&catalog, query, limit + 1);
            let more = found.len() > limit;
            found.truncate(limit);
            Ok(json!({
                "count": found.len(), "more": more,
                "results": found.iter().map(filament_json).collect::<Vec<_>>(),
                "attribution": ATTRIBUTION,
            }))
        }
        "add" => {
            let key = required(params, "key")?;
            let (entries, added, already) =
                add_from_catalog(host, key, str_param(params, "group").unwrap_or_default())?;
            let message = format!(
                "{} {}",
                if already {
                    "Already in the library:"
                } else {
                    "Added"
                },
                added.name
            );
            refresh(host, &entries, &message)?;
            Ok(json!({"filament": entry_json(&added), "already": already}))
        }
        "add-manual" => {
            required(params, "name")?;
            required(params, "hex")?;
            let mut entries = load(host)?;
            let mut added = Entry {
                id: library::next_manual_id(&entries),
                group: String::new(),
                manufacturer: String::new(),
                name: String::new(),
                material: "PLA".into(),
                finish: Finish::Standard,
                hex: String::new(),
                roughness: None,
                notes: String::new(),
            };
            overlay(&mut added, params)?;
            entries.push(added.clone());
            save(host, &entries)?;
            refresh(host, &entries, &format!("Added {}", added.name))?;
            Ok(json!({"filament": entry_json(&added)}))
        }
        "list" => {
            let entries = load(host)?;
            let filter = str_param(params, "filter").unwrap_or_default();
            let group_by = str_param(params, "group_by").unwrap_or("Group");
            let shown = panel::filtered(&entries, filter);
            let ordered: Vec<Value> = panel::grouped(&shown, group_by)
                .into_iter()
                .flat_map(|(_, list)| list)
                .map(entry_json)
                .collect();
            Ok(json!({
                "count": ordered.len(), "filaments": ordered,
                "storage_bytes": library::stored_size(&library::encode(&entries)),
                "storage_budget": library::LIBRARY_BUDGET,
                "attribution": ATTRIBUTION,
            }))
        }
        "edit" => {
            let id = required(params, "id")?;
            let mut entries = load(host)?;
            let mut edited = find(&entries, id)?.clone();
            overlay(&mut edited, params)?;
            if let Some(slot) = entries.iter_mut().find(|e| e.id == edited.id) {
                *slot = edited.clone();
            }
            save(host, &entries)?;
            refresh(host, &entries, &format!("Saved {}", edited.name))?;
            Ok(json!({"filament": entry_json(&edited)}))
        }
        "delete" => {
            let id = required(params, "id")?;
            let mut entries = load(host)?;
            let name = find(&entries, id)?.name.clone();
            entries.retain(|e| e.id != id);
            save(host, &entries)?;
            refresh(host, &entries, &format!("Deleted {name}"))?;
            Ok(json!({"deleted": id, "count": entries.len()}))
        }
        "apply" => {
            let id = required(params, "id")?;
            let entries = load(host)?;
            let filament = find(&entries, id)?.clone();
            let targets = bodies(host, params)?;
            apply(host, &filament, &targets)
        }
        // Panel entries: `params` is the panel event.
        "open" => {
            let entries = load(host)?;
            let state = load_ui(host)?;
            // The panel's Refresh button searches again. The ribbon button does not, so the
            // library opens without the catalog folder.
            let search = params.get("panel").is_some();
            render(host, &entries, &state, "", search)?;
            host.show_panel()?;
            Ok(json!({"count": entries.len()}))
        }
        "ui-search" | "ui-filter" => {
            let mut state = load_ui(host)?;
            let value = clip(changed(params), MAX_QUERY);
            // `clip` trims; the field must get back exactly what it holds while typing.
            let typed = library::truncate(changed(params), MAX_QUERY).to_string();
            match str_param(params, "path").unwrap_or_default() {
                "/q/query" => state.query = typed,
                "/f/filter" => state.filter = typed,
                "/f/group_by" => state.group_by = value,
                other => return Err(input("path", format!("unknown field `{other}`"))),
            }
            let entries = load(host)?;
            render(host, &entries, &state, "", true)?;
            save_ui(host, &state)?;
            Ok(json!({}))
        }
        "ui-add" => {
            let (entries, added, already) = add_from_catalog(host, found_row(params)?, "")?;
            let message = format!(
                "{} {}",
                if already {
                    "Already in the library:"
                } else {
                    "Added"
                },
                added.name
            );
            refresh(host, &entries, &message)?;
            Ok(json!({"filament": added.id, "already": already}))
        }
        "ui-edit" => {
            let entries = load(host)?;
            let e = find(&entries, selected(params)?)?;
            host.open_form(
                "edit",
                &json!({
                    "id": e.id, "name": e.name, "manufacturer": e.manufacturer, "group": e.group,
                    "material": e.material, "finish": e.finish.as_str(), "hex": e.hex,
                    "roughness": e.roughness.unwrap_or(0.0), "notes": e.notes,
                }),
            )?;
            Ok(json!({}))
        }
        "ui-new" => {
            host.open_form(
                "add-manual",
                &json!({"name": "New filament", "hex": "#808080", "material": "PLA", "finish": "standard"}),
            )?;
            Ok(json!({}))
        }
        "ui-delete" => {
            let entries = load(host)?;
            let e = find(&entries, selected(params)?)?;
            let title = format!("{} {}", e.manufacturer, e.name);
            host.open_form("delete", &json!({"id": e.id, "name": title.trim()}))?;
            Ok(json!({}))
        }
        "ui-apply" => {
            let entries = load(host)?;
            let filament = find(&entries, selected(params)?)?.clone();
            let targets = bodies(host, &Value::Null)?;
            let reply = apply(host, &filament, &targets)?;
            let done = format!("Applied {}", filament.name);
            show_result(host, &entries, &done, &targets)?;
            Ok(reply)
        }
        _ => Err(input("entry", format!("no entry `{entry}`"))),
    }
}

#[cfg(test)]
#[path = "ops_tests.rs"]
mod tests;
