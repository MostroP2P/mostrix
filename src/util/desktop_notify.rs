//! Desktop notifications for out-of-focus alerts: a popup with a short,
//! content-free text so a minimized terminal says *what* happened.
//!
//! Two delivery routes, picked once at startup by [`detect_channel`]:
//! - **OSC**: terminals with a known notification escape (kitty, foot, WezTerm,
//!   Ghostty, iTerm2) get it written by [`crate::ui::terminal_alert`] next to
//!   the bell. It reaches the user's desktop even over SSH and needs no binary.
//! - **External**: elsewhere, a local `notify-send` (with the Mostrix icon) or
//!   `osascript`, spawned fire-and-forget like [`crate::util::alert_sound`].
//!
//! Without Message Preview the text never contains trade data (amounts,
//! invoices, chat content): it can end up in a notification history or on a
//! locked screen. Preview (`notification_preview`, opt-in) adds a short snippet.

use std::path::PathBuf;
use std::process::Stdio;
use tokio::process::Command;

use crate::ui::terminal_alert::AlertKind;
use crate::util::alert_sound::SoundCommand;

pub const NOTIFICATION_TITLE: &str = "Mostrix";
const ICON_PNG: &[u8] = include_bytes!("../../static/mostrix-icon.png");
const ICON_FILE_NAME: &str = "mostrix-icon.png";

/// Notification escape sequence understood by the terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OscFlavor {
    /// `OSC 9 ; body` (iTerm2).
    Osc9,
    /// kitty's `OSC 99` desktop notification protocol.
    Osc99,
    /// `OSC 777 ; notify ; title ; body` (foot, WezTerm, Ghostty).
    Osc777,
}

/// How desktop notifications are delivered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DesktopChannel {
    /// No route (e.g. SSH into a terminal without a known escape, or Windows).
    Off,
    /// Written to the terminal as an escape sequence.
    Osc(OscFlavor),
    /// A local command (`notify-send`, `osascript`).
    External,
}

/// Pick the delivery route from environment variables (`env` = `std::env::var`).
///
/// Only terminals known to implement a notification escape get one: an unknown
/// terminal may print it or, for `OSC 9`, read it as something else (Windows
/// Terminal and ConEmu use `OSC 9` for other features). Inside tmux or screen
/// escapes need passthrough, so the local command is used instead.
pub fn detect_channel(env: impl Fn(&str) -> Option<String>) -> DesktopChannel {
    let is = |key: &str, value: &str| env(key).is_some_and(|v| v == value);
    let multiplexed = env("TMUX").is_some() || env("STY").is_some();
    let remote = env("SSH_CONNECTION").is_some() || env("SSH_TTY").is_some();

    if !multiplexed {
        let term = env("TERM").unwrap_or_default();
        if env("KITTY_WINDOW_ID").is_some() || term == "xterm-kitty" {
            return DesktopChannel::Osc(OscFlavor::Osc99);
        }
        if term.starts_with("foot")
            || is("TERM_PROGRAM", "WezTerm")
            || is("TERM_PROGRAM", "ghostty")
        {
            return DesktopChannel::Osc(OscFlavor::Osc777);
        }
        if is("TERM_PROGRAM", "iTerm.app") || is("LC_TERMINAL", "iTerm2") {
            return DesktopChannel::Osc(OscFlavor::Osc9);
        }
    }
    // Over SSH a local command would notify the remote host, not the user.
    if remote || cfg!(windows) {
        return DesktopChannel::Off;
    }
    DesktopChannel::External
}

/// Channel for this process, from the real environment.
pub fn detect_channel_from_env() -> DesktopChannel {
    detect_channel(|key| std::env::var(key).ok())
}

/// Longest preview snippet, in characters.
const PREVIEW_MAX_CHARS: usize = 100;

/// One-line, length-capped snippet of an event for the popup body.
pub fn preview_snippet(text: &str) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= PREVIEW_MAX_CHARS {
        return flat;
    }
    let cut: String = flat.chars().take(PREVIEW_MAX_CHARS - 1).collect();
    format!("{}…", cut.trim_end())
}

