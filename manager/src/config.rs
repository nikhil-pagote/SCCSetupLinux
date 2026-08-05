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
        if is_active_assignment(line, key) {
            if !done {
                out.push(format!("{key}={value}"));
                done = true;
            } else {
                // additional active duplicate -> comment out so a stale later
                // value can't win on re-parse
                out.push(format!("#{line}"));
            }
        } else {
            out.push(line.to_string()); // comments and other lines untouched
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

    #[test]
    fn apply_never_rewrites_comment_lines() {
        // Documentation comments that look like assignments must survive verbatim.
        let c = "#   OW_LOCATION=denver,us    a specific city\n#OW_LOCATION=off\nATOMMAN_WEATHER_REFRESH=600\n";
        let out = apply_to_config(c, &Settings { location: Location::Coords(1.0, 2.0), refresh: 600 });
        assert!(out.contains("#   OW_LOCATION=denver,us    a specific city"), "doc comment clobbered:\n{out}");
        assert!(out.contains("#OW_LOCATION=off"), "commented setting clobbered:\n{out}");
        // and the requested value is the one an appended active line carries
        assert_eq!(parse(&out).location, Location::Coords(1.0, 2.0));
    }

    #[test]
    fn apply_neutralizes_duplicate_active_lines() {
        let c = "OW_LOCATION=old1\nOW_LOCATION=old2\nATOMMAN_WEATHER_REFRESH=600\n";
        let out = apply_to_config(c, &Settings { location: Location::City("Paris".into()), refresh: 600 });
        // exactly one active OW_LOCATION line, and it is the new value
        assert_eq!(parse(&out).location, Location::City("Paris".into()));
        assert_eq!(out.lines().filter(|l| is_active_assignment(l, "OW_LOCATION")).count(), 1);
    }
}
