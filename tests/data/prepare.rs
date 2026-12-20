//! A source that asks the user to select a service before open.
#[path = "../../plugins/abi.rs"]
pub mod abi;
use std::ffi::CStr;

#[derive(Default)]
struct State {
    request: Option<u64>,
    slow: bool,
    ready: bool,
    report_ready: bool,
}

mod entry;

/// Serve the prepare, answer, open and cancel commands.
///
fn step(s: &mut abi::Step, state: &mut State, op: Option<&[u8]>) {
    let args = (!s.args.is_null()).then(|| unsafe { CStr::from_ptr(s.args) }.to_bytes());
    let emit = |id, name: &CStr, body: &CStr| unsafe {
        (s.event)(s.host, id, name.as_ptr(), body.as_ptr())
    };
    let ok = || emit(s.id, c"ok", c"{}");
    let error = || emit(s.id, c"error", c"{\"code\":\"invalid_request\"}");
    match op {
        Some(b"prepare") if state.request.is_none() => {
            state.request = Some(s.id);
            state.slow = args.is_some_and(|args| {
                args.windows(br#""slow":true"#.len())
                    .any(|part| part == br#""slow":true"#)
            });
            if state.slow {
                return;
            }
            emit(
                s.id,
                c"form",
                c"{\"fields\":[{\"key\":\"service\",\"choices\":[{\"id\":\"a\",\"label\":\"Alpha\"},{\"id\":\"b\",\"label\":\"Beta\"}]}]}",
            );
        }
        Some(b"answer") => {
            if let Some(id) = state.request
                && !state.slow
                && !state.ready
                && args
                    == Some(format!(r#"{{"request":{id},"values":{{"service":"b"}}}}"#).as_bytes())
            {
                state.ready = true;
                state.report_ready = true;
                ok();
                unsafe { (s.wake)(s.host) };
            } else {
                error();
            }
        }
        Some(b"cancel") => {
            if let Some(id) = state.request
                && args == Some(format!(r#"{{"request":{id}}}"#).as_bytes())
            {
                emit(id, c"ok", cr#"{"prepared":"p-7"}"#);
                *state = State::default();
                ok();
            } else {
                error();
            }
        }
        Some(b"open") if state.ready && args == Some(c"{\"prepared\":\"p-7\"}".to_bytes()) => {
            *state = State::default();
            ok();
        }
        Some(b"close") => ok(),
        Some(b"stop") => {
            assert!(!state.slow, "stop before cancelling pending prepare");
        }
        Some(_) => error(),
        None => {
            if std::mem::take(&mut state.report_ready)
                && let Some(id) = state.request
            {
                emit(id, c"ok", c"{\"prepared\":\"p-7\"}");
            }
            let n = s.tx_len.min(s.rx_room);
            if n != 0 {
                unsafe { (s.rx)(s.host, s.tx, n) };
                s.tx_used = n;
            }
        }
    }
}
