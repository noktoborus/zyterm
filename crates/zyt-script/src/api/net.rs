//! `zyt.net`: ports a script listens on, and the connections they take.
//!
//! A script may open a port of this machine and carry the line to whoever
//! connects — a telnet client, another program. Every socket goes into
//! [`SocketRegistry`], and the end of the run closes what is left there, so a
//! script that failed or was stopped leaves no port taken and no client
//! talking to nothing.
//!
//! The shared worker watches the sockets. Lua waits on its own thread.
//!
//! [`SocketRegistry`]: crate::sockets::SocketRegistry

use super::{Context, external};
use crate::error::ScriptError;
use crate::sockets::{Held, Listening, SocketId, SocketRegistry};
use mlua::{Lua, Table, UserData, UserDataMethods};
use std::io::ErrorKind;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};

/// How much of a connection is read at once.
const CHUNK: usize = 16 * 1024;

/// Builds the table.
pub(crate) fn table(lua: &Lua, context: &Arc<Context>) -> mlua::Result<Table> {
    let net = lua.create_table()?;

    net.set(
        "listen",
        lua.create_function({
            let context = context.clone();
            move |_, how: Table| {
                context.check()?;
                let host: Option<String> = how.get("host")?;
                let host = host
                    .filter(|host| !host.trim().is_empty())
                    .unwrap_or_else(|| String::from("127.0.0.1"));
                let port: u16 = how.get("port")?;
                let address = joined(host.trim(), port);

                let listener = crate::runtime()
                    .map_err(external)?
                    .block_on(TcpListener::bind(&address))
                    .map_err(|source| failed(format!("cannot listen on {address}"), source))?;
                let bound = listener
                    .local_addr()
                    .map(|address| address.to_string())
                    .unwrap_or(address);

                let id = registry(&context)?.adopt(Held::Listener(Arc::new(Listening {
                    listener,
                    next: Mutex::default(),
                })));
                log::debug!("{} listens on {bound}", context.name);
                Ok(Listener {
                    socket: Socket::new(id, &context),
                    address: bound,
                })
            }
        })?,
    )?;

    Ok(net)
}

/// What a socket handle of the script carries: its number in the list, and
/// the list itself.
struct Socket {
    id: SocketId,
    context: Arc<Context>,
}

impl Socket {
    fn new(id: SocketId, context: &Arc<Context>) -> Self {
        Self {
            id,
            context: context.clone(),
        }
    }

    /// The socket, while it is open.
    fn held(&self) -> Option<Held> {
        self.context
            .sockets
            .lock()
            .ok()
            .and_then(|list| list.get(self.id))
    }

    fn close(&self) {
        if let Ok(mut list) = self.context.sockets.lock() {
            list.close(self.id);
        }
    }
}

impl Drop for Socket {
    /// A handle the script let go of closes its socket: nothing can reach it
    /// any more.
    fn drop(&mut self) {
        self.close();
    }
}

/// A port a script listens on.
struct Listener {
    socket: Socket,
    address: String,
}

impl Listener {
    fn listener(&self) -> mlua::Result<Arc<Listening>> {
        match self.socket.held() {
            Some(Held::Listener(listener)) => Ok(listener),
            _ => Err(failed(
                format!("{} is closed", self.address),
                ErrorKind::NotConnected.into(),
            )),
        }
    }

    /// Waits for somebody to connect, and answers with nothing when nobody
    /// did in time.
    fn accept(&self, timeout: Duration) -> mlua::Result<Option<Connection>> {
        let context = &self.socket.context;
        context.check()?;
        let listener = self.listener()?;
        let pending = listener
            .next
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        let (stream, peer) = match pending {
            Some(client) => client,
            None => {
                let Some(client) = context.wait(Some(timeout), listener.listener.accept())? else {
                    return Ok(None);
                };
                client.map_err(|source| {
                    failed(format!("cannot accept on {}", self.address), source)
                })?
            }
        };
        stream
            .set_nodelay(true)
            .map_err(|source| failed(format!("cannot take {peer}"), source))?;
        let id = registry(context)?.adopt(Held::Stream(Arc::new(stream)));
        log::debug!("{} took {peer} on {}", context.name, self.address);
        Ok(Some(Connection {
            socket: Socket::new(id, context),
            peer: peer.to_string(),
        }))
    }
}

impl UserData for Listener {
    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_method("accept", |_, this, timeout: Option<u64>| {
            this.accept(Duration::from_millis(timeout.unwrap_or(0)))
        });
        methods.add_method("address", |_, this, ()| Ok(this.address.clone()));
        methods.add_method("is_open", |_, this, ()| Ok(this.socket.held().is_some()));
        methods.add_method("close", |_, this, ()| {
            this.socket.close();
            Ok(())
        });
    }
}

/// One connection a port took.
struct Connection {
    socket: Socket,
    peer: String,
}

