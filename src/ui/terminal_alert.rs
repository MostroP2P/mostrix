//! Out-of-focus alerts: terminal bell, notification sound request, desktop
//! notification and window-title unread badge, all behind the
//! `notifications_enabled` setting. Sound, desktop popup and message preview
//! have their own switches (`notification_sound`, `notification_desktop`,
//! `notification_preview`), set from Settings → Background Alerts.
//!
//! Events (trade DMs, chat messages) and focus/input changes only mutate
//! [`TerminalAlertState`]. Bytes reach the terminal exclusively through
//! [`TerminalAlertState::flush`], which the main loop calls right after
//! `terminal.draw` so escape sequences never interleave with a frame.

use std::io::{self, Write};
use std::time::{Duration, Instant};

use mostro_core::message::Action;

use crate::util::desktop_notify::{self, DesktopChannel, NOTIFICATION_TITLE};

pub const APP_TITLE: &str = "Mostrix";
/// xterm window op: save the current window title on the terminal's title stack.
/// Terminals without a title stack ignore it.
pub const PUSH_TITLE: &str = "\x1b[22;0t";
/// xterm window op: restore the window title saved by [`PUSH_TITLE`].
pub const POP_TITLE: &str = "\x1b[23;0t";
const BELL: &str = "\x07";
/// Bursts (e.g. several DMs in one relay batch) ring / play once.
const ATTENTION_COOLDOWN: Duration = Duration::from_secs(3);
/// Without focus reporting, recent keyboard/mouse input is the only presence signal.
const IDLE_BEFORE_ALERT_WHEN_FOCUS_UNKNOWN: Duration = Duration::from_secs(30);

/// What an alert is about. Variants are declared from lowest to highest
/// priority, so `max` picks the one a coalesced burst should be presented as.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AlertKind {
    /// Kind-14 chat from the trade counterparty.
    PeerChat,
    /// Admin side: a new message in a dispute chat (buyer or seller).
    DisputeChat,
    /// User side: a new message from the solver in a dispute chat.
    SolverChat,
    /// Trade DM from Mostro that only reports progress.
    TradeUpdate,
    /// Admin side: an assistant (e.g. Serbero) handed off a dispute or failed to open it.
    AssistantDm,
    /// Trade DM from Mostro that asks the local user to act.
    TradeAction,
}

impl AlertKind {
    /// Classify a trade DM by its action alone. Covers the actions Mostro sends
    /// only to the party that must act; role-dependent ones (e.g. `FiatSentOk`,
    /// which only the seller acts on) are upgraded by the caller from the stored
    /// trade row (`orders::local_user_must_act`).
    pub fn from_trade_action(action: &Action) -> Self {
        match action {
            Action::AddInvoice
            | Action::PayInvoice
            | Action::PayBondInvoice
            | Action::AddBondInvoice
            | Action::HoldInvoicePaymentAccepted
            | Action::CooperativeCancelInitiatedByPeer
            | Action::DisputeInitiatedByPeer => Self::TradeAction,
            _ => Self::TradeUpdate,
        }
    }

    /// Urgent alerts break through the burst cooldown once (see [`TerminalAlertState::flush`]).
    pub fn is_urgent(self) -> bool {
        matches!(self, Self::TradeAction | Self::AssistantDm)
    }
}

/// Terminal focus as reported by `FocusGained` / `FocusLost`.
/// Stays `Unknown` until the first report (not every terminal/multiplexer sends them).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    Unknown,
    Focused,
    Unfocused,
}

