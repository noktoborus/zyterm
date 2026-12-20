//! Type overrides for enabled source plugins.
use crate::{
    config::Settings,
    plugins::Target,
    ui::{access::Named, icons, widgets},
};
use rust_i18n::t;
use serde_json::Value;

pub(super) fn block(ui: &mut egui::Ui, settings: &mut Settings, targets: &mut [Target]) -> bool {
    let mut changed = false;
    let locale = settings.locale.code();
    for target in targets {
        let kind = &target.kind;
        let Some((id, fields)) = target.manifest.as_ref().ok().and_then(|m| m.fields(kind)) else {
            continue;
        };
        if fields.is_empty() {
            continue;
        }
        ui.heading(target.name(locale));
        let mut edited = false;
        egui::Grid::new(("source-settings", id, kind))
            .spacing([16.0, 6.0])
            .show(ui, |ui| {
                for field in fields {
                    let name = field.label(locale);
                    let saved = settings.plugin_settings.get(id);
                    let current = field.value(saved, kind);
                    let overridden = saved
                        .and_then(|p| p.types.get(kind))
                        .is_some_and(|m| m.contains_key(&field.key));
                    ui.label(name);
                    let value = edit(ui, field, name, current, &target.choices);
                    if current.is_some_and(|v| !field.accepts(v)) {
                        ui.colored_label(
                            ui.visuals().error_fg_color,
                            t!("settings.plugin_invalid"),
                        );
                    }
                    let reset =
                        overridden && ui.small_button(t!("settings.plugin_inherit")).clicked();
                    if value.is_some() || reset {
                        let values = settings
                            .plugin_settings
                            .entry(id.into())
                            .or_default()
                            .types
                            .entry(kind.clone())
                            .or_default();
                        if let Some(value) = value {
                            values.insert(field.key.clone(), value);
                        } else {
                            values.remove(&field.key);
                        }
                        edited = true;
                    }
                    ui.end_row();
                }
            });
        if edited {
            target.configure(settings);
            changed = true;
        }
        ui.add_space(24.0);
    }
    changed
}

pub(in crate::ui) fn edit(
    ui: &mut egui::Ui,
    field: &zyterm::Field,
    name: &str,
    current: Option<&Value>,
    choices: &std::collections::BTreeMap<String, String>,
) -> Option<Value> {
    match field.kind.as_str() {
        "bool" => {
            let mut on = current.and_then(Value::as_bool).unwrap_or_default();
            widgets::switch(ui, &mut on, name)
                .changed()
                .then_some(Value::Bool(on))
        }
        "integer" => {
            let range = field.range();
            let mut n = current
                .and_then(Value::as_i64)
                .unwrap_or_default()
                .clamp(*range.start(), *range.end());
            ui.add(egui::DragValue::new(&mut n).range(range))
                .named(name)
                .changed()
                .then(|| n.into())
        }
        "strings" => list(ui, name, current),
        "map" => map(ui, name, current),
        "target_set" => targets(ui, current, choices),
        _ => {
            let mut text = current
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            ui.add(
                egui::TextEdit::singleline(&mut text)
                    .password(field.sensitive)
                    .min_size(egui::vec2(ui.spacing().text_edit_width, 0.0)),
            )
            .named(name)
            .changed()
            .then_some(Value::String(text))
        }
    }
}

fn list(ui: &mut egui::Ui, name: &str, current: Option<&Value>) -> Option<Value> {
    let mut values = current
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut changed = false;
    ui.vertical(|ui| {
        let mut remove = None;
        let mut swap = None;
        let len = values.len();
        for (i, item) in values.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                let key = format!("{name} {}", i + 1);
                if let Value::String(text) = item {
                    changed |= ui.text_edit_singleline(text).named(&key).changed();
                }
                for (offset, icon, label) in [
                    (-1, icons::UP, t!("settings.plugin_up")),
                    (1, icons::DOWN, t!("settings.plugin_down")),
                ] {
                    let j = i.wrapping_add_signed(offset);
                    if ui
                        .add_enabled(j < len, egui::Button::new(icon))
                        .tip(&format!("{label} {key}"))
                        .clicked()
                    {
                        swap = Some((i, j));
                    }
                }
                if ui
                    .button(icons::REMOVE)
                    .tip(&format!("{} {key}", t!("settings.remove")))
                    .clicked()
                {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = remove {
            values.remove(i);
            changed = true;
        } else if let Some((i, j)) = swap {
            values.swap(i, j);
            changed = true;
        } else if ui
            .button(icons::ADD)
            .tip(&format!("{} {name}", t!("settings.font_add")))
            .clicked()
        {
            values.push(Value::String(String::new()));
            changed = true;
        }
    });
    changed.then_some(Value::Array(values))
}

fn map(ui: &mut egui::Ui, name: &str, current: Option<&Value>) -> Option<Value> {
    let mut values = current
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let mut changed = false;
    ui.vertical(|ui| {
        let mut remove = None;
        for (key, value) in &mut values {
            ui.horizontal(|ui| {
                ui.label(key);
                if let Value::String(text) = value {
                    changed |= ui
                        .text_edit_singleline(text)
                        .named(&format!("{name} {key}"))
                        .changed();
                }
                if ui
                    .button(icons::REMOVE)
                    .tip(&format!("{} {name} {key}", t!("settings.remove")))
                    .clicked()
                {
                    remove = Some(key.clone());
                }
            });
        }
        if let Some(key) = remove {
            values.remove(&key);
            changed = true;
        }
        ui.horizontal(|ui| {
            let id = ui.make_persistent_id("new-key");
            let mut key = ui
                .data_mut(|d| d.get_temp::<String>(id))
                .unwrap_or_default();
            ui.add(egui::TextEdit::singleline(&mut key).hint_text(t!("settings.plugin_key")))
                .named(&format!("{} {name}", t!("settings.plugin_key")));
            let valid = !key.trim().is_empty() && !values.contains_key(&key);
            if ui
                .add_enabled(valid, egui::Button::new(icons::ADD))
                .tip(&format!("{} {name}", t!("settings.font_add")))
                .clicked()
            {
                values.insert(std::mem::take(&mut key), Value::String(String::new()));
                changed = true;
            }
            ui.data_mut(|d| d.insert_temp(id, key));
        });
    });
    changed.then_some(Value::Object(values))
}

fn targets(
    ui: &mut egui::Ui,
    current: Option<&Value>,
    choices: &std::collections::BTreeMap<String, String>,
) -> Option<Value> {
    let mut ids = current
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut changed = false;
    ui.vertical(|ui| {
        let offline: Vec<_> = ids
            .iter()
            .filter_map(Value::as_str)
            .filter(|id| !choices.contains_key(*id))
            .map(str::to_owned)
            .collect();
        if choices.is_empty() {
            ui.label(t!("settings.plugin_scan"));
        }
        for id in choices.keys().chain(&offline) {
            let label = choices
                .get(id)
                .map_or_else(|| id.clone(), |name| format!("{name} ({id})"));
            let mut on = ids.iter().any(|v| v == id.as_str());
            if ui.checkbox(&mut on, label).changed() {
                if on {
                    ids.push(Value::String(id.clone()));
                } else {
                    ids.retain(|v| v != id.as_str());
                }
                changed = true;
            }
        }
    });
    changed.then_some(Value::Array(ids))
}
