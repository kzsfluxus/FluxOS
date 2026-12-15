//! System settings (`system/settings.json`, ABI v2): a flat JSON object of
//! strings, numbers and booleans, e.g. `{"lang": "en", "zoom": 1.25, "notify_system": true}`.
//!
//! The host writes the file; apps read it with `system_read`, and an app with
//! the `system:settings` permission changes one value with `settings_set`.
//! After a change every app gets the `SETTINGS_CHANGED` event (12).

/// The event apps get after a setting changed.
pub const EV_SETTINGS_CHANGED: u32 = 12;

/// Languages of the user interface.
pub const LANGS: [&str; 4] = ["hu", "en", "de", "fr"];
/// Allowed interface zoom.
pub const ZOOM_MIN: f64 = 0.75;
pub const ZOOM_MAX: f64 = 2.0;

/// A setting's value.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Text(String),
    Num(f64),
    Bool(bool),
}

/// Whether `key = value` is a setting the host accepts (it checks the same).
pub fn valid(key: &str, value: &Value) -> bool {
    match (key, value) {
        ("lang", Value::Text(l)) => LANGS.contains(&l.as_str()),
        ("zoom", Value::Num(z)) => (ZOOM_MIN..=ZOOM_MAX).contains(z),
        // Alarms also in the computer's notification area (the host asks the browser first).
        ("notify_system", Value::Bool(_)) => true,
        // After this many minutes without use the vault closes by itself.
        ("vault_lock_minutes", Value::Num(m)) => [5.0, 10.0, 30.0].contains(m),
        // A server the network reads go through ("" = none); https only (H1).
        ("net_proxy", Value::Text(p)) => p.is_empty() || (p.len() <= 300 && p.starts_with("https://") && !p.contains(char::is_whitespace) && !p.contains('"') && !p.contains('\\')),
        // The sites each app may read from: "app=host,host;app=host". Apps can only take sites away.
        ("net_sites", Value::Text(t)) => t.len() <= 20000,
        _ => false,
    }
}

/// Parses a flat JSON object; unknown or malformed parts are skipped.
pub fn parse(json: &str) -> Vec<(String, Value)> {
    let mut out = Vec::new();
    let s = json.trim();
    let Some(body) = s.strip_prefix('{').and_then(|b| b.strip_suffix('}')) else { return out };
    let mut chars = body.chars().peekable();
    loop {
        // Key.
        while chars.peek().is_some_and(|c| c.is_whitespace() || *c == ',') {
            chars.next();
        }
        if chars.next() != Some('"') {
            break;
        }
        let Some(key) = read_string(&mut chars) else { break };
        while chars.peek().is_some_and(|c| c.is_whitespace()) {
            chars.next();
        }
        if chars.next() != Some(':') {
            break;
        }
        while chars.peek().is_some_and(|c| c.is_whitespace()) {
            chars.next();
        }
        // Value: a string, a number or a boolean (anything else up to the next comma is skipped).
        let value = if chars.peek() == Some(&'"') {
            chars.next();
            read_string(&mut chars).map(Value::Text)
        } else {
            let raw: String = std::iter::from_fn(|| chars.next_if(|c| *c != ',' && *c != '}')).collect();
            match raw.trim() {
                "true" => Some(Value::Bool(true)),
                "false" => Some(Value::Bool(false)),
                r => r.parse::<f64>().ok().filter(|n| n.is_finite()).map(Value::Num),
            }
        };
        if let Some(v) = value {
            out.push((key, v));
        }
    }
    out
}

fn read_string(chars: &mut std::iter::Peekable<std::str::Chars>) -> Option<String> {
    let mut s = String::new();
    loop {
        match chars.next()? {
            '"' => return Some(s),
            '\\' => match chars.next()? {
                'n' => s.push('\n'),
                't' => s.push('\t'),
                'u' => {
                    let hex: String = (0..4).filter_map(|_| chars.next()).collect();
                    s.push(u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32).unwrap_or('\u{fffd}'));
                }
                c => s.push(c),
            },
            c => s.push(c),
        }
    }
}

/// Writes settings as a JSON object (keys in the given order).
pub fn to_json(items: &[(String, Value)]) -> String {
    let mut out = String::from("{\n");
    for (i, (k, v)) in items.iter().enumerate() {
        let v = match v {
            Value::Text(t) => format!("\"{}\"", t.replace('\\', "\\\\").replace('"', "\\\"")),
            Value::Num(n) => format!("{n}"),
            Value::Bool(b) => format!("{b}"),
        };
        out.push_str(&format!("  \"{k}\": {v}{}\n", if i + 1 < items.len() { "," } else { "" }));
    }
    out.push_str("}\n");
    out
}