/// Notification body for a coalesced burst presented as `kind`.
/// `unread` is the window-title count; it is appended when above one.
/// `preview` (only passed when `notification_preview` is on) follows the kind text.
pub fn notification_body(kind: AlertKind, unread: usize, preview: Option<&str>) -> String {
    let what = match kind {
        AlertKind::TradeAction => "A trade needs your action",
        AlertKind::AssistantDm => "A dispute needs a solver",
        AlertKind::TradeUpdate => "Trade update from Mostro",
        AlertKind::SolverChat => "New message from the dispute solver",
        AlertKind::DisputeChat => "New message in a dispute chat",
        AlertKind::PeerChat => "New message from your counterparty",
    };
    let count = if unread > 1 {
        format!(" ({unread} unread)")
    } else {
        String::new()
    };
    match preview.filter(|p| !p.is_empty()) {
        Some(p) => format!("{what}{count}: {p}"),
        None => format!("{what}{count}"),
    }
}

/// Body for the Settings → Test Notification action.
pub const TEST_BODY: &str = "Test notification: alerts are working";

/// Drop characters that would end or split the escape sequence.
fn sanitize(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control() && *c != ';')
        .collect()
}

/// Base64 of `silent` for kitty's `s` key: the toast must not add the OS
/// notification sound on top of Mostrix's own tiered sound.
const OSC99_SILENT: &str = "c2lsZW50";

/// Escape sequence that shows a notification with `title` and `body`.
///
/// `id` (kitty only) must be unique per notification: kitty replaces a still
/// visible toast that has the same id. `urgent` sets kitty's critical urgency;
/// the other escapes have no urgency field.
pub fn osc_sequence(flavor: OscFlavor, title: &str, body: &str, id: &str, urgent: bool) -> String {
    let (title, body) = (sanitize(title), sanitize(body));
    match flavor {
        OscFlavor::Osc9 => format!("\x1b]9;{title}: {body}\x07"),
        OscFlavor::Osc777 => format!("\x1b]777;notify;{title};{body}\x07"),
        // Two chunks with the same id: title (d=0: more follows), then body.
        OscFlavor::Osc99 => {
            let meta = format!("i={id}:u={}:s={OSC99_SILENT}", if urgent { 2 } else { 1 });
            format!("\x1b]99;{meta}:d=0;{title}\x1b\\\x1b]99;{meta}:d=1:p=body;{body}\x1b\\")
        }
    }
}

