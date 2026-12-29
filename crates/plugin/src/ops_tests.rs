use std::collections::BTreeMap;

use super::*;
use crate::panel::Cell;

const CATALOG: &str = "\
filamentcolors\t1\tPrusament\tJet Black\tPETG\tstandard\t#111111\thttps://filamentcolors.xyz/swatch/1
filamentcolors\t2\tBambu Lab\tCharcoal\tPLA\tmatte\t#333333\thttps://filamentcolors.xyz/swatch/2
filamentcolors\t3\tOverture\tClear Blue\tPETG\ttranslucent\t#2255cc\thttps://filamentcolors.xyz/swatch/3
";

#[derive(Default)]
struct Mock {
    store: BTreeMap<String, Value>,
    catalog: Option<String>,
    catalog_reads: usize,
    calls: Vec<(String, Value)>,
    materials: Vec<Value>,
    selection: Value,
    panel: Cells,
    forms: Vec<(String, Value)>,
}

impl Host for Mock {
    fn run(&mut self, command: &str, args: Value) -> Result<Value> {
        self.calls.push((command.into(), args.clone()));
        Ok(match command {
            "selection.get" => self.selection.clone(),
            "material.list" => json!({"materials": self.materials}),
            "material.create" => {
                self.materials
                    .push(json!({"name": args["name"], "user": true}));
                json!({})
            }
            _ => json!({}),
        })
    }
    fn storage_get(&mut self, key: &str) -> Result<Option<Value>> {
        Ok(self.store.get(key).cloned())
    }
    fn storage_set(&mut self, key: &str, value: &Value) -> Result<()> {
        self.store.insert(key.into(), value.clone());
        Ok(())
    }
    fn read_catalog(&mut self) -> Result<Option<String>> {
        self.catalog_reads += 1;
        Ok(self.catalog.clone())
    }
    fn panel(&mut self, cells: Cells) -> Result<()> {
        self.panel = cells;
        Ok(())
    }
    fn show_panel(&mut self) -> Result<()> {
        Ok(())
    }
    fn open_form(&mut self, entry: &str, params: &Value) -> Result<()> {
        self.forms.push((entry.into(), params.clone()));
        Ok(())
    }
}

fn mock() -> Mock {
    Mock {
        catalog: Some(CATALOG.into()),
        ..Mock::default()
    }
}

fn call(host: &mut Mock, entry: &str, params: Value) -> Result<Value> {
    execute(host, entry, &params)
}

fn cell(host: &Mock, path: &str) -> String {
    match host.panel.iter().find(|(p, _)| p == path) {
        Some((_, Cell::Text(t))) => t.clone(),
        other => panic!("{path}: {other:?}"),
    }
}

