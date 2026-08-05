//! egui management GUI. Runs unprivileged; at startup it spawns the root helper
//! via pkexec (one password prompt) and thereafter applies settings by sending
//! the helper a request over its stdin. Wayland-safe: the window is never root.

use crate::config::{self, Location, Settings};
use crate::geocode;
use eframe::egui;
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
        Some(Session {
            _child: child,
            stdin,
            stdout,
        })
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
        let read_only = session.is_none();
        App {
            session,
            mode,
            city,
            coords,
            refresh: s.refresh.to_string(),
            resolved: None,
            status: if read_only {
                "Read-only: authentication was not granted. Apply is disabled.".into()
            } else {
                String::new()
            },
            service_active: geocode::service_active(),
            version: geocode::daemon_version().unwrap_or_else(|| "not installed".into()),
        }
    }

    /// Build a validated Settings from the form, or an error string.
    fn build(&self) -> Result<Settings, String> {
        let refresh: u32 = self
            .refresh
            .trim()
            .parse()
            .map_err(|_| "Refresh must be a whole number of seconds".to_string())?;
        if refresh == 0 {
            return Err("Refresh must be greater than 0".into());
        }
        let location = match self.mode {
            Mode::Auto => Location::Auto,
            Mode::Off => Location::Off,
            Mode::City => {
                let g = self
                    .resolved
                    .as_ref()
                    .ok_or("Click 'Look up' to resolve the city first")?;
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

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| {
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
                        if ui.text_edit_singleline(&mut self.city).changed() {
                            // the resolved coords no longer match the typed city
                            self.resolved = None;
                        }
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
