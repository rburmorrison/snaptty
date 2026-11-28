#[cfg(target_os = "linux")]
use std::ffi::CString;
use std::ffi::OsStr;
#[cfg(target_os = "linux")]
use std::fs;
#[cfg(target_os = "linux")]
use std::os::unix::ffi::OsStrExt as _;
#[cfg(target_os = "linux")]
use std::path::{Path, PathBuf};

use super::types::{
    ClipboardBackend, ClipboardHostPlatform, LinuxClipboardTool, LinuxEnvironmentSnapshot,
};

#[cfg(target_os = "linux")]
const WSL_DEFAULT_POWERSHELL_PATHS: &[&str] = &[
    "/mnt/c/Windows/System32/WindowsPowerShell/v1.0/powershell.exe",
    "/c/Windows/System32/WindowsPowerShell/v1.0/powershell.exe",
];

/// Returns `true` when the Linux environment snapshot indicates execution under WSL.
#[must_use]
pub fn is_wsl(snapshot: &LinuxEnvironmentSnapshot) -> bool {
    if has_non_empty_value(snapshot.wsl_distro_name.as_deref())
        || has_non_empty_value(snapshot.wsl_interop.as_deref())
    {
        return true;
    }

    snapshot.proc_version.as_deref().is_some_and(|version| {
        let lower = version.to_ascii_lowercase();
        lower.contains("microsoft") || lower.contains("wsl")
    })
}

/// Returns `true` when WSL Windows interop is active and usable for spawning `.exe` bridges.
#[must_use]
pub fn is_wsl_interop_available(snapshot: &LinuxEnvironmentSnapshot) -> bool {
    if snapshot.wsl_interop_socket_exists == Some(false) {
        return false;
    }

    let has_enabled_entry = first_line_eq(snapshot.wsl_interop_binfmt.as_deref(), "enabled")
        || first_line_eq(snapshot.wsl_interop_late_binfmt.as_deref(), "enabled");

    if let Some(binfmt_status) = snapshot.binfmt_misc_status.as_deref() {
        return first_line_eq(Some(binfmt_status), "enabled") && has_enabled_entry;
    }

    // WSL1 does not expose `binfmt_misc`, so allow interop unless an explicit registration is disabled.
    if snapshot.wsl_interop_binfmt.is_some() || snapshot.wsl_interop_late_binfmt.is_some() {
        has_enabled_entry
    } else {
        true
    }
}

/// Resolves the clipboard backend from the host platform and Linux environment snapshot.
///
/// # Errors
///
/// Returns an actionable error if the host platform has no supported clipboard backend or if a
/// required display session, Linux clipboard utility, or WSL bridge executable is missing.
pub fn resolve_backend(
    platform: ClipboardHostPlatform,
    linux_env: &LinuxEnvironmentSnapshot,
) -> anyhow::Result<ClipboardBackend> {
    match platform {
        ClipboardHostPlatform::Macos => Ok(ClipboardBackend::MacosPasteboard),
        ClipboardHostPlatform::Windows => Ok(ClipboardBackend::WindowsNative),
        ClipboardHostPlatform::Linux => resolve_linux_or_wsl_backend(linux_env),
        ClipboardHostPlatform::Other => {
            anyhow::bail!("Clipboard output is not supported on this operating system")
        }
    }
}

fn resolve_linux_or_wsl_backend(
    linux_env: &LinuxEnvironmentSnapshot,
) -> anyhow::Result<ClipboardBackend> {
    if is_wsl(linux_env) {
        let wslg_fallback = resolve_linux_tool(linux_env).ok();
        let interop_available = is_wsl_interop_available(linux_env);

        if interop_available && let Some(executable) = &linux_env.wsl_powershell_path {
            return Ok(ClipboardBackend::WslPowerShell {
                executable: executable.clone(),
                fallback: wslg_fallback,
            });
        }

        if let Some(tool) = wslg_fallback {
            return Ok(ClipboardBackend::LinuxTool(tool));
        }

        if !interop_available {
            anyhow::bail!(
                "Clipboard output in WSL requires active Windows interop (`[interop] enabled=true` in `/etc/wsl.conf` and a valid `WSL_INTEROP` socket) or WSLg with `wl-copy`/`xclip`"
            );
        }

        anyhow::bail!(
            "Clipboard output in WSL could not find `powershell.exe` (or `pwsh.exe`) for Windows clipboard interop, and no WSLg `wl-copy`/`xclip` fallback is available"
        );
    }

    resolve_linux_tool(linux_env).map(ClipboardBackend::LinuxTool)
}

