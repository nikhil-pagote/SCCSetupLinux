# Changelog

All notable changes to this project are documented here. The format is based on
[Keep a Changelog](https://keepachangelog.com/), and this project adheres to
semantic versioning. The version is the single source of truth in `Cargo.toml`.

## [scc-lcd-settings 0.1.0] - 2026-08-05

The companion GUI is versioned independently of the daemon; this entry tracks
its first release. The daemon itself is unchanged.

### Added
- **`scc-lcd-settings`, an optional GUI manager**, shipped as a separate `.deb`
  (`Depends: scc-lcd-daemon`). A pure-Rust (egui) app, independent of any desktop
  environment (X11/Wayland), that sets the weather location (auto, a city name
  geocoded to exact coordinates, or a lat,lon pair) and the refresh interval and
  restarts the service to apply — no hand-editing of `/etc/default/scc-lcd`. It
  runs unprivileged and elevates once at startup via polkit to write the config
  and restart the service; without a display it does nothing and the daemon still
  runs headless. Lives in `manager/` as its own crate.

## [1.9.3] - 2026-07-30

### Fixed
- **Weather icon showed the 12-hour outlook, not the current hour** — and a sun
  at night. met.no orders each forecast entry's blocks as `next_12_hours`,
  `next_1_hours`, `next_6_hours`, and the parser read the first `symbol_code` it
  found, i.e. the 12-hour outlook. Its day/night suffix reflects that whole span,
  so a clear night rendered as a sun. The parser now reads `next_1_hours` (the
  current hour). Location accuracy is unchanged — a coarse auto-location can still
  disagree with your window; pin `OW_LOCATION` for an exact point.

## [1.9.2] - 2026-07-25

### Changed
- **Weather now comes from met.no** (Norwegian Meteorological Institute) — the
  same source GNOME Weather / `libgweather` use — instead of Open-Meteo, so the
  panel agrees with the desktop weather app. Still free and keyless (met.no
  requires only an identifying User-Agent, now sent on all requests). Location
  handling is unchanged (auto IP-geolocation, or `OW_LOCATION` as a `lat,lon`
  pair / city name); today's high/low is derived from met.no's hourly forecast.

### Fixed
- **Wrong weather icons.** The condition → panel-icon table was inherited from a
  community reference whose icon labels were guesses for a different (OpenWeather)
  code space and do not match this firmware — so e.g. "partly cloudy" drew a
  night-rain icon. The panel's icon set (1–40) was swept on real hardware and the
  mapping rebuilt against what it actually draws. Overcast and fog now use the
  cloudy icon (24), clear/partly-cloudy use sun/sun+cloud/moon (1/2/3), and the
  unknown-condition fallback is cloudy (24) instead of hail (9).

## [1.9.1] - 2026-07-22

### Fixed
- Weather no longer stays blank for up to 10 minutes after boot when the network
  comes up late (e.g. Wi-Fi that connects only after login). Until the first
  successful fetch the daemon now retries every 30 s instead of waiting the full
  refresh interval; once it has a value it reverts to the normal refresh.

## [1.9.0] - 2026-07-21

### Added
- **Performance-mode button.** The panel's "Mode Adjustment" button
  (Energy saving / Balanced / Performance) now works: the daemon applies the
  selected mode via the vendor EC (`0xDE`→`0x68`, values 1/2/3), verified on
  hardware to move the CPU RAPL power limits (~45/54/65 W long-term). The panel
  reports its current mode on connect, so a daemon restart re-applies it.

### Removed
- **Link-silence reconnect** (added in 1.8.0). It misfired whenever the panel
  sat on a non-stats screen (mode menu, clock face) — normal use — repeatedly
  reopening the port. Genuine disconnects are already covered by the
  write-error reconnect, so silence is no longer treated as a dead link.

## [1.8.0] - 2026-07-21

### Added
- **Discrete/eGPU support.** A GPU backend is selected at startup: a working
  NVIDIA card (`nvidia-smi`) or an AMD `amdgpu` card is preferred over the Intel
  iGPU, so an Oculink eGPU is reported instead of the integrated graphics.
  Temperature and utilisation come from the card's own driver.
- **Sensor fallbacks.** CPU temperature now tries
  `coretemp`/`k10temp`/`zenpower`/`cpu_thermal`/`acpitz`; disk temperature falls
  back from `nvme` to `drivetemp` (SATA/USB).
- **Date-tile weather.** Optional weather block on the Date tile. Forecast data
  comes from Open-Meteo (free, keyless). Location is auto-detected from the
  public IP by default, or
  set via `OW_LOCATION` (`lat,lon`, a city name, or `off`); refresh interval via
  `ATOMMAN_WEATHER_REFRESH` (default 600s).
- **Link-silence reconnect.** The port is reopened after 15s without any panel
  traffic (suspend/resume, USB re-enumeration), not only on a write error.
- **`/etc/default/scc-lcd`** config file (read by the service via
  `EnvironmentFile`), shipped as a preserved conffile.

### Changed
- The Date packet now uses the braced, 4-digit-year format
  (`{Date:YYYY/MM/DD;...}`) to carry the weather block; the panel accepts both
  this and the previous vendor format.
- `curl` added to `Recommends` (used for weather).

## [1.7.0] - 2026-07-20

### Added
- Initial Linux daemon: streams CPU, GPU, memory, SSD, fan RPM and network
  rates to the front panel, and applies volume changes from its touch control.
  Packaged as a `.deb` with a systemd unit and udev rule.

[scc-lcd-settings 0.1.0]: https://github.com/nikhil-pagote/SCCSetupLinux/releases/tag/scc-lcd-settings-v0.1.0
[1.9.3]: https://github.com/nikhil-pagote/SCCSetupLinux/releases/tag/v1.9.3
[1.9.2]: https://github.com/nikhil-pagote/SCCSetupLinux/releases/tag/v1.9.2
[1.9.1]: https://github.com/nikhil-pagote/SCCSetupLinux/releases/tag/v1.9.1
[1.9.0]: https://github.com/nikhil-pagote/SCCSetupLinux/releases/tag/v1.9.0
[1.8.0]: https://github.com/nikhil-pagote/SCCSetupLinux/releases/tag/v1.8.0
[1.7.0]: https://github.com/nikhil-pagote/SCCSetupLinux/releases/tag/v1.7.0
