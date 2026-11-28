use std::io::Write as _;

use crate::theme::RgbColor;

const MAX_OSC_PAYLOAD_BYTES: usize = 32;
const MAX_CSI_PAYLOAD_BYTES: usize = 16;

/// Foreground and background RGB colors reported in response to OSC 10 and OSC 11 terminal queries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TerminalQueryColors {
    /// Default terminal foreground color reported for OSC 10 (`\x1b]10;?`).
    pub foreground: RgbColor,
    /// Default terminal background color reported for OSC 11 (`\x1b]11;?`).
    pub background: RgbColor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ParserState {
    Ground,
    Escape,
    Osc,
    OscEscape,
    Csi,
}

/// Delimiter that closed an incoming Operating System Command (`ESC ] ...`) query so the reply
/// can echo the same style back to the child.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OscTerminator {
    /// Legacy xterm-style ASCII Bell (`0x07` / `\x07`).
    Bell,
    /// Standard ECMA-48 String Terminator (`ESC \` / `\x1b\\`).
    StringTerminator,
}

/// Pure streaming byte state machine that detects standard terminal capability/color queries in
/// PTY output and formats non-blocking replies across arbitrary chunk boundaries.
#[derive(Debug, Clone)]
pub struct TerminalQueryResponder {
    colors: Option<TerminalQueryColors>,
    state: ParserState,
    osc_buffer: [u8; MAX_OSC_PAYLOAD_BYTES],
    osc_len: usize,
    osc_overflowed: bool,
    csi_buffer: [u8; MAX_CSI_PAYLOAD_BYTES],
    csi_len: usize,
    csi_overflowed: bool,
}

impl TerminalQueryResponder {
    /// Creates a new responder that answers color queries using `colors` when provided.
    #[must_use]
    pub const fn new(colors: Option<TerminalQueryColors>) -> Self {
        Self {
            colors,
            state: ParserState::Ground,
            osc_buffer: [0; MAX_OSC_PAYLOAD_BYTES],
            osc_len: 0,
            osc_overflowed: false,
            csi_buffer: [0; MAX_CSI_PAYLOAD_BYTES],
            csi_len: 0,
            csi_overflowed: false,
        }
    }

    /// Consumes a chunk of PTY output bytes and returns any terminal reply bytes to send back.
    #[must_use]
    pub fn feed(&mut self, chunk: &[u8]) -> Vec<u8> {
        let mut replies = Vec::new();

        for &byte in chunk {
            self.step(byte, &mut replies);
        }

        replies
    }

    fn step(&mut self, byte: u8, replies: &mut Vec<u8>) {
        match self.state {
            ParserState::Ground => {
                if byte == 0x1b {
                    self.state = ParserState::Escape;
                }
            }
            ParserState::Escape => match byte {
                b']' => self.begin_osc(),
                b'[' => self.begin_csi(),
                0x1b => {}
                _ => self.state = ParserState::Ground,
            },
            ParserState::Osc => match byte {
                0x07 => {
                    self.finish_osc(OscTerminator::Bell, replies);
                    self.state = ParserState::Ground;
                }
                0x1b => self.state = ParserState::OscEscape,
                0x00..=0x1f | 0x7f => self.state = ParserState::Ground,
                _ => self.push_osc_byte(byte),
            },
            ParserState::OscEscape => match byte {
                b'\\' => {
                    self.finish_osc(OscTerminator::StringTerminator, replies);
                    self.state = ParserState::Ground;
                }
                b']' => self.begin_osc(),
                b'[' => self.begin_csi(),
                0x1b => {}
                _ => self.state = ParserState::Ground,
            },
            ParserState::Csi => match byte {
                0x1b => self.state = ParserState::Escape,
                0x20..=0x3f => self.push_csi_byte(byte),
                0x40..=0x7e => {
                    self.push_csi_byte(byte);
                    self.finish_csi(replies);
                    self.state = ParserState::Ground;
                }
                _ => self.state = ParserState::Ground,
            },
        }
    }

    const fn begin_osc(&mut self) {
        self.osc_len = 0;
        self.osc_overflowed = false;
        self.state = ParserState::Osc;
    }

    const fn begin_csi(&mut self) {
        self.csi_len = 0;
        self.csi_overflowed = false;
        self.state = ParserState::Csi;
    }

    const fn push_osc_byte(&mut self, byte: u8) {
        if self.osc_len < self.osc_buffer.len() {
            self.osc_buffer[self.osc_len] = byte;
            self.osc_len += 1;
        } else {
            self.osc_overflowed = true;
        }
    }

    const fn push_csi_byte(&mut self, byte: u8) {
        if self.csi_len < self.csi_buffer.len() {
            self.csi_buffer[self.csi_len] = byte;
            self.csi_len += 1;
        } else {
            self.csi_overflowed = true;
        }
    }

    fn finish_osc(&self, terminator: OscTerminator, replies: &mut Vec<u8>) {
        if self.osc_overflowed {
            return;
        }

        let Some(colors) = self.colors else {
            return;
        };

        let payload = &self.osc_buffer[..self.osc_len];
        match payload {
            b"10;?" => write_osc_color_reply(replies, 10, colors.foreground, terminator),
            b"11;?" => write_osc_color_reply(replies, 11, colors.background, terminator),
            _ => {}
        }
    }

