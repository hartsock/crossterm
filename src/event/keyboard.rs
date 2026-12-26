//! A nonblocking keyboard capability query on the ordinary event queue.

use super::filter::{EventFilter, Filter, KeyboardEnhancementFlagsFilter};
use super::{lock_internal_event_reader, timeout::PollTimeout, Event, InternalEvent};
use std::{io, time::Duration};

/// A user event during negotiation, or the terminal's final answer.
#[derive(Debug, Eq, PartialEq)]
pub enum KeyboardReply {
    /// Deliver this event exactly as if it had come from the ordinary reader.
    Input(Event),
    /// Primary device attributes arrived. True if keyboard flags preceded them.
    Complete(bool),
}

/// A scoped, sentinel-terminated query for keyboard enhancement support.
///
/// The caller owns raw mode and chooses the output writer. No terminal flags
/// are changed here. Poll on the same thread as the ordinary event reader.
/// Drop the query on completion, cancellation or expiry of the caller's
/// deadline. Incomplete reply prefixes return to the ordinary input queue.
#[derive(Debug)]
pub struct KeyboardQuery {
    flags: bool,
}

struct InputOrReply;

impl Filter for InputOrReply {
    fn eval(&self, event: &InternalEvent) -> bool {
        EventFilter.eval(event) || KeyboardEnhancementFlagsFilter.eval(event)
    }
}

impl KeyboardQuery {
    /// Send the keyboard query followed by a primary device attributes query.
    /// Returns immediately without waiting for input. Only one query may own
    /// the parser at a time.
    pub fn start(output: &mut dyn io::Write) -> io::Result<Self> {
        lock_internal_event_reader().keyboard_query(true)?;
        let guard = Self { flags: false };
        output.write_all(b"\x1b[?u\x1b[c")?;
        output.flush()?;
        Ok(guard)
    }

    /// Poll for one input event or the final reply. A timeout leaves the
    /// query open for a later poll. Silence never implies terminal support.
    pub fn poll(&mut self, timeout: Duration) -> io::Result<Option<KeyboardReply>> {
        let budget = PollTimeout::new(Some(timeout));
        let mut reader = lock_internal_event_reader();
        while reader.poll(budget.leftover(), &InputOrReply)? {
            match reader.read(&InputOrReply)? {
                InternalEvent::Event(event) => return Ok(Some(KeyboardReply::Input(event))),
                InternalEvent::PrimaryDeviceAttributes => {
                    return Ok(Some(KeyboardReply::Complete(self.flags)));
                }
                InternalEvent::KeyboardEnhancementFlags(_) => self.flags = true,
                InternalEvent::CursorPosition(..) => unreachable!("not selected by InputOrReply"),
            }
            if budget.elapsed() {
                break;
            }
        }
        Ok(None)
    }
}

impl Drop for KeyboardQuery {
    fn drop(&mut self) {
        let _ = lock_internal_event_reader().keyboard_query(false);
    }
}

// Model: gpt-6.3-astra | Harness: Codex CLI | Operator: Shawn Hartsock | Time: 07:51 EST | Date: 2026-12-26
