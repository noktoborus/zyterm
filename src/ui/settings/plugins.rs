//! Type overrides for enabled source plugins.
use crate::{
    config::Settings,
    plugins::Target,
    ui::{access::Named, widgets},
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
        let mut controls = fields
            .iter()
            .filter(|f| matches!(f.kind.as_str(), "bool" | "integer" | "string"))
            .peekable();
        if controls.peek().is_none() {
            continue;
        }
        ui.heading(target.name(locale));
        let mut edited = false;
        egui::Grid::new(("source-settings", id, kind))
            .spacing([16.0, 6.0])
            .show(ui, |ui| {
                for field in controls {
                    let name = field.label(locale);
                    let saved = settings.plugin_settings.get(id);
                    let current = field.value(saved, kind);
                    let overridden = saved
                        .and_then(|p| p.types.get(kind))
                        .is_some_and(|m| m.contains_key(&field.key));
                    ui.label(name);
                    let value = match field.kind.as_str() {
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
                        _ => {
                            let mut text = current
                                .and_then(Value::as_str)
                                .unwrap_or_default()
                                .to_owned();
                            ui.add(
                                egui::TextEdit::singleline(&mut text)
                                    .min_size(egui::vec2(ui.spacing().text_edit_width, 0.0)),
                            )
                            .named(name)
                            .changed()
                            .then_some(Value::String(text))
                        }
                    };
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