fn resolve_linux_tool(linux_env: &LinuxEnvironmentSnapshot) -> anyhow::Result<LinuxClipboardTool> {
    let has_wayland = has_non_empty_value(linux_env.wayland_display.as_deref());
    let has_x11 = has_non_empty_value(linux_env.x11_display.as_deref());

    if has_wayland && let Some(executable) = &linux_env.wl_copy_path {
        return Ok(LinuxClipboardTool::WlCopy {
            executable: executable.clone(),
        });
    }

    if has_x11 && let Some(executable) = &linux_env.xclip_path {
        return Ok(LinuxClipboardTool::Xclip {
            executable: executable.clone(),
        });
    }

    match (has_wayland, has_x11) {
        (true, true) => anyhow::bail!(
            "Clipboard output on Wayland/X11 requires `wl-copy` (install `wl-clipboard`) or `xclip` (install `xclip`)"
        ),
        (true, false) => anyhow::bail!(
            "Clipboard output on Wayland requires `wl-copy` (install the `wl-clipboard` package)"
        ),
        (false, true) => {
            anyhow::bail!("Clipboard output on X11 requires `xclip` (install the `xclip` package)")
        }
        (false, false) => anyhow::bail!(
            "Clipboard output on Linux requires an active Wayland (`WAYLAND_DISPLAY`) or X11 (`DISPLAY`) session"
        ),
    }
}

fn first_line_eq(contents: Option<&str>, expected: &str) -> bool {
    contents
        .and_then(|text| text.lines().next())
        .is_some_and(|first_line| first_line.trim().eq_ignore_ascii_case(expected))
}

fn has_non_empty_value(value: Option<&OsStr>) -> bool {
    let Some(raw) = value else {
        return false;
    };

    if raw.is_empty() {
        return false;
    }

    raw.to_str().is_none_or(|text| !text.trim().is_empty())
}

#[cfg(target_os = "linux")]
pub(super) fn collect_linux_environment() -> LinuxEnvironmentSnapshot {
    let path_env = std::env::var_os("PATH");
    let path_dirs: Vec<PathBuf> = path_env
        .as_deref()
        .map(|raw| std::env::split_paths(raw).collect())
        .unwrap_or_default();

    let wsl_interop = std::env::var_os("WSL_INTEROP");
    let wsl_interop_socket_exists = wsl_interop
        .as_deref()
        .filter(|value| has_non_empty_value(Some(value)))
        .map(|socket_path| Path::new(socket_path).exists());

    let proc_version = read_first_existing(&["/proc/sys/kernel/osrelease", "/proc/version"]);
    let binfmt_misc_status = read_non_empty("/proc/sys/fs/binfmt_misc/status");
    let wsl_interop_binfmt = read_non_empty("/proc/sys/fs/binfmt_misc/WSLInterop");
    let wsl_interop_late_binfmt = read_non_empty("/proc/sys/fs/binfmt_misc/WSLInterop-late");

    let wsl_powershell_path = find_executable_in_dirs(&path_dirs, "powershell.exe")
        .or_else(|| {
            WSL_DEFAULT_POWERSHELL_PATHS
                .iter()
                .map(Path::new)
                .find(|candidate| is_executable_file(candidate))
                .map(Path::to_path_buf)
        })
        .or_else(|| find_executable_in_dirs(&path_dirs, "pwsh.exe"));

    LinuxEnvironmentSnapshot {
        wayland_display: std::env::var_os("WAYLAND_DISPLAY"),
        x11_display: std::env::var_os("DISPLAY"),
        wsl_distro_name: std::env::var_os("WSL_DISTRO_NAME"),
        wsl_interop,
        wsl_interop_socket_exists,
        proc_version,
        binfmt_misc_status,
        wsl_interop_binfmt,
        wsl_interop_late_binfmt,
        wl_copy_path: find_executable_in_dirs(&path_dirs, "wl-copy"),
        xclip_path: find_executable_in_dirs(&path_dirs, "xclip"),
        wsl_powershell_path,
    }
}

#[cfg(target_os = "linux")]
fn read_non_empty(path: &str) -> Option<String> {
    fs::read_to_string(path)
        .ok()
        .filter(|contents| !contents.trim().is_empty())
}

