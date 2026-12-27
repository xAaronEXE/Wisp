//! How much of an AI plan is used up, read from what the tools leave on this PC.
use crate::config::{Ai, Number, Seat};
use crate::date::{Date, DAY};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    /// What is limited, when it is not simply everything: a model, a feature.
    pub label: String,
    /// Per cent.
    pub used: f32,
    /// Unix seconds; 0 when nobody said.
    pub resets_at: i64,
    pub length: i64,
}

/// One account somewhere.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    /// Stays the same from one reading to the next, whoever did the reading.
    pub id: String,
    pub name: String,
    /// Whose service it is; may be the same as the name.
    pub maker: String,
    pub windows: Vec<Window>,
    /// When the numbers were written, Unix seconds.
    pub seen: i64,
    /// How often a limit can still be reset by hand.
    pub spare: u32,
}

/// Something worth telling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    NearlyOut,
    Fresh,
}
const NEARLY: f32 = 90.0;

/// What happened between two readings of the same limit, in per cent.
pub fn turn(was: f32, is: f32) -> Option<Turn> {
    match (was >= NEARLY, is >= NEARLY) {
        (false, true) => Some(Turn::NearlyOut),
        (true, false) if is < was / 2.0 => Some(Turn::Fresh),
        _ => None,
    }
}

impl Window {
    /// The window as of `now`: after its reset nothing is used.
    pub fn current(&self, now: i64) -> Window {
        let over = self.resets_at > 0 && now >= self.resets_at;
        Window { used: if over { 0.0 } else { self.used }, ..self.clone() }
    }
    /// How much of its time has gone by, 0–1.
    pub fn gone(&self, now: i64) -> Option<f32> {
        let left = self.resets_at - now;
        (self.length > 0 && left > 0 && left <= self.length).then_some(1.0 - left as f32 / self.length as f32)
    }
    /// In how many seconds it will be used up, if things go on like this and that is before the reset.
    pub fn runs_out(&self, now: i64) -> Option<i64> {
        let left = self.resets_at - now;
        let gone = self.length - left;
        // The first moments of a window say little about the rest.
        if left <= 0 || gone <= self.length / 20 || self.used <= 1.0 {
            return None;
        }
        let empty = ((100.0 - self.used) * gone as f32 / self.used) as i64;
        (empty < left).then_some(empty.max(0))
    }
}

impl Plan {
    /// The one number that stands for the whole plan.
    pub fn main(&self, which: Number, now: i64) -> Option<Window> {
        // A limit on everything says more than one on a single model.
        let whole: Vec<_> = self.windows.iter().filter(|w| w.label.is_empty()).collect();
        let from = if whole.is_empty() { self.windows.iter().collect() } else { whole };
        let from = from.into_iter().filter(|w| w.resets_at == 0 || w.resets_at > now).cloned();
        match which {
            Number::Fullest => from.max_by(|a, b| a.used.total_cmp(&b.used)),
            Number::Session => from.min_by_key(|w| w.length),
            Number::Week => from.min_by_key(|w| (w.length - 7 * DAY).abs()),
        }
    }
}

/// Where each account is shown. Unless told otherwise, the first account of each of the first four
/// services is on the bar.
pub fn seats(cfg: &Ai, plans: &[Plan]) -> Vec<Seat> {
    let mut makers: Vec<&str> = vec![];
    plans
        .iter()
        .map(|p| {
            let first = !makers.contains(&p.maker.as_str());
            if first {
                makers.push(&p.maker);
            }
            cfg.accounts.get(&p.id).copied().unwrap_or(if first && makers.len() <= 4 { Seat::Bar } else { Seat::Panel })
        })
        .collect()
}

/// The same account can be read in more than one way: keep the newest numbers, in the order of first sight.
pub fn merge(all: Vec<Plan>) -> Vec<Plan> {
    let mut out: Vec<Plan> = vec![];
    for p in all {
        match out.iter_mut().find(|o| o.id == p.id) {
            Some(o) if p.seen > o.seen => *o = p,
            Some(_) => {}
            None => out.push(p),
        }
    }
    out
}

