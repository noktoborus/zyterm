//! A profile draft belongs to one source selection. Closing drops all edits.
use crate::app::{App, Ask, AskSource};
use crate::plugins::{Target, prepare::Reply};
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
    preparing: bool,
    reply: Option<Reply>,
}

/// Keep the current line until the user confirms this target.
pub(super) fn wanted(source: &Target, target: Option<&str>, title: &str) -> Option<Ask> {
    let (_, fields) = source.manifest.as_ref().ok()?.profile(&source.kind)?;
    if fields.is_empty() && !source.manifest.as_ref().ok()?.prepares(&source.kind) {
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
        preparing: false,
        reply: None,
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
        let owner = id.to_owned();
        let needs_prepare = source.manifest.as_ref().unwrap().prepares(&self.kind);
        if self.preparing && self.reply.is_none() {
            match source.prepared() {
                Ok(reply) => self.reply = reply,
                Err(error) => {
                    app.open_source_menu();
                    app.report(Err(crate::error::AppError::Plugin { source: error }));
                    return false;
                }
            }
        }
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
                if self.preparing && self.reply.is_none() {
                    ui.label(t!("plugin.preparing"));
                    return;
                }
                if !self.preparing
                    && let Some(saved) = saved
                {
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
                if matches!(self.reply, Some(Reply::Ready)) {
                    ui.label(t!("plugin.ready"));
                } else {
                    egui::ScrollArea::vertical()
                        .max_height(ui.ctx().content_rect().height() * 0.55)
                        .show(ui, |ui| {
                            egui::Grid::new((self.request, &self.selected)).show(ui, |ui| {
                                for f in fields {
                                    let question = match &self.reply {
                                        Some(Reply::Form(questions)) => {
                                            match questions.iter().find(|q| q.key == f.key) {
                                                Some(q) => Some(q),
                                                None => continue,
                                            }
                                        }
                                        _ if f.kind == "choice" => continue,
                                        _ => None,
                                    };
                                    let name = f.label(app.settings.locale.code());
                                    ui.label(name);
                                    let current = self.values.get(&f.key).or(f.default.as_ref());
                                    if let Some(q) = question
                                        && f.kind == "choice"
                                    {
                                        ui.vertical(|ui| {
                                            ui.set_min_width(ui.spacing().text_edit_width);
                                            for choice in &q.choices {
                                                let selected =
                                                    self.values.get(&f.key).and_then(Value::as_str)
                                                        == Some(&choice.id);
                                                if ui.radio(selected, &choice.label).clicked() {
                                                    self.values.insert(
                                                        f.key.clone(),
                                                        choice.id.clone().into(),
                                                    );
                                                }
                                            }
                                        });
                                    } else if let Some(v) =
                                        edit(ui, f, name, current, &source.choices)
                                    {
                                        self.values.insert(f.key.clone(), v);
                                    }
                                    let value = self.values.get(&f.key).or(f.default.as_ref());
                                    if let Some(q) = question {
                                        ready &= value.is_some_and(|v| q.accepts(f, v));
                                    } else if value.is_some_and(|v| !f.accepts(v)) {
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
                }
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
                let action = match self.reply {
                    Some(Reply::Form(_)) => t!("plugin.answer"),
                    None if needs_prepare => t!("plugin.prepare"),
                    _ => t!("ask.connect"),
                };
                submit = ui.add_enabled(ready, egui::Button::new(action)).clicked();
            });
        if !open || ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            app.open_source_menu();
            return false;
        }
        if !submit {
            return true;
        }
        let mut args = Map::new();
        if let Some(Reply::Form(questions)) = &self.reply {
            for q in questions {
                let field = fields.iter().find(|f| f.key == q.key).unwrap();
                if let Some(v) = self.values.get(&q.key).or(field.default.as_ref()) {
                    args.insert(q.key.clone(), v.clone());
                }
            }
            source.answer(Value::Object(args));
            self.reply = None;
            return true;
        }
        for f in fields {
            if !self.preparing
                && let Some(v) = self.values.get(&f.key).or(f.default.as_ref())
                && (f.kind != "choice" || v.is_string())
            {
                args.insert(f.key.clone(), v.clone());
            }
        }
        if needs_prepare && !self.preparing {
            if let Err(error) = source.prepare(self.target.as_deref(), Value::Object(args), ctx) {
                app.open_source_menu();
                app.report(Err(crate::error::AppError::Plugin { source: error }));
                return false;
            }
            self.preparing = true;
            return true;
        }
        for f in fields.iter().filter(|f| f.sensitive) {
            self.values.remove(&f.key);
        }
        let outcome = app.session.connect_plugin(
            source,
            self.target.as_deref(),
            self.title.clone(),
            (!needs_prepare).then_some(Value::Object(args)),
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