#[cfg(target_os = "linux")]
fn read_first_existing(paths: &[&str]) -> Option<String> {
    paths.iter().find_map(|path| read_non_empty(path))
}

#[cfg(target_os = "linux")]
fn find_executable_in_dirs(directories: &[PathBuf], binary_name: &str) -> Option<PathBuf> {
    directories
        .iter()
        .map(|dir| dir.join(binary_name))
        .find(|candidate| is_executable_file(candidate))
}

#[cfg(target_os = "linux")]
fn is_executable_file(path: &Path) -> bool {
    let Ok(metadata) = fs::metadata(path) else {
        return false;
    };
    if !metadata.is_file() {
        return false;
    }

    let Ok(c_path) = CString::new(path.as_os_str().as_bytes()) else {
        return false;
    };
    // SAFETY: `c_path` is a valid NUL-terminated path passed read-only to `access(2)`.
    unsafe { libc::access(c_path.as_ptr(), libc::X_OK) == 0 }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::path::PathBuf;

    use super::{is_wsl, is_wsl_interop_available, resolve_backend};
    use crate::clipboard::types::{
        ClipboardBackend, ClipboardHostPlatform, LinuxClipboardTool, LinuxEnvironmentSnapshot,
    };

    #[test]
    fn is_wsl_detects_env_vars_and_proc_kernel_markers() {
        let empty = LinuxEnvironmentSnapshot::default();
        assert!(!is_wsl(&empty));

        let with_distro = LinuxEnvironmentSnapshot {
            wsl_distro_name: Some(OsString::from("Ubuntu")),
            ..LinuxEnvironmentSnapshot::default()
        };
        assert!(is_wsl(&with_distro));

        let with_interop = LinuxEnvironmentSnapshot {
            wsl_interop: Some(OsString::from("/run/WSL/123_interop")),
            ..LinuxEnvironmentSnapshot::default()
        };
        assert!(is_wsl(&with_interop));

        let with_wsl2_kernel = LinuxEnvironmentSnapshot {
            proc_version: Some(String::from("5.15.153.1-microsoft-standard-WSL2")),
            ..LinuxEnvironmentSnapshot::default()
        };
        assert!(is_wsl(&with_wsl2_kernel));

        let with_wsl1_kernel = LinuxEnvironmentSnapshot {
            proc_version: Some(String::from("4.4.0-19041-Microsoft")),
            ..LinuxEnvironmentSnapshot::default()
        };
        assert!(is_wsl(&with_wsl1_kernel));

        let regular_linux = LinuxEnvironmentSnapshot {
            wsl_distro_name: Some(OsString::from("   ")),
            proc_version: Some(String::from("6.8.0-45-generic")),
            ..LinuxEnvironmentSnapshot::default()
        };
        assert!(!is_wsl(&regular_linux));
    }

    #[test]
    fn is_wsl_interop_available_handles_wsl2_wsl1_systemd_and_stale_sockets() {
        // WSL2 with binfmt_misc mounted and WSLInterop enabled.
        assert!(is_wsl_interop_available(&LinuxEnvironmentSnapshot {
            binfmt_misc_status: Some(String::from("enabled\n")),
            wsl_interop_binfmt: Some(String::from("enabled\ninterpreter /init\n")),
            wsl_interop_socket_exists: Some(true),
            ..LinuxEnvironmentSnapshot::default()
        }));

        // WSL2 systemd distro where legacy WSLInterop is disabled but WSLInterop-late is enabled.
        assert!(is_wsl_interop_available(&LinuxEnvironmentSnapshot {
            binfmt_misc_status: Some(String::from("enabled\n")),
            wsl_interop_binfmt: Some(String::from("disabled\n")),
            wsl_interop_late_binfmt: Some(String::from("enabled\ninterpreter /init\n")),
            ..LinuxEnvironmentSnapshot::default()
        }));

        // WSL2 with `[interop] enabled=false` (binfmt_misc enabled, neither WSLInterop entry exists).
        assert!(!is_wsl_interop_available(&LinuxEnvironmentSnapshot {
            binfmt_misc_status: Some(String::from("enabled\n")),
            ..LinuxEnvironmentSnapshot::default()
        }));

        // WSL2 with binfmt_misc globally disabled.
        assert!(!is_wsl_interop_available(&LinuxEnvironmentSnapshot {
            binfmt_misc_status: Some(String::from("disabled\n")),
            wsl_interop_binfmt: Some(String::from("enabled\n")),
            ..LinuxEnvironmentSnapshot::default()
        }));

        // Stale WSL_INTEROP socket (e.g., tmux session after parent terminal closed).
        assert!(!is_wsl_interop_available(&LinuxEnvironmentSnapshot {
            binfmt_misc_status: Some(String::from("enabled\n")),
            wsl_interop_binfmt: Some(String::from("enabled\n")),
            wsl_interop_socket_exists: Some(false),
            ..LinuxEnvironmentSnapshot::default()
        }));

        // WSL1 (binfmt_misc not mounted).
        assert!(is_wsl_interop_available(&LinuxEnvironmentSnapshot {
            proc_version: Some(String::from("4.4.0-19041-Microsoft")),
            ..LinuxEnvironmentSnapshot::default()
        }));
    }

    #[test]
    fn resolve_backend_handles_macos_windows_and_other() {
        let empty = LinuxEnvironmentSnapshot::default();
        assert_eq!(
            resolve_backend(ClipboardHostPlatform::Macos, &empty).expect("macos"),
            ClipboardBackend::MacosPasteboard
        );
        assert_eq!(
            resolve_backend(ClipboardHostPlatform::Windows, &empty).expect("windows"),
            ClipboardBackend::WindowsNative
        );
        assert!(resolve_backend(ClipboardHostPlatform::Other, &empty).is_err());
    }

    #[test]
    fn resolve_backend_handles_linux_wayland_x11_and_headless_errors() {
        let wayland_snapshot = LinuxEnvironmentSnapshot {
            wayland_display: Some(OsString::from("wayland-0")),
            x11_display: Some(OsString::from(":0")),
            wl_copy_path: Some(PathBuf::from("/usr/bin/wl-copy")),
            xclip_path: Some(PathBuf::from("/usr/bin/xclip")),
            ..LinuxEnvironmentSnapshot::default()
        };
        assert_eq!(
            resolve_backend(ClipboardHostPlatform::Linux, &wayland_snapshot).expect("wayland"),
            ClipboardBackend::LinuxTool(LinuxClipboardTool::WlCopy {
                executable: PathBuf::from("/usr/bin/wl-copy"),
            })
        );

        let xwayland_fallback = LinuxEnvironmentSnapshot {
            wayland_display: Some(OsString::from("wayland-0")),
            x11_display: Some(OsString::from(":0")),
            xclip_path: Some(PathBuf::from("/usr/bin/xclip")),
            ..LinuxEnvironmentSnapshot::default()
        };
        assert_eq!(
            resolve_backend(ClipboardHostPlatform::Linux, &xwayland_fallback)
                .expect("xwayland fallback"),
            ClipboardBackend::LinuxTool(LinuxClipboardTool::Xclip {
                executable: PathBuf::from("/usr/bin/xclip"),
            })
        );

        let missing_wayland_tool = LinuxEnvironmentSnapshot {
            wayland_display: Some(OsString::from("wayland-0")),
            ..LinuxEnvironmentSnapshot::default()
        };
        let wayland_err = resolve_backend(ClipboardHostPlatform::Linux, &missing_wayland_tool)
            .expect_err("missing wl-copy");
        assert!(wayland_err.to_string().contains("wl-clipboard"));

        let missing_x11_tool = LinuxEnvironmentSnapshot {
            x11_display: Some(OsString::from(":0")),
            ..LinuxEnvironmentSnapshot::default()
        };
        let x11_err = resolve_backend(ClipboardHostPlatform::Linux, &missing_x11_tool)
            .expect_err("missing xclip");
        assert!(x11_err.to_string().contains("xclip"));

        let headless = LinuxEnvironmentSnapshot::default();
        let headless_err =
            resolve_backend(ClipboardHostPlatform::Linux, &headless).expect_err("headless");
        assert!(headless_err.to_string().contains("WAYLAND_DISPLAY"));
    }

    #[test]
    fn resolve_backend_handles_wsl_interop_and_wslg_fallbacks() {
        let wsl_with_fallback = LinuxEnvironmentSnapshot {
            wsl_distro_name: Some(OsString::from("Ubuntu")),
            binfmt_misc_status: Some(String::from("enabled\n")),
            wsl_interop_binfmt: Some(String::from("enabled\n")),
            wayland_display: Some(OsString::from("wayland-0")),
            wl_copy_path: Some(PathBuf::from("/usr/bin/wl-copy")),
            wsl_powershell_path: Some(PathBuf::from("/mnt/c/Windows/System32/powershell.exe")),
            ..LinuxEnvironmentSnapshot::default()
        };
        assert_eq!(
            resolve_backend(ClipboardHostPlatform::Linux, &wsl_with_fallback).expect("wsl"),
            ClipboardBackend::WslPowerShell {
                executable: PathBuf::from("/mnt/c/Windows/System32/powershell.exe"),
                fallback: Some(LinuxClipboardTool::WlCopy {
                    executable: PathBuf::from("/usr/bin/wl-copy"),
                }),
            }
        );

        let wsl_systemd_late = LinuxEnvironmentSnapshot {
            wsl_distro_name: Some(OsString::from("Ubuntu")),
            binfmt_misc_status: Some(String::from("enabled\n")),
            wsl_interop_binfmt: Some(String::from("disabled\n")),
            wsl_interop_late_binfmt: Some(String::from("enabled\n")),
            wsl_powershell_path: Some(PathBuf::from("/mnt/c/Windows/System32/powershell.exe")),
            ..LinuxEnvironmentSnapshot::default()
        };
        assert_eq!(
            resolve_backend(ClipboardHostPlatform::Linux, &wsl_systemd_late)
                .expect("wsl-late enabled"),
            ClipboardBackend::WslPowerShell {
                executable: PathBuf::from("/mnt/c/Windows/System32/powershell.exe"),
                fallback: None,
            }
        );

        // `[interop] enabled=false` leaves WSLInterop files absent while powershell.exe remains on DrvFs.
        let wsl_interop_absent_with_wslg = LinuxEnvironmentSnapshot {
            wsl_distro_name: Some(OsString::from("Ubuntu")),
            binfmt_misc_status: Some(String::from("enabled\n")),
            x11_display: Some(OsString::from(":0")),
            xclip_path: Some(PathBuf::from("/usr/bin/xclip")),
            wsl_powershell_path: Some(PathBuf::from("/mnt/c/Windows/System32/powershell.exe")),
            ..LinuxEnvironmentSnapshot::default()
        };
        assert_eq!(
            resolve_backend(ClipboardHostPlatform::Linux, &wsl_interop_absent_with_wslg)
                .expect("wslg fallback when WSLInterop entries absent"),
            ClipboardBackend::LinuxTool(LinuxClipboardTool::Xclip {
                executable: PathBuf::from("/usr/bin/xclip"),
            })
        );

        let wsl_stale_socket_no_wslg = LinuxEnvironmentSnapshot {
            wsl_distro_name: Some(OsString::from("Ubuntu")),
            wsl_interop: Some(OsString::from("/run/WSL/999_interop")),
            wsl_interop_socket_exists: Some(false),
            binfmt_misc_status: Some(String::from("enabled\n")),
            wsl_interop_binfmt: Some(String::from("enabled\n")),
            wsl_powershell_path: Some(PathBuf::from("/mnt/c/Windows/System32/powershell.exe")),
            ..LinuxEnvironmentSnapshot::default()
        };
        let stale_err = resolve_backend(ClipboardHostPlatform::Linux, &wsl_stale_socket_no_wslg)
            .expect_err("stale socket without wslg");
        assert!(stale_err.to_string().contains("WSL_INTEROP"));

        let wsl_no_powershell_no_wslg = LinuxEnvironmentSnapshot {
            proc_version: Some(String::from("5.15.153.1-microsoft-standard-WSL2")),
            binfmt_misc_status: Some(String::from("enabled\n")),
            wsl_interop_binfmt: Some(String::from("enabled\n")),
            ..LinuxEnvironmentSnapshot::default()
        };
        let missing_ps_err =
            resolve_backend(ClipboardHostPlatform::Linux, &wsl_no_powershell_no_wslg)
                .expect_err("missing powershell without wslg");
        assert!(missing_ps_err.to_string().contains("powershell.exe"));

        // WSL1 without binfmt_misc still resolves WslPowerShell.
        let wsl1 = LinuxEnvironmentSnapshot {
            proc_version: Some(String::from("4.4.0-19041-Microsoft")),
            wsl_powershell_path: Some(PathBuf::from("/mnt/c/Windows/System32/powershell.exe")),
            ..LinuxEnvironmentSnapshot::default()
        };
        assert!(matches!(
            resolve_backend(ClipboardHostPlatform::Linux, &wsl1).expect("wsl1"),
            ClipboardBackend::WslPowerShell { .. }
        ));
    }
}