#[test]
fn search_add_edit_list_delete() {
    let mut h = mock();
    let found = call(&mut h, "search", json!({"query": "pla matte"})).unwrap();
    assert_eq!(found["results"][0]["key"], "filamentcolors:2");
    call(
        &mut h,
        "add",
        json!({"key": "filamentcolors:2", "group": "Desk"}),
    )
    .unwrap();
    assert_eq!(
        call(&mut h, "add", json!({"key": "filamentcolors:2"})).unwrap()["already"],
        true
    );
    call(
        &mut h,
        "add-manual",
        json!({"name": "Ivory", "hex": "FFFFF0"}),
    )
    .unwrap();
    call(
        &mut h,
        "edit",
        json!({"id": "manual:1", "group": "Desk", "finish": "silk", "roughness": 0.3}),
    )
    .unwrap();
    let list = call(&mut h, "list", json!({})).unwrap();
    assert_eq!(list["count"], 2);
    let ivory = list["filaments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["id"] == "manual:1")
        .unwrap();
    assert_eq!(ivory["finish"], "silk");
    assert_eq!(ivory["hex"], "#fffff0");
    assert_eq!(ivory["roughness"], 0.3);
    call(&mut h, "delete", json!({"id": "manual:1"})).unwrap();
    assert_eq!(call(&mut h, "list", json!({})).unwrap()["count"], 1);
    assert!(call(&mut h, "delete", json!({"id": "manual:1"})).is_err());
    assert!(call(&mut h, "add", json!({"key": "filamentcolors:99"})).is_err());
    assert!(call(&mut h, "add-manual", json!({"name": "x", "hex": "red"})).is_err());
}

#[test]
fn apply_creates_then_updates_and_assigns() {
    let mut h = mock();
    call(&mut h, "add", json!({"key": "filamentcolors:2"})).unwrap();
    h.selection = json!({"count": 2, "items": [{"type": "face", "body": "Body1"}, {"type": "body", "name": "Body1"}]});
    h.calls.clear();
    let out = call(&mut h, "apply", json!({"id": "filamentcolors:2"})).unwrap();
    assert_eq!(
        out["material"],
        "Bambu Lab Charcoal (PLA matte) [filamentcolors:2]"
    );
    assert_eq!(out["bodies"], json!(["Body1"]));
    let names: Vec<&str> = h.calls.iter().map(|c| c.0.as_str()).collect();
    assert_eq!(
        names,
        [
            "selection.get",
            "material.list",
            "material.create",
            "material.assign",
            "appearance.assign"
        ]
    );
    assert_eq!(h.calls[2].1["pbr"]["roughness"], 0.9);
    assert_eq!(h.calls[4].1, json!({"bodies": ["Body1"]}));
    h.calls.clear();
    call(
        &mut h,
        "apply",
        json!({"id": "filamentcolors:2", "bodies": ["Body2"]}),
    )
    .unwrap();
    assert_eq!(h.calls[1].0, "material.edit");
}

#[test]
fn translucent_has_no_pbr() {
    let mut h = mock();
    call(&mut h, "add", json!({"key": "filamentcolors:3"})).unwrap();
    call(
        &mut h,
        "apply",
        json!({"id": "filamentcolors:3", "bodies": ["Body1"]}),
    )
    .unwrap();
    let create = h.calls.iter().find(|c| c.0 == "material.create").unwrap();
    assert!(create.1["pbr"].is_null());
    assert!(create.1["opacity"].as_f64().unwrap() < 1.0);
}

#[test]
fn panel_events_and_missing_catalog() {
    let mut h = Mock::default();
    // Without a query the catalog is not touched, so the library works without it.
    call(
        &mut h,
        "add-manual",
        json!({"name": "Ivory", "hex": "#fffff0"}),
    )
    .unwrap();
    assert_eq!(h.catalog_reads, 0);
    call(
        &mut h,
        "ui-search",
        json!({"panel": "filaments", "path": "/q/query", "value": {"text": "black "}}),
    )
    .unwrap();
    assert!(cell(&h, "/status/message").contains("sync.sh"));
    assert_eq!(cell(&h, "/q/query"), "black ");
    assert!(call(&mut h, "search", json!({"query": "black"})).is_err());
    h.catalog = Some(CATALOG.into());
    call(
        &mut h,
        "ui-search",
        json!({"path": "/q/query", "value": {"text": "black"}}),
    )
    .unwrap();
    assert_eq!(cell(&h, "/search/0/id"), "filamentcolors:1");
    call(&mut h, "ui-add", json!({"row": "filamentcolors:1"})).unwrap();
    call(
        &mut h,
        "ui-filter",
        json!({"path": "/f/group_by", "value": {"text": "Material"}}),
    )
    .unwrap();
    assert!(cell(&h, "/library/0/colour").starts_with("PETG"));
    // What the table shows is what its buttons take; the search results' rows are not.
    let row = cell(&h, "/library/1/id");
    assert_eq!(row, "lib/filamentcolors:1");
    assert!(call(&mut h, "ui-add", json!({"row": row})).is_err());
    for entry in ["ui-edit", "ui-delete", "ui-apply"] {
        let err = call(&mut h, entry, json!({"row": "filamentcolors:1"})).unwrap_err();
        assert!(matches!(err, Error::Input { reason, .. } if reason.contains("Library")));
    }
    call(&mut h, "ui-edit", json!({"row": "lib/manual:1"})).unwrap();
    call(&mut h, "ui-delete", json!({"row": "lib/manual:1"})).unwrap();
    assert_eq!(
        h.forms.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(),
        ["edit", "delete"]
    );
    assert!(call(&mut h, "ui-edit", json!({"row": "note:0"})).is_err());
}

#[test]
fn unreadable_library_is_never_overwritten() {
    for stored in [json!("filamentcolors:1\tone\tnewer\tformat"), json!([1])] {
        let mut h = mock();
        h.store.insert(LIB_KEY.into(), stored.clone());
        assert!(call(&mut h, "add", json!({"key": "filamentcolors:2"})).is_err());
        assert!(call(&mut h, "add-manual", json!({"name": "x", "hex": "#000000"})).is_err());
        assert_eq!(h.store[LIB_KEY], stored);
    }
}

#[test]
fn a_deleted_namesake_keeps_its_design_material() {
    let mut h = mock();
    for hex in ["#111111", "#222222"] {
        call(&mut h, "add-manual", json!({"name": "Black", "hex": hex})).unwrap();
    }
    let on = |id: &str| json!({"id": id, "bodies": ["Body1"]});
    call(&mut h, "apply", on("manual:1")).unwrap();
    call(&mut h, "delete", json!({"id": "manual:1"})).unwrap();
    h.calls.clear();
    call(&mut h, "apply", on("manual:2")).unwrap();
    assert!(h.calls.iter().all(|c| c.0 != "material.edit"));
    assert_eq!(h.materials.len(), 2);
}

#[test]
fn ribbon_open_does_not_need_the_catalog() {
    let mut h = mock();
    let typed = json!({"panel": "filaments", "path": "/q/query", "value": {"text": "black"}});
    call(&mut h, "ui-search", typed).unwrap();
    h.catalog_reads = 0;
    call(&mut h, "open", json!({})).unwrap();
    assert_eq!(h.catalog_reads, 0);
    assert_eq!(cell(&h, "/q/query"), "black");
    assert!(cell(&h, "/search/0/colour").contains("Refresh"));
    call(
        &mut h,
        "open",
        json!({"panel": "filaments", "event": "press"}),
    )
    .unwrap();
    assert_eq!(cell(&h, "/search/0/id"), "filamentcolors:1");
}

#[test]
fn full_library_is_refused() {
    let mut h = mock();
    let notes = "n".repeat(library::MAX_NOTES);
    let mut added = 0;
    let err = loop {
        match call(
            &mut h,
            "add-manual",
            json!({"name": "x", "hex": "#000000", "notes": notes}),
        ) {
            Ok(_) => added += 1,
            Err(e) => break e,
        }
        assert!(added < 2000);
    };
    assert!(matches!(err, Error::Input { reason, .. } if reason.contains("full")));
    let stored = serde_json::to_string(&h.store).unwrap().len();
    assert!(stored <= library::STORAGE_CAP, "{stored}");
}

/// A selected body is drawn in the highlight colour, so a panel button must deselect and report.
#[test]
fn panel_buttons_deselect_and_report() {
    let mut h = mock();
    call(&mut h, "add", json!({"key": "filamentcolors:1"})).unwrap();
    h.selection = json!({"count": 1, "items": [{"type": "body", "name": "Body1"}]});
    let row = format!("{}filamentcolors:1", panel::LIBRARY_ROW);
    h.calls.clear();
    call(
        &mut h,
        "ui-apply",
        json!({"panel": "filaments", "row": row}),
    )
    .unwrap();
    assert_eq!(h.calls.last().unwrap().0, "select.clear");
    assert_eq!(cell(&h, "/status/message"), "Applied Jet Black: Body1");
    // Scripts name their bodies and keep their selection.
    h.calls.clear();
    call(
        &mut h,
        "apply",
        json!({"id": "filamentcolors:1", "bodies": ["Body1"]}),
    )
    .unwrap();
    assert!(h.calls.iter().all(|c| c.0 != "select.clear"));
}

#[test]
fn catalog_parts_are_read_until_one_is_missing() {
    let mut asked = Vec::new();
    let all = read_parts(|name| {
        asked.push(name.to_string());
        Ok(match name {
            "catalog.tsv" => Some("a\n".into()),
            "catalog-2.tsv" => Some("b".into()),
            "catalog-3.tsv" => Some("c\n".into()),
            _ => None,
        })
    });
    assert_eq!(all, Ok(Some("a\nb\nc\n".into())));
    assert_eq!(asked.last().map(String::as_str), Some("catalog-4.tsv"));
    assert_eq!(read_parts(|_| Ok(None)), Ok(None));
    let mut count = 0;
    let endless = read_parts(|_| {
        count += 1;
        Ok(Some("x\n".into()))
    });
    assert_eq!(endless.map(|s| s.map(|s| s.lines().count())), Ok(Some(12)));
    assert_eq!(count, 12);
}