#[derive(Debug)]
pub struct TerminalAlertState {
    enabled: bool,
    /// Unix seconds at launch; older events are startup hydration, not news.
    launch_ts: i64,
    focus: Focus,
    last_input: Option<Instant>,
    unread: usize,
    /// Highest-priority kind owed a bell + sound since the last flush.
    pending: Option<AlertKind>,
    /// When the bell last rang, and for what.
    last_attention: Option<(Instant, AlertKind)>,
    /// Set by [`Self::flush`]; the main loop plays the sound (needs the async runtime).
    sound_requested: Option<AlertKind>,
    /// Count currently rendered in the window title (0 = title untouched / restored).
    shown_badge: usize,
    /// Route for desktop notifications, detected once at startup.
    desktop: DesktopChannel,
    desktop_enabled: bool,
    /// Mostrix plays its own sound (the terminal bell is separate and always rings).
    sound_enabled: bool,
    /// Desktop popups include a snippet of the event (opt-in: it can expose trade data).
    preview_enabled: bool,
    /// Snippet for the pending kind, kept only while `preview_enabled`.
    pending_preview: Option<String>,
    /// The pending alert is Settings → Test Notification.
    test_pending: bool,
    /// Set by [`Self::flush`] on the [`DesktopChannel::External`] route; the main
    /// loop spawns the notifier (needs the async runtime).
    desktop_requested: Option<(AlertKind, String)>,
    /// Sequence number for kitty notification ids (`mostrix-<pid>-<n>`).
    desktop_seq: u64,
}

impl TerminalAlertState {
    pub fn new(launch_ts: i64) -> Self {
        Self {
            enabled: true,
            launch_ts,
            focus: Focus::Unknown,
            last_input: None,
            unread: 0,
            pending: None,
            last_attention: None,
            sound_requested: None,
            shown_badge: 0,
            desktop: DesktopChannel::Off,
            desktop_enabled: true,
            sound_enabled: true,
            preview_enabled: false,
            pending_preview: None,
            test_pending: false,
            desktop_requested: None,
            desktop_seq: 0,
        }
    }

    pub fn set_desktop_channel(&mut self, channel: DesktopChannel) {
        self.desktop = channel;
    }

    pub fn desktop_channel(&self) -> DesktopChannel {
        self.desktop
    }

    pub fn set_desktop_enabled(&mut self, enabled: bool) {
        self.desktop_enabled = enabled;
    }

    pub fn desktop_enabled(&self) -> bool {
        self.desktop_enabled
    }

    pub fn set_sound_enabled(&mut self, enabled: bool) {
        self.sound_enabled = enabled;
    }

    pub fn sound_enabled(&self) -> bool {
        self.sound_enabled
    }

    pub fn set_preview_enabled(&mut self, enabled: bool) {
        self.preview_enabled = enabled;
        if !enabled {
            self.pending_preview = None;
        }
    }

    pub fn preview_enabled(&self) -> bool {
        self.preview_enabled
    }

    /// Settings → Test Notification: fire every channel on the next flush,
    /// even while focused and inside the cooldown. Returns `false` (no-op)
    /// when alerts are off.
    pub fn request_test(&mut self) -> bool {
        if !self.enabled {
            return false;
        }
        self.pending = Some(AlertKind::TradeAction);
        self.test_pending = true;
        self.last_attention = None;
        true
    }

    /// Notification for the main loop to show through a local command, once per flushed alert.
    pub fn take_desktop_request(&mut self) -> Option<(AlertKind, String)> {
        self.desktop_requested.take()
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        if !enabled {
            self.clear_unread();
        }
    }

