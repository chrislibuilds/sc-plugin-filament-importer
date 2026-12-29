//! The wasm side: SolidCraft's `panel-plugin` world.

use serde_json::Value;

use crate::ops::{self, Error, Host};
use crate::panel::{Cell, Cells, PANEL};

wit_bindgen::generate!({ path: "wit", world: "panel-plugin" });

use craft::plugin::types::{CommandFailure, Datum, FieldFailure, PluginError, Value as Scalar};
use craft::plugin::ui::{
    self, ButtonSpec, Column, Declarations, DockZone, Field, FieldKind, FormSpec, Layout, Node,
    PanelSpec, SelectionMode, Tab, TableSpec, UiEvent, Widget,
};
use craft::plugin::{commands, files, forms, log, user_storage};

/// The manifest's panel layout: `describe` must answer the same thing.
const LAYOUT: &str = include_str!("../../../plugin/layouts/filaments.json");

struct Plugin;
struct App;

fn keep(e: PluginError) -> Error {
    let (kind, subject, reason) = match e {
        PluginError::PermissionDenied(s) => ("permission", s, String::new()),
        PluginError::CommandFailed(f) => ("command", f.command, f.reason),
        PluginError::LimitExceeded(s) => ("limit", s, String::new()),
        PluginError::InvalidManifest(f) => ("manifest", f.field, f.reason),
        PluginError::InvalidInput(f) => ("input", f.field, f.reason),
        PluginError::Trap(s) => ("trap", s, String::new()),
        PluginError::Cancelled => ("cancelled", String::new(), String::new()),
        PluginError::Unsupported(s) => ("unsupported", s, String::new()),
    };
    Error::Host {
        kind,
        subject,
        reason,
    }
}

fn give_back(e: Error) -> PluginError {
    match e {
        Error::Input { field, reason } => PluginError::InvalidInput(FieldFailure { field, reason }),
        Error::Host {
            kind,
            subject,
            reason,
        } => match kind {
            "permission" => PluginError::PermissionDenied(subject),
            "command" => PluginError::CommandFailed(CommandFailure {
                command: subject,
                reason,
            }),
            "limit" => PluginError::LimitExceeded(subject),
            "manifest" => PluginError::InvalidManifest(FieldFailure {
                field: subject,
                reason,
            }),
            "input" => PluginError::InvalidInput(FieldFailure {
                field: subject,
                reason,
            }),
            "cancelled" => PluginError::Cancelled,
            "unsupported" => PluginError::Unsupported(subject),
            _ => PluginError::Trap(subject),
        },
    }
}

fn parse(text: &str) -> Result<Value, Error> {
    serde_json::from_str(text).map_err(|e| Error::Input {
        field: "json".into(),
        reason: e.to_string(),
    })
}

impl Host for App {
    fn run(&mut self, command: &str, args: Value) -> ops::Result<Value> {
        parse(&commands::run(command, &args.to_string()).map_err(keep)?)
    }
    fn storage_get(&mut self, key: &str) -> ops::Result<Option<Value>> {
        user_storage::get(key)
            .map_err(keep)?
            .map(|text| parse(&text))
            .transpose()
    }
    fn storage_set(&mut self, key: &str, value: &Value) -> ops::Result<()> {
        user_storage::set(key, &value.to_string()).map_err(keep)
    }
    fn read_catalog(&mut self) -> ops::Result<Option<String>> {
        ops::read_parts(|name| match files::read_file("catalog", name) {
            Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
            // The one reason the host gives for a file that is not there; the run goes on.
            Err(PluginError::InvalidInput(f)) if f.reason == "no such file" => Ok(None),
            Err(e) => Err(keep(e)),
        })
    }
    fn panel(&mut self, cells: Cells) -> ops::Result<()> {
        let data: Vec<Datum> = cells
            .into_iter()
            .map(|(path, cell)| Datum {
                path,
                value: match cell {
                    Cell::Text(t) => Scalar::Text(t),
                    Cell::Integer(n) => Scalar::Integer(n),
                },
            })
            .collect();
        ui::clear_data(PANEL).map_err(keep)?;
        ui::set_data(PANEL, &data).map_err(keep)
    }
    fn show_panel(&mut self) -> ops::Result<()> {
        ui::show_panel(PANEL, true).map_err(keep)
    }
    fn open_form(&mut self, entry: &str, params: &Value) -> ops::Result<()> {
        forms::open(entry, &params.to_string()).map_err(keep)
    }
}

