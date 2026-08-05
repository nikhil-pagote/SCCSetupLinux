# scc-lcd-settings GUI Manager Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ship an optional pure-Rust GUI that manages the scc-lcd-daemon's weather config (location, refresh) and restarts its service, as a separate `.deb`.

**Architecture:** A standalone crate at `manager/` in the same repo. One binary with two modes: an `egui` GUI (runs as the user) and a `--helper` mode (runs as root via `pkexec`). The GUI spawns the helper once at startup (single password prompt), then sends it the desired settings over a stdin/stdout line protocol; the helper writes `/etc/default/scc-lcd` atomically and restarts `sccs-lcd.service`. The daemon is untouched.

**Tech Stack:** Rust (edition 2024), `eframe`/`egui` 0.36, `pkexec` (polkit), shell-outs to `curl`/`systemctl`/`dpkg-query`.

## Global Constraints

- Manager crate lives at `manager/` with its **own `Cargo.toml` and `Cargo.lock`** — NOT a Cargo workspace member. `eframe` must never appear in the daemon's lockfile.
- **The daemon crate is not modified by any task in this plan.**
- Config file path: `/etc/default/scc-lcd`. Service: `sccs-lcd.service`. Managed keys ONLY: `OW_LOCATION`, `ATOMMAN_WEATHER_REFRESH`.
- Config writes **preserve all other lines and comments** (set-or-replace individual keys), and are **atomic** (temp file in same dir + `rename`, mode `0644`).
- The helper accepts only a fixed request (apply settings + restart); it never runs arbitrary commands and validates every value.
- Pure Rust, no desktop-toolkit deps (no GTK/Qt/zenity). Runs on X11 or Wayland.
- `eframe = "0.36"`, edition `2024`, release profile `opt-level="z"`, `lto=true`, `strip=true` (mirror the daemon).
- The manager `.deb` `Depends: scc-lcd-daemon, libc6`; `Recommends: policykit-1, curl`.
- Commit after each task. Do not push (user pushes/releases explicitly).

---

### Task 1: Crate scaffold + config module (pure logic, unit-tested)

**Files:**
- Create: `manager/Cargo.toml`
- Create: `manager/src/main.rs` (mode dispatch stub)
- Create: `manager/src/config.rs`
- Create: `manager/.gitignore`

**Interfaces:**
- Produces (used by Tasks 2–4):
  - `pub enum Location { Auto, City(String), Coords(f64, f64), Off }`
  - `pub struct Settings { pub location: Location, pub refresh: u32 }`
  - `pub const DEFAULT_REFRESH: u32 = 600;`
  - `pub const CONFIG_PATH: &str = "/etc/default/scc-lcd";`
  - `pub const SERVICE: &str = "sccs-lcd.service";`
  - `pub fn parse(contents: &str) -> Settings`
  - `pub fn validate_coords(s: &str) -> Result<(f64, f64), String>`
  - `pub fn apply_to_config(contents: &str, s: &Settings) -> String`
  - `pub fn encode_request(s: &Settings) -> String`
  - `pub fn decode_request(block: &str) -> Result<Settings, String>`

- [ ] **Step 1: Create `manager/Cargo.toml`**

```toml
[package]
name = "scc-lcd-settings"
version = "0.1.0"
edition = "2024"
license = "MIT"

[[bin]]
name = "scc-lcd-settings"
path = "src/main.rs"

[dependencies]
eframe = "0.36"

[profile.release]
opt-level = "z"
lto = true
strip = true
```

- [ ] **Step 2: Create `manager/.gitignore`**

```
/target
```

- [ ] **Step 3: Create `manager/src/main.rs` (stub dispatch)**

```rust
mod config;

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("--helper") => eprintln!("helper mode not implemented yet"),
        _ => eprintln!("gui mode not implemented yet"),
    }
}
```

- [ ] **Step 4: Write the failing tests in `manager/src/config.rs`**