/// Sets one value in a settings JSON text.
pub fn with(json: &str, key: &str, value: Value) -> String {
    let mut items = parse(json);
    match items.iter_mut().find(|(k, _)| k == key) {
        Some(item) => item.1 = value,
        None => items.push((key.to_string(), value)),
    }
    to_json(&items)
}

/// The current settings as the host gave them (`system/settings.json`).
#[cfg(any(feature = "abi-v2", not(any(target_arch = "wasm32", fluxos_wasm_check))))]
pub fn read() -> Vec<(String, Value)> {
    crate::sys::system_read("settings.json").map(|b| parse(&String::from_utf8_lossy(&b))).unwrap_or_default()
}

/// Asks the host to change a setting (needs `system:settings`). 0 on success,
/// -2 for an unknown key or a bad value, -3 without the permission.
#[cfg(any(feature = "abi-v2", not(any(target_arch = "wasm32", fluxos_wasm_check))))]
pub fn set(key: &str, value: Value) -> i32 {
    if !valid(key, &value) {
        return -2;
    }
    let v = match &value {
        Value::Text(t) => format!("\"{t}\""),
        Value::Num(n) => format!("{n}"),
        Value::Bool(b) => format!("{b}"),
    };
    crate::sys::settings_set(key, &v)
}

/// The sites each app may read from (settings `net_sites`), by app id.
pub fn parse_sites(text: &str) -> Vec<(String, Vec<String>)> {
    text.split(';')
        .filter_map(|part| {
            let (app, hosts) = part.split_once('=')?;
            let hosts: Vec<String> = hosts.split(',').map(|h| h.trim().to_string()).filter(|h| !h.is_empty()).collect();
            (!app.trim().is_empty() && !hosts.is_empty()).then(|| (app.trim().to_string(), hosts))
        })
        .collect()
}

/// The `net_sites` text for a list (apps with no site left out).
pub fn sites_text(list: &[(String, Vec<String>)]) -> String {
    list.iter().filter(|(_, h)| !h.is_empty()).map(|(a, h)| format!("{a}={}", h.join(","))).collect::<Vec<_>>().join(";")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_write_and_validate() {
        let p = parse("{ \"lang\" : \"en\", \"zoom\": 1.25, \"x\": true, \"n\": null, \"q\": \"a\\\"b\\u00e1\" }");
        assert_eq!(p, vec![("lang".into(), Value::Text("en".into())), ("zoom".into(), Value::Num(1.25)), ("x".into(), Value::Bool(true)), ("q".into(), Value::Text("a\"bá".into()))]);
        assert!(valid("notify_system", &Value::Bool(false)) && !valid("notify_system", &Value::Num(1.0)));
        assert_eq!(parse(&with("{}", "notify_system", Value::Bool(true))), vec![("notify_system".into(), Value::Bool(true))]);
        let j = with("{\"lang\": \"hu\"}", "zoom", Value::Num(1.5));
        assert_eq!(parse(&j), vec![("lang".into(), Value::Text("hu".into())), ("zoom".into(), Value::Num(1.5))]);
        assert_eq!(parse(&with(&j, "lang", Value::Text("de".into())))[0].1, Value::Text("de".into()));
        assert!(parse("nem json").is_empty());
        assert!(valid("lang", &Value::Text("fr".into())) && !valid("lang", &Value::Text("xx".into())));
        assert!(valid("zoom", &Value::Num(2.0)) && !valid("zoom", &Value::Num(3.0)) && !valid("theme", &Value::Num(1.0)));
    }

    #[test]
    fn set_goes_through_the_stub() {
        crate::sys::test_set_system(&[("settings.json", b"{\"lang\": \"hu\"}")]);
        assert_eq!(set("lang", Value::Text("en".into())), 0);
        assert_eq!(set("lang", Value::Text("xx".into())), -2);
        assert_eq!(read()[0].1, Value::Text("en".into()));
        crate::sys::test_settings_denied(true);
        assert_eq!(set("zoom", Value::Num(1.5)), -3);
        crate::sys::test_settings_denied(false);
    }

    #[test]
    fn sites_round_trip() {
        let l = parse_sites(" news = telex.hu, 24.hu ;x=;bad ;y=a.hu");
        assert_eq!(l, vec![("news".into(), vec!["telex.hu".into(), "24.hu".into()]), ("y".into(), vec!["a.hu".into()])]);
        assert_eq!(sites_text(&l), "news=telex.hu,24.hu;y=a.hu");
        assert!(parse_sites("").is_empty());
    }
}
