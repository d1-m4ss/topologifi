//! The rpcd exec plugin protocol: `list` prints the method signature,
//! `call <method>` reads JSON arguments on stdin and prints a JSON answer.

use crate::json::{self, Value};
use crate::tree::Options;
use crate::Rendered;
use std::collections::HashMap;
use std::fmt::Write;

pub const SIGNATURE: &str =
    r#"{"render":{"fold":"string","show":"string"},"alias":{"mac":"string","name":"string","icon":"string","parent":"string"},"known":{"macs":"string"}}"#;

pub fn quote(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The string members of a JSON object. Other values are left out.
pub fn string_members(text: &str) -> HashMap<String, String> {
    let object = json::parse(text).unwrap_or(Value::Null);
    object.members().iter().filter_map(|(k, v)| Some((k.clone(), v.str()?.to_string()))).collect()
}

/// `{"fold": "id,id", "show": "offline,signal"}`
pub fn options(arguments: &str) -> Options {
    let members = string_members(arguments);
    // Node ids and option names: short, and only the characters they are made of.
    let plain = |w: &&str| {
        !w.is_empty() && w.len() <= 64 && w.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._@".contains(&b))
    };
    let words = |key: &str| members.get(key).into_iter().flat_map(|v| v.split(',')).filter(plain);
    let mut o = Options { folded: words("fold").map(str::to_string).collect(), ..Options::default() };
    for word in words("show") {
        match word {
            "offline" => o.offline = true,
            "idle" => o.idle = true,
            "signal" => o.signal = true,
            "ssid" => o.ssid = true,
            "channel" => o.channel = true,
            "wifi" => o.wifi = true,
            "wired" => o.wired = true,
            "traffic" => o.traffic = true,
            "infra" => o.infra = true,
            "vpn" => o.vpn = true,
            "provider" => o.provider = true,
            "new" => o.news = true,
            "down" => o.down = true,
            "still" => o.still = true,
            _ => {}
        }
    }
    o
}

pub fn answer(r: &Rendered) -> String {
    let list = |items: &[String]| items.iter().map(|i| quote(i)).collect::<Vec<_>>().join(",");
    format!(
        "{{\"svg\":{},\"width\":{},\"height\":{},\"anchor_x\":{},\"anchor_y\":{},\"online\":{},\"offline\":{},\"panel\":{},\"events\":[{}],\"unknown\":[{}]}}",
        quote(&r.svg),
        r.width,
        r.height,
        r.anchor_x,
        r.anchor_y,
        r.online,
        r.offline,
        quote(&r.panel),
        list(&r.events),
        list(&r.unknown)
    )
}