```rust
//! Pure config logic: parse /etc/default/scc-lcd, map the GUI's Settings onto
//! its two managed keys while preserving every other line, and (de)serialize a
//! Settings value for the GUI<->helper pipe.

#[derive(Debug, Clone, PartialEq)]
pub enum Location {
    Auto,
    City(String),
    Coords(f64, f64),
    Off,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub location: Location,
    pub refresh: u32,
}

pub const DEFAULT_REFRESH: u32 = 600;
pub const CONFIG_PATH: &str = "/etc/default/scc-lcd";
pub const SERVICE: &str = "sccs-lcd.service";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_reads_active_keys_ignoring_comments() {
        let c = "# comment\n#OW_LOCATION=off\nOW_LOCATION=52.04,-0.76\nATOMMAN_WEATHER_REFRESH=300\n";
        let s = parse(c);
        assert_eq!(s.location, Location::Coords(52.04, -0.76));
        assert_eq!(s.refresh, 300);
    }

    #[test]
    fn parse_defaults_when_absent() {
        let s = parse("# nothing here\n");
        assert_eq!(s.location, Location::Auto);
        assert_eq!(s.refresh, DEFAULT_REFRESH);
    }

    #[test]
    fn parse_off_and_city() {
        assert_eq!(parse("OW_LOCATION=off\n").location, Location::Off);
        assert_eq!(parse("OW_LOCATION=Denver,US\n").location, Location::City("Denver,US".into()));
    }

    #[test]
    fn validate_coords_ok_and_range() {
        assert_eq!(validate_coords("52.04,-0.76").unwrap(), (52.04, -0.76));
        assert!(validate_coords("91,0").is_err());
        assert!(validate_coords("nope").is_err());
    }

    #[test]
    fn apply_replaces_active_line_preserving_comments() {
        let c = "# keep me\nOW_LOCATION=old\nATOMMAN_WEATHER_REFRESH=600\n# tail\n";
        let s = Settings { location: Location::Coords(1.0, 2.0), refresh: 900 };
        let out = apply_to_config(c, &s);
        assert!(out.contains("# keep me"));
        assert!(out.contains("# tail"));
        assert!(out.contains("OW_LOCATION=1,2"));
        assert!(out.contains("ATOMMAN_WEATHER_REFRESH=900"));
        assert!(!out.contains("OW_LOCATION=old"));
    }

    #[test]
    fn apply_auto_comments_out_active_location() {
        let c = "OW_LOCATION=Denver\nATOMMAN_WEATHER_REFRESH=600\n";
        let out = apply_to_config(c, &Settings { location: Location::Auto, refresh: 600 });
        assert!(out.contains("#OW_LOCATION=Denver"));
        assert!(!out.lines().any(|l| l.trim() == "OW_LOCATION=Denver"));
    }

    #[test]
    fn apply_appends_when_absent() {
        let out = apply_to_config("# empty\n", &Settings { location: Location::Off, refresh: 120 });
        assert!(out.contains("OW_LOCATION=off"));
        assert!(out.contains("ATOMMAN_WEATHER_REFRESH=120"));
    }

    #[test]
    fn request_roundtrips() {
        for loc in [Location::Auto, Location::Off, Location::City("Milton Keynes".into()), Location::Coords(52.04, -0.76)] {
            let s = Settings { location: loc, refresh: 600 };
            let decoded = decode_request(&encode_request(&s)).unwrap();
            assert_eq!(decoded, s);
        }
    }

    #[test]
    fn decode_rejects_bad_coords() {
        assert!(decode_request("APPLY\nlocation=coords:91,0\nrefresh=600\nEND\n").is_err());
    }
}
```

- [ ] **Step 5: Run tests to verify they fail**

Run: `cargo test --manifest-path manager/Cargo.toml`
Expected: FAIL — `parse`, `validate_coords`, `apply_to_config`, `encode_request`, `decode_request` not defined.

- [ ] **Step 6: Implement the functions in `manager/src/config.rs`** (above the `#[cfg(test)]` block)

