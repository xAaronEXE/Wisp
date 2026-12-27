//! Browser native messaging. Only fixed provider IDs and numeric percentages are persisted.
use crate::{jobs, win};
use serde_json::{json, Value};
use smooth_platform::util;
use std::io::{Read, Write};

pub const ORIGIN: &str = "chrome-extension://ghjemdaipmdebelhbjfjlpkhpdoaefij/";

fn reading(message: &Value) -> Option<(&str, Value)> {
    let provider = message.get("provider")?.as_str()?;
    if !matches!(provider, "claude" | "gemini" | "grok") {
        return None;
    }
    let data = message.get("data")?.as_object()?;
    let percent = |key: &str| data.get(key)?.as_f64().filter(|n| (0.0..=100.0).contains(n));
    let mut limits = serde_json::Map::new();
    for (key, window) in [("session", "five_hour"), ("weekly", "seven_day")] {
        if let Some(n) = percent(key) {
            limits.insert(window.into(), json!({"used_percentage":n}));
        }
    }
    let value = if limits.is_empty() { json!({"used_percentage":percent("overall")?}) } else { json!({"rate_limits":limits}) };
    Some((provider, value))
}

fn receive(mut input: impl Read) -> Option<()> {
    let mut size = [0; 4];
    input.read_exact(&mut size).ok()?;
    let length = u32::from_le_bytes(size) as usize;
    if !(1..=2048).contains(&length) {
        return None;
    }
    let mut bytes = vec![0; length];
    input.read_exact(&mut bytes).ok()?;
    let message = serde_json::from_slice(&bytes).ok()?;
    let (provider, mut value) = reading(&message)?;
    value["seen"] = json!(util::now());
    smooth_core::store::write_atomic(&jobs::feed(provider), value.to_string().as_bytes()).ok()?;
    win::call(win::Call::Usage);
    Some(())
}

pub fn run() -> i32 {
    let ok = receive(std::io::stdin().lock()).is_some();
    let answer = json!({"ok":ok}).to_string();
    let mut output = std::io::stdout().lock();
    let result = output.write_all(&(answer.len() as u32).to_le_bytes()).and_then(|_| output.write_all(answer.as_bytes())).and_then(|_| output.flush());
    i32::from(!ok || result.is_err())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_allow_supported_numeric_readings() {
        assert!(reading(&json!({"provider":"../x","data":{"overall":5}})).is_none());
        assert!(reading(&json!({"provider":"grok","data":{"weekly":101}})).is_none());
        assert!(receive(&[0xff; 4][..]).is_none());
        assert!(receive(&[4, 0, 0, 0, 1][..]).is_none());
        let (_, v) = reading(&json!({"provider":"claude","data":{"weekly":10,"session":0,"text":"ignored"}})).unwrap();
        assert_eq!(v, json!({"rate_limits":{"five_hour":{"used_percentage":0.0},"seven_day":{"used_percentage":10.0}}}));
    }
}