    fn finish_csi(&self, replies: &mut Vec<u8>) {
        if self.csi_overflowed {
            return;
        }

        let payload = &self.csi_buffer[..self.csi_len];
        match payload {
            b"c" | b"0c" => replies.extend_from_slice(b"\x1b[?62;c"),
            b">c" | b">0c" => replies.extend_from_slice(b"\x1b[>0;10;1c"),
            b"5n" => replies.extend_from_slice(b"\x1b[0n"),
            b"6n" => replies.extend_from_slice(b"\x1b[1;1R"),
            _ => {}
        }
    }
}

fn write_osc_color_reply(
    replies: &mut Vec<u8>,
    osc_code: u8,
    color: RgbColor,
    terminator: OscTerminator,
) {
    let suffix = match terminator {
        OscTerminator::Bell => "\x07",
        OscTerminator::StringTerminator => "\x1b\\",
    };

    // Expand 8-bit sRGB channels to 16-bit X11 `rgb:RRRR/GGGG/BBBB` notation (`0xab` -> `abab`).
    let _ = write!(
        replies,
        "\x1b]{osc_code};rgb:{r:02x}{r:02x}/{g:02x}{g:02x}/{b:02x}{b:02x}{suffix}",
        r = color.red,
        g = color.green,
        b = color.blue,
    );
}

#[cfg(test)]
mod tests {
    use crate::theme::RgbColor;

    use super::{TerminalQueryColors, TerminalQueryResponder};

    const SAMPLE_COLORS: TerminalQueryColors = TerminalQueryColors {
        foreground: RgbColor::new(0xdd, 0xee, 0xff),
        background: RgbColor::new(0x10, 0x20, 0x30),
    };

    #[test]
    fn answers_osc_color_queries_with_matching_bel_or_st_terminator() {
        let mut responder = TerminalQueryResponder::new(Some(SAMPLE_COLORS));

        let bel_reply = responder.feed(b"\x1b]10;?\x07\x1b]11;?\x07");
        assert_eq!(
            bel_reply,
            b"\x1b]10;rgb:dddd/eeee/ffff\x07\x1b]11;rgb:1010/2020/3030\x07"
        );

        let st_reply = responder.feed(b"\x1b]10;?\x1b\\\x1b]11;?\x1b\\");
        assert_eq!(
            st_reply,
            b"\x1b]10;rgb:dddd/eeee/ffff\x1b\\\x1b]11;rgb:1010/2020/3030\x1b\\"
        );
    }

    #[test]
    fn answers_da1_da2_dsr_and_cpr_queries() {
        let mut responder = TerminalQueryResponder::new(Some(SAMPLE_COLORS));

        assert_eq!(responder.feed(b"\x1b[c"), b"\x1b[?62;c");
        assert_eq!(responder.feed(b"\x1b[0c"), b"\x1b[?62;c");
        assert_eq!(responder.feed(b"\x1b[>c"), b"\x1b[>0;10;1c");
        assert_eq!(responder.feed(b"\x1b[>0c"), b"\x1b[>0;10;1c");
        assert_eq!(responder.feed(b"\x1b[5n"), b"\x1b[0n");
        assert_eq!(responder.feed(b"\x1b[6n"), b"\x1b[1;1R");
    }

    #[test]
    fn matches_queries_split_across_arbitrary_byte_boundaries() {
        let mut responder = TerminalQueryResponder::new(Some(SAMPLE_COLORS));
        let stream = b"prefix \x1b]10;?\x07mid\x1b]11;?\x1b\\\x1b[c\x1b[6n suffix";

        let mut collected = Vec::new();
        for byte in stream {
            collected.extend_from_slice(&responder.feed(std::slice::from_ref(byte)));
        }

        assert_eq!(
            collected,
            b"\x1b]10;rgb:dddd/eeee/ffff\x07\x1b]11;rgb:1010/2020/3030\x1b\\\x1b[?62;c\x1b[1;1R"
        );
    }

    #[test]
    fn skips_osc_color_replies_when_colors_are_unset_while_answering_da1() {
        let mut responder = TerminalQueryResponder::new(None);
        let reply = responder.feed(b"\x1b]10;?\x07\x1b]11;?\x07\x1b[c");
        assert_eq!(reply, b"\x1b[?62;c");
    }

    #[test]
    fn ignores_non_query_osc_titles_and_long_sgr_sequences() {
        let mut responder = TerminalQueryResponder::new(Some(SAMPLE_COLORS));
        let non_queries = concat!(
            "\x1b]2;A very long terminal window title exceeding thirty two bytes\x07",
            "\x1b[38;2;131;148;150;48;2;10;20;30mstyled text\x1b[0m",
            "\x1b]10;rgb:1111/2222/3333\x07",
        );

        assert_eq!(responder.feed(non_queries.as_bytes()), b"");
        assert_eq!(responder.feed(b"\x1b[c"), b"\x1b[?62;c");
    }
}