```rust
pub fn parse(contents: &str) -> Settings {
    let mut location = Location::Auto;
    let mut refresh = DEFAULT_REFRESH;
    for line in contents.lines() {
        let line = line.trim();
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        if let Some(v) = line.strip_prefix("OW_LOCATION=") {
            location = parse_location(v.trim());
        } else if let Some(v) = line.strip_prefix("ATOMMAN_WEATHER_REFRESH=") {
            if let Ok(n) = v.trim().parse::<u32>() {
                refresh = n;
            }
        }
    }
    Settings { location, refresh }
}

fn parse_location(v: &str) -> Location {
    let v = v.trim_matches('"').trim();
    match v.to_ascii_lowercase().as_str() {
        "off" | "none" => Location::Off,
        "" => Location::Auto,
        _ => {
            if let Some((a, b)) = v.split_once(',') {
                if let (Ok(lat), Ok(lon)) = (a.trim().parse::<f64>(), b.trim().parse::<f64>()) {
                    return Location::Coords(lat, lon);
                }
            }
            Location::City(v.to_string())
        }
    }
}

pub fn validate_coords(s: &str) -> Result<(f64, f64), String> {
    let (a, b) = s.split_once(',').ok_or("expected 'lat,lon'")?;
    let lat: f64 = a.trim().parse().map_err(|_| "latitude is not a number".to_string())?;
    let lon: f64 = b.trim().parse().map_err(|_| "longitude is not a number".to_string())?;
    if !(-90.0..=90.0).contains(&lat) {
        return Err("latitude out of range (-90..90)".into());
    }
    if !(-180.0..=180.0).contains(&lon) {
        return Err("longitude out of range (-180..180)".into());
    }
    Ok((lat, lon))
}

fn is_active_assignment(line: &str, key: &str) -> bool {
    line.trim_start()
        .strip_prefix(key)
        .is_some_and(|r| r.starts_with('='))
}

fn is_any_assignment(line: &str, key: &str) -> bool {
    line.trim_start()
        .trim_start_matches('#')
        .trim_start()
        .strip_prefix(key)
        .is_some_and(|r| r.starts_with('='))
}

fn finish(lines: Vec<String>, original: &str) -> String {
    let mut s = lines.join("\n");
    if original.ends_with('\n') {
        s.push('\n');
    }
    s
}

fn set_or_replace_key(contents: &str, key: &str, value: &str) -> String {
    let mut out = Vec::new();
    let mut done = false;
    for line in contents.lines() {
        if !done && is_any_assignment(line, key) {
            out.push(format!("{key}={value}"));
            done = true;
        } else {
            out.push(line.to_string());
        }
    }
    if !done {
        out.push(format!("{key}={value}"));
    }
    finish(out, contents)
}

fn unset_key(contents: &str, key: &str) -> String {
    let mut out = Vec::new();
    for line in contents.lines() {
        if is_active_assignment(line, key) {
            out.push(format!("#{line}"));
        } else {
            out.push(line.to_string());
        }
    }
    finish(out, contents)
}

pub fn apply_to_config(contents: &str, s: &Settings) -> String {
    let c = match &s.location {
        Location::Auto => unset_key(contents, "OW_LOCATION"),
        Location::Off => set_or_replace_key(contents, "OW_LOCATION", "off"),
        Location::City(name) => set_or_replace_key(contents, "OW_LOCATION", name),
        Location::Coords(lat, lon) => {
            set_or_replace_key(contents, "OW_LOCATION", &format!("{lat},{lon}"))
        }
    };
    set_or_replace_key(&c, "ATOMMAN_WEATHER_REFRESH", &s.refresh.to_string())
}

pub fn encode_request(s: &Settings) -> String {
    let loc = match &s.location {
        Location::Auto => "auto".to_string(),
        Location::Off => "off".to_string(),
        Location::City(n) => format!("city:{n}"),
        Location::Coords(lat, lon) => format!("coords:{lat},{lon}"),
    };
    format!("APPLY\nlocation={loc}\nrefresh={}\nEND\n", s.refresh)
}

pub fn decode_request(block: &str) -> Result<Settings, String> {
    let mut location = None;
    let mut refresh = None;
    for line in block.lines() {
        if let Some(v) = line.strip_prefix("location=") {
            location = Some(if v == "auto" {
                Location::Auto
            } else if v == "off" {
                Location::Off
            } else if let Some(name) = v.strip_prefix("city:") {
                if name.is_empty() {
                    return Err("empty city".into());
                }
                Location::City(name.to_string())
            } else if let Some(c) = v.strip_prefix("coords:") {
                let (lat, lon) = validate_coords(c)?;
                Location::Coords(lat, lon)
            } else {
                return Err(format!("bad location: {v}"));
            });
        } else if let Some(v) = line.strip_prefix("refresh=") {
            refresh = Some(v.parse::<u32>().map_err(|_| "bad refresh".to_string())?);
        }
    }
    Ok(Settings {
        location: location.ok_or("missing location")?,
        refresh: refresh.ok_or("missing refresh")?,
    })
}
```

- [ ] **Step 7: Add `mod config;` is already in main.rs; run tests to verify they pass**

Run: `cargo test --manifest-path manager/Cargo.toml`
Expected: PASS (all config tests). Then `cargo build --manifest-path manager/Cargo.toml` compiles the stub binary.

- [ ] **Step 8: Commit**

```bash
git add manager/Cargo.toml manager/Cargo.lock manager/.gitignore manager/src/main.rs manager/src/config.rs
git commit -m "settings: scaffold manager crate + config logic"
```

---

### Task 2: Privileged helper mode

**Files:**
- Create: `manager/src/helper.rs`
- Modify: `manager/src/main.rs` (wire `--helper` to `helper::run`)

