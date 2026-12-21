//! Rust port of the PalCalc breeding solver, loaded by PalCalc Avalonia Edition.
//!
//! The original solver (C#, `PalCalc.Solver`) is by Tyler Camp, MIT License.
//! Game data is loaded once and kept under a handle, and `pcs_solve` runs a search with
//! live progress and Pause/Cancel. The whole breeding search is ported (on every core,
//! with required attacks, Special Cakes, Gender Reversers, and surgery).
//! `rust/bridge/PROTOCOL.md` describes the JSON formats. Rust callers skip the JSON and
//! the handles: [`native`] builds the same game data and requests from `palcalc-data`.
//!
//! # How C# talks to this library
//! - Every function is `extern "C"` and named `pcs_*` (PalCalc solver).
//! - Text goes in as a NUL-terminated UTF-8 string that C# owns.
//! - Text comes back as a NUL-terminated UTF-8 string this library owns.
//!   C# must hand it back to [`pcs_free_string`] once it has copied it.
//! - Calls that can fail return a JSON envelope, `{"ok":true,"value":...}` or
//!   `{"ok":false,"error":"..."}`, so a bad request never crashes the app.
//!   A Rust panic is caught at the boundary and reported the same way.

pub mod attacks;
pub mod candidates;
pub mod effort;
pub mod game_data;
pub mod math_check;
pub mod mechanics;
pub mod native;
pub mod probabilities;
pub mod protocol;
pub mod prune;
pub mod search;
pub mod solve;
pub mod ticks;

use std::ffi::{CStr, CString, c_char, c_void};
use std::panic::{self, AssertUnwindSafe};

use serde::Serialize;
use serde_json::{Value, json};

use crate::game_data::GameData;
use crate::protocol::SolveRequest;
use crate::solve::{Control, Host, Status};

/// This library's version, from `Cargo.toml`, NUL-terminated for C.
static VERSION: &str = concat!(env!("CARGO_PKG_VERSION"), "\0");

/// The reply every fallible call sends back as JSON.
#[derive(Debug, Serialize)]
#[serde(untagged)]
pub enum Reply {
    Ok { ok: bool, value: Value },
    Err { ok: bool, error: String },
}

impl Reply {
    pub fn ok(value: Value) -> Self {
        Reply::Ok { ok: true, value }
    }

    pub fn err(error: impl Into<String>) -> Self {
        Reply::Err {
            ok: false,
            error: error.into(),
        }
    }

    fn to_json(&self) -> String {
        // Serializing a Value or a String can't fail; fall back to a fixed error anyway.
        serde_json::to_string(self)
            .unwrap_or_else(|_| r#"{"ok":false,"error":"Could not encode the reply."}"#.to_owned())
    }
}

/// Parses `input` as JSON and returns it unchanged. Proves data survives the trip
/// from C# to Rust and back. Plain Rust, so tests can call it without pointers.
pub fn echo_json(input: &str) -> Reply {
    match serde_json::from_str::<Value>(input) {
        Ok(value) => Reply::ok(value),
        Err(e) => Reply::err(format!("The request isn't valid JSON: {e}")),
    }
}

/// Returns this library's version, for example `0.1.0`.
/// The string is static: do not pass it to [`pcs_free_string`].
#[unsafe(no_mangle)]
pub extern "C" fn pcs_version() -> *const c_char {
    VERSION.as_ptr().cast()
}

/// Reads `input` as JSON and sends it back in a reply envelope.
/// Returns a string the caller must free with [`pcs_free_string`].
///
/// # Safety
/// `input` must be null or point to a NUL-terminated string that stays valid
/// for the length of this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pcs_echo_json(input: *const c_char) -> *mut c_char {
    // SAFETY: the caller promises `input` is null or a valid NUL-terminated string.
    let reply = unsafe { with_utf8(input, echo_json) };
    into_c_string(reply.to_json())
}

/// Reads game data (see PROTOCOL.md) and keeps it for later searches.
/// Replies `{"ok":true,"value":{"handle":N}}`. Free the reply with [`pcs_free_string`];
/// release the data with [`pcs_unload_game_data`] when no longer needed.
///
/// # Safety
/// `input` must be null or point to a NUL-terminated string that stays valid
/// for the length of this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pcs_load_game_data(input: *const c_char) -> *mut c_char {
    // SAFETY: the caller promises `input` is null or a valid NUL-terminated string.
    let reply = unsafe {
        with_utf8(input, |json| match GameData::from_json(json) {
            Ok(data) => Reply::ok(json!({ "handle": game_data::store(data) })),
            Err(e) => Reply::err(e),
        })
    };
    into_c_string(reply.to_json())
}