fn num(v: &Value, keys: &[&str]) -> Option<f64> {
    keys.iter().find_map(|k| v.get(k)).and_then(|x| x.as_f64().or_else(|| x.as_str()?.parse().ok()))
}
/// Whole seconds, within reason: what is read may be anything.
fn secs(n: f64) -> i64 {
    n.clamp(0.0, 1e11) as i64
}
fn length(minutes: Option<f64>) -> i64 {
    secs(minutes.unwrap_or(0.0) * 60.0)
}
/// A moment as Unix seconds, or written out: `2026-12-26T17:50:51.000Z`.
fn moment(v: &Value) -> Option<i64> {
    if let Some(n) = v.as_f64() {
        // Some count in thousandths.
        return Some(secs(if n > 1e11 { n / 1000.0 } else { n }));
    }
    let s = v.as_str()?;
    let day = Date::parse(s.get(..10)?)?;
    let part = |r: std::ops::Range<usize>| s.get(r).and_then(|x| x.parse::<i64>().ok());
    let mut t = day.days() * DAY;
    if s.len() > 10 {
        t += part(11..13)? * 3600 + part(14..16)? * 60 + part(17..19).unwrap_or(0);
    }
    // `+02:00` at the end.
    let zone = s.len().checked_sub(6).and_then(|i| s.get(i..)).filter(|z| s.len() > 19 && z.starts_with(['+', '-']) && z.as_bytes()[3] == b':');
    if let Some(z) = zone {
        let away = z.get(1..3)?.parse::<i64>().ok()? * 3600 + z.get(4..6)?.parse::<i64>().ok()? * 60;
        t -= if z.starts_with('-') { -away } else { away };
    }
    Some(t)
}

/// Live local quota feeds. No missing value is treated as a full or empty quota.
pub fn live(provider: &str, data: &str, modified: i64, now: i64) -> Option<Plan> {
    let name = match provider {
        "claude" => "Claude",
        "gemini" => "Gemini",
        "grok" => "Grok",
        _ => return None,
    };
    let v: Value = serde_json::from_str(data).ok()?;
    let seen = match v.get("seen") {
        Some(t) => moment(t)?,
        None => modified,
    };
    if seen <= 0 || seen > now || now - seen >= 1800 {
        return None;
    }
    let mut windows = Vec::new();
    let mut add = |w: &Value, label: &str, duration: i64| -> Option<()> {
        let used = if let Some(f) = w.get("remainingFraction") {
            (1.0 - f.as_f64()?) * 100.0
        } else if let Some(left) = w.get("remaining_percentage") {
            100.0 - left.as_f64()?
        } else {
            w.get("used_percentage")?.as_f64()?
        };
        let reset = match w.get("resets_at").or_else(|| w.get("resetTime")) {
            Some(t) if !t.is_null() => {
                let end = moment(t)?;
                if end <= now {
                    return None;
                }
                end
            }
            _ => 0,
        };
        if !(0.0..=100.0).contains(&used) {
            return None;
        }
        windows.push(Window { label: label.chars().filter(|c| !c.is_control()).take(48).collect(), used: used as f32, resets_at: reset, length: duration });
        Some(())
    };
    if provider == "gemini" && v.get("buckets").is_some() {
        for b in v.get("buckets")?.as_array()?.iter().take(32) {
            add(b, b.get("modelId").and_then(Value::as_str).unwrap_or_default(), DAY);
        }
    } else if let Some(limits) = v.get("rate_limits") {
        for (key, duration) in [("five_hour", 18000), ("seven_day", 7 * DAY)] {
            if let Some(w) = limits.get(key) {
                add(w, "", duration);
            }
        }
    } else {
        add(&v, "", if provider == "grok" { 7 * DAY } else { 0 })?;
    }
    (!windows.is_empty()).then(|| Plan { id: provider.into(), name: name.into(), maker: name.into(), windows, seen, spare: 0 })
}

/// Desktop records percentages and sample times, but no reset timestamps.
pub fn claude_desktop(json: &str, now: i64) -> Option<Plan> {
    let history: Value = serde_json::from_str(json).ok()?;
    if history.get("version")?.as_u64()? != 2 {
        return None;
    }
    let (seen, sample) = history
        .get("samples")?
        .as_array()?
        .iter()
        .filter_map(|s| {
            let t = s.get("t")?.as_i64()? / 1000;
            (t > 0 && t <= now).then_some((t, s))
        })
        .max_by_key(|(t, _)| *t)?;
    // Never combine windows across samples or fall back across an account switch.
    let usage = sample.get("u")?;
    let mut windows = Vec::new();
    for (key, length) in [("fh", 5 * 3600), ("sd", 7 * DAY)] {
        if let Some(used) = usage.get(key).and_then(Value::as_f64) {
            if now - seen < length && (0.0..=100.0).contains(&used) {
                windows.push(Window { label: String::new(), used: used as f32, resets_at: 0, length });
            }
        }
    }
    (!windows.is_empty()).then(|| Plan { id: "claude".into(), name: "Claude".into(), maker: "Claude".into(), windows, seen, spare: 0 })
}