**Interfaces:**
- Consumes: `config::{Settings, decode_request, apply_to_config, CONFIG_PATH, SERVICE}`
- Produces (used by Task 4):
  - `pub fn run() -> !` — prints `READY`, then loops: read one `APPLY..END` block from stdin, apply, print `OK` or `ERR <msg>`.
  - `pub fn apply(s: &config::Settings, path: &std::path::Path, restart: impl Fn() -> Result<(), String>) -> Result<(), String>`

- [ ] **Step 1: Write the failing test in `manager/src/helper.rs`**

```rust
//! Root-side command loop launched via `pkexec scc-lcd-settings --helper`.
//! Reads a single fixed request (apply settings), writes the config atomically
//! and restarts the service. No arbitrary command execution.

use crate::config::{self, Settings};
use std::io::{self, BufRead, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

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
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test --manifest-path manager/Cargo.toml apply_`
Expected: FAIL — `apply` not defined.

- [ ] **Step 3: Implement `manager/src/helper.rs`** (above the test module)

```rust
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
```

- [ ] **Step 4: Wire `--helper` in `manager/src/main.rs`**

```rust
mod config;
mod helper;

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("--helper") => helper::run(),
        _ => eprintln!("gui mode not implemented yet"),
    }
}
```

- [ ] **Step 5: Run tests to verify they pass**

Run: `cargo test --manifest-path manager/Cargo.toml`
Expected: PASS (config + helper tests).

- [ ] **Step 6: Commit**

```bash
git add manager/src/helper.rs manager/src/main.rs
git commit -m "settings: privileged helper mode (apply + restart)"
```

---

### Task 3: Geocode + service status (shell-outs)

**Files:**
- Create: `manager/src/geocode.rs`
- Modify: `manager/src/main.rs` (add `mod geocode;`)

**Interfaces:**
- Produces (used by Task 4):
  - `pub struct Geo { pub name: String, pub country: String, pub lat: f64, pub lon: f64 }`
  - `pub fn geocode(city: &str) -> Result<Geo, String>`
  - `pub fn service_active() -> bool`
  - `pub fn daemon_version() -> Option<String>`

- [ ] **Step 1: Write the failing test in `manager/src/geocode.rs`**

```rust
//! Open-Meteo geocoding and service status, via curl/systemctl/dpkg-query --
//! matching the daemon's shell-out style (no HTTP or systemd Rust crates).

use std::process::Command;

const UA: &str = concat!(
    "scc-lcd-settings/",
    env!("CARGO_PKG_VERSION"),
    " (github.com/nikhil-pagote/SCCSetupLinux)"
);

#[derive(Debug, PartialEq)]
pub struct Geo {
    pub name: String,
    pub country: String,
    pub lat: f64,
    pub lon: f64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_geocode_extracts_first_result() {
        let json = r#"{"results":[{"id":1,"name":"Milton Keynes","latitude":52.04,"longitude":-0.76,"country":"United Kingdom"}]}"#;
        let g = parse_geocode(json).unwrap();
        assert_eq!(g.name, "Milton Keynes");
        assert_eq!(g.country, "United Kingdom");
        assert_eq!((g.lat, g.lon), (52.04, -0.76));
    }

    #[test]
    fn parse_geocode_none_when_empty() {
        assert!(parse_geocode(r#"{"generationtime_ms":0.1}"#).is_none());
    }
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test --manifest-path manager/Cargo.toml parse_geocode`
Expected: FAIL — `parse_geocode` not defined.

- [ ] **Step 3: Implement `manager/src/geocode.rs`** (above the test module)

```rust
fn json_str(hay: &str, key: &str) -> Option<String> {
    let i = hay.find(key)? + key.len();
    let rest = hay[i..].trim_start();
    let rest = rest.strip_prefix('"')?;
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

fn json_num(hay: &str, key: &str) -> Option<f64> {
    let i = hay.find(key)? + key.len();
    let rest = hay[i..].trim_start();
    let end = rest
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == '+' || c == 'e' || c == 'E'))
        .unwrap_or(rest.len());
    rest[..end].parse().ok()
}

fn parse_geocode(json: &str) -> Option<Geo> {
    let start = json.find("\"results\":")?;
    let s = &json[start..];
    Some(Geo {
        name: json_str(s, "\"name\":")?,
        country: json_str(s, "\"country\":").unwrap_or_default(),
        lat: json_num(s, "\"latitude\":")?,
        lon: json_num(s, "\"longitude\":")?,
    })
}

pub fn geocode(city: &str) -> Result<Geo, String> {
    let out = Command::new("curl")
        .args([
            "-sG",
            "--connect-timeout",
            "3",
            "--max-time",
            "5",
            "-A",
            UA,
            "--data-urlencode",
            &format!("name={city}"),
            "--data",
            "count=1",
            "https://geocoding-api.open-meteo.com/v1/search",
        ])
        .output()
        .map_err(|e| format!("spawn curl: {e}"))?;
    if !out.status.success() {
        return Err("geocoding request failed".into());
    }
    let body = String::from_utf8_lossy(&out.stdout);
    parse_geocode(&body).ok_or_else(|| format!("no match for '{city}'"))
}

pub fn service_active() -> bool {
    Command::new("systemctl")
        .args(["is-active", "--quiet", crate::config::SERVICE])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

pub fn daemon_version() -> Option<String> {
    let out = Command::new("dpkg-query")
        .args(["-W", "-f=${Version}", "scc-lcd-daemon"])
        .output()
        .ok()?;
    if out.status.success() {
        let v = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (!v.is_empty()).then_some(v)
    } else {
        None
    }
}
```

