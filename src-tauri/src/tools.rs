use crate::models::{AppSettings, ToolInfo, ToolsStatus};
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
pub const CREATE_NO_WINDOW: u32 = 0x08000000;

pub fn configure_std_command(cmd: &mut Command) {
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    {
        let _ = cmd;
    }
}

pub fn configure_tokio_command(cmd: &mut tokio::process::Command) {
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    {
        let _ = cmd;
    }
}

/// Resolve an external tool binary by priority:
/// 1. Explicit user setting path
/// 2. Bundled `bin/` or `resources/bin/` next to the MetaStudio executable
/// 3. Standard Windows install locations (Chocolatey, Program Files)
/// 4. System PATH
pub fn resolve_tool_path(tool_name: &str, configured_path: &str) -> Option<PathBuf> {
    let trimmed = configured_path.trim();
    if !trimmed.is_empty() {
        let p = PathBuf::from(trimmed);
        if p.is_file() {
            return Some(p);
        }
    }

    let exe_name = if cfg!(windows) && !tool_name.ends_with(".exe") {
        format!("{tool_name}.exe")
    } else {
        tool_name.to_string()
    };

    if let Ok(current_exe) = std::env::current_exe() {
        if let Some(exe_dir) = current_exe.parent() {
            let candidates = [
                exe_dir.join(&exe_name),
                exe_dir.join("bin").join(&exe_name),
                exe_dir.join("resources").join("bin").join(&exe_name),
            ];
            for candidate in candidates {
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }

    if let Some(found) = find_in_path(&exe_name) {
        return Some(found);
    }

    #[cfg(windows)]
    {
        let mut standard_candidates = vec![
            PathBuf::from(r"C:\ProgramData\chocolatey\bin").join(&exe_name),
            PathBuf::from(r"C:\ffmpeg\bin").join(&exe_name),
            PathBuf::from(r"C:\Program Files\ffmpeg\bin").join(&exe_name),
            PathBuf::from(r"C:\Program Files\ExifTool").join(&exe_name),
        ];
        if tool_name.eq_ignore_ascii_case("exiftool") {
            standard_candidates.push(PathBuf::from(r"C:\ProgramData\chocolatey\lib\exiftool\tools\exiftool.exe"));
            standard_candidates.push(PathBuf::from(r"C:\Windows\exiftool.exe"));
        }
        for candidate in standard_candidates {
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    None
}

fn find_in_path(binary_name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(binary_name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

pub fn probe_tool(tool_name: &str, configured_path: &str) -> ToolInfo {
    let Some(resolved) = resolve_tool_path(tool_name, configured_path) else {
        return ToolInfo {
            name: tool_name.to_string(),
            available: false,
            resolved_path: None,
            version: None,
            error: Some(format!("{tool_name} was not found on PATH or configured path.")),
        };
    };

    let version_arg = if tool_name.eq_ignore_ascii_case("exiftool") {
        "-ver"
    } else {
        "-version"
    };

    let mut cmd = Command::new(&resolved);
    cmd.arg(version_arg);
    configure_std_command(&mut cmd);

    match cmd.output() {
        Ok(output) if output.status.success() => {
            let raw = String::from_utf8_lossy(&output.stdout);
            let first_line = raw.lines().next().unwrap_or("").trim().to_string();
            let version = if first_line.is_empty() {
                Some("Detected".to_string())
            } else {
                Some(first_line)
            };
            ToolInfo {
                name: tool_name.to_string(),
                available: true,
                resolved_path: Some(resolved.to_string_lossy().to_string()),
                version,
                error: None,
            }
        }
        Ok(output) => {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            ToolInfo {
                name: tool_name.to_string(),
                available: false,
                resolved_path: Some(resolved.to_string_lossy().to_string()),
                version: None,
                error: Some(if stderr.is_empty() {
                    format!("Exited with status {}", output.status)
                } else {
                    stderr
                }),
            }
        }
        Err(err) => ToolInfo {
            name: tool_name.to_string(),
            available: false,
            resolved_path: Some(resolved.to_string_lossy().to_string()),
            version: None,
            error: Some(format!("Failed to execute {}: {err}", Path::new(&resolved).display())),
        },
    }
}

pub fn check_all_tools(settings: &AppSettings) -> ToolsStatus {
    ToolsStatus {
        ffmpeg: probe_tool("ffmpeg", &settings.ffmpeg_path),
        ffprobe: probe_tool("ffprobe", &settings.ffprobe_path),
        exiftool: probe_tool("exiftool", &settings.exiftool_path),
    }
}
