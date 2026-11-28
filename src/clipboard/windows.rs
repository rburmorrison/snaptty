use std::ptr;
use std::thread;
use std::time::Duration;

use anyhow::Context as _;
use windows_sys::Win32::Foundation::{GlobalFree, HGLOBAL};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};

use super::encoding::encode_dibv5;
use super::types::ClipboardImage;

const CF_DIBV5: u32 = 17;
const OPEN_CLIPBOARD_ATTEMPTS: usize = 5;
const OPEN_CLIPBOARD_RETRY_DELAY: Duration = Duration::from_millis(25);
const PNG_FORMAT_UTF16: [u16; 4] = [b'P' as u16, b'N' as u16, b'G' as u16, 0];

struct ClipboardLock;

impl ClipboardLock {
    fn acquire() -> anyhow::Result<Self> {
        for attempt in 0..OPEN_CLIPBOARD_ATTEMPTS {
            // SAFETY: Passing null owner associates the clipboard lock with the current task.
            if unsafe { OpenClipboard(ptr::null_mut()) } != 0 {
                return Ok(Self);
            }

            if attempt + 1 < OPEN_CLIPBOARD_ATTEMPTS {
                thread::sleep(OPEN_CLIPBOARD_RETRY_DELAY);
            }
        }

        let os_error = std::io::Error::last_os_error();
        Err(anyhow::Error::new(os_error)
            .context("Failed to open Windows clipboard after multiple attempts"))
    }
}

impl Drop for ClipboardLock {
    fn drop(&mut self) {
        // SAFETY: `ClipboardLock` is only constructed after `OpenClipboard` succeeds.
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

pub(super) fn copy_image(image: &ClipboardImage<'_>) -> anyhow::Result<()> {
    let straight_rgba = image
        .straight_rgba_bytes
        .context("Windows clipboard backend requires straight RGBA8 pixel data")?;
    let dibv5_bytes = encode_dibv5(image.width_pixels, image.height_pixels, straight_rgba)?;

    let _lock = ClipboardLock::acquire()?;

    // SAFETY: Clipboard is open and owned by the current thread via `_lock`.
    if unsafe { EmptyClipboard() } == 0 {
        let os_error = std::io::Error::last_os_error();
        return Err(anyhow::Error::new(os_error).context("Failed to empty Windows clipboard"));
    }

    // SAFETY: `PNG_FORMAT_UTF16` is a static NUL-terminated UTF-16 string.
    let png_format = unsafe { RegisterClipboardFormatW(PNG_FORMAT_UTF16.as_ptr()) };
    if png_format == 0 {
        let os_error = std::io::Error::last_os_error();
        return Err(
            anyhow::Error::new(os_error).context("Failed to register Win32 PNG clipboard format")
        );
    }

    set_clipboard_bytes(png_format, image.png_bytes)
        .context("Failed to write PNG format to Windows clipboard")?;
    set_clipboard_bytes(CF_DIBV5, &dibv5_bytes)
        .context("Failed to write CF_DIBV5 format to Windows clipboard")?;

    Ok(())
}

fn set_clipboard_bytes(format: u32, bytes: &[u8]) -> anyhow::Result<()> {
    if bytes.is_empty() {
        anyhow::bail!("Clipboard payload cannot be empty");
    }

    // SAFETY: `GlobalAlloc` allocates a movable global memory block of `bytes.len()` bytes.
    let handle: HGLOBAL = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes.len()) };
    if handle.is_null() {
        let os_error = std::io::Error::last_os_error();
        return Err(
            anyhow::Error::new(os_error).context("GlobalAlloc failed for clipboard payload")
        );
    }

    // SAFETY: `handle` is a valid non-null `HGLOBAL` allocated above.
    let locked = unsafe { GlobalLock(handle) };
    if locked.is_null() {
        let os_error = std::io::Error::last_os_error();
        // SAFETY: `SetClipboardData` has not taken ownership of `handle`.
        unsafe {
            let _ = GlobalFree(handle);
        }
        return Err(anyhow::Error::new(os_error).context("GlobalLock failed for clipboard payload"));
    }

    // SAFETY: `locked` points to `bytes.len()` writable bytes owned exclusively before `SetClipboardData`.
    unsafe {
        ptr::copy_nonoverlapping(bytes.as_ptr(), locked.cast::<u8>(), bytes.len());
        let _ = GlobalUnlock(handle);
    }

    // SAFETY: Clipboard is open and `handle` is unlocked `GMEM_MOVEABLE` memory.
    let result = unsafe { SetClipboardData(format, handle) };
    if result.is_null() {
        let os_error = std::io::Error::last_os_error();
        // SAFETY: `SetClipboardData` failed, so ownership did not transfer to the system.
        unsafe {
            let _ = GlobalFree(handle);
        }
        return Err(anyhow::Error::new(os_error).context("SetClipboardData failed"));
    }

    Ok(())
}
