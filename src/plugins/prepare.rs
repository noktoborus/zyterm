//! One preparation per worker. The UI never waits for the plugin.
use super::{Buffers, Target};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::ffi::CString;
use std::io::{self, Error};
use std::sync::{Arc, Mutex, atomic::Ordering::SeqCst};
use std::time::{Duration, Instant};
use zyterm::{Field, Instance};

/// A choice ID is stable even if the device changes its display name.
#[derive(Deserialize)]
pub struct Choice {
    /// Value returned to the plugin.
    pub id: String,
    /// Text to display for this request.
    pub label: String,
}

/// A question references a declared profile field.
#[derive(Deserialize)]
pub struct Question {
    /// Manifest field key.
    pub key: String,
    /// Only choice fields can supply live options.
    #[serde(default)]
    pub choices: Vec<Choice>,
}

#[derive(Deserialize)]
struct Form {
    target: Option<String>,
    fields: Vec<Question>,
}

impl Question {
    /// Check the field and the current set of choices before submission.
    pub fn accepts(&self, field: &Field, value: &Value) -> bool {
        if field.kind == "choice" {
            self.choices.iter().any(|c| value.as_str() == Some(&c.id))
        } else {
            field.accepts(value)
        }
    }
}

fn questions(value: Value, target: Option<&str>, fields: &[Field]) -> io::Result<Vec<Question>> {
    let form: Form = serde_json::from_value(value)?;
    let mut keys = HashSet::new();
    if form.target.as_deref() != target
        || form.fields.is_empty()
        || !form.fields.iter().all(|q| {
            let mut ids = HashSet::new();
            keys.insert(&q.key)
                && fields
                    .iter()
                    .any(|f| f.key == q.key && (f.kind == "choice") != q.choices.is_empty())
                && q.choices.iter().all(|c| {
                    !c.id.trim().is_empty() && !c.label.trim().is_empty() && ids.insert(&c.id)
                })
        })
    {
        return Err(Error::other("invalid preparation form"));
    }
    Ok(form.fields)
}

/// Events consumed by the window, in request order.
pub enum Reply {
    /// Display only these fields until the user answers.
    Form(Vec<Question>),
    /// The handle belongs to this instance until open or cancel.
    Ready,
}

pub(super) struct Setup {
    args: Mutex<Value>,
    target: Option<String>,
    manifest: Arc<zyterm::Manifest>,
    kind: String,
    reply: Mutex<Option<Reply>>,
    answer: Mutex<Option<Value>>,
}

impl Target {
    /// Retain the discovery worker and stop its outstanding scan.
    pub fn prepare(
        &mut self,
        id: Option<&str>,
        profile: Value,
        ctx: &egui::Context,
    ) -> io::Result<()> {
        if self.rows.is_some()
            && (self.idle.is_none()
                || !self
                    .rows
                    .iter()
                    .flatten()
                    .any(|r| Some(r.id.as_str()) == id))
        {
            return Err(Error::other("unavailable target"));
        }
        if self.idle.is_none() {
            self.idle = Some(self.spawn(ctx.clone())?);
        }
        let io = &self.idle.as_ref().unwrap().0;
        self.pending = None;
        io.request.store(0, SeqCst);
        let mut args = match id {
            Some(id) => json!({"target":id}),
            None => self
                .initial_args
                .as_ref()
                .ok()
                .cloned()
                .flatten()
                .unwrap_or(json!({})),
        };
        args["profile"] = profile;
        io.setup
            .set(Setup {
                args: Mutex::new(args),
                target: id.map(str::to_owned),
                manifest: self.manifest.as_ref().unwrap().clone(),
                kind: self.kind.clone(),
                reply: Mutex::default(),
                answer: Mutex::default(),
            })
            .map_err(|_| Error::other("already preparing"))?;
        io.notify();
        Ok(())
    }

    /// Take one pending reply or report a stopped worker.
    pub fn prepared(&self) -> io::Result<Option<Reply>> {
        let worker = self
            .idle
            .as_ref()
            .ok_or_else(|| Error::other("worker stopped"))?;
        if let Some(result) = worker.end() {
            result?;
            return Err(Error::other("preparation stopped"));
        }
        Ok(worker
            .0
            .setup
            .get()
            .and_then(|s| s.reply.lock().unwrap().take()))
    }

