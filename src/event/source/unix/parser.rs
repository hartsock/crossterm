//! Both Unix event sources share one decoder. Only a live keyboard query
//! needs to distinguish a partial private reply from ordinary type-ahead.

use crate::event::filter::{Filter, KeyboardEnhancementFlagsFilter};
use crate::event::{sys::unix::parse::parse_event, InternalEvent};
use std::{collections::VecDeque, io};

#[derive(Debug)]
pub(super) struct Parser {
    buffer: Vec<u8>,
    internal_events: VecDeque<InternalEvent>,
    pub(super) probing: bool,
}

impl Default for Parser {
    fn default() -> Self {
        Self {
            buffer: Vec::with_capacity(256),
            internal_events: VecDeque::with_capacity(128),
            probing: false,
        }
    }
}

impl Parser {
    pub(super) fn keyboard_query(&mut self, active: bool) -> io::Result<()> {
        if active && self.probing {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "keyboard query in progress",
            ));
        }
        self.probing = active;
        self.internal_events
            .retain(|e| !KeyboardEnhancementFlagsFilter.eval(e));
        if !active && (b"\x1b[?".starts_with(&self.buffer) || self.buffer.starts_with(b"\x1b[?")) {
            self.replay();
        }
        Ok(())
    }

    // A potential response contains only ESC followed by printable ASCII.
    // Reparse each character independently so the escape cannot absorb
    // the next typed key. The event that exposed the mismatch is still
    // passed through the ordinary parser, including multibyte characters.
    fn replay(&mut self) {
        for b in self.buffer.drain(..) {
            if let Ok(Some(event)) = parse_event(&[b], false) {
                self.internal_events.push_back(event);
            }
        }
    }

    fn accepts(&self, next: u8) -> bool {
        if self.buffer == b"\x1b" || self.buffer == b"\x1b[" {
            return next != b'\x1b';
        }
        if !self.buffer.starts_with(b"\x1b[?") {
            return true;
        }
        let body = &self.buffer[3..];
        match next {
            b'0'..=b'9' | b';' => body.len() < 128,
            b'c' => body.split(|&b| b == b';').all(|field| !field.is_empty()),
            b'u' => !body.is_empty() && body.iter().all(u8::is_ascii_digit),
            _ => false,
        }
    }

    pub(super) fn advance(&mut self, buffer: &[u8], more: bool) {
        for (idx, byte) in buffer.iter().enumerate() {
            if self.probing && !self.accepts(*byte) {
                self.replay();
            }
            self.buffer.push(*byte);
            let more = idx + 1 < buffer.len() || more || (self.probing && self.buffer == b"\x1b");
            match parse_event(&self.buffer, more) {
                Ok(Some(event)) => {
                    self.internal_events.push_back(event);
                    self.buffer.clear();
                }
                Ok(None) => {}
                Err(_) if self.probing && self.buffer.starts_with(b"\x1b[?") => self.replay(),
                Err(_) => self.buffer.clear(),
            }
        }
    }
}

impl Iterator for Parser {
    type Item = InternalEvent;

    fn next(&mut self) -> Option<Self::Item> {
        self.internal_events.pop_front()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::{Event, KeyCode, KeyEvent, KeyModifiers};

    #[test]
    fn a_fragmented_answer_preserves_both_adjacent_keys() {
        let mut p = Parser::default();
        p.keyboard_query(true).unwrap();
        for byte in b"a\x1b[?0u\x1b[?1;2cb" {
            p.advance(&[*byte], false);
        }
        assert!(matches!(
            p.next(),
            Some(InternalEvent::Event(Event::Key(_)))
        ));
        assert!(matches!(
            p.next(),
            Some(InternalEvent::KeyboardEnhancementFlags(_))
        ));
        assert_eq!(p.next(), Some(InternalEvent::PrimaryDeviceAttributes));
        assert_eq!(
            p.next(),
            Some(InternalEvent::Event(Event::Key(KeyCode::Char('b').into())))
        );
        assert_eq!(p.next(), None);
    }

    #[test]
    fn unrecognized_or_partial_replies_survive_cancellation_in_order() {
        let mut p = Parser::default();
        p.keyboard_query(true).unwrap();
        p.advance(b"\x1b[?9x\x1b[?1;", false);
        p.keyboard_query(false).unwrap();
        p.advance(b"a", false);
        for b in b"\x1b[?9x\x1b[?1;a" {
            assert_eq!(p.next(), parse_event(&[*b], false).unwrap());
        }
        assert_eq!(p.next(), None);
    }

    /// Keyboard flags are decimal. Treat a non-representable mask as
    /// ordinary input and leave a subsequent sentinel available.
    #[test]
    fn invalid_keyboard_mask_does_not_answer_the_query() {
        let mut p = Parser::default();
        p.keyboard_query(true).unwrap();
        p.advance(b"\x1b[?999u\x1b[?1;2c", false);
        for b in b"\x1b[?999u" {
            assert_eq!(p.next(), parse_event(&[*b], false).unwrap());
        }
        assert_eq!(p.next(), Some(InternalEvent::PrimaryDeviceAttributes));
        assert_eq!(p.next(), None);
    }

    #[test]
    fn a_cancelled_query_preserves_unrelated_key_prefixes() {
        let mut p = Parser::default();
        p.keyboard_query(true).unwrap();
        assert_eq!(
            p.keyboard_query(true).unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        p.advance(b"\x1b[13;", false);
        p.keyboard_query(false).unwrap();
        p.advance(b"2u", false);
        assert_eq!(p.next(), parse_event(b"\x1b[13;2u", false).unwrap());
        assert_eq!(p.next(), None);
    }

    #[cfg(feature = "bracketed-paste")]
    #[test]
    fn pasted_replies_cannot_choose_the_mode() {
        let mut p = Parser::default();
        p.keyboard_query(true).unwrap();
        p.advance(b"\x1b[200~text\x1b[?0u\x1b[?1;2c\x1b[201~", false);
        assert_eq!(
            p.next(),
            Some(InternalEvent::Event(Event::Paste(
                "text\x1b[?0u\x1b[?1;2c".into()
            )))
        );
        assert_eq!(p.next(), None);
    }

    #[test]
    fn xterm_modifier_keys_use_the_same_mapping_as_csi_u() {
        for (input, key, modifiers) in [
            (&b"\x1b[27;2;13~"[..], KeyCode::Enter, KeyModifiers::SHIFT),
            (
                b"\x1b[27;6;116~",
                KeyCode::Char('t'),
                KeyModifiers::CONTROL | KeyModifiers::SHIFT,
            ),
        ] {
            let mut p = Parser::default();
            p.advance(input, false);
            assert_eq!(
                p.next(),
                Some(InternalEvent::Event(Event::Key(KeyEvent::new(
                    key, modifiers
                ))))
            );
            assert_eq!(p.next(), None);
        }
    }
}

// Model: gpt-6.3-astra | Harness: Codex CLI | Operator: Shawn Hartsock | Time: 07:55 EST | Date: 2026-12-26
