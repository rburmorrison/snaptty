/// Scans raw PTY bytes for OSC 0 or OSC 2 window title sequences and returns the last
/// non-empty title emitted by the child command.
#[must_use]
pub fn extract_osc_window_title(raw_bytes: &[u8]) -> Option<String> {
    let mut index = 0;
    let mut last_title: Option<String> = None;

    while index + 2 < raw_bytes.len() {
        if raw_bytes[index] == 0x1b && raw_bytes[index + 1] == b']' {
            let body_start = index + 2;
            if let Some((title, next_index)) = parse_osc_title(&raw_bytes[body_start..]) {
                if !title.is_empty() {
                    last_title = Some(title);
                }

                index = body_start + next_index;
                continue;
            }
        }

        index += 1;
    }

    last_title
}

fn parse_osc_title(after_osc_intro: &[u8]) -> Option<(String, usize)> {
    let (code_len, code) = if after_osc_intro.starts_with(b"0;") {
        (2, 0_u8)
    } else if after_osc_intro.starts_with(b"2;") {
        (2, 2_u8)
    } else {
        return None;
    };

    let _ = code;
    let payload_slice = &after_osc_intro[code_len..];
    let (payload_end, terminator_len) = find_osc_terminator(payload_slice)?;
    let title = String::from_utf8_lossy(&payload_slice[..payload_end]).into_owned();

    Some((title, code_len + payload_end + terminator_len))
}

fn find_osc_terminator(slice: &[u8]) -> Option<(usize, usize)> {
    let mut index = 0;

    while index < slice.len() {
        if slice[index] == 0x07 {
            return Some((index, 1));
        }

        if slice[index] == 0x1b && slice.get(index + 1) == Some(&b'\\') {
            return Some((index, 2));
        }

        index += 1;
    }

    None
}

#[cfg(test)]
mod tests {
    use super::extract_osc_window_title;

    #[test]
    fn extracts_last_non_empty_osc_0_or_2_title_with_bel_or_st() {
        let bytes = b"\x1b]0;Initial Title\x07hello\x1b]2;Final \xf0\x9f\x9a\x80 Title\x1b\\world";
        assert_eq!(
            extract_osc_window_title(bytes).as_deref(),
            Some("Final 🚀 Title")
        );
    }

    #[test]
    fn ignores_empty_and_unterminated_sequences_and_other_osc_codes() {
        let bytes =
            b"\x1b]8;;https://example.com\x07link\x1b]2;Keep Me\x07\x1b]0;\x07\x1b]2;Unterminated";
        assert_eq!(extract_osc_window_title(bytes).as_deref(), Some("Keep Me"));
    }

    #[test]
    fn returns_none_when_no_title_sequence_is_present() {
        assert_eq!(extract_osc_window_title(b"\x1b[32mok\x1b[0m\r\n"), None);
    }
}
