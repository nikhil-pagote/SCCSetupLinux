# Design: `scc-lcd-settings` — a GUI manager for the daemon

**Date:** 2026-08-05
**Status:** Approved (pending written-spec review)
**Branch:** `feature/settings-gui-manager`

## Summary

A small, optional **management GUI** for `scc-lcd-daemon`. It is a *manager*, not
part of the app: it edits the daemon's config and controls its service. The
daemon is unchanged and continues to run headless from `/etc/default/scc-lcd`.

Delivered as a **separate `.deb`** so only people who want a GUI download it. The
core `scc-lcd-daemon` package stays exactly as it is today.

## Goals

- Let a user pin the weather location and refresh interval without hand-editing a
  root-owned file, and restart the service to apply — from a graphical app.
- Prevent the wrong-location problem: geocode a typed city name and show what it
  resolved to *before* saving.
- Pure Rust, independent of any desktop environment (X11 or Wayland, no
  GTK/Qt/zenity, no GNOME/KDE/COSMIC specifics).

## Non-goals (v1)

- **No daemon changes.** The daemon crate stays std+libc only and untouched.
- **No °C/°F toggle.** Deferred: the panel firmware likely hardcodes the `°C`
  glyph, so a unit switch needs a hardware-probe session first.
- No `SCC_LCD_PORT` editing (niche — stays a manual edit).
- No system-tray, no live "what the panel shows" preview, no persistent daemon
  reconfiguration protocol.

## Distribution & repo layout

- **Core:** `scc-lcd-daemon` `.deb` — unchanged.
- **Manager:** a standalone crate in this repo at `manager/`, with **its own
  `Cargo.toml` and `Cargo.lock`** (NOT a Cargo workspace member), so `egui`'s
  dependency tree never enters the daemon's lockfile. Builds
  `scc-lcd-settings_<ver>_amd64.deb`.
- The manager package declares **`Depends: scc-lcd-daemon`** (any version — the
  config keys are stable), plus `Recommends: policykit-1` (for `pkexec`) and
  `curl` (geocoding), reusing the shell-out style the daemon already uses.
- Manager version is independent of the daemon version.

## Toolkit

`egui` / `eframe`. Pure Rust, renders on X11 and Wayland with no desktop-toolkit
dependency. Chosen over `iced` for simplicity on a small settings form.

## Privilege model (the key decision)

Target UX: **launch → one password prompt → app loads → edit → Apply writes
config and restarts, with no second prompt.**

The user's desktop (COSMIC) is Wayland, where running a whole GUI as root often
cannot connect to the compositor. So we get the same UX without a root GUI:

1. On launch, the GUI (running as the normal user) spawns a **privileged helper**
   via `pkexec scc-lcd-settings --helper`. This is the single startup password
   prompt (polkit).
2. The helper runs as root and **stays alive for the session**, reading a tiny
   line-based command protocol on stdin and replying on stdout.
3. The GUI window itself stays unprivileged, so Wayland is happy.
4. **Apply** sends the helper a request; the helper writes the config and restarts
   the service. No re-prompt.

**Helper is a constrained privilege boundary.** It hardcodes the file path
(`/etc/default/scc-lcd`) and service name (`sccs-lcd.service`) and accepts only:
- `SET OW_LOCATION <validated-value>` / `UNSET OW_LOCATION`
- `SET ATOMMAN_WEATHER_REFRESH <positive-int>`
- `RESTART`
It never executes arbitrary commands and validates every value before writing.

**Degraded mode:** if elevation is cancelled or `pkexec` is absent, the GUI still
loads **read-only** — fields populated from the config, **Apply disabled**, and
the equivalent `sudo` command shown so the user can apply manually. This mirrors
the daemon's "degrade gracefully" convention.

Optional polish: ship a `polkit` `.policy` action so the prompt reads
"Authentication is required to manage the SCC LCD service" instead of the generic
pkexec text. Not required for function.

## Settings (v1)

- **Location mode:** Auto (IP) / City name / Lat,Lon / Off.
  - City → geocode via Open-Meteo's keyless geocoder (shell out to `curl`, same
    as the daemon) and show "Found: <name>, <country> (<lat>, <lon>)" for
    confirmation before it can be applied.
  - Lat,Lon → validate both parse as numbers in range.
- **Refresh interval:** positive integer seconds (default 600).
- **Status panel:** service active/inactive (via `systemctl is-active`) and
  installed daemon version.

### Location mode → config representation

| Mode    | `/etc/default/scc-lcd` result                     |
|---------|---------------------------------------------------|
| Auto    | no active `OW_LOCATION` line (commented/removed)  |
| City    | `OW_LOCATION=<city>`                               |
| Lat,Lon | `OW_LOCATION=<lat>,<lon>`                          |
| Off     | `OW_LOCATION=off`                                  |
| Refresh | `ATOMMAN_WEATHER_REFRESH=<n>`                      |

## Config file handling

- **Read** (unprivileged): parse the two managed keys, ignoring comments;
  pre-fill the form.
- **Write** (helper, root): **set-or-replace individual keys, preserving all
  other lines and comments.** For each managed key, replace an existing line
  (whether active or commented) in place, else append. Write atomically
  (temp file in the same dir + `rename`) as `root:root 0644`. The file is a dpkg
  conffile; user edits are expected and supported.

## Components

- `manager/src/main.rs` — entry point; dispatches to GUI mode or `--helper` mode.
- `manager/src/config.rs` — pure logic: parse config, set-or-replace-key
  transform, lat/lon and refresh validation, location-mode ↔ config mapping.
  **Unit-tested, no root, no display.**
- `manager/src/helper.rs` — root command loop; hardcoded path/service; validates
  and applies; atomic write; `systemctl restart`.
- `manager/src/gui.rs` — egui form, status panel, geocode preview, Apply.
- `manager/src/geocode.rs` — shell out to `curl` for Open-Meteo geocoding +
  `systemctl` for status (mirrors the daemon's approach).

## Data flow (Apply)

```
GUI (user)                         Helper (root, started at launch via pkexec)
  build desired keys  ──stdin──▶   validate each key
                                   atomic-write /etc/default/scc-lcd
                                   systemctl restart sccs-lcd.service
  show result         ◀──stdout──  OK | ERR <message>
```

## Error handling

- Elevation denied/absent → read-only mode (above).
- Geocode returns no result / network error → inline "couldn't find that place";
  Apply stays disabled until a valid location is chosen.
- Helper write/restart failure → surfaced verbatim in the GUI; config left as the
  helper found it (atomic write means no partial file).
- Invalid lat/lon or refresh → inline validation; Apply disabled.

## Testing

- **Automated (unit, in `config.rs`):** config parse; set-or-replace-key
  preserves comments and other keys; append-when-absent; lat/lon range
  validation; refresh validation; each location mode → expected config lines.
- **Manual:** startup elevation prompt; Apply writes + restarts (verify with
  `systemctl show -p ActiveEnterTimestamp` and the config file); geocode preview;
  read-only degraded mode; headless box (binary present, does not launch, daemon
  unaffected).

## Packaging

- `manager/tools/build-deb.sh` mirrors the daemon's: build (release), run tests,
  assemble the `.deb`.
- Ships: `/usr/bin/scc-lcd-settings`,
  `/usr/share/applications/scc-lcd-settings.desktop`, optional
  `/usr/share/polkit-1/actions/*.policy`, an app icon.
- `control`: `Depends: scc-lcd-daemon, libc6`; `Recommends: policykit-1, curl`.

## Open questions

None blocking. Optional polkit `.policy` file and app icon are polish, included
by default unless they add friction.