/// Forgets game data loaded by [`pcs_load_game_data`]. Returns 1 if it was loaded, else 0.
/// A search already running keeps its own copy until it ends.
#[unsafe(no_mangle)]
pub extern "C" fn pcs_unload_game_data(handle: u64) -> i32 {
    // Can't panic in practice, but nothing may unwind into C#.
    panic::catch_unwind(|| i32::from(game_data::remove(handle))).unwrap_or(0)
}

/// Receives progress. Only ever called on the thread that called [`pcs_solve`], never
/// from worker threads. `status` is valid only during the call.
pub type StatusCallback = unsafe extern "C" fn(user: *mut c_void, status: *const Status);

/// Asked between batches of work, on the thread that called [`pcs_solve`]:
/// 0 = keep going, 1 = pause, 2 = cancel.
pub type ControlCallback = unsafe extern "C" fn(user: *mut c_void) -> i32;

/// Runs one search (request format in PROTOCOL.md) and blocks until it ends.
/// Replies `{"ok":true,"value":{"results":[...],"isCanceled":false}}` or an error.
/// Free the reply with [`pcs_free_string`].
///
/// # Safety
/// - `request` must be null or a NUL-terminated string valid for the whole call.
/// - `on_status` and `check_control` must be safe to call with `user` until this
///   function returns, and must not unwind.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pcs_solve(
    request: *const c_char,
    on_status: StatusCallback,
    check_control: ControlCallback,
    user: *mut c_void,
) -> *mut c_char {
    let host = CallbackHost {
        on_status,
        check_control,
        user,
    };
    // SAFETY: the caller promises `request` is null or a valid NUL-terminated string.
    let reply = unsafe {
        with_utf8(request, |json| {
            let request: SolveRequest = match serde_json::from_str(json) {
                Ok(request) => request,
                Err(e) => return Reply::err(format!("The search request isn't valid: {e}")),
            };
            match solve::solve(&request, &host) {
                Ok(response) => serde_json::to_value(response)
                    .map(Reply::ok)
                    .unwrap_or_else(|e| Reply::err(format!("Could not encode the results: {e}"))),
                Err(e) => Reply::err(e),
            }
        })
    };
    into_c_string(reply.to_json())
}

/// The C# side of a search, reached through the two callbacks.
struct CallbackHost {
    on_status: StatusCallback,
    check_control: ControlCallback,
    user: *mut c_void,
}

impl Host for CallbackHost {
    fn status(&self, status: &Status) {
        // SAFETY: `pcs_solve`'s caller promises the callback is callable with `user`.
        unsafe { (self.on_status)(self.user, status) }
    }

    fn control(&self) -> Control {
        // SAFETY: as above.
        match unsafe { (self.check_control)(self.user) } {
            0 => Control::Run,
            1 => Control::Pause,
            // Anything else (including a confused caller) stops the search.
            _ => Control::Cancel,
        }
    }
}

/// Test-only: evaluates formulas one at a time so C# tests can compare each against the
/// C# solver (see `math_check.rs`). Replies `{"ok":true,"value":[...]}`; free the reply
/// with [`pcs_free_string`].
///
/// # Safety
/// `input` must be null or point to a NUL-terminated string that stays valid
/// for the length of this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pcs_check_math(input: *const c_char) -> *mut c_char {
    // SAFETY: the caller promises `input` is null or a valid NUL-terminated string.
    let reply = unsafe {
        with_utf8(input, |json| {
            match serde_json::from_str::<math_check::CheckRequest>(json) {
                Ok(request) => match math_check::run(&request) {
                    Ok(results) => Reply::ok(json!(results)),
                    Err(e) => Reply::err(e),
                },
                Err(e) => Reply::err(format!("The math check request isn't valid: {e}")),
            }
        })
    };
    into_c_string(reply.to_json())
}

/// Test-only: builds the Pals a search would start from (C# `InitialPalBuilder`) and
/// returns them with the values Rust worked out (`protocol::CandidateDebug`), so tests can
/// compare against C#. Replies `{"ok":true,"value":{"candidates":[...]}}`; free the reply
/// with [`pcs_free_string`].
///
/// # Safety
/// `input` must be null or point to a NUL-terminated string that stays valid
/// for the length of this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pcs_start_candidates(input: *const c_char) -> *mut c_char {
    // SAFETY: the caller promises `input` is null or a valid NUL-terminated string.
    let reply = unsafe {
        with_utf8(input, |json| {
            let request: SolveRequest = match serde_json::from_str(json) {
                Ok(request) => request,
                Err(e) => return Reply::err(format!("The search request isn't valid: {e}")),
            };
            let Some(data) = game_data::get(request.game_data) else {
                return Reply::err("The game data for this search isn't loaded.");
            };
            let built =
                solve::validate(&request, &data).and_then(|()| candidates::build(&request, &data));
            match built {
                Ok(list) => {
                    let list: Vec<protocol::CandidateDebug> = list.iter().map(Into::into).collect();
                    Reply::ok(json!({ "candidates": list }))
                }
                Err(e) => Reply::err(e),
            }
        })
    };
    into_c_string(reply.to_json())
}