- [ ] **Step 4: Add `mod geocode;` to `manager/src/main.rs`**

Add the line `mod geocode;` beneath `mod helper;`. (It will be unused until Task 4; add `#[allow(dead_code)]` is not needed because the GUI stub compiles it as a module — if the compiler warns about unused functions, that is acceptable and resolved in Task 4.)

- [ ] **Step 5: Run tests to verify they pass**

Run: `cargo test --manifest-path manager/Cargo.toml`
Expected: PASS.

- [ ] **Step 6: Commit**

```bash
git add manager/src/geocode.rs manager/src/main.rs
git commit -m "settings: geocode + service status helpers"
```

---

### Task 4: egui GUI + privileged-session client

**Files:**
- Create: `manager/src/gui.rs`
- Modify: `manager/src/main.rs` (wire GUI mode to `gui::run`)

**Interfaces:**
- Consumes: `config::{Settings, Location, parse, validate_coords, encode_request, CONFIG_PATH}`, `helper` (none directly), `geocode::{geocode, Geo, service_active, daemon_version}`.
- Produces: `pub fn run()` — the GUI entry point.

**Note:** GUI rendering is verified manually (no unit test asserts pixels). The testable pieces (config, request encoding, geocode parsing) are already covered by Tasks 1–3.

- [ ] **Step 1: Implement the privileged-session client in `manager/src/gui.rs`**

```rust
//! egui management GUI. Runs unprivileged; at startup it spawns the root helper
//! via pkexec (one password prompt) and thereafter applies settings by sending
//! the helper a request over its stdin. Wayland-safe: the window is never root.

use crate::config::{self, Location, Settings};
use crate::geocode;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

/// A running, already-authenticated root helper.
struct Session {
    _child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl Session {
    /// Spawn `pkexec <self> --helper`. Blocks until the helper prints READY
    /// (auth succeeded) or the process ends (auth cancelled -> None).
    fn start() -> Option<Session> {
        let exe = std::env::current_exe().ok()?;
        let mut child = Command::new("pkexec")
            .arg(exe)
            .arg("--helper")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .ok()?;
        let stdin = child.stdin.take()?;
        let mut stdout = BufReader::new(child.stdout.take()?);
        let mut line = String::new();
        if stdout.read_line(&mut line).ok()? == 0 || line.trim() != "READY" {
            return None;
        }
        Some(Session { _child: child, stdin, stdout })
    }

    fn apply(&mut self, s: &Settings) -> Result<(), String> {
        self.stdin
            .write_all(config::encode_request(s).as_bytes())
            .map_err(|e| format!("send: {e}"))?;
        self.stdin.flush().map_err(|e| format!("flush: {e}"))?;
        let mut resp = String::new();
        self.stdout
            .read_line(&mut resp)
            .map_err(|e| format!("recv: {e}"))?;
        let resp = resp.trim();
        if resp == "OK" {
            Ok(())
        } else {
            Err(resp.strip_prefix("ERR ").unwrap_or(resp).to_string())
        }
    }
}
```

- [ ] **Step 2: Implement the app state + form in `manager/src/gui.rs`** (append)

