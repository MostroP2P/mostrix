//! Desktop notifications for out-of-focus alerts: a popup with a short,
//! content-free text so a minimized terminal says *what* happened.
//!
//! Two delivery routes, picked once at startup by [`detect_channel`]:
//! - **OSC**: terminals with a known notification escape (kitty, foot, WezTerm,
//!   Ghostty, iTerm2) get it written by [`crate::ui::terminal_alert`] next to
//!   the bell. It reaches the user's desktop even over SSH and needs no binary.
//! - **External**: elsewhere, a local `notify-send` (with the Mostrix icon),
//!   `osascript`, or on Windows a toast shown by `powershell.exe`, spawned
//!   fire-and-forget like [`crate::util::alert_sound`].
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
    /// No route (e.g. SSH into a terminal without a known escape).
    Off,
    /// Written to the terminal as an escape sequence.
    Osc(OscFlavor),
    /// A local command (`notify-send`, `osascript`, a Windows toast via `powershell.exe`).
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
    if remote {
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

/// Characters that can reorder or hide text without being visible: every
/// Unicode bidi format character (LRM / RLM / ALM marks, the LRE…RLO embeddings
/// and overrides, the LRI…PDI isolates), zero-width and invisible operators,
/// the Mongolian vowel separator, interlinear annotation marks, tag characters
/// (usable to smuggle hidden text) and the BOM.
fn is_unsafe_format_char(c: char) -> bool {
    matches!(
        c,
        '\u{061C}'
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2069}'
            | '\u{FEFF}'
            | '\u{FFF9}'..='\u{FFFB}'
            | '\u{E0000}'..='\u{E007F}'
    )
}

/// One-line, length-capped snippet of an event for the popup body.
///
/// The text is remote-controlled (chat), so control characters (NUL makes
/// `Command::arg` fail, which would suppress the popup) and bidi / zero-width
/// formatting characters (which can disguise the text) are turned into spaces
/// before whitespace is collapsed and the cap applied.
pub fn preview_snippet(text: &str) -> String {
    let cleaned: String = text
        .chars()
        .map(|c| {
            if c.is_control() || is_unsafe_format_char(c) {
                ' '
            } else {
                c
            }
        })
        .collect();
    let flat = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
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

/// Escape freedesktop body markup (`<b>`, `<a href>`, `<img>`…), which most
/// notification servers render: preview text must show as typed.
fn markup_escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// `notify-send` runs the body through `g_strcompress`, which would turn a
/// literal `\n` or `\\` in chat text into escapes; double backslashes first.
fn notify_send_body(text: &str) -> String {
    markup_escaped(text).replace('\\', "\\\\")
}

/// AppUserModelID of Windows PowerShell, registered on every Windows 10/11
/// install. An unregistered id makes `Show` fail silently, and registering one
/// for Mostrix would need a Start Menu shortcut, so toasts borrow this one
/// (Windows labels them "Windows PowerShell"; the toast text says Mostrix).
const WINDOWS_TOAST_APP_ID: &str =
    "{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\WindowsPowerShell\\v1.0\\powershell.exe";

/// XML text with every character outside a small safe set written as a
/// numeric character reference. The result has no quote of any kind (incl.
/// PowerShell's Unicode quotes), so it is inert inside a single-quoted
/// PowerShell string as well as in XML. Control characters and the
/// noncharacters U+FFFE / U+FFFF are dropped (XML 1.0 cannot carry them, even
/// as references, and `LoadXml` would reject the whole toast).
fn xml_inert(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control() && !matches!(c, '\u{FFFE}' | '\u{FFFF}'))
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, ' ' | '.' | ',' | ':' | '(' | ')' | '-') {
                c.to_string()
            } else {
                format!("&#{};", c as u32)
            }
        })
        .collect()
}

/// Toast XML: title + body, optional icon, no toast sound (Mostrix plays its own
/// tiered sound). Urgent toasts stay on screen longer.
pub fn windows_toast_xml(body: &str, urgent: bool, icon: Option<&str>) -> String {
    let duration = if urgent { "long" } else { "short" };
    let image = icon
        .map(|path| {
            let uri = format!("file:///{}", path.replace('\\', "/"));
            format!(
                r#"<image placement="appLogoOverride" src="{}"/>"#,
                xml_inert(&uri)
            )
        })
        .unwrap_or_default();
    format!(
        r#"<toast duration="{duration}"><visual><binding template="ToastGeneric"><text>{}</text><text>{}</text>{image}</binding></visual><audio silent="true"/></toast>"#,
        xml_inert(NOTIFICATION_TITLE),
        xml_inert(body),
    )
}