    /// Mirror every alert switch from `settings`. Called at startup before any
    /// listener can deliver an event (the preview snippet is decided when the
    /// event is recorded) and again each frame to follow on-disk edits.
    pub fn apply_settings(&mut self, settings: &crate::settings::Settings) {
        self.set_enabled(settings.notifications_enabled);
        self.set_desktop_enabled(settings.notification_desktop);
        self.set_sound_enabled(settings.notification_sound);
        self.set_preview_enabled(settings.notification_preview);
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn focus(&self) -> Focus {
        self.focus
    }

    pub fn unread(&self) -> usize {
        self.unread
    }

    pub fn set_focus(&mut self, focused: bool) {
        if focused {
            self.focus = Focus::Focused;
            self.clear_unread();
        } else {
            self.focus = Focus::Unfocused;
        }
    }

    /// Keyboard / mouse / paste input: the user is looking at Mostrix.
    pub fn note_input(&mut self, now: Instant) {
        self.last_input = Some(now);
        self.clear_unread();
    }

    /// Record a new `kind` event with rumor timestamp `event_ts`. Returns whether it alerted.
    pub fn record_event(&mut self, event_ts: i64, kind: AlertKind) -> bool {
        self.record(event_ts, kind, None, Instant::now())
    }

    /// Like [`Self::record_event`], with a snippet (chat text, DM subject…) shown
    /// in the desktop popup when `notification_preview` is on; dropped otherwise.
    pub fn record_event_with_preview(
        &mut self,
        event_ts: i64,
        kind: AlertKind,
        preview: &str,
    ) -> bool {
        self.record(event_ts, kind, Some(preview), Instant::now())
    }

    pub fn record_event_at(&mut self, event_ts: i64, kind: AlertKind, now: Instant) -> bool {
        self.record(event_ts, kind, None, now)
    }

    fn record(
        &mut self,
        event_ts: i64,
        kind: AlertKind,
        preview: Option<&str>,
        now: Instant,
    ) -> bool {
        if !self.enabled || event_ts < self.launch_ts || self.user_is_present(now) {
            return false;
        }
        self.unread = self.unread.saturating_add(1);
        // The popup previews the latest event of the highest pending kind.
        if self.pending.is_none_or(|p| kind >= p) {
            self.pending = Some(kind);
            self.pending_preview = preview
                .filter(|_| self.preview_enabled)
                .map(desktop_notify::preview_snippet);
        }
        true
    }

    /// The kind to play a sound for, once per flushed alert; resets on read.
    pub fn take_sound_request(&mut self) -> Option<AlertKind> {
        self.sound_requested.take()
    }

    fn user_is_present(&self, now: Instant) -> bool {
        match self.focus {
            Focus::Focused => true,
            Focus::Unfocused => false,
            Focus::Unknown => self.last_input.is_some_and(|t| {
                now.saturating_duration_since(t) < IDLE_BEFORE_ALERT_WHEN_FOCUS_UNKNOWN
            }),
        }
    }

    fn clear_unread(&mut self) {
        self.unread = 0;
        self.pending = None;
        self.pending_preview = None;
        self.test_pending = false;
    }

    /// Bursts ring once per [`ATTENTION_COOLDOWN`], except that an urgent kind
    /// still rings when the bell inside the cooldown was for a non-urgent one
    /// (a chat ping must not swallow an invoice request right after it).
    fn should_ring(&self, kind: AlertKind, now: Instant) -> bool {
        match self.last_attention {
            None => true,
            Some((t, last_kind)) => {
                now.saturating_duration_since(t) >= ATTENTION_COOLDOWN
                    || (kind.is_urgent() && !last_kind.is_urgent())
            }
        }
    }

    /// Write pending bell / title changes to `out` and arm [`Self::take_sound_request`].
    /// No-op when nothing changed.
    pub fn flush(&mut self, out: &mut impl Write, now: Instant) -> io::Result<()> {
        let mut wrote = false;
        if let Some(kind) = self.pending.take() {
            if self.should_ring(kind, now) {
                self.last_attention = Some((now, kind));
                if self.sound_enabled {
                    self.sound_requested = Some(kind);
                }
                out.write_all(BELL.as_bytes())?;
                self.notify_desktop(out, kind)?;
                wrote = true;
            }
        }
        self.test_pending = false;
        self.pending_preview = None;
        if self.unread != self.shown_badge {
            // Raw OSC 0 rather than crossterm `SetTitle`, which may bypass `out` via WinAPI.
            write!(out, "\x1b]0;{}\x07", title_text(self.unread))?;
            if self.unread == 0 {
                // Title-stack terminals get their original title back; others keep "Mostrix".
                out.write_all(POP_TITLE.as_bytes())?;
                out.write_all(PUSH_TITLE.as_bytes())?;
            }
            self.shown_badge = self.unread;
            wrote = true;
        }
        if wrote {
            out.flush()?;
        }
        Ok(())
    }
}

impl TerminalAlertState {
    /// Show the desktop notification for a ringing alert: written to `out` on
    /// the OSC route, handed to the main loop on the external one.
    fn notify_desktop(&mut self, out: &mut impl Write, kind: AlertKind) -> io::Result<()> {
        if !self.desktop_enabled {
            return Ok(());
        }
        let body = if self.test_pending {
            desktop_notify::TEST_BODY.to_string()
        } else {
            desktop_notify::notification_body(kind, self.unread, self.pending_preview.as_deref())
        };
        match self.desktop {
            DesktopChannel::Off => {}
            DesktopChannel::Osc(flavor) => {
                self.desktop_seq += 1;
                let id = format!("mostrix-{}-{}", std::process::id(), self.desktop_seq);
                let seq = desktop_notify::osc_sequence(
                    flavor,
                    NOTIFICATION_TITLE,
                    &body,
                    &id,
                    kind.is_urgent(),
                );
                out.write_all(seq.as_bytes())?;
            }
            DesktopChannel::External => self.desktop_requested = Some((kind, body)),
        }
        Ok(())
    }
}

pub fn title_text(unread: usize) -> String {
    if unread == 0 {
        APP_TITLE.to_string()
    } else {
        format!("({unread}) {APP_TITLE}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAUNCH: i64 = 1_000;
    const RESTORE_TITLE: &str = "\x1b]0;Mostrix\x07";

    fn state() -> TerminalAlertState {
        TerminalAlertState::new(LAUNCH)
    }

    fn flushed(s: &mut TerminalAlertState, now: Instant) -> String {
        let mut out = Vec::new();
        s.flush(&mut out, now).expect("flush");
        String::from_utf8(out).expect("utf8")
    }

    #[test]
    fn title_text_shows_count_only_when_unread() {
        assert_eq!(title_text(0), "Mostrix");
        assert_eq!(title_text(3), "(3) Mostrix");
    }

    #[test]
    fn events_before_launch_are_historical() {
        let mut s = state();
        s.set_focus(false);
        assert!(!s.record_event_at(LAUNCH - 1, AlertKind::PeerChat, Instant::now()));
        assert_eq!(s.unread(), 0);
        assert!(s.record_event_at(LAUNCH, AlertKind::PeerChat, Instant::now()));
    }

    #[test]
    fn unfocused_event_rings_bell_sets_badge_and_requests_sound() {
        let mut s = state();
        s.set_focus(false);
        let now = Instant::now();
        assert!(s.record_event_at(LAUNCH + 1, AlertKind::PeerChat, now));
        assert!(s.record_event_at(LAUNCH + 2, AlertKind::PeerChat, now));
        assert!(s.take_sound_request().is_none(), "only armed by flush");
        let out = flushed(&mut s, now);
        assert_eq!(out.matches(BELL).count(), 2, "bell + OSC title terminator");
        assert!(out.contains("(2) Mostrix"));
        assert!(!out.contains(POP_TITLE));
        assert!(s.take_sound_request().is_some());
        assert!(s.take_sound_request().is_none());
    }

    #[test]
    fn focused_user_gets_no_alert() {
        let mut s = state();
        s.set_focus(true);
        assert!(!s.record_event_at(LAUNCH + 1, AlertKind::PeerChat, Instant::now()));
        assert_eq!(flushed(&mut s, Instant::now()), "");
        assert!(s.take_sound_request().is_none());
    }

    #[test]
    fn unknown_focus_alerts_only_after_idle() {
        let mut s = state();
        let t0 = Instant::now();
        assert_eq!(s.focus(), Focus::Unknown);
        s.note_input(t0);
        assert!(!s.record_event_at(LAUNCH + 1, AlertKind::PeerChat, t0 + Duration::from_secs(5)));
        assert!(s.record_event_at(
            LAUNCH + 1,
            AlertKind::PeerChat,
            t0 + Duration::from_secs(31)
        ));
    }

    #[test]
    fn unknown_focus_without_any_input_alerts() {
        let mut s = state();
        assert!(s.record_event_at(LAUNCH + 1, AlertKind::PeerChat, Instant::now()));
    }

    #[test]
    fn regaining_focus_clears_badge_and_restores_title() {
        let mut s = state();
        s.set_focus(false);
        let now = Instant::now();
        s.record_event_at(LAUNCH + 1, AlertKind::PeerChat, now);
        flushed(&mut s, now);

        s.set_focus(true);
        assert_eq!(s.unread(), 0);
        let out = flushed(&mut s, now);
        assert!(out.contains(RESTORE_TITLE));
        assert!(out.ends_with(&format!("{POP_TITLE}{PUSH_TITLE}")));
        assert_eq!(flushed(&mut s, now), "", "restore is written once");
    }

    #[test]
    fn input_clears_unread_and_pending_bell() {
        let mut s = state();
        s.set_focus(false);
        let now = Instant::now();
        s.record_event_at(LAUNCH + 1, AlertKind::PeerChat, now);
        s.note_input(now);
        assert_eq!(s.unread(), 0);
        assert_eq!(flushed(&mut s, now), "");
    }

    #[test]
    fn bell_and_sound_respect_cooldown() {
        let mut s = state();
        s.set_focus(false);
        let t0 = Instant::now();
        s.record_event_at(LAUNCH + 1, AlertKind::PeerChat, t0);
        assert!(flushed(&mut s, t0).starts_with(BELL));
        assert!(s.take_sound_request().is_some());

        let t1 = t0 + Duration::from_secs(1);
        s.record_event_at(LAUNCH + 2, AlertKind::PeerChat, t1);
        assert!(!flushed(&mut s, t1).starts_with(BELL));
        assert!(s.take_sound_request().is_none());

        let t2 = t0 + Duration::from_secs(4);
        s.record_event_at(LAUNCH + 3, AlertKind::PeerChat, t2);
        assert!(flushed(&mut s, t2).starts_with(BELL));
        assert!(s.take_sound_request().is_some());
    }

    #[test]
    fn disabled_records_nothing() {
        let mut s = state();
        s.set_enabled(false);
        s.set_focus(false);
        let now = Instant::now();
        assert!(!s.record_event_at(LAUNCH + 1, AlertKind::PeerChat, now));
        assert_eq!(flushed(&mut s, now), "");
        assert!(s.take_sound_request().is_none());
    }

    #[test]
    fn disabling_clears_shown_badge_and_reenabling_starts_fresh() {
        let mut s = state();
        s.set_focus(false);
        let now = Instant::now();
        s.record_event_at(LAUNCH + 1, AlertKind::PeerChat, now);
        flushed(&mut s, now);

        s.set_enabled(false);
        assert!(!s.enabled());
        assert_eq!(s.unread(), 0);
        assert!(flushed(&mut s, now).contains(RESTORE_TITLE));

        s.set_enabled(true);
        assert_eq!(flushed(&mut s, now), "", "old count must not come back");
    }

    #[test]
    fn trade_actions_needing_input_are_urgent() {
        for action in [
            Action::AddInvoice,
            Action::PayInvoice,
            Action::PayBondInvoice,
            Action::AddBondInvoice,
            Action::HoldInvoicePaymentAccepted,
            Action::CooperativeCancelInitiatedByPeer,
            Action::DisputeInitiatedByPeer,
        ] {
            assert_eq!(
                AlertKind::from_trade_action(&action),
                AlertKind::TradeAction
            );
        }
        for action in [
            Action::BuyerInvoiceAccepted,
            Action::Released,
            Action::Canceled,
        ] {
            assert_eq!(
                AlertKind::from_trade_action(&action),
                AlertKind::TradeUpdate
            );
        }
        assert!(AlertKind::TradeAction.is_urgent());
        assert!(AlertKind::AssistantDm.is_urgent());
        assert!(!AlertKind::PeerChat.is_urgent());
        assert!(!AlertKind::TradeUpdate.is_urgent());
    }

    #[test]
    fn burst_requests_sound_for_highest_priority_kind() {
        let mut s = state();
        s.set_focus(false);
        let now = Instant::now();
        s.record_event_at(LAUNCH + 1, AlertKind::PeerChat, now);
        s.record_event_at(LAUNCH + 2, AlertKind::TradeAction, now);
        s.record_event_at(LAUNCH + 3, AlertKind::SolverChat, now);
        flushed(&mut s, now);
        assert_eq!(s.take_sound_request(), Some(AlertKind::TradeAction));
    }

    #[test]
    fn urgent_event_breaks_cooldown_after_non_urgent_bell() {
        let mut s = state();
        s.set_focus(false);
        let t0 = Instant::now();
        s.record_event_at(LAUNCH + 1, AlertKind::PeerChat, t0);
        flushed(&mut s, t0);
        assert_eq!(s.take_sound_request(), Some(AlertKind::PeerChat));

        let t1 = t0 + Duration::from_secs(1);
        s.record_event_at(LAUNCH + 2, AlertKind::TradeAction, t1);
        assert!(flushed(&mut s, t1).starts_with(BELL));
        assert_eq!(s.take_sound_request(), Some(AlertKind::TradeAction));

        // A second urgent event inside the cooldown is coalesced as usual.
        let t2 = t1 + Duration::from_secs(1);
        s.record_event_at(LAUNCH + 3, AlertKind::AssistantDm, t2);
        assert!(!flushed(&mut s, t2).starts_with(BELL));
        assert!(s.take_sound_request().is_none());
    }

    #[test]
    fn non_urgent_event_respects_cooldown_after_urgent_bell() {
        let mut s = state();
        s.set_focus(false);
        let t0 = Instant::now();
        s.record_event_at(LAUNCH + 1, AlertKind::TradeAction, t0);
        flushed(&mut s, t0);
        s.take_sound_request();

        let t1 = t0 + Duration::from_secs(1);
        s.record_event_at(LAUNCH + 2, AlertKind::PeerChat, t1);
        assert!(!flushed(&mut s, t1).starts_with(BELL));
        assert!(s.take_sound_request().is_none());
        assert_eq!(s.unread(), 2, "badge still counts it");
    }

    use crate::util::desktop_notify::OscFlavor;

    fn unfocused_with(channel: DesktopChannel) -> TerminalAlertState {
        let mut s = state();
        s.set_focus(false);
        s.set_desktop_channel(channel);
        s
    }

    #[test]
    fn osc_route_writes_notification_after_bell() {
        let mut s = unfocused_with(DesktopChannel::Osc(OscFlavor::Osc777));
        let now = Instant::now();
        s.record_event_at(LAUNCH + 1, AlertKind::TradeAction, now);
        let out = flushed(&mut s, now);
        assert!(out.starts_with(&format!(
            "{BELL}\x1b]777;notify;Mostrix;A trade needs your action\x07"
        )));
        assert!(s.take_desktop_request().is_none());
    }

    #[test]
    fn each_kitty_toast_gets_a_fresh_id() {
        let mut s = unfocused_with(DesktopChannel::Osc(OscFlavor::Osc99));
        let t0 = Instant::now();
        s.record_event_at(LAUNCH + 1, AlertKind::PeerChat, t0);
        let first = flushed(&mut s, t0);
        // Urgent right after a chat breaks the cooldown: it must be a new toast.
        s.record_event_at(LAUNCH + 2, AlertKind::TradeAction, t0);
        let second = flushed(&mut s, t0);
        let id = |out: &str| {
            out.split("]99;i=")
                .nth(1)
                .unwrap()
                .split(':')
                .next()
                .unwrap()
                .to_string()
        };
        assert_ne!(id(&first), id(&second));
        assert!(second.contains(":u=2:"));
    }

    #[test]
    fn external_route_hands_notification_to_main_loop() {
        let mut s = unfocused_with(DesktopChannel::External);
        let now = Instant::now();
        s.record_event_at(LAUNCH + 1, AlertKind::PeerChat, now);
        s.record_event_at(LAUNCH + 2, AlertKind::PeerChat, now);
        let out = flushed(&mut s, now);
        assert!(!out.contains("777"));
        assert_eq!(
            s.take_desktop_request(),
            Some((
                AlertKind::PeerChat,
                "New message from your counterparty (2 unread)".to_string()
            ))
        );
        assert!(s.take_desktop_request().is_none());
    }

    #[test]
    fn desktop_notification_follows_bell_cooldown() {
        let mut s = unfocused_with(DesktopChannel::External);
        let t0 = Instant::now();
        s.record_event_at(LAUNCH + 1, AlertKind::PeerChat, t0);
        flushed(&mut s, t0);
        assert!(s.take_desktop_request().is_some());
        let t1 = t0 + Duration::from_secs(1);
        s.record_event_at(LAUNCH + 2, AlertKind::PeerChat, t1);
        flushed(&mut s, t1);
        assert!(s.take_desktop_request().is_none());
    }

    #[test]
    fn desktop_disabled_keeps_bell_and_sound() {
        let mut s = unfocused_with(DesktopChannel::Osc(OscFlavor::Osc9));
        s.set_desktop_enabled(false);
        let now = Instant::now();
        s.record_event_at(LAUNCH + 1, AlertKind::TradeAction, now);
        let out = flushed(&mut s, now);
        assert!(out.starts_with(BELL));
        assert!(!out.contains("\x1b]9;"));
        assert!(s.take_sound_request().is_some());
    }

    #[test]
    fn test_request_fires_while_focused_and_inside_cooldown() {
        let mut s = state();
        s.set_desktop_channel(DesktopChannel::External);
        s.set_focus(false);
        let t0 = Instant::now();
        s.record_event_at(LAUNCH + 1, AlertKind::TradeAction, t0);
        flushed(&mut s, t0);
        s.take_desktop_request();
        s.take_sound_request();

        s.set_focus(true);
        assert!(s.request_test());
        let out = flushed(&mut s, t0 + Duration::from_secs(1));
        assert!(out.starts_with(BELL));
        assert_eq!(s.take_sound_request(), Some(AlertKind::TradeAction));
        assert_eq!(
            s.take_desktop_request(),
            Some((
                AlertKind::TradeAction,
                desktop_notify::TEST_BODY.to_string()
            ))
        );
        assert_eq!(s.unread(), 0, "a test is not unread news");
    }

    #[test]
    fn test_request_is_refused_when_alerts_are_off() {
        let mut s = state();
        s.set_enabled(false);
        assert!(!s.request_test());
        assert_eq!(flushed(&mut s, Instant::now()), "");
    }

    #[test]
    fn sound_switch_off_keeps_bell_but_requests_no_sound() {
        let mut s = state();
        s.set_focus(false);
        s.set_sound_enabled(false);
        let now = Instant::now();
        s.record_event_at(LAUNCH + 1, AlertKind::TradeAction, now);
        assert!(flushed(&mut s, now).starts_with(BELL));
        assert!(s.take_sound_request().is_none());
    }

    #[test]
    fn preview_is_dropped_unless_enabled() {
        let mut s = unfocused_with(DesktopChannel::External);
        s.record_event_with_preview(LAUNCH + 1, AlertKind::PeerChat, "secret text");
        flushed(&mut s, Instant::now());
        let (_, body) = s.take_desktop_request().expect("popup");
        assert!(!body.contains("secret"));
    }

    #[test]
    fn saved_preview_switch_applies_to_the_first_event() {
        let mut s = unfocused_with(DesktopChannel::External);
        let saved = crate::settings::Settings {
            notification_desktop: true,
            notification_preview: true,
            ..crate::settings::Settings::default()
        };
        s.apply_settings(&saved);
        s.record_event_with_preview(LAUNCH + 1, AlertKind::PeerChat, "first chat");
        flushed(&mut s, Instant::now());
        let (_, body) = s.take_desktop_request().expect("popup");
        assert!(body.contains("first chat"), "{body}");
    }

    #[test]
    fn preview_follows_latest_event_of_highest_kind() {
        let mut s = unfocused_with(DesktopChannel::External);
        s.set_preview_enabled(true);
        s.record_event_with_preview(LAUNCH + 1, AlertKind::TradeAction, "pay-invoice");
        s.record_event_with_preview(LAUNCH + 2, AlertKind::PeerChat, "hello");
        flushed(&mut s, Instant::now());
        let (kind, body) = s.take_desktop_request().expect("popup");
        assert_eq!(kind, AlertKind::TradeAction);
        assert!(body.contains("pay-invoice"), "{body}");
        assert!(!body.contains("hello"), "{body}");
    }

    #[test]
    fn preview_does_not_leak_into_the_next_alert() {
        let mut s = unfocused_with(DesktopChannel::External);
        s.set_preview_enabled(true);
        let t0 = Instant::now();
        s.record_event_with_preview(LAUNCH + 1, AlertKind::PeerChat, "first");
        flushed(&mut s, t0);
        s.take_desktop_request();
        let t1 = t0 + Duration::from_secs(5);
        s.record_event_at(LAUNCH + 2, AlertKind::PeerChat, t1);
        flushed(&mut s, t1);
        let (_, body) = s.take_desktop_request().expect("popup");
        assert!(!body.contains("first"), "{body}");
    }
}