/// What a read of a connection came to.
enum Came {
    Bytes(Vec<u8>),
    Nothing,
    Closed,
}

impl Connection {
    fn stream(&self) -> Option<Arc<TcpStream>> {
        match self.socket.held() {
            Some(Held::Stream(stream)) => Some(stream),
            _ => None,
        }
    }

    fn read(&self, timeout: Duration) -> mlua::Result<Came> {
        let Some(stream) = self.stream() else {
            return Ok(Came::Closed);
        };
        let mut buffer = vec![0; CHUNK];
        let read = async {
            loop {
                stream.readable().await?;
                match stream.try_read(&mut buffer) {
                    Err(e) if e.kind() == ErrorKind::WouldBlock => continue,
                    result => return result,
                }
            }
        };
        match self.socket.context.wait(Some(timeout), read)? {
            None => return Ok(Came::Nothing),
            Some(Ok(0)) => (),
            Some(Ok(count)) => {
                buffer.truncate(count);
                return Ok(Came::Bytes(buffer));
            }
            Some(Err(error)) => log::debug!("lost {}: {error}", self.peer),
        }
        self.socket.close();
        Ok(Came::Closed)
    }

    fn write(&self, data: &[u8]) -> mlua::Result<bool> {
        let context = &self.socket.context;
        context.check_writing()?;
        let Some(stream) = self.stream() else {
            return Ok(false);
        };
        let write = async {
            let mut left = data;
            while !left.is_empty() {
                stream.writable().await?;
                match stream.try_write(left) {
                    Err(e) if e.kind() == ErrorKind::WouldBlock => continue,
                    Ok(0) => return Err(std::io::Error::from(ErrorKind::WriteZero)),
                    Ok(n) => left = &left[n..],
                    Err(error) => return Err(error),
                }
            }
            Ok(())
        };
        let result = crate::runtime().map_err(external)?.block_on(async {
            tokio::select! {
                _ = context.cancel.interrupted(context.tidying.load(std::sync::atomic::Ordering::Acquire)) => Err(external(ScriptError::Cancelled)),
                result = write => Ok(result),
            }
        })?;
        if let Err(error) = result {
            log::debug!("lost {}: {error}", self.peer);
            self.socket.close();
            return Ok(false);
        }
        Ok(true)
    }
}

impl UserData for Connection {
    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_method("read", |lua, this, timeout: Option<u64>| {
            let came = this.read(Duration::from_millis(timeout.unwrap_or(0)))?;
            let answer = match came {
                Came::Bytes(bytes) => (
                    mlua::Value::String(lua.create_string(&bytes)?),
                    mlua::Value::Nil,
                ),
                Came::Nothing => (mlua::Value::Nil, mlua::Value::Nil),
                Came::Closed => (
                    mlua::Value::Nil,
                    mlua::Value::String(lua.create_string("closed")?),
                ),
            };
            Ok(answer)
        });
        methods.add_method("write", |lua, this, data: mlua::LuaString| {
            if this.write(&data.as_bytes())? {
                Ok((mlua::Value::Boolean(true), mlua::Value::Nil))
            } else {
                Ok((
                    mlua::Value::Nil,
                    mlua::Value::String(lua.create_string("closed")?),
                ))
            }
        });
        methods.add_method("peer", |_, this, ()| Ok(this.peer.clone()));
        methods.add_method("is_open", |_, this, ()| Ok(this.stream().is_some()));
        methods.add_method("close", |_, this, ()| {
            this.socket.close();
            Ok(())
        });
    }
}

/// The socket a handle of the script stands for, for a wait: nothing when the
/// value is no socket of `zyt.net`, and an inner nothing when it is closed.
pub(crate) fn held_of(value: &mlua::AnyUserData) -> Option<Option<Held>> {
    if let Ok(listener) = value.borrow::<Listener>() {
        return Some(listener.socket.held());
    }
    if let Ok(connection) = value.borrow::<Connection>() {
        return Some(connection.socket.held());
    }
    None
}

/// The list of sockets, or the error of a run whose list is gone.
fn registry(context: &Context) -> mlua::Result<std::sync::MutexGuard<'_, SocketRegistry>> {
    context.sockets.lock().map_err(|_| {
        failed(
            String::from("the sockets of the script"),
            ErrorKind::Other.into(),
        )
    })
}

/// A host and a port as one address, an IPv6 host in brackets.
fn joined(host: &str, port: u16) -> String {
    if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    }
}

fn failed(what: String, source: std::io::Error) -> mlua::Error {
    external(ScriptError::Net { what, source })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_of_six_is_put_in_brackets() {
        assert_eq!(joined("127.0.0.1", 2323), "127.0.0.1:2323");
        assert_eq!(joined("::1", 2323), "[::1]:2323");
        assert_eq!(joined("[::1]", 2323), "[::1]:2323");
        assert_eq!(joined("localhost", 23), "localhost:23");
    }
}