/// `powershell.exe` command that shows the toast through the WinRT toast API
/// (Windows PowerShell 5.1 ships on every Windows 10/11; `pwsh` 7 cannot load
/// WinRT types). The script goes through `-EncodedCommand` (UTF-16LE base64),
/// so no command-line quoting is involved.
fn windows_toast_command(body: &str, urgent: bool, icon: Option<&str>) -> SoundCommand {
    use base64::{engine::general_purpose::STANDARD, Engine};
    let script = format!(
        "$ErrorActionPreference = 'Stop'\n\
         $null = [Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime]\n\
         $null = [Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType = WindowsRuntime]\n\
         $xml = New-Object Windows.Data.Xml.Dom.XmlDocument\n\
         $xml.LoadXml('{}')\n\
         [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('{WINDOWS_TOAST_APP_ID}').Show([Windows.UI.Notifications.ToastNotification]::new($xml))\n",
        windows_toast_xml(body, urgent, icon)
    );
    let utf16: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    SoundCommand::from_parts(
        "powershell.exe",
        [
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-EncodedCommand",
        ]
        .into_iter()
        .map(String::from)
        .chain([STANDARD.encode(utf16)])
        .collect(),
    )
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
        return vec![windows_toast_command(body, urgent, icon)];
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
    args.push(notify_send_body(body));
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
            quoted(&markup_escaped(body)),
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
    fn preview_snippet_strips_controls_and_bidi_overrides() {
        // A NUL would make `Command::arg` fail and suppress the popup.
        let snippet = preview_snippet("pay\0me\x1b[31m now\u{202E}gnp.exe\u{200B}!");
        assert_eq!(snippet, "pay me [31m now gnp.exe !");
        assert!(snippet
            .chars()
            .all(|c| !c.is_control() && !is_unsafe_format_char(c)));
        // ALM (not caught by `is_control`) and tag characters (hidden text).
        assert_eq!(preview_snippet("a\u{061C}b\u{E0041}c"), "a b c");
    }

    #[test]
    fn linux_body_shows_markup_and_backslashes_literally() {
        assert_eq!(
            markup_escaped("<b>x</b> & <a href=\"u\">"),
            "&lt;b&gt;x&lt;/b&gt; &amp; &lt;a href=\"u\"&gt;"
        );
        // notify-send `g_strcompress`es the body: `\n` must stay two characters.
        assert_eq!(notify_send_body(r"a\nb\\c<"), r"a\\nb\\\\c&lt;");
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
    fn windows_toast_text_cannot_break_out() {
        // Quotes (ASCII and PowerShell's Unicode ones), markup and controls.
        let hostile = "a'b\u{2019}c\"<x>&$(calc)\x07`d";
        let inert = xml_inert(hostile);
        assert!(!inert.contains(['\'', '\u{2018}', '\u{2019}', '"', '<', '>', '$', '`']));
        assert_eq!(
            inert,
            "a&#39;b&#8217;c&#34;&#60;x&#62;&#38;&#36;(calc)&#96;d"
        );
        // Noncharacters XML 1.0 rejects even as references; other Unicode is kept.
        assert_eq!(
            xml_inert("a\u{FFFE}b\u{FFFF}c\u{FFFD}é"),
            "abc&#65533;&#233;"
        );
    }

    #[test]
    fn windows_toast_xml_is_silent_with_icon_and_urgency() {
        let xml = windows_toast_xml("Hi", true, Some(r"C:\Users\me\mostrix-icon.png"));
        assert!(xml.starts_with(r#"<toast duration="long">"#));
        assert!(xml.contains("<text>Mostrix</text><text>Hi</text>"));
        assert!(xml.contains(r#"<audio silent="true"/>"#));
        assert!(
            xml.contains("placement=\"appLogoOverride\" src=\"file:&#47;&#47;&#47;C:&#47;Users")
        );
        let xml = windows_toast_xml("Hi", false, None);
        assert!(xml.starts_with(r#"<toast duration="short">"#));
        assert!(!xml.contains("<image"));
    }

    #[test]
    fn windows_toast_command_encodes_the_script() {
        use base64::{engine::general_purpose::STANDARD, Engine};
        let c = windows_toast_command("Hi", false, None);
        assert_eq!(c.program, "powershell.exe");
        assert_eq!(c.args[c.args.len() - 2], "-EncodedCommand");
        let bytes = STANDARD.decode(c.args.last().unwrap()).unwrap();
        let utf16: Vec<u16> = bytes
            .chunks(2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .collect();
        let script = String::from_utf16(&utf16).unwrap();
        assert!(script.contains("CreateToastNotifier('{1AC14E77"));
        assert!(script.contains("<text>Hi</text>"));
    }

    #[cfg(windows)]
    #[test]
    fn windows_uses_a_powershell_toast() {
        let c = external_candidates("x", true, None);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].program, "powershell.exe");
    }

    #[test]
    fn embedded_icon_is_a_png() {
        assert!(ICON_PNG.starts_with(b"\x89PNG"));
    }
}
