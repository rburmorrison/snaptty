use anyhow::Context as _;
use objc2::rc::Retained;
use objc2::{ClassType as _, msg_send};
use objc2_app_kit::{NSPasteboard, NSPasteboardTypePNG};
use objc2_foundation::NSData;

fn general_pasteboard() -> anyhow::Result<Retained<NSPasteboard>> {
    // SAFETY: `+[NSPasteboard generalPasteboard]` returns a retained/autoreleased `NSPasteboard`
    // or `nil` in headless/sandboxed sessions without WindowServer pasteboard access.
    let pasteboard: Option<Retained<NSPasteboard>> =
        unsafe { msg_send![NSPasteboard::class(), generalPasteboard] };

    pasteboard.context("macOS general pasteboard is unavailable in this session")
}

pub(super) fn ensure_available() -> anyhow::Result<()> {
    general_pasteboard().map(|_| ())
}

pub(super) fn copy_png(png_bytes: &[u8]) -> anyhow::Result<()> {
    let pasteboard = general_pasteboard()?;
    pasteboard.clearContents();

    let png_data = NSData::with_bytes(png_bytes);
    // SAFETY: `NSPasteboardTypePNG` is an immutable AppKit extern constant initialized by Foundation/AppKit.
    let copied = pasteboard.setData_forType(Some(&png_data), unsafe { NSPasteboardTypePNG });
    if !copied {
        anyhow::bail!("macOS pasteboard rejected PNG image data");
    }

    Ok(())
}

pub(super) fn read_png() -> Option<Vec<u8>> {
    let pasteboard = general_pasteboard().ok()?;
    // SAFETY: `NSPasteboardTypePNG` is an immutable AppKit extern constant initialized by Foundation/AppKit.
    let data = pasteboard.dataForType(unsafe { NSPasteboardTypePNG })?;
    Some(data.to_vec())
}

#[cfg(test)]
mod tests {
    use super::{copy_png, read_png};

    #[test]
    #[ignore = "mutates the live macOS system pasteboard; run explicitly with --ignored"]
    fn live_macos_pasteboard_round_trips_png_bytes() {
        let sample_png = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR\x00\x00\x00\x01";
        copy_png(sample_png).expect("copy PNG to macOS pasteboard");
        let read_back = read_png().expect("read PNG back from macOS pasteboard");
        assert_eq!(read_back, sample_png);
    }
}
