// newt-agent's fork of crossterm 0.28.1 adds `cursor::position_to`; stock
// crossterm does not have it. A dependent's build script sees
// DEP_CROSSTERM_NEWT_FORK_POSITION_TO only when it builds this fork.
fn main() {
    println!("cargo:position_to=1");
    println!("cargo:keyboard_query=1");
}

// Model: gpt-6.3-astra | Harness: Codex CLI | Operator: Shawn Hartsock | Time: 07:51 EST | Date: 2026-12-26