/// What Claude Code passes to a status line command on stdin.
pub fn claude(json: &str, seen: i64) -> Option<Plan> {
    let v: Value = serde_json::from_str(json).ok()?;
    let limits = v.get("rate_limits")?;
    let win = |k: &str, length: i64| {
        let w = limits.get(k)?;
        let used = num(w, &["used_percentage"])?;
        if !(0.0..=100.).contains(&used) {
            return None;
        }
        Some(Window { label: String::new(), used: used as f32, resets_at: secs(num(w, &["resets_at"])?), length })
    };
    let windows: Vec<_> = [win("five_hour", 5 * 3600), win("seven_day", 7 * DAY)].into_iter().flatten().collect();
    (!windows.is_empty()).then(|| Plan { id: "claude".into(), name: "Claude".into(), maker: "Claude".into(), windows, seen, spare: 0 })
}

/// Read the account quota only. Never infer a session allowance from context tokens.
pub fn codex(json: &str, seen: i64) -> Option<Plan> {
    let response: Value = serde_json::from_str(json).ok()?;
    let limits = response.pointer("/rateLimitsByLimitId/codex").or_else(|| response.get("rateLimits"))?;
    if limits.get("limitId").and_then(Value::as_str).is_some_and(|id| id != "codex") {
        return None;
    }
    let mut windows = Vec::new();
    for key in ["primary", "secondary"] {
        let Some(w) = limits.get(key).filter(|w| w.is_object()) else { continue };
        let used = w.get("usedPercent")?.as_f64()?;
        let resets_at = w.get("resetsAt")?.as_i64()?;
        let minutes = w.get("windowDurationMins")?.as_i64()?;
        if !(0.0..=100.).contains(&used) || minutes <= 0 || resets_at <= seen {
            continue;
        }
        windows.push(Window { label: String::new(), used: used as f32, resets_at, length: minutes.checked_mul(60)? });
    }
    windows.sort_by_key(|w| w.length);
    (!windows.is_empty()).then(|| Plan { id: "codex".into(), name: "Codex".into(), maker: "Codex".into(), windows, seen, spare: 0 })
}

/// One of the files in which T3 Code keeps what it knows about a provider.
pub fn t3(json: &str) -> Option<Plan> {
    let v: Value = serde_json::from_str(json).ok()?;
    let text = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default();
    if v.get("enabled").and_then(Value::as_bool) == Some(false) {
        return None;
    }
    let limits = v.get("usageLimits")?;
    let windows: Vec<_> = limits
        .get("windows")?
        .as_array()?
        .iter()
        .filter_map(|w| {
            let label = w.get("label").and_then(Value::as_str).unwrap_or_default();
            Some(Window {
                label: if ["", "Session", "Weekly", "Monthly", "Overall"].contains(&label) { String::new() } else { label.into() },
                used: num(w, &["usedPercent"])? as f32,
                resets_at: w.get("resetsAt").and_then(moment).unwrap_or(0),
                length: length(num(w, &["windowDurationMins"])),
            })
        })
        .collect();
    let (driver, instance) = (text("driver"), text("instanceId"));
    let maker = match driver {
        "claudeAgent" => "Claude".into(),
        "opencode" => "OpenCode".into(),
        d => crate::i18n::capital(d),
    };
    let id = match instance {
        "claudeAgent" => "claude",
        "" => driver,
        i => i,
    };
    if windows.is_empty() || id.is_empty() {
        return None;
    }
    Some(Plan {
        id: id.into(),
        name: if text("displayName").is_empty() { maker.clone() } else { text("displayName").into() },
        maker,
        windows,
        seen: limits.get("checkedAt").and_then(moment).unwrap_or(0),
        spare: limits.pointer("/resetCredits/availableCount").and_then(Value::as_u64).unwrap_or(0) as u32,
    })
}

