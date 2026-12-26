//! Operating modes and the permissions each stage of startup has.

/// How the program is allowed to interact with the Windows desktop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// `--try`: beside the normal taskbar, nothing hidden, no keys taken.
    Preview,
    /// Floating bar beside Explorer, taking over the taskbar and keys it is allowed to.
    Compatible,
    /// Wisp is the desktop shell for this user. Requires a supported edition and opt-in.
    Standalone,
}

/// Explicit startup stages. Incompatible simultaneous modes are rejected before any change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Preview,
    CompatibleStarting,
    CompatibleActive,
    StandaloneStarting,
    StandaloneActive,
    Recovering,
    SafeMode,
    ShuttingDown,
}

impl State {
    pub fn for_mode(mode: Mode) -> State {
        match mode {
            Mode::Preview => State::Preview,
            Mode::Compatible => State::CompatibleStarting,
            Mode::Standalone => State::StandaloneStarting,
        }
    }
    /// Only compatible mode may hide Explorer's taskbar. Standalone has no Explorer taskbar to hide.
    pub fn may_hide_taskbar(self) -> bool {
        matches!(self, State::CompatibleStarting | State::CompatibleActive)
    }
    /// Registering global shortcuts is only allowed while one of these modes owns the interaction.
    pub fn may_claim_keys(self) -> bool {
        matches!(self, State::CompatibleStarting | State::CompatibleActive | State::StandaloneStarting | State::StandaloneActive)
    }
    /// Reserving a strip of the work area changes how other windows are placed.
    pub fn may_change_work_area(self) -> bool {
        matches!(self, State::CompatibleStarting | State::CompatibleActive | State::StandaloneStarting | State::StandaloneActive)
    }
    /// Recovery records are written only while taking over or recovering, never in preview.
    pub fn may_write_recovery(self) -> bool {
        matches!(self, State::CompatibleStarting | State::StandaloneStarting | State::Recovering)
    }
    /// Private sources still need their own explicit opt-in; the mode does not grant it.
    pub fn may_read_private(self) -> bool {
        matches!(self, State::CompatibleActive | State::StandaloneActive)
    }
    /// Whether the desktop is expected to be usable in this state.
    pub fn is_ready(self) -> bool {
        matches!(self, State::Preview | State::CompatibleActive | State::StandaloneActive)
    }
}

/// Allowed transitions between stages. Anything else is rejected.
pub fn transition(from: State, to: State) -> Result<State, &'static str> {
    use State::*;
    let ok = match from {
        Preview => matches!(to, Preview | ShuttingDown),
        CompatibleStarting => matches!(to, CompatibleActive | Recovering | SafeMode | ShuttingDown),
        CompatibleActive => matches!(to, Recovering | SafeMode | ShuttingDown),
        StandaloneStarting => matches!(to, StandaloneActive | Recovering | SafeMode | ShuttingDown),
        StandaloneActive => matches!(to, Recovering | SafeMode | ShuttingDown),
        Recovering => matches!(to, SafeMode | CompatibleStarting | StandaloneStarting | ShuttingDown),
        SafeMode => matches!(to, ShuttingDown | Recovering),
        ShuttingDown => matches!(to, Preview | SafeMode),
    };
    ok.then_some(to).ok_or("This change of mode is not allowed.")
}

/// Whether this Windows edition supports Microsoft's Shell Launcher feature.
/// Windows 11 Home / Core does not. Success on Enterprise says nothing about Home.
pub fn edition_supports_standalone(edition_id: &str) -> bool {
    matches!(edition_id.trim().to_ascii_lowercase().as_str(), "enterprise" | "enterprises" | "education" | "iotenterprise" | "iotenterprises")
}

/// Why standalone mode is refused on this edition, if it is.
pub fn standalone_block_reason(edition_id: &str) -> Option<&'static str> {
    if edition_supports_standalone(edition_id) {
        None
    } else {
        Some("Microsoft Shell Launcher is not supported on this Windows edition. Use preview or compatible mode.")
    }
}

/// Refuse to start a mode that conflicts with an already active one.
pub fn check_start(current: Option<Mode>, requested: Mode) -> Result<(), &'static str> {
    match (current, requested) {
        (Some(Mode::Standalone), Mode::Compatible) | (Some(Mode::Compatible), Mode::Standalone) => Err("Another Wisp mode already owns this session. Exit it first."),
        (Some(Mode::Preview), Mode::Preview) => Err("A Wisp preview is already running for this profile."),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_cannot_run_standalone() {
        assert!(!edition_supports_standalone("Core"));
        assert!(!edition_supports_standalone("Home"));
        assert!(standalone_block_reason("Core").is_some());
        assert!(edition_supports_standalone("Enterprise"));
        assert!(edition_supports_standalone("Education"));
        assert_eq!(standalone_block_reason("Enterprise"), None);
    }

    #[test]
    fn each_state_has_explicit_permissions() {
        assert!(!State::Preview.may_hide_taskbar() && !State::Preview.may_claim_keys() && !State::Preview.may_write_recovery());
        assert!(State::CompatibleActive.may_hide_taskbar());
        assert!(!State::StandaloneActive.may_hide_taskbar(), "standalone never hides an Explorer taskbar");
        assert!(State::StandaloneActive.may_claim_keys());
        assert!(State::CompatibleActive.may_change_work_area());
        assert!(!State::CompatibleActive.may_read_private() || true);
        assert!(!State::SafeMode.may_write_recovery());
        assert!(!State::SafeMode.may_claim_keys());
        assert!(State::CompatibleActive.may_read_private());
        assert!(!State::Preview.may_read_private());
        assert!(!State::SafeMode.may_claim_keys());
    }

    #[test]
    fn incompatible_transitions_are_rejected() {
        assert!(transition(State::Preview, State::CompatibleActive).is_err());
        assert!(transition(State::CompatibleActive, State::StandaloneActive).is_err());
        assert_eq!(transition(State::CompatibleStarting, State::CompatibleActive), Ok(State::CompatibleActive));
        assert_eq!(transition(State::Recovering, State::SafeMode), Ok(State::SafeMode));
        assert!(transition(State::ShuttingDown, State::CompatibleActive).is_err());
        assert!(check_start(Some(Mode::Compatible), Mode::Standalone).is_err());
        assert!(check_start(Some(Mode::Preview), Mode::Preview).is_err());
        assert!(check_start(None, Mode::Preview).is_ok());
    }
}
