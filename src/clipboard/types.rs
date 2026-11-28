use std::ffi::OsString;
use std::path::PathBuf;

/// Rendered image payload passed to a clipboard backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClipboardImage<'a> {
    /// Encoded PNG file bytes.
    pub png_bytes: &'a [u8],
    /// Image width in physical pixels.
    pub width_pixels: u32,
    /// Image height in physical pixels.
    pub height_pixels: u32,
    /// Non-premultiplied RGBA8 pixel buffer (`width_pixels * height_pixels * 4` bytes), when
    /// needed for Windows `CF_DIBV5` encoding.
    pub straight_rgba_bytes: Option<&'a [u8]>,
}

/// Host operating system family used to select a clipboard backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipboardHostPlatform {
    /// Apple macOS (`NSPasteboard`).
    Macos,
    /// Microsoft Windows (`user32` clipboard).
    Windows,
    /// Linux (native Wayland/X11 or WSL).
    Linux,
    /// Any other operating system without clipboard support.
    Other,
}

impl ClipboardHostPlatform {
    /// Returns the host platform compiled into the current binary.
    #[must_use]
    pub const fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::Macos
        } else if cfg!(windows) {
            Self::Windows
        } else if cfg!(target_os = "linux") {
            Self::Linux
        } else {
            Self::Other
        }
    }
}

/// Snapshot of Linux / WSL environment variables, `/proc` metadata, and discovered tools.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct LinuxEnvironmentSnapshot {
    /// Value of `WAYLAND_DISPLAY`.
    pub wayland_display: Option<OsString>,
    /// Value of `DISPLAY`.
    pub x11_display: Option<OsString>,
    /// Value of `WSL_DISTRO_NAME`.
    pub wsl_distro_name: Option<OsString>,
    /// Value of `WSL_INTEROP`.
    pub wsl_interop: Option<OsString>,
    /// Whether the `WSL_INTEROP` Unix socket path exists (`None` when `WSL_INTEROP` is unset).
    pub wsl_interop_socket_exists: Option<bool>,
    /// Contents of `/proc/sys/kernel/osrelease` or `/proc/version`.
    pub proc_version: Option<String>,
    /// Contents of `/proc/sys/fs/binfmt_misc/status` (`None` on WSL1 or when unmounted).
    pub binfmt_misc_status: Option<String>,
    /// Contents of `/proc/sys/fs/binfmt_misc/WSLInterop`.
    pub wsl_interop_binfmt: Option<String>,
    /// Contents of `/proc/sys/fs/binfmt_misc/WSLInterop-late`.
    pub wsl_interop_late_binfmt: Option<String>,
    /// Resolved path to `wl-copy`, if available.
    pub wl_copy_path: Option<PathBuf>,
    /// Resolved path to `xclip`, if available.
    pub xclip_path: Option<PathBuf>,
    /// Resolved path to `powershell.exe` or `pwsh.exe` for WSL interop, if available.
    pub wsl_powershell_path: Option<PathBuf>,
}

/// External Linux clipboard persistence utility.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinuxClipboardTool {
    /// Wayland clipboard utility (`wl-copy --type image/png`).
    WlCopy {
        /// Path to the `wl-copy` executable.
        executable: PathBuf,
    },
    /// X11 clipboard utility (`xclip -selection clipboard -t image/png`).
    Xclip {
        /// Path to the `xclip` executable.
        executable: PathBuf,
    },
}

/// Resolved clipboard backend for copying rendered PNG screenshots.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipboardBackend {
    /// Native macOS `NSPasteboard` writer using `NSPasteboardTypePNG`.
    MacosPasteboard,
    /// Native Win32 clipboard writer using `"PNG"` and `CF_DIBV5`.
    WindowsNative,
    /// WSL bridge invoking Windows PowerShell to populate the Windows host clipboard.
    WslPowerShell {
        /// Path to `powershell.exe` or `pwsh.exe`.
        executable: PathBuf,
        /// Optional `WSLg` Linux clipboard fallback when Windows interop fails at runtime.
        fallback: Option<LinuxClipboardTool>,
    },
    /// Native Linux clipboard tool (`wl-copy` or `xclip`).
    LinuxTool(LinuxClipboardTool),
}