```rust
#[derive(PartialEq, Clone, Copy)]
enum Mode {
    Auto,
    City,
    Coords,
    Off,
}

struct App {
    session: Option<Session>,
    mode: Mode,
    city: String,
    coords: String,
    refresh: String,
    resolved: Option<geocode::Geo>,
    status: String,
    service_active: bool,
    version: String,
}

impl App {
    fn new(session: Option<Session>) -> Self {
        let current = std::fs::read_to_string(config::CONFIG_PATH).unwrap_or_default();
        let s = config::parse(&current);
        let (mode, city, coords) = match &s.location {
            Location::Auto => (Mode::Auto, String::new(), String::new()),
            Location::Off => (Mode::Off, String::new(), String::new()),
            Location::City(n) => (Mode::City, n.clone(), String::new()),
            Location::Coords(a, b) => (Mode::Coords, String::new(), format!("{a},{b}")),
        };
        App {
            session,
            mode,
            city,
            coords,
            refresh: s.refresh.to_string(),
            resolved: None,
            status: if session_hint() { String::new() } else {
                "Read-only: authentication was not granted. Apply is disabled.".into()
            },
            service_active: geocode::service_active(),
            version: geocode::daemon_version().unwrap_or_else(|| "not installed".into()),
        }
    }

    /// Build a validated Settings from the form, or an error string.
    fn build(&self) -> Result<Settings, String> {
        let refresh: u32 = self.refresh.trim().parse().map_err(|_| "Refresh must be a whole number of seconds".to_string())?;
        if refresh == 0 {
            return Err("Refresh must be greater than 0".into());
        }
        let location = match self.mode {
            Mode::Auto => Location::Auto,
            Mode::Off => Location::Off,
            Mode::City => {
                let g = self.resolved.as_ref().ok_or("Click 'Look up' to resolve the city first")?;
                Location::Coords(g.lat, g.lon)
            }
            Mode::Coords => {
                let (lat, lon) = config::validate_coords(self.coords.trim())?;
                Location::Coords(lat, lon)
            }
        };
        Ok(Settings { location, refresh })
    }
}

fn session_hint() -> bool {
    // Placeholder overwritten in new(): real value comes from Option<Session>.
    true
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("SCC LCD Settings");
            ui.label(format!(
                "Daemon: {} · service {}",
                self.version,
                if self.service_active { "running" } else { "stopped" }
            ));
            ui.separator();

            ui.label("Weather location");
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.mode, Mode::Auto, "Auto (IP)");
                ui.selectable_value(&mut self.mode, Mode::City, "City");
                ui.selectable_value(&mut self.mode, Mode::Coords, "Lat, Lon");
                ui.selectable_value(&mut self.mode, Mode::Off, "Off");
            });

            match self.mode {
                Mode::City => {
                    ui.horizontal(|ui| {
                        ui.text_edit_singleline(&mut self.city);
                        if ui.button("Look up").clicked() {
                            match geocode::geocode(self.city.trim()) {
                                Ok(g) => {
                                    self.status = format!("Found: {}, {} ({}, {})", g.name, g.country, g.lat, g.lon);
                                    self.resolved = Some(g);
                                }
                                Err(e) => {
                                    self.status = e;
                                    self.resolved = None;
                                }
                            }
                        }
                    });
                }
                Mode::Coords => {
                    ui.text_edit_singleline(&mut self.coords);
                    ui.label("Format: lat,lon  e.g. 52.04,-0.76");
                }
                _ => {}
            }

            ui.separator();
            ui.horizontal(|ui| {
                ui.label("Refresh (seconds):");
                ui.text_edit_singleline(&mut self.refresh);
            });

            ui.separator();
            let can_apply = self.session.is_some();
            ui.add_enabled_ui(can_apply, |ui| {
                if ui.button("Apply & restart").clicked() {
                    match self.build() {
                        Ok(s) => {
                            let session = self.session.as_mut().unwrap();
                            match session.apply(&s) {
                                Ok(()) => {
                                    self.service_active = geocode::service_active();
                                    self.status = "Applied and restarted.".into();
                                }
                                Err(e) => self.status = format!("Apply failed: {e}"),
                            }
                        }
                        Err(e) => self.status = e,
                    }
                }
            });
            if !can_apply {
                ui.label("Run with authentication to apply. Or edit /etc/default/scc-lcd and run: sudo systemctl restart sccs-lcd.service");
            }

            if !self.status.is_empty() {
                ui.separator();
                ui.label(&self.status);
            }
        });
    }
}
```

- [ ] **Step 2a: Fix the `session_hint` shortcut**

Replace the `status:` initializer in `App::new` so it uses the real session presence instead of the `session_hint()` placeholder, and delete the `session_hint` function:

```rust
        let read_only = session.is_none();
        App {
            session,
            // ...unchanged fields...
            status: if read_only {
                "Read-only: authentication was not granted. Apply is disabled.".into()
            } else {
                String::new()
            },
            // ...unchanged fields...
        }
```

