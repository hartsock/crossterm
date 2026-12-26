//! Public API of the Unix keyboard query. Input through a real terminal is
//! exercised by the consumer's normal and panic-path PTY tests.

#[cfg(all(unix, feature = "events"))]
#[test]
fn a_query_targets_a_writer_and_polls_without_an_implicit_wait() {
    use crossterm::event::{KeyboardQuery, KeyboardReply};
    use std::{io, time::Duration};
    let _begin: fn(&mut dyn io::Write) -> io::Result<KeyboardQuery> = KeyboardQuery::start;
    let _poll: fn(&mut KeyboardQuery, Duration) -> io::Result<Option<KeyboardReply>> =
        KeyboardQuery::poll;
}

// Model: gpt-6.3-astra | Harness: Codex CLI | Operator: Shawn Hartsock | Time: 07:51 EST | Date: 2026-12-26
