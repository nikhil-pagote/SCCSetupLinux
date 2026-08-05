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
