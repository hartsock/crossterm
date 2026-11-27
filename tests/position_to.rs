//! Public API contract for directing a cursor query to an explicit writer.
//! Runtime terminal behavior is exercised by the consumer's PTY suite.

#[cfg(all(unix, feature = "events"))]
#[test]
fn cursor_query_accepts_a_caller_supplied_writer() {
    let _query: fn(&mut dyn std::io::Write) -> std::io::Result<(u16, u16)> =
        crossterm::cursor::position_to;
}