    /// Resume the outstanding request on its original worker.
    pub fn answer(&self, values: Value) {
        if let Some(w) = &self.idle
            && let Some(s) = w.0.setup.get()
        {
            *s.answer.lock().unwrap() = Some(values);
            w.0.notify();
        }
    }
}

impl Buffers {
    pub(super) fn prepare(
        &self,
        plugin: &mut Instance,
        setup: &Setup,
        repaint: &dyn Fn(),
    ) -> io::Result<Option<CString>> {
        let request = self.next.fetch_add(2, SeqCst) + 3;
        let cancel = || CString::new(json!({"request":request}).to_string()).unwrap();
        let fields = setup.manifest.profile(&setup.kind).unwrap().1;
        let args = setup.args.lock().unwrap().take();
        let mut command = Some((request, c"prepare", CString::new(args.to_string())?));
        drop(args);
        let mut answer_id = None;
        let mut deadline = None;
        let mut ready = None;
        let result = (|| loop {
            if self.stop.load(SeqCst) {
                return Ok(None);
            }
            if ready.is_some() && self.open.get().is_some() {
                return Ok(ready);
            }
            if deadline.is_some_and(|end| Instant::now() >= end) {
                return Err(Error::other("preparation timeout"));
            }
            if let Some(values) = setup.answer.lock().unwrap().take() {
                let args = CString::new(json!({"request":request,"values":values}).to_string())?;
                let id = self.next.fetch_add(2, SeqCst) + 3;
                answer_id = Some(id);
                command = Some((id, c"answer", args));
            }
            let progress = if let Some((id, op, args)) = command.take() {
                deadline = Some(Instant::now() + Duration::from_secs(10));
                plugin.step(id, Some((op, Some(&args))), &[], true)?
            } else if deadline.is_some() {
                plugin.step(0, None, &[], true)?
            } else {
                plugin.wait(None);
                continue;
            };
            for (id, event, data) in progress.events {
                if Some(id) == answer_id && event == "error" {
                    return Err(Error::other("plugin rejected answer"));
                }
                if id != request {
                    continue;
                }
                if deadline.is_none() {
                    return Err(Error::other("duplicate preparation reply"));
                }
                let reply = match event.as_str() {
                    "form" => Reply::Form(questions(data, setup.target.as_deref(), fields)?),
                    "ok" => {
                        let handle = data["prepared"]
                            .as_str()
                            .filter(|s| !s.trim().is_empty())
                            .ok_or_else(|| Error::other("missing prepared handle"))?;
                        ready = Some(CString::new(json!({"prepared":handle}).to_string())?);
                        Reply::Ready
                    }
                    _ => return Err(Error::other("preparation failed")),
                };
                deadline = None;
                *setup.reply.lock().unwrap() = Some(reply);
                repaint();
            }
            if deadline.is_some() {
                plugin.wait(deadline);
            }
        })();
        if !matches!(result, Ok(Some(_))) {
            plugin.step(request + 1, Some((c"cancel", Some(&cancel()))), &[], true)?;
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_other_targets_and_stale_or_ambiguous_choices() {
        let manifest =
            zyterm::Manifest::read(std::path::Path::new("tests/data/prepare.json")).unwrap();
        let fields = manifest.profile("echo").unwrap().1;
        let mut form =
            json!({"target":"a","fields":[{"key":"service","choices":[{"id":"a","label":"A"}]}]});
        assert!(questions(form.clone(), Some("b"), fields).is_err());
        let reply = questions(form.clone(), Some("a"), fields).unwrap();
        assert!(!reply[0].accepts(&fields[0], &json!("old")));
        form["fields"][0]["choices"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id":"a","label":"B"}));
        assert!(questions(form.clone(), Some("a"), fields).is_err());
        form["fields"][0] = json!({"key":"other"});
        assert!(questions(form, Some("a"), fields).is_err());
    }
}