(Order the struct fields so `session` is moved into the struct after `read_only` is computed. Remove the `fn session_hint`.)

- [ ] **Step 3: Implement `run()` in `manager/src/gui.rs`** (append)

```rust
pub fn run() {
    if std::env::var_os("DISPLAY").is_none() && std::env::var_os("WAYLAND_DISPLAY").is_none() {
        eprintln!(
            "scc-lcd-settings: no graphical display detected.\n\
             Edit /etc/default/scc-lcd and run: sudo systemctl restart sccs-lcd.service"
        );
        std::process::exit(1);
    }

    // One password prompt at startup; None if cancelled -> read-only GUI.
    let session = Session::start();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([420.0, 360.0]),
        ..Default::default()
    };
    let _ = eframe::run_native(
        "SCC LCD Settings",
        options,
        Box::new(|_cc| Ok(Box::new(App::new(session)))),
    );
}
```

- [ ] **Step 4: Wire GUI mode in `manager/src/main.rs`**

```rust
mod config;
mod geocode;
mod gui;
mod helper;

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("--helper") => helper::run(),
        _ => gui::run(),
    }
}
```

- [ ] **Step 5: Build (add `egui` import path)**

`eframe` re-exports `egui`. Ensure `gui.rs` refers to it as `egui::...` (eframe exposes `eframe::egui`); add `use eframe::egui;` at the top of `gui.rs` if the bare `egui::` path does not resolve.

Run: `cargo build --manifest-path manager/Cargo.toml`
Expected: compiles. Then `cargo test --manifest-path manager/Cargo.toml` still PASS.

- [ ] **Step 6: Manual verification**

Run: `cargo run --manifest-path manager/Cargo.toml`
Expected: a polkit password prompt appears, then the window opens. Choose "City", type "Milton Keynes", click "Look up" → shows resolved coords. Click "Apply & restart" → status "Applied and restarted." Verify:
```bash
grep OW_LOCATION /etc/default/scc-lcd
systemctl show sccs-lcd.service -p ActiveEnterTimestamp
```
Also cancel the password prompt once and confirm the window still opens read-only with Apply disabled.

- [ ] **Step 7: Commit**

```bash
git add manager/src/gui.rs manager/src/main.rs
git commit -m "settings: egui GUI + pkexec privileged session"
```

---

### Task 5: Packaging (.deb, .desktop, polkit, build script)

**Files:**
- Create: `manager/packaging/control.in`
- Create: `manager/packaging/scc-lcd-settings.desktop`
- Create: `manager/packaging/com.github.nikhil_pagote.scc-lcd-settings.policy`
- Create: `manager/tools/build-deb.sh`

**Interfaces:** none (build artifact).

- [ ] **Step 1: Create `manager/packaging/control.in`**

```
Package: scc-lcd-settings
Version: @VERSION@
Section: utils
Priority: optional
Architecture: amd64
Maintainer: Nikhil Pagote <nikhil.pagote@gmail.com>
Depends: scc-lcd-daemon, libc6
Recommends: policykit-1, curl
Description: GUI manager for the SCC front-panel LCD daemon
 An optional graphical settings manager for scc-lcd-daemon. Pick the weather
 location (auto, city, or coordinates) and refresh interval, and restart the
 service to apply -- without hand-editing the system config file.
 .
 Pure Rust (egui), independent of any desktop environment. The daemon runs
 headless without this package; install it only where you want a GUI.
```

- [ ] **Step 2: Create `manager/packaging/scc-lcd-settings.desktop`**

```
[Desktop Entry]
Type=Application
Name=SCC LCD Settings
Comment=Configure the SCC front-panel LCD daemon
Exec=scc-lcd-settings
Terminal=false
Categories=Settings;HardwareSettings;
Keywords=SCC;LCD;AtomMan;Minisforum;weather;
```

- [ ] **Step 3: Create `manager/packaging/com.github.nikhil_pagote.scc-lcd-settings.policy`**

```xml
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE policyconfig PUBLIC "-//freedesktop//DTD PolicyKit Policy Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/PolicyKit/1.0/policyconfig.dtd">
<policyconfig>
  <action id="com.github.nikhil_pagote.scc-lcd-settings.manage">
    <description>Manage the SCC LCD service</description>
    <message>Authentication is required to change SCC LCD settings and restart the service</message>
    <defaults>
      <allow_any>auth_admin</allow_any>
      <allow_inactive>auth_admin</allow_inactive>
      <allow_active>auth_admin_keep</allow_active>
    </defaults>
    <annotate key="org.freedesktop.policykit.exec.path">/usr/bin/scc-lcd-settings</annotate>
    <annotate key="org.freedesktop.policykit.exec.allow_gui">true</annotate>
  </action>
</policyconfig>
```

