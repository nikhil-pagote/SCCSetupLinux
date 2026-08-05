//! Root-side command loop launched via `pkexec scc-lcd-settings --helper`.
//! Reads a single fixed request (apply settings), writes the config atomically
//! and restarts the service. No arbitrary command execution.

use crate::config::{self, Settings};
use std::io::{self, BufRead, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

fn write_atomic(path: &Path, contents: &str) -> Result<(), String> {
    let dir = path.parent().ok_or("config path has no parent")?;
    let name = path.file_name().ok_or("config path has no file name")?;
    let tmp = dir.join(format!(".{}.tmp", name.to_string_lossy()));
    std::fs::write(&tmp, contents).map_err(|e| format!("write temp: {e}"))?;
    std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o644))
        .map_err(|e| format!("chmod temp: {e}"))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("rename: {e}"))?;
    Ok(())
}

pub fn apply(
    s: &Settings,
    path: &Path,
    restart: impl Fn() -> Result<(), String>,
) -> Result<(), String> {
    let current = std::fs::read_to_string(path).unwrap_or_default();
    let updated = config::apply_to_config(&current, s);
    write_atomic(path, &updated)?;
    restart()
}

fn restart_service() -> Result<(), String> {
    let status = Command::new("systemctl")
        .args(["restart", config::SERVICE])
        .status()
        .map_err(|e| format!("spawn systemctl: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("systemctl restart failed ({status})"))
    }
}

pub fn run() -> ! {
    let stdin = io::stdin();
    let mut out = io::stdout();
    // Readiness handshake: the GUI waits for this line to know auth succeeded.
    writeln!(out, "READY").ok();
    out.flush().ok();

    let mut block = String::new();
    let mut in_block = false;
    for line in stdin.lock().lines() {
        let line = match line {
            Ok(l) => l,
            Err(_) => std::process::exit(0),
        };
        match line.trim() {
            "APPLY" => {
                block.clear();
                in_block = true;
            }
            "END" if in_block => {
                in_block = false;
                let resp = match config::decode_request(&block) {
                    Ok(s) => match apply(&s, Path::new(config::CONFIG_PATH), restart_service) {
                        Ok(()) => "OK".to_string(),
                        Err(e) => format!("ERR {e}"),
                    },
                    Err(e) => format!("ERR {e}"),
                };
                writeln!(out, "{resp}").ok();
                out.flush().ok();
            }
            _ if in_block => {
                block.push_str(&line);
                block.push('\n');
            }
            _ => {}
        }
    }
    std::process::exit(0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Location;
    use std::cell::Cell;

    #[test]
    fn apply_writes_config_and_calls_restart() {
        let dir = std::env::temp_dir().join(format!("scc-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("scc-lcd");
        std::fs::write(&path, "# hi\nOW_LOCATION=old\nATOMMAN_WEATHER_REFRESH=600\n").unwrap();

        let restarted = Cell::new(false);
        let s = Settings { location: Location::Coords(1.0, 2.0), refresh: 300 };
        apply(&s, &path, || {
            restarted.set(true);
            Ok(())
        })
        .unwrap();

        let written = std::fs::read_to_string(&path).unwrap();
        assert!(written.contains("# hi"));
        assert!(written.contains("OW_LOCATION=1,2"));
        assert!(written.contains("ATOMMAN_WEATHER_REFRESH=300"));
        assert!(restarted.get());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn apply_propagates_restart_error() {
        let dir = std::env::temp_dir().join(format!("scc-test-err-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("scc-lcd");
        std::fs::write(&path, "").unwrap();
        let s = Settings { location: Location::Off, refresh: 600 };
        let r = apply(&s, &path, || Err("boom".into()));
        assert_eq!(r, Err("boom".into()));
        std::fs::remove_dir_all(&dir).ok();
    }
}
