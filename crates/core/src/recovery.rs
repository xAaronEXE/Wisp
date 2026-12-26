//! Versioned recovery record. Bounded, local and safe to inspect from the recovery tool.
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const SCHEMA: u32 = 2;
pub const FILE: &str = "recovery.json";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Record {
    pub product: String,
    pub version: String,
    pub schema: u32,
    /// User name of the owner; compared with the user running the recovery tool.
    pub owner: String,
    /// Windows user SID of the owner, e.g. `S-1-5-21-...`. Stronger than the display name.
    pub sid: String,
    pub session: u32,
    pub pid: u32,
    pub mode: String,
    pub started_at: i64,
    /// True after the previous run exited cleanly.
    pub ready: bool,
    pub attempts: u32,
    pub last_good: String,
}

#[allow(clippy::derivable_impls)] // schema defaults to SCHEMA, not 0
impl Default for Record {
    fn default() -> Self {
        Self {
            product: String::new(),
            version: String::new(),
            schema: SCHEMA,
            owner: String::new(),
            sid: String::new(),
            session: 0,
            pid: 0,
            mode: String::new(),
            started_at: 0,
            ready: false,
            attempts: 0,
            last_good: String::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    RestoreTaskbar,
    RemoveShellRegistration,
    DisableAutostart,
    KeepRecordForSafeMode,
}

pub fn path(dir: &Path) -> PathBuf {
    dir.join(FILE)
}

pub fn load(dir: &Path) -> Result<Record, String> {
    let text = std::fs::read_to_string(path(dir)).map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

pub fn save(dir: &Path, r: &Record) -> Result<(), String> {
    let text = serde_json::to_string_pretty(r).map_err(|e| e.to_string())?;
    crate::store::write_atomic(&path(dir), text.as_bytes()).map_err(|e| e.to_string())
}

/// Verify that a record belongs to this product, a known schema version, this user (SID and
/// display name) and session. A record without a SID is rejected.
pub fn validate(r: &Record, product: &str, owner: &str, sid: &str, session: u32) -> Result<(), &'static str> {
    if r.product != product {
        return Err("The record belongs to another product.");
    }
    if r.schema != SCHEMA {
        return Err("The record has a schema version this build does not know.");
    }
    if sid.trim().is_empty() || !r.sid.eq_ignore_ascii_case(sid.trim()) {
        return Err("The record belongs to another user.");
    }
    if !r.owner.eq_ignore_ascii_case(owner) {
        return Err("The record belongs to another user.");
    }
    if r.session != session {
        return Err("The record belongs to another Windows session.");
    }
    if r.version.is_empty() {
        return Err("The record has no product version.");
    }
    Ok(())
}

/// What the independent recovery tool should do for this record. Bounded and repeatable.
pub fn rollback_plan(r: &Record, owner_ok: bool) -> Vec<Action> {
    let mut out = vec![Action::RestoreTaskbar, Action::RemoveShellRegistration];
    if !r.ready || !owner_ok {
        out.push(Action::DisableAutostart);
        out.push(Action::KeepRecordForSafeMode);
    }
    out
}

/// Update a record for a new start. A previous clean run resets the attempt count.
#[allow(clippy::too_many_arguments)]
pub fn begin(prev: Option<&Record>, version: &str, owner: &str, sid: &str, session: u32, pid: u32, mode: &str, now: i64) -> Record {
    let (attempts, last_good) = match prev {
        Some(p) if p.product == crate::APP && p.owner.eq_ignore_ascii_case(owner) && !sid.is_empty() && p.sid.eq_ignore_ascii_case(sid) => {
            if p.ready {
                (0, p.version.clone())
            } else {
                (p.attempts.saturating_add(1), p.last_good.clone())
            }
        }
        _ => (0, String::new()),
    };
    Record {
        product: crate::APP.into(),
        version: version.into(),
        schema: SCHEMA,
        owner: owner.into(),
        sid: sid.into(),
        session,
        pid,
        mode: mode.into(),
        started_at: now,
        ready: false,
        attempts,
        last_good,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec() -> Record {
        Record {
            product: "Wisp".into(),
            version: "0.6.0".into(),
            owner: "Ada".into(),
            sid: "S-1-5-21-1".into(),
            session: 1,
            pid: 42,
            mode: "compatible".into(),
            started_at: 100,
            ready: false,
            attempts: 1,
            last_good: "0.6.0".into(),
            ..Default::default()
        }
    }

    #[test]
    fn validates_product_owner_session_and_schema() {
        let r = rec();
        let sid = "s-1-5-21-1";
        assert!(validate(&r, "Wisp", "ada", sid, 1).is_ok());
        assert!(validate(&r, "WispLite", "Ada", sid, 1).is_err());
        assert!(validate(&r, "Wisp", "Bob", sid, 1).is_err());
        assert!(validate(&r, "Wisp", "Ada", "S-1-5-21-2", 1).is_err());
        assert!(validate(&r, "Wisp", "Ada", "", 1).is_err());
        assert!(validate(&r, "Wisp", "Ada", sid, 2).is_err());
        assert!(validate(&Record { schema: 99, ..r.clone() }, "Wisp", "Ada", sid, 1).is_err());
        assert!(validate(&Record { sid: String::new(), ..r.clone() }, "Wisp", "Ada", sid, 1).is_err());
        assert!(validate(&Record { version: String::new(), ..r.clone() }, "Wisp", "Ada", sid, 1).is_err());
    }

    #[test]
    fn rollback_is_bounded_and_repeatable() {
        let r = rec();
        let plan = rollback_plan(&r, true);
        assert!(plan.contains(&Action::RestoreTaskbar));
        assert!(plan.contains(&Action::DisableAutostart));
        assert_eq!(plan, rollback_plan(&r, true));
        let clean = Record { ready: true, ..r };
        assert_eq!(rollback_plan(&clean, true), vec![Action::RestoreTaskbar, Action::RemoveShellRegistration]);
        assert!(rollback_plan(&clean, false).contains(&Action::KeepRecordForSafeMode));
    }

    #[test]
    fn attempts_count_only_unclean_runs() {
        let sid = "S-1-5-21-1";
        let first = begin(None, "0.6.0", "Ada", sid, 1, 10, "compatible", 1);
        assert_eq!(first.attempts, 0);
        let second = begin(Some(&first), "0.6.0", "Ada", sid, 1, 11, "compatible", 2);
        assert_eq!(second.attempts, 1);
        let clean = Record { ready: true, ..second };
        let third = begin(Some(&clean), "0.6.0", "Ada", sid, 1, 12, "compatible", 3);
        assert_eq!((third.attempts, third.last_good.as_str()), (0, "0.6.0"));
        // Another user's record is not trusted.
        let other = Record { owner: "Bob".into(), ..clean.clone() };
        assert_eq!(begin(Some(&other), "0.6.0", "Ada", sid, 1, 13, "compatible", 4).attempts, 0);
        let other_sid = Record { sid: "S-1-5-21-9".into(), ..clean.clone() };
        assert_eq!(begin(Some(&other_sid), "0.6.0", "Ada", sid, 1, 14, "compatible", 5).attempts, 0);
    }

    #[test]
    fn record_round_trip_and_future_schema_rejected() {
        let dir = std::env::temp_dir().join(format!("wisp-recovery-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let r = rec();
        save(&dir, &r).unwrap();
        assert_eq!(load(&dir).unwrap(), r);
        let text = std::fs::read_to_string(path(&dir)).unwrap().replace("\"schema\": 2", "\"schema\": 3");
        std::fs::write(path(&dir), text).unwrap();
        let future = load(&dir).unwrap();
        assert!(validate(&future, "Wisp", "Ada", "S-1-5-21-1", 1).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
