//! A profile draft belongs to one source selection. Closing drops all edits.
use crate::app::{App, Ask, AskSource};
use crate::plugins::Target;
use crate::ui::{access::Named, settings::plugins::edit};
use rust_i18n::t;
use serde_json::{Map, Value};
use zyterm::{Field, Profile};

/// The host keeps profile names and IDs out of open requests.
pub struct Draft {
    /// Source type whose discovery worker must stay available.
    pub kind: String,
    target: Option<String>,
    title: String,
    request: uuid::Uuid,
    selected: Option<String>,
    name: String,
    values: Map<String, Value>,
    remember: bool,
}

/// Only sources with static profile fields need the dialog.
pub(super) fn wanted(source: &Target, target: Option<&str>, title: &str) -> Option<Ask> {
    let (_, fields) = source.manifest.as_ref().ok()?.profile(&source.kind)?;
    if fields.is_empty() {
        return None;
    }
    let draft = Draft {
        kind: source.kind.clone(),
        target: target.map(str::to_owned),
        title: title.into(),
        request: uuid::Uuid::new_v4(),
        selected: None,
        name: String::new(),
        values: Map::new(),
        remember: false,
    };
    Some(Ask {
        source: AskSource::Plugin(Box::new(draft)),
        values: Vec::new(),
        opening: true,
    })
}

impl Draft {
    fn select(&mut self, saved: Option<(&String, &Profile)>, fields: &[Field]) {
        self.selected = saved.map(|(id, _)| id.clone());
        self.name = saved.map(|(_, p)| p.name.clone()).unwrap_or_default();
        self.remember = saved.is_some();
        self.values = saved.map(|(_, p)| p.values.clone()).unwrap_or_default();
        for field in fields.iter().filter(|f| f.sensitive) {
            self.values.remove(&field.key);
        }
    }

    fn matches(&self, p: &Profile) -> bool {
        p.kind == self.kind && p.target == self.target
    }

    /// Keep a discovery worker until the user connects or cancels.
    pub(super) fn draw(&mut self, app: &mut App, ctx: &egui::Context) -> bool {
        let Some(source) = app.plugins.iter_mut().find(|t| t.kind == self.kind) else {
            return false;
        };
        let Some((id, fields)) = source
            .manifest
            .as_ref()
            .ok()
            .and_then(|m| m.profile(&self.kind))
        else {
            return false;
        };
        let saved = app.settings.plugin_settings.get(id);
        let mut open = true;
        let mut submit = false;
        let mut ready = true;
        egui::Window::new(&self.title)
            .id(egui::Id::unique("source-profile"))
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .order(egui::Order::Foreground)
            .movable(false)
            .collapsible(false)
            .open(&mut open)
            .show(ctx, |ui| {
                if let Some(saved) = saved {
                    ui.horizontal_wrapped(|ui| {
                        if self.selected.is_some() && ui.button(t!("plugin.new")).clicked() {
                            self.select(None, fields);
                        }
                        for (key, p) in &saved.profiles {
                            if self.matches(p)
                                && ui
                                    .selectable_label(self.selected.as_ref() == Some(key), &p.name)
                                    .clicked()
                            {
                                self.select(Some((key, p)), fields);
                            }
                        }
                    });
                }
                egui::ScrollArea::vertical()
                    .max_height(ui.ctx().content_rect().height() * 0.55)
                    .show(ui, |ui| {
                        egui::Grid::new((self.request, &self.selected)).show(ui, |ui| {
                            for f in fields {
                                let name = f.label(app.settings.locale.code());
                                ui.label(name);
                                let current = self.values.get(&f.key).or(f.default.as_ref());
                                if let Some(v) = edit(ui, f, name, current, &source.choices) {
                                    self.values.insert(f.key.clone(), v);
                                }
                                if self.values.get(&f.key).is_some_and(|v| !f.accepts(v)) {
                                    ui.colored_label(
                                        ui.visuals().error_fg_color,
                                        t!("settings.plugin_invalid"),
                                    );
                                    ready = false;
                                }
                                ui.end_row();
                            }
                        });
                    });
                ui.separator();
                ui.checkbox(&mut self.remember, t!("plugin.remember"));
                if self.remember {
                    let label = t!("plugin.name");
                    ui.horizontal(|ui| {
                        ui.label(&*label);
                        ui.text_edit_singleline(&mut self.name).named(&label);
                    });
                    ready &= !self.name.trim().is_empty();
                    if saved.is_some_and(|s| {
                        s.profiles.iter().any(|(key, p)| {
                            self.matches(p)
                                && Some(key) != self.selected.as_ref()
                                && p.name == self.name.trim()
                        })
                    }) {
                        ui.colored_label(ui.visuals().error_fg_color, t!("plugin.duplicate"));
                        ready = false;
                    }
                }
                submit = ui
                    .add_enabled(ready, egui::Button::new(t!("ask.connect")))
                    .clicked();
            });
        if !open || ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            app.open_source_menu();
            return false;
        }
        if !submit {
            return true;
        }
        let mut args = Map::new();
        for f in fields {
            if let Some(v) = self.values.get(&f.key).or(f.default.as_ref()) {
                args.insert(f.key.clone(), v.clone());
            }
            if f.sensitive {
                self.values.remove(&f.key);
            }
        }
        let owner = id.to_owned();
        let outcome = app.session.connect_plugin(
            source,
            self.target.as_deref(),
            self.title.clone(),
            Some(Value::Object(args)),
            ctx.clone(),
        );
        if outcome.is_ok() && self.remember {
            let store = app.settings.plugin_settings.entry(owner).or_default();
            let key = self
                .selected
                .take()
                .unwrap_or_else(|| self.request.to_string());
            store.profiles.insert(
                key,
                Profile {
                    kind: self.kind.clone(),
                    target: self.target.clone(),
                    name: self.name.trim().to_owned(),
                    values: std::mem::take(&mut self.values),
                },
            );
            app.save_settings();
        }
        app.report(outcome);
        false
    }
}
