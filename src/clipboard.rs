//! Cross-platform PNG clipboard backend resolution and image copy.

mod encoding;
#[cfg(target_os = "macos")]
mod macos;
mod probe;
mod subprocess;
mod types;
#[cfg(windows)]
mod windows;

use std::time::Duration;

pub use encoding::{
    encode_dibv5, encode_png_base64, encode_powershell_encoded_command, wsl_powershell_script,
};
pub use probe::{is_wsl, is_wsl_interop_available, resolve_backend};
pub use subprocess::{copy_via_linux_tool, copy_via_wsl_powershell};
pub use types::{
    ClipboardBackend, ClipboardHostPlatform, ClipboardImage, LinuxClipboardTool,
    LinuxEnvironmentSnapshot,
};

/// Resolves the active host clipboard backend before command execution so missing tools or
/// headless sessions fail fast.
///
/// # Errors
///
/// Returns an error if the current OS or session lacks a supported or accessible clipboard backend.
pub fn resolve_system_backend() -> anyhow::Result<ClipboardBackend> {
    #[cfg(target_os = "macos")]
    macos::ensure_available()?;

    #[cfg(target_os = "linux")]
    let linux_env = probe::collect_linux_environment();
    #[cfg(not(target_os = "linux"))]
    let linux_env = LinuxEnvironmentSnapshot::default();

    resolve_backend(ClipboardHostPlatform::current(), &linux_env)
}

/// Copies a rendered PNG image to the clipboard using `backend`.
///
/// # Errors
///
/// Returns an error if the target clipboard backend fails (and, on WSL, any `WSLg` fallback also
/// fails or is unavailable).
pub fn copy_image(backend: &ClipboardBackend, image: &ClipboardImage<'_>) -> anyhow::Result<()> {
    copy_image_with_timeouts(
        backend,
        image,
        subprocess::LINUX_TOOL_TIMEOUT,
        subprocess::WSL_POWERSHELL_TIMEOUT,
    )
}

/// Copies a rendered PNG image using explicit subprocess timeouts (useful for integration tests).
///
/// # Errors
///
/// Returns an error if the target clipboard backend fails or exceeds the configured timeout.
pub fn copy_image_with_timeouts(
    backend: &ClipboardBackend,
    image: &ClipboardImage<'_>,
    linux_timeout: Duration,
    wsl_timeout: Duration,
) -> anyhow::Result<()> {
    match backend {
        ClipboardBackend::MacosPasteboard => copy_macos(image.png_bytes),
        ClipboardBackend::WindowsNative => copy_windows(image),
        ClipboardBackend::LinuxTool(tool) => {
            copy_via_linux_tool(tool, image.png_bytes, linux_timeout)
        }
        ClipboardBackend::WslPowerShell {
            executable,
            fallback,
        } => match copy_via_wsl_powershell(executable, image.png_bytes, wsl_timeout) {
            Ok(()) => Ok(()),
            Err(wsl_error) => {
                let Some(fallback_tool) = fallback else {
                    return Err(wsl_error);
                };

                match copy_via_linux_tool(fallback_tool, image.png_bytes, linux_timeout) {
                    Ok(()) => {
                        eprintln!(
                            "warning: WSL Windows clipboard bridge failed ({wsl_error:#}); fell back to WSLg clipboard"
                        );
                        Ok(())
                    }
                    Err(fallback_error) => Err(anyhow::anyhow!(
                        "WSL Windows clipboard bridge failed ({wsl_error:#}); WSLg fallback also failed ({fallback_error:#})"
                    )),
                }
            }
        },
    }
}

#[cfg(target_os = "macos")]
fn copy_macos(png_bytes: &[u8]) -> anyhow::Result<()> {
    macos::copy_png(png_bytes)
}

#[cfg(not(target_os = "macos"))]
fn copy_macos(_png_bytes: &[u8]) -> anyhow::Result<()> {
    anyhow::bail!("macOS pasteboard backend is unavailable on this platform")
}

#[cfg(windows)]
fn copy_windows(image: &ClipboardImage<'_>) -> anyhow::Result<()> {
    windows::copy_image(image)
}

#[cfg(not(windows))]
fn copy_windows(_image: &ClipboardImage<'_>) -> anyhow::Result<()> {
    anyhow::bail!("Windows clipboard backend is unavailable on this platform")
}

/// Reads raw PNG bytes currently stored on the macOS general pasteboard, if present.
#[cfg(target_os = "macos")]
#[must_use]
pub fn read_macos_pasteboard_png() -> Option<Vec<u8>> {
    macos::read_png()
}