- [ ] **Step 4: Create `manager/tools/build-deb.sh`**

```bash
#!/bin/bash
# Build the release binary and wrap it in a .deb. Mirrors the daemon's script.
# Version comes from Cargo.toml so there is one source of truth.
set -euo pipefail

SRC="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"   # manager/
OUT="$(cd "$SRC/../.." && pwd)"                           # repo parent (with the daemon .deb)
PKG="$SRC/pkg"

VERSION=$(grep -m1 '^version' "$SRC/Cargo.toml" | cut -d'"' -f2)
DEB="$OUT/scc-lcd-settings_${VERSION}_amd64.deb"

echo "building scc-lcd-settings $VERSION"
cargo build --release --manifest-path "$SRC/Cargo.toml"
cargo test --release --manifest-path "$SRC/Cargo.toml"

rm -rf "$PKG"
mkdir -p "$PKG/DEBIAN" "$PKG/usr/bin" \
         "$PKG/usr/share/applications" \
         "$PKG/usr/share/polkit-1/actions"

install -m 755 "$SRC/target/release/scc-lcd-settings" "$PKG/usr/bin/scc-lcd-settings"
install -m 644 "$SRC/packaging/scc-lcd-settings.desktop" \
        "$PKG/usr/share/applications/scc-lcd-settings.desktop"
install -m 644 "$SRC/packaging/com.github.nikhil_pagote.scc-lcd-settings.policy" \
        "$PKG/usr/share/polkit-1/actions/com.github.nikhil_pagote.scc-lcd-settings.policy"

sed "s/@VERSION@/$VERSION/" "$SRC/packaging/control.in" > "$PKG/DEBIAN/control"

rm -f "$OUT"/scc-lcd-settings_*.deb
fakeroot dpkg-deb --build --root-owner-group "$PKG" "$DEB" >/dev/null
rm -rf "$PKG"

echo "built $DEB"
echo "install with: sudo apt install $DEB"
```

- [ ] **Step 5: Make executable and build**

```bash
chmod +x manager/tools/build-deb.sh
bash manager/tools/build-deb.sh
```
Expected: builds, tests pass, prints `built .../scc-lcd-settings_0.1.0_amd64.deb`.

- [ ] **Step 6: Manual install verification**

```bash
sudo apt install ../scc-lcd-settings_0.1.0_amd64.deb
```
Expected: installs (pulls scc-lcd-daemon if not present). "SCC LCD Settings" appears in the app menu and launches with the polkit prompt.

- [ ] **Step 7: Commit**

```bash
git add manager/packaging manager/tools/build-deb.sh
git commit -m "settings: package as scc-lcd-settings .deb"
```

---

## Self-Review

**Spec coverage:**
- Separate `.deb`, `Depends: scc-lcd-daemon` → Task 5. ✓
- Own crate, own lockfile, not a workspace member → Task 1 (Cargo.toml, no root `[workspace]`). ✓
- egui/eframe → Tasks 1, 4. ✓
- Startup password prompt → persistent helper → apply w/o re-prompt → Tasks 2 (helper `run`/`READY`), 4 (`Session::start`/`apply`). ✓
- Wayland-safe (GUI unprivileged) → Task 4. ✓
- Location modes Auto/City/Coords/Off + geocode preview → Tasks 1 (mapping), 3 (geocode), 4 (form). ✓
- Refresh interval → Tasks 1, 4. ✓
- Set-or-replace keys preserving comments, atomic write → Tasks 1 (`apply_to_config`), 2 (`write_atomic`). ✓
- Constrained helper (fixed request only) → Task 2. ✓
- Read-only degraded mode + headless message → Task 4. ✓
- Status panel (active/version) → Tasks 3, 4. ✓
- polkit policy + .desktop → Task 5. ✓
- Daemon untouched → no task modifies daemon files. ✓
- °C/°F and SCC_LCD_PORT excluded → not present. ✓

**Placeholder scan:** Task 4 intentionally introduces then removes a `session_hint()` shim (Step 2 → Step 2a) to keep Step 2's code block self-contained; Step 2a is an explicit, coded fix, not a TODO. No other placeholders.

**Type consistency:** `Settings`/`Location` identical across Tasks 1–4. `Session::apply(&Settings)`, `encode_request(&Settings)`, `decode_request(&str)->Result<Settings>`, `geocode(&str)->Result<Geo>` names match across producers/consumers. ✓