impl exports::craft::plugin::entry::Guest for Plugin {
    fn execute(entry: String, params: String) -> Result<String, PluginError> {
        std::panic::set_hook(Box::new(|p| log::log(log::Level::Error, &p.to_string())));
        let params = parse(&params).map_err(give_back)?;
        ops::execute(&mut App, &entry, &params)
            .map(|reply| reply.to_string())
            .map_err(give_back)
    }
}

fn string(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

fn optional(v: &Value) -> Option<String> {
    v.as_str().map(str::to_string)
}

fn list(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}

fn button(v: &Value) -> ButtonSpec {
    ButtonSpec {
        label: string(&v["label"]),
        icon: optional(&v["icon"]),
        entry: string(&v["entry"]),
    }
}

fn index(v: &Value) -> u32 {
    v.as_u64().unwrap_or_default() as u32
}

/// Only the widgets this plugin's layout uses.
fn widget(v: &Value) -> Widget {
    if let Some(children) = v.get("group") {
        Widget::Group(list(children).map(index).collect())
    } else if let Some(tabs) = v.get("tabs") {
        Widget::Tabs(
            list(tabs)
                .map(|t| Tab {
                    label: string(&t["label"]),
                    child: index(&t["child"]),
                })
                .collect(),
        )
    } else if let Some(buttons) = v.get("toolbar") {
        Widget::Toolbar(list(buttons).map(button).collect())
    } else if let Some(form) = v.get("form") {
        Widget::Form(FormSpec {
            bind: string(&form["bind"]),
            fields: list(&form["fields"])
                .map(|f| Field {
                    key: string(&f["key"]),
                    label: string(&f["label"]),
                    kind: if f["kind"] == "choice" {
                        FieldKind::Choice
                    } else {
                        FieldKind::Text
                    },
                    choices: list(&f["choices"]).map(string).collect(),
                    on_change: optional(&f["on_change"]),
                })
                .collect(),
        })
    } else if let Some(table) = v.get("table") {
        Widget::Table(TableSpec {
            bind: string(&table["bind"]),
            row_id: string(&table["row_id"]),
            columns: list(&table["columns"])
                .map(|c| Column {
                    key: string(&c["key"]),
                    label: string(&c["label"]),
                    unit: optional(&c["unit"]),
                })
                .collect(),
            select: if table["select"] == "single" {
                SelectionMode::Single
            } else {
                SelectionMode::None
            },
            on_select: optional(&table["on_select"]),
            on_edit: optional(&table["on_edit"]),
        })
    } else {
        Widget::Text(string(&v["text"]))
    }
}

impl exports::craft::plugin::ui_provider::Guest for Plugin {
    fn describe() -> Declarations {
        let layout: Value = serde_json::from_str(LAYOUT).unwrap_or_default();
        let panel = PanelSpec {
            id: PANEL.into(),
            title: "Filaments".into(),
            zones: vec![DockZone::Right, DockZone::Bottom],
            layout: Layout {
                root: index(&layout["root"]),
                nodes: list(&layout["nodes"])
                    .map(|n| Node {
                        widget: widget(&n["widget"]),
                    })
                    .collect(),
            },
        };
        Declarations {
            ui_version: 1,
            panels: vec![panel],
            workspaces: vec![],
        }
    }

    fn on_event(_event: UiEvent) -> Result<(), PluginError> {
        Ok(())
    }

    fn on_enter(_workspace: String) -> Result<(), PluginError> {
        Ok(())
    }

    fn on_exit(_workspace: String) -> Result<(), PluginError> {
        Ok(())
    }
}

export!(Plugin);
