//! Local notification sound for out-of-focus alerts.
//!
//! Many terminals (e.g. on Pop!_OS / GNOME) turn the bell into a silent taskbar
//! hint, so Mostrix also plays a short desktop sound itself. Players are
//! external commands tried in order; stdio is detached so nothing reaches the TUI.
//!
//! The sound depends on the alert's [`SoundTier`], so a request to act is
//! distinguishable from a chat ping without looking at the screen.

use std::path::Path;
use std::process::Stdio;
use tokio::process::Command;

use crate::ui::terminal_alert::AlertKind;

const FREEDESKTOP_DIR: &str = "/usr/share/sounds/freedesktop/stereo";
/// Generic sounds tried after a tier's own ones (older or trimmed sound themes).
const FREEDESKTOP_FALLBACKS: &[&str] = &["message.oga", "bell.oga"];

/// How an alert sounds. Several [`AlertKind`]s share a tier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundTier {
    /// The user must act (invoice, bond, release, dispute handoff).
    Urgent,
    /// Trade progress from Mostro that needs no input.
    Update,
    /// A new chat message.
    Chat,
}

impl SoundTier {
    pub fn for_kind(kind: AlertKind) -> Self {
        match kind {
            AlertKind::TradeAction | AlertKind::AssistantDm => Self::Urgent,
            AlertKind::TradeUpdate => Self::Update,
            AlertKind::PeerChat | AlertKind::SolverChat | AlertKind::DisputeChat => Self::Chat,
        }
    }

    /// Freedesktop sound theme files, most specific first.
    fn freedesktop_files(self) -> &'static [&'static str] {
        match self {
            Self::Urgent => &["dialog-warning.oga", "window-attention.oga"],
            Self::Update => &["dialog-information.oga", "complete.oga"],
            Self::Chat => &["message-new-instant.oga"],
        }
    }

    /// Sound theme event id for `canberra-gtk-play --id`.
    fn canberra_id(self) -> &'static str {
        match self {
            Self::Urgent => "dialog-warning",
            Self::Update => "dialog-information",
            Self::Chat => "message-new-instant",
        }
    }

    fn macos_sound(self) -> &'static str {
        match self {
            Self::Urgent => "/System/Library/Sounds/Sosumi.aiff",
            Self::Update => "/System/Library/Sounds/Ping.aiff",
            Self::Chat => "/System/Library/Sounds/Glass.aiff",
        }
    }

    fn windows_sound(self) -> &'static str {
        match self {
            Self::Urgent => "Exclamation",
            Self::Update | Self::Chat => "Asterisk",
        }
    }
}

/// One external command invocation (sound player, notifier).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SoundCommand {
    pub program: String,
    pub args: Vec<String>,
}

impl SoundCommand {
    pub fn from_parts(program: &str, args: Vec<String>) -> Self {
        Self {
            program: program.to_string(),
            args,
        }
    }

    fn new(program: &str, args: &[&str]) -> Self {
        Self {
            program: program.to_string(),
            args: args.iter().map(|a| a.to_string()).collect(),
        }
    }
}

/// Players to try, in order, for an alert of `tier`.
pub fn sound_candidates(
    tier: SoundTier,
    remote_session: bool,
    file_exists: impl Fn(&str) -> bool,
) -> Vec<SoundCommand> {
    // Over SSH the players would sound on the remote host, not at the user.
    if remote_session {
        return Vec::new();
    }
    if cfg!(target_os = "macos") {
        return vec![SoundCommand::new("afplay", &[tier.macos_sound()])];
    }
    if cfg!(windows) {
        let script = format!(
            "[System.Media.SystemSounds]::{}.Play()",
            tier.windows_sound()
        );
        return vec![SoundCommand::new(
            "powershell",
            &["-NoProfile", "-Command", &script],
        )];
    }
    let mut out = Vec::new();
    let file = tier
        .freedesktop_files()
        .iter()
        .chain(FREEDESKTOP_FALLBACKS)
        .map(|name| format!("{FREEDESKTOP_DIR}/{name}"))
        .find(|path| file_exists(path));
    if let Some(file) = file {
        out.push(SoundCommand::new("paplay", &[&file]));
        out.push(SoundCommand::new("pw-play", &[&file]));
    }
    out.push(SoundCommand::new(
        "canberra-gtk-play",
        &["--id", tier.canberra_id()],
    ));
    out
}

fn is_remote_session() -> bool {
    std::env::var_os("SSH_CONNECTION").is_some() || std::env::var_os("SSH_TTY").is_some()
}

/// Fire-and-forget: try each candidate for `kind` until one exits successfully.
/// Must be called from within the Tokio runtime.
pub fn play_alert_sound(kind: AlertKind) {
    let tier = SoundTier::for_kind(kind);
    let candidates = sound_candidates(tier, is_remote_session(), |p| Path::new(p).exists());
    if candidates.is_empty() {
        return;
    }
    tokio::spawn(async move {
        for candidate in candidates {
            let status = Command::new(&candidate.program)
                .args(&candidate.args)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .await;
            match status {
                Ok(s) if s.success() => return,
                Ok(s) => log::debug!("alert sound: {} exited with {s}", candidate.program),
                Err(e) => log::debug!("alert sound: {} unavailable: {e}", candidate.program),
            }
        }
        log::debug!("alert sound: no player succeeded");
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    fn sound(name: &str) -> String {
        format!("{FREEDESKTOP_DIR}/{name}")
    }

    #[test]
    fn kinds_map_to_tiers() {
        assert_eq!(
            SoundTier::for_kind(AlertKind::TradeAction),
            SoundTier::Urgent
        );
        assert_eq!(
            SoundTier::for_kind(AlertKind::AssistantDm),
            SoundTier::Urgent
        );
        assert_eq!(
            SoundTier::for_kind(AlertKind::TradeUpdate),
            SoundTier::Update
        );
        for kind in [
            AlertKind::PeerChat,
            AlertKind::SolverChat,
            AlertKind::DisputeChat,
        ] {
            assert_eq!(SoundTier::for_kind(kind), SoundTier::Chat);
        }
    }

    #[test]
    fn remote_session_skips_players() {
        assert!(sound_candidates(SoundTier::Urgent, true, |_| true).is_empty());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_tiers_pick_their_own_sound_when_installed() {
        for (tier, file, id) in [
            (SoundTier::Urgent, "dialog-warning.oga", "dialog-warning"),
            (
                SoundTier::Update,
                "dialog-information.oga",
                "dialog-information",
            ),
            (
                SoundTier::Chat,
                "message-new-instant.oga",
                "message-new-instant",
            ),
        ] {
            let c = sound_candidates(tier, false, |_| true);
            assert_eq!(c[0], SoundCommand::new("paplay", &[&sound(file)]));
            assert_eq!(c[1], SoundCommand::new("pw-play", &[&sound(file)]));
            assert_eq!(c[2], SoundCommand::new("canberra-gtk-play", &["--id", id]));
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_tier_falls_back_to_its_second_then_generic_sound() {
        let c = sound_candidates(SoundTier::Urgent, false, |p| {
            p.ends_with("window-attention.oga")
        });
        assert_eq!(c[0].args, vec![sound("window-attention.oga")]);

        let c = sound_candidates(SoundTier::Update, false, |p| p.ends_with("message.oga"));
        assert_eq!(c[0].args, vec![sound("message.oga")]);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_without_sound_files_falls_back_to_canberra() {
        let c = sound_candidates(SoundTier::Chat, false, |_| false);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].program, "canberra-gtk-play");
    }
}