/// Double-quoted literal for AppleScript and GVariant text (same escaping rules here).
fn quoted(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Local commands to try, in order, for the [`DesktopChannel::External`] route.
///
/// On Linux `notify-send` (libnotify) is often missing (e.g. Pop!_OS), so the
/// same `org.freedesktop.Notifications.Notify` call is retried with `gdbus`,
/// which ships with GLib on GNOME and most desktops.
pub fn external_candidates(body: &str, urgent: bool, icon: Option<&str>) -> Vec<SoundCommand> {
    if cfg!(target_os = "macos") {
        let script = format!(
            "display notification {} with title {}",
            quoted(body),
            quoted(NOTIFICATION_TITLE)
        );
        return vec![SoundCommand::from_parts(
            "osascript",
            vec!["-e".into(), script],
        )];
    }
    if cfg!(windows) {
        return Vec::new();
    }
    let mut args = vec![
        "--app-name".to_string(),
        NOTIFICATION_TITLE.to_string(),
        "--urgency".to_string(),
        if urgent { "critical" } else { "normal" }.to_string(),
    ];
    if let Some(icon) = icon {
        args.push("--icon".to_string());
        args.push(icon.to_string());
    }
    args.push(NOTIFICATION_TITLE.to_string());
    args.push(body.to_string());
    let notify_send = SoundCommand::from_parts("notify-send", args);

    // Notify(app_name, replaces_id, app_icon, summary, body, actions, hints, expire_timeout)
    let gdbus = SoundCommand::from_parts(
        "gdbus",
        [
            "call",
            "--session",
            "--dest",
            "org.freedesktop.Notifications",
            "--object-path",
            "/org/freedesktop/Notifications",
            "--method",
            "org.freedesktop.Notifications.Notify",
            // Method arguments follow; without it `-1` parses as an option.
            "--",
        ]
        .into_iter()
        .map(String::from)
        .chain([
            quoted(NOTIFICATION_TITLE),
            "0".to_string(),
            quoted(icon.unwrap_or("")),
            quoted(NOTIFICATION_TITLE),
            quoted(body),
            "[]".to_string(),
            format!("{{\"urgency\": <byte {}>}}", if urgent { 2 } else { 1 }),
            "-1".to_string(),
        ])
        .collect(),
    );
    vec![notify_send, gdbus]
}

/// Write the embedded icon to the user cache dir (once) and return its path.
async fn ensure_icon() -> Option<PathBuf> {
    let dir = dirs::cache_dir()?.join("mostrix");
    let path = dir.join(ICON_FILE_NAME);
    let up_to_date = tokio::fs::metadata(&path)
        .await
        .is_ok_and(|m| m.len() == ICON_PNG.len() as u64);
    if !up_to_date {
        tokio::fs::create_dir_all(&dir).await.ok()?;
        if let Err(e) = tokio::fs::write(&path, ICON_PNG).await {
            log::debug!("desktop notify: cannot write icon: {e}");
            return None;
        }
    }
    Some(path)
}

/// Fire-and-forget notification through a local command.
/// Must be called from within the Tokio runtime.
pub fn notify_external(kind: AlertKind, body: String) {
    let urgent = kind.is_urgent();
    tokio::spawn(async move {
        let icon = ensure_icon().await;
        let icon = icon.as_ref().and_then(|p| p.to_str());
        for candidate in external_candidates(&body, urgent, icon) {
            let status = Command::new(&candidate.program)
                .args(&candidate.args)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .await;
            match status {
                Ok(s) if s.success() => return,
                Ok(s) => log::debug!("desktop notify: {} exited with {s}", candidate.program),
                Err(e) => log::debug!("desktop notify: {} unavailable: {e}", candidate.program),
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn detect(vars: &[(&str, &str)]) -> DesktopChannel {
        let map: HashMap<String, String> = vars
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        detect_channel(|k| map.get(k).cloned())
    }

    #[test]
    fn known_terminals_get_their_escape() {
        assert_eq!(
            detect(&[("KITTY_WINDOW_ID", "1")]),
            DesktopChannel::Osc(OscFlavor::Osc99)
        );
        assert_eq!(
            detect(&[("TERM", "foot")]),
            DesktopChannel::Osc(OscFlavor::Osc777)
        );
        assert_eq!(
            detect(&[("TERM_PROGRAM", "WezTerm")]),
            DesktopChannel::Osc(OscFlavor::Osc777)
        );
        assert_eq!(
            detect(&[("TERM_PROGRAM", "ghostty")]),
            DesktopChannel::Osc(OscFlavor::Osc777)
        );
        assert_eq!(
            detect(&[("LC_TERMINAL", "iTerm2"), ("SSH_TTY", "/dev/pts/1")]),
            DesktopChannel::Osc(OscFlavor::Osc9),
            "escapes work over SSH"
        );
    }

    #[cfg(not(windows))]
    #[test]
    fn unknown_local_terminal_uses_external_command() {
        assert_eq!(
            detect(&[("TERM", "xterm-256color"), ("VTE_VERSION", "7600")]),
            DesktopChannel::External
        );
    }

    #[test]
    fn unknown_terminal_over_ssh_is_off() {
        assert_eq!(
            detect(&[("TERM", "xterm-256color"), ("SSH_CONNECTION", "1 2 3 4")]),
            DesktopChannel::Off
        );
    }

    #[cfg(not(windows))]
    #[test]
    fn multiplexer_skips_escapes() {
        assert_eq!(
            detect(&[("KITTY_WINDOW_ID", "1"), ("TMUX", "/tmp/tmux-1000/default")]),
            DesktopChannel::External
        );
        assert_eq!(
            detect(&[("KITTY_WINDOW_ID", "1"), ("TMUX", "x"), ("SSH_TTY", "y")]),
            DesktopChannel::Off
        );
    }

    #[test]
    fn body_names_the_kind_and_counts_bursts() {
        assert_eq!(
            notification_body(AlertKind::TradeAction, 1, None),
            "A trade needs your action"
        );
        assert_eq!(
            notification_body(AlertKind::PeerChat, 3, None),
            "New message from your counterparty (3 unread)"
        );
    }

    #[test]
    fn body_appends_preview_after_kind_and_count() {
        assert_eq!(
            notification_body(AlertKind::PeerChat, 2, Some("see you at 5")),
            "New message from your counterparty (2 unread): see you at 5"
        );
        assert_eq!(
            notification_body(AlertKind::PeerChat, 1, Some("")),
            "New message from your counterparty"
        );
    }

    #[test]
    fn preview_snippet_is_single_line_and_capped() {
        assert_eq!(preview_snippet("hi\n  there\tyou"), "hi there you");
        let long = "x".repeat(300);
        let snippet = preview_snippet(&long);
        assert_eq!(snippet.chars().count(), PREVIEW_MAX_CHARS);
        assert!(snippet.ends_with('…'));
    }

    #[test]
    fn osc_sequences_are_well_formed() {
        assert_eq!(
            osc_sequence(OscFlavor::Osc777, "Mostrix", "Hi", "x", true),
            "\x1b]777;notify;Mostrix;Hi\x07"
        );
        assert_eq!(
            osc_sequence(OscFlavor::Osc9, "Mostrix", "Hi", "x", true),
            "\x1b]9;Mostrix: Hi\x07"
        );
        assert_eq!(
            osc_sequence(OscFlavor::Osc99, "Mostrix", "Hi", "mostrix-7-1", false),
            "\x1b]99;i=mostrix-7-1:u=1:s=c2lsZW50:d=0;Mostrix\x1b\\\
             \x1b]99;i=mostrix-7-1:u=1:s=c2lsZW50:d=1:p=body;Hi\x1b\\"
        );
    }

    #[test]
    fn kitty_urgent_toast_is_critical_and_silent() {
        let seq = osc_sequence(OscFlavor::Osc99, "Mostrix", "Hi", "a", true);
        assert_eq!(seq.matches(":u=2:s=c2lsZW50:").count(), 2);
    }

    #[test]
    fn osc_text_cannot_break_out_of_the_sequence() {
        let seq = osc_sequence(OscFlavor::Osc777, "Mostrix", "a;b\x07c\x1b]0;x", "x", false);
        assert_eq!(seq, "\x1b]777;notify;Mostrix;abc]0x\x07");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_uses_notify_send_with_icon_and_urgency() {
        let c = external_candidates("A trade needs your action", true, Some("/tmp/i.png"));
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].program, "notify-send");
        assert_eq!(
            c[0].args,
            [
                "--app-name",
                "Mostrix",
                "--urgency",
                "critical",
                "--icon",
                "/tmp/i.png",
                "Mostrix",
                "A trade needs your action"
            ]
        );
        let c = external_candidates("x", false, None);
        assert!(c[0].args.contains(&"normal".to_string()));
        assert!(!c[0].args.contains(&"--icon".to_string()));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_falls_back_to_gdbus_notify_call() {
        let c = external_candidates("Say \"hi\"", true, Some("/tmp/i.png"));
        assert_eq!(c[1].program, "gdbus");
        assert_eq!(
            &c[1].args[9..],
            [
                "\"Mostrix\"",
                "0",
                "\"/tmp/i.png\"",
                "\"Mostrix\"",
                "\"Say \\\"hi\\\"\"",
                "[]",
                "{\"urgency\": <byte 2>}",
                "-1"
            ]
        );
    }

    #[test]
    fn embedded_icon_is_a_png() {
        assert!(ICON_PNG.starts_with(b"\x89PNG"));
    }
}