/// Numbers somebody writes down for us: one account, a list of them, or `{"accounts": […]}`.
/// `{"name": "…", "windows": [{"label": "…", "used": 42, "of": 100, "resets_at": …, "minutes": 10080}]}`
pub fn own(json: &str, from: &str, seen: i64) -> Vec<Plan> {
    if let Some(p) = t3(json) {
        return vec![p];
    }
    let Ok(v) = serde_json::from_str::<Value>(json) else { return vec![] };
    let list = match v.get("accounts").unwrap_or(&v) {
        Value::Array(a) => a.clone(),
        one => vec![one.clone()],
    };
    let plan = |v: &Value| {
        let name = v.get("name")?.as_str()?.to_string();
        let one = |w: &Value| {
            let of = num(w, &["of"]).filter(|o| *o > 0.0).unwrap_or(100.0);
            Some(Window {
                label: w.get("label").and_then(Value::as_str).unwrap_or_default().into(),
                used: (num(w, &["used"])? / of * 100.0).clamp(0.0, 100.0) as f32,
                resets_at: w.get("resets_at").and_then(moment).unwrap_or(0),
                length: length(num(w, &["minutes"])),
            })
        };
        let windows: Vec<_> = v.get("windows")?.as_array()?.iter().filter_map(one).collect();
        let seen = v.get("seen").and_then(moment).unwrap_or(seen);
        (!windows.is_empty()).then(|| Plan { id: format!("{from}#{name}"), maker: name.clone(), name, windows, seen, spare: 0 })
    };
    list.iter().filter_map(plan).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn win(used: f32, resets_at: i64, length: i64) -> Window {
        Window { label: String::new(), used, resets_at, length }
    }
    #[test]
    fn live_buckets_require_real_percentages_and_respect_expiry() {
        let data = r#"{"buckets":[{"modelId":"Pro","remainingFraction":0.75},{"remainingAmount":4},{"remainingFraction":2}]}"#;
        let p = live("gemini", data, 100, 100).unwrap();
        assert_eq!(p.windows.len(), 1);
        assert_eq!(p.windows[0].used, 25.0);
        assert_eq!(p.windows[0].label, "Pro");
        assert!(live("gemini", data, 100, 1900).is_none());
        assert!(live("grok", r#"{"used_percentage":0,"resets_at":99}"#, 100, 100).is_none());
        assert!(live("grok", r#"{"remaining_percentage":101}"#, 100, 100).is_none());
        assert_eq!(live("grok", r#"{"remaining_percentage":70}"#, 100, 100).unwrap().windows[0].used, 30.0);
    }

    #[test]
    fn desktop_usage_tracks_latest_sample_and_expires_windows() {
        let data = r#"{"version":2,"samples":[{"t":200000,"u":{"fh":4,"sd":3}},{"t":100000,"u":{"fh":99}}]}"#;
        let p = claude_desktop(data, 250).unwrap();
        assert_eq!(p.seen, 200);
        assert_eq!(p.main(Number::Fullest, 250).unwrap().used, 4.0);
        assert_eq!(p.windows[0].resets_at, 0);
        assert_eq!(claude_desktop(data, 200 + 18000).unwrap().windows[0].used, 3.0);
        assert!(claude_desktop(data, 200 + 7 * DAY).is_none());
    }

    #[test]
    fn desktop_usage_respects_account_changes_and_validates_percentages() {
        let data = r#"{"version":2,"samples":[{"t":100000,"u":{"fh":45}},{"t":200000,"u":{}}]}"#;
        assert!(claude_desktop(data, 250).is_none());
        let data = r#"{"version":2,"samples":[{"t":100000,"u":{"fh":101,"sd":0}}]}"#;
        let p = claude_desktop(data, 250).unwrap();
        assert_eq!(p.windows.len(), 1);
        assert_eq!(p.windows[0].used, 0.0);
    }

    #[test]
    fn reads_claude() {
        let p = claude(r#"{"model":{},"rate_limits":{"five_hour":{"used_percentage":34,"resets_at":1000},"seven_day":{"used_percentage":58.5,"resets_at":2000}}}"#, 5).unwrap();
        assert_eq!(p.windows, [win(34.0, 1000, 18000), win(58.5, 2000, 7 * DAY)]);
        assert_eq!(claude(r#"{"rate_limits":{}}"#, 0), None);
        assert_eq!(claude("nope", 0), None);
    }
    #[test]
    fn reads_only_reported_codex_windows() {
        let f = r#"{"rateLimits":{"limitId":"codex","primary":{"usedPercent":2,"windowDurationMins":10080,"resetsAt":999},"secondary":null}}"#;
        assert_eq!(codex(f, 100).unwrap().windows, [win(2., 999, 604800)]);
        assert!(codex(f, 999).is_none());
        assert!(codex(&f.replace("codex", "other"), 100).is_none());
        assert!(codex(&f.replace(":2,", ":102,"), 100).is_none());
    }
    const T3: &str = r#"{"displayName":"Work","driver":"cursor","instanceId":"cursor_work","enabled":true,"auth":{"x":1},"usageLimits":{"checkedAt":"1970-01-02T00:00:10.500Z","windows":[
        {"id":"a","kind":"monthly","label":"Other Models","usedPercent":100,"resetsAt":"1970-01-03T01:00:00.000Z","windowDurationMins":44640},
        {"id":"t","kind":"monthly","label":"Overall","usedPercent":66.6,"resetsAt":"1970-01-03T01:00:00.000Z","windowDurationMins":44640}],"resetCredits":{"availableCount":2}}}"#;
    #[test]
    fn reads_t3_code() {
        let p = t3(T3).unwrap();
        assert_eq!((p.id.as_str(), p.name.as_str(), p.maker.as_str(), p.seen, p.spare), ("cursor_work", "Work", "Cursor", DAY + 10, 2));
        assert_eq!(p.windows[1], win(66.6, 2 * DAY + 3600, 44640 * 60));
        assert_eq!(p.main(Number::Fullest, 0).unwrap().used, 66.6, "one model being used up is not the whole plan");
        assert_eq!(t3(r#"{"driver":"claudeAgent","instanceId":"claudeAgent","usageLimits":{"windows":[{"label":"Weekly","usedPercent":3}]}}"#).unwrap().id, "claude");
        for bad in ["", "[]", "{}", r#"{"driver":"x","usageLimits":{"windows":[],"unavailable":{}}}"#, &T3.replace("true", "false")] {
            assert_eq!(t3(bad), None, "{bad}");
        }
    }
    #[test]
    fn reads_what_people_write() {
        let p = own(r#"[{"name":"Budget","windows":[{"label":"Tokens","used":5,"of":20,"resets_at":"1970-01-02","minutes":60}]},{"name":"empty","windows":[]},7]"#, "f", 9);
        assert_eq!((p.len(), p[0].id.as_str(), p[0].windows[0].used, p[0].windows[0].resets_at, p[0].seen), (1, "f#Budget", 25.0, DAY, 9));
        assert_eq!(own(r#"{"accounts":[{"name":"A","windows":[{"used":300}]}]}"#, "f", 0)[0].windows[0].used, 100.0);
        assert_eq!(own(T3, "f", 0)[0].id, "cursor_work");
        assert!(own("{", "f", 0).is_empty() && own("{}", "f", 0).is_empty());
    }
    #[test]
    fn knows_moments() {
        let m = |s: &str| moment(&Value::String(s.into()));
        assert_eq!(m("1970-01-01T02:00:00+02:00"), Some(0));
        assert_eq!(m("1970-01-01T00:00:05.250Z"), Some(5));
        assert_eq!(moment(&serde_json::json!(1_700_000_000_000i64)), Some(1_700_000_000));
        assert_eq!((m("soon"), m("1970-01-01T"), m("ąęśćżźółnń")), (None, None, None));
    }
    #[test]
    fn the_newest_reading_counts() {
        let p = |id: &str, seen| Plan { id: id.into(), seen, ..Default::default() };
        let m = merge(vec![p("a", 1), p("b", 5), p("a", 3), p("b", 2)]);
        assert_eq!(m.iter().map(|p| (p.id.as_str(), p.seen)).collect::<Vec<_>>(), [("a", 3), ("b", 5)]);
    }
    #[test]
    fn one_account_of_each_service_is_on_the_bar() {
        let p = |id: &str, maker: &str| Plan { id: id.into(), maker: maker.into(), ..Default::default() };
        let all = [p("a", "A"), p("a2", "A"), p("b", "B"), p("c", "C"), p("d", "D")];
        let mut cfg = Ai::default();
        assert_eq!(seats(&cfg, &all), [Seat::Bar, Seat::Panel, Seat::Bar, Seat::Bar, Seat::Bar]);
        cfg.accounts = [("a".to_string(), Seat::Hidden), ("a2".to_string(), Seat::Bar)].into();
        assert_eq!(seats(&cfg, &all)[..2], [Seat::Hidden, Seat::Bar]);
    }
    #[test]
    fn predicts() {
        let w = win(80.0, 18000, 18000);
        assert!(w.runs_out(9000).is_some_and(|s| (s - 2250).abs() < 3));
        assert_eq!((w.current(18000).used, win(80.0, 0, 0).current(5).used), (0.0, 80.0));
        assert_eq!((w.gone(9000), w.gone(-1), w.gone(18000)), (Some(0.5), None, None));
        assert_eq!((win(30.0, 7 * DAY, 7 * DAY).runs_out(5 * DAY), win(9.0, 18000, 18000).runs_out(10), win(50.0, 0, 0).runs_out(5)), (None, None, None));
    }
    #[test]
    fn says_it_once() {
        assert_eq!([turn(89.0, 91.0), turn(91.0, 95.0), turn(95.0, 89.0), turn(95.0, 0.0), turn(0.0, 10.0)], [Some(Turn::NearlyOut), None, None, Some(Turn::Fresh), None]);
    }
}