/// Frees a string this library returned. Null is ignored.
///
/// # Safety
/// `text` must be null or a pointer returned by a `pcs_*` function that says it
/// must be freed, and must not be freed twice.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pcs_free_string(text: *mut c_char) {
    if !text.is_null() {
        // SAFETY: `text` came from `CString::into_raw` in `into_c_string`.
        drop(unsafe { CString::from_raw(text) });
    }
}

/// Turns a C string into `&str` and runs `work` on it, catching panics and bad input.
///
/// # Safety
/// Same as the `pcs_*` function that calls it: `input` is null or a valid
/// NUL-terminated string for the length of the call.
unsafe fn with_utf8(input: *const c_char, work: impl FnOnce(&str) -> Reply) -> Reply {
    if input.is_null() {
        return Reply::err("The request was empty.");
    }

    // SAFETY: checked for null above; the caller promises the rest.
    let bytes = unsafe { CStr::from_ptr(input) };
    let Ok(text) = bytes.to_str() else {
        return Reply::err("The request isn't valid UTF-8 text.");
    };

    // A panic must not cross into C#: that would take the whole app down.
    panic::catch_unwind(AssertUnwindSafe(|| work(text)))
        .unwrap_or_else(|_| Reply::err("The Rust solver hit an internal error."))
}

/// Hands a Rust string to C#. JSON never holds a raw NUL (serde escapes it),
/// but strip any just in case rather than fail.
fn into_c_string(text: String) -> *mut c_char {
    let text = if text.contains('\0') {
        text.replace('\0', "")
    } else {
        text
    };
    CString::new(text)
        .expect("NUL bytes were removed above")
        .into_raw()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call_echo(input: &str) -> Value {
        let input = CString::new(input).unwrap();
        // SAFETY: `input` is a valid C string; the reply is freed below.
        unsafe {
            let reply = pcs_echo_json(input.as_ptr());
            let text = CStr::from_ptr(reply).to_str().unwrap().to_owned();
            pcs_free_string(reply);
            serde_json::from_str(&text).unwrap()
        }
    }

    #[test]
    fn version_matches_cargo_toml() {
        // SAFETY: pcs_version returns a static NUL-terminated string.
        let version = unsafe { CStr::from_ptr(pcs_version()) };
        assert_eq!(version.to_str().unwrap(), env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn echo_returns_the_same_json() {
        let reply = call_echo(r#"{"pal":"Anubis","passives":["Swift","Legend"],"steps":6}"#);
        assert_eq!(reply["ok"], true);
        assert_eq!(reply["value"]["pal"], "Anubis");
        assert_eq!(reply["value"]["passives"][1], "Legend");
        assert_eq!(reply["value"]["steps"], 6);
    }

    #[test]
    fn echo_keeps_non_english_text() {
        let reply = call_echo(r#"{"name":"アヌビス ✓"}"#);
        assert_eq!(reply["value"]["name"], "アヌビス ✓");
    }

    #[test]
    fn bad_json_is_an_error_not_a_crash() {
        let reply = call_echo("{not json");
        assert_eq!(reply["ok"], false);
        assert!(reply["error"].as_str().unwrap().contains("valid JSON"));
    }

    #[test]
    fn null_request_is_an_error() {
        // SAFETY: null is allowed; the reply is freed below.
        unsafe {
            let reply = pcs_echo_json(std::ptr::null());
            let text = CStr::from_ptr(reply).to_str().unwrap().to_owned();
            pcs_free_string(reply);
            assert!(text.contains("empty"));
        }
    }

    #[test]
    fn panics_become_errors() {
        // SAFETY: valid C string.
        let reply = unsafe { with_utf8(c"{}".as_ptr(), |_| panic!("boom")) };
        assert!(matches!(reply, Reply::Err { .. }));
    }

    #[test]
    fn freeing_null_is_allowed() {
        // SAFETY: null is explicitly ignored.
        unsafe { pcs_free_string(std::ptr::null_mut()) };
    }
}
