//! `zyt.wait`: one wait for the line, the sockets and a timer at once.
//!
//! ```lua
//! local ready = zyt.wait{ line = true, sockets = { listener, client },
//!                         writable = { client }, timeout = 1000 }
//! -- ready.line, ready[listener], ready[client], ready.writable[client]
//! ```
//!
//! Poll each socket once per wake. A closed socket is ready for Lua
//! to observe the close.

use super::{Context, external};
use crate::error::ScriptError;
use crate::sockets::Held;
use mlua::{AnyUserData, Lua, Table, Value};
use std::future::poll_fn;
use std::sync::Arc;
use std::task::Poll;
use std::time::Duration;

/// Builds the function `zyt.wait`.
pub(crate) fn function(lua: &Lua, context: &Arc<Context>) -> mlua::Result<mlua::Function> {
    lua.create_function({
        let context = context.clone();
        move |lua, how: Table| wait(lua, &context, &how)
    })
}

/// One socket asked about, and what it is asked for.
struct Asked {
    value: AnyUserData,
    held: Option<Held>,
    readable: bool,
    writable: bool,
}

fn wait(lua: &Lua, context: &Arc<Context>, how: &Table) -> mlua::Result<Table> {
    context.check()?;
    let line = how.get::<Option<bool>>("line")?.unwrap_or(false);
    let timeout = how
        .get::<Option<u64>>("timeout")?
        .map(Duration::from_millis);
    let mut asked: Vec<Asked> = Vec::new();
    take_sockets(how, "sockets", &mut asked, |asked| asked.readable = true)?;
    take_sockets(how, "writable", &mut asked, |asked| asked.writable = true)?;

    let mut readable = vec![false; asked.len()];
    let mut writable = vec![false; asked.len()];
    let sockets = poll_fn(|cx| {
        let mut found = false;
        for (index, socket) in asked.iter().enumerate() {
            match &socket.held {
                Some(Held::Listener(port)) if socket.readable => {
                    let mut next = port.next.lock().unwrap_or_else(|e| e.into_inner());
                    if next.is_none()
                        && let Poll::Ready(client) = port.listener.poll_accept(cx)
                    {
                        *next = Some(client?);
                    }
                    readable[index] = next.is_some();
                }
                Some(Held::Listener(_)) => (),
                Some(Held::Stream(s)) => {
                    readable[index] = socket.readable && s.poll_read_ready(cx)?.is_ready();
                    writable[index] = socket.writable && s.poll_write_ready(cx)?.is_ready();
                }
                None => {
                    readable[index] = socket.readable;
                    writable[index] = socket.writable;
                }
            }
            found |= readable[index] || writable[index];
        }
        if found {
            Poll::Ready(Ok::<_, std::io::Error>(()))
        } else {
            Poll::Pending
        }
    });
    let outcome = context
        .wait(timeout, async {
            tokio::select! {
                biased;
                result = sockets => result,
                _ = context.line.readable(), if line => Ok(()),
            }
        })?
        .transpose()
        .map_err(|source| external(ScriptError::Wait { source }))?;
    let timed_out = outcome.is_none();
    let line_ready = line && (context.line.waiting() > 0 || !context.line.is_open());
    let ready = lua.create_table()?;
    ready.set("line", line_ready)?;
    ready.set("timeout", timed_out)?;
    let ready_to_write = lua.create_table()?;
    for (index, socket) in asked.iter().enumerate() {
        if readable[index] {
            ready.set(Value::UserData(socket.value.clone()), true)?;
        }
        if writable[index] {
            ready_to_write.set(Value::UserData(socket.value.clone()), true)?;
        }
    }
    ready.set("writable", ready_to_write)?;
    Ok(ready)
}

/// Adds the sockets of `how[field]` to what is asked, once each.
fn take_sockets(
    how: &Table,
    field: &str,
    asked: &mut Vec<Asked>,
    mark: impl Fn(&mut Asked),
) -> mlua::Result<()> {
    let Some(list) = how.get::<Option<Table>>(field)? else {
        return Ok(());
    };
    for value in list.sequence_values::<AnyUserData>() {
        let value = value?;
        let Some(held) = super::net::held_of(&value) else {
            return Err(mlua::Error::external(format!(
                "zyt.wait: {field} holds something that is no socket"
            )));
        };
        match asked.iter_mut().find(|known| known.value == value) {
            Some(known) => mark(known),
            None => {
                let mut fresh = Asked {
                    value,
                    held,
                    readable: false,
                    writable: false,
                };
                mark(&mut fresh);
                asked.push(fresh);
            }
        }
    }
    Ok(())
}
