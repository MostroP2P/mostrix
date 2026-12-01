//! Settings → Background Alerts submenu: the master switch, the per-channel
//! switches (sound, desktop notification, message preview) and a test action.
//! Labels read the live [`TerminalAlertState`], which mirrors `settings.toml`.

use super::remove_relay_popup::render_list_popup;
use super::tabs::settings_tab::NOTIFICATIONS_LABEL;
use super::terminal_alert::TerminalAlertState;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlertSettingsRow {
    /// `notifications_enabled`: every out-of-focus alert.
    Alerts,
    /// `notification_sound`.
    Sound,
    /// `notification_desktop`.
    Desktop,
    /// `notification_preview`.
    Preview,
    /// Fire every enabled channel once.
    Test,
}

pub const ALERT_SETTINGS_ROWS: [AlertSettingsRow; 5] = [
    AlertSettingsRow::Alerts,
    AlertSettingsRow::Sound,
    AlertSettingsRow::Desktop,
    AlertSettingsRow::Preview,
    AlertSettingsRow::Test,
];

pub fn alert_settings_row(idx: usize) -> Option<AlertSettingsRow> {
    ALERT_SETTINGS_ROWS.get(idx).copied()
}

fn on_off(enabled: bool) -> &'static str {
    if enabled {
        "ON"
    } else {
        "OFF"
    }
}

impl AlertSettingsRow {
    pub fn label(self, alert: &TerminalAlertState) -> String {
        match self {
            Self::Alerts => format!("{NOTIFICATIONS_LABEL}: {}", on_off(alert.enabled())),
            Self::Sound => format!("Sound: {}", on_off(alert.sound_enabled())),
            Self::Desktop => {
                format!("Desktop Notification: {}", on_off(alert.desktop_enabled()))
            }
            Self::Preview => format!("Message Preview: {}", on_off(alert.preview_enabled())),
            Self::Test => "Test Notification".to_string(),
        }
    }
}

pub fn render_alert_settings_popup(
    f: &mut ratatui::Frame,
    alert: &TerminalAlertState,
    selected: usize,
) {
    let labels: Vec<String> = ALERT_SETTINGS_ROWS
        .iter()
        .map(|row| row.label(alert))
        .collect();
    render_list_popup(
        f,
        " \u{1f514} Background Alerts ",
        "",
        &labels,
        selected,
        "\u{2191}\u{2193} move \u{2022} Enter toggle / run \u{2022} Esc close",
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    fn render(alert: &TerminalAlertState) -> String {
        let mut terminal = Terminal::new(TestBackend::new(80, 20)).unwrap();
        terminal
            .draw(|f| render_alert_settings_popup(f, alert, 0))
            .unwrap();
        terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect()
    }

    #[test]
    fn rows_map_by_index() {
        assert_eq!(alert_settings_row(0), Some(AlertSettingsRow::Alerts));
        assert_eq!(alert_settings_row(4), Some(AlertSettingsRow::Test));
        assert_eq!(alert_settings_row(5), None);
    }

    #[test]
    fn popup_shows_live_switch_states() {
        let mut alert = TerminalAlertState::new(0);
        let out = render(&alert);
        for expected in [
            "Background Alerts: ON",
            "Sound: ON",
            "Desktop Notification: ON",
            "Message Preview: OFF",
            "Test Notification",
        ] {
            assert!(out.contains(expected), "missing {expected:?}");
        }
        alert.set_sound_enabled(false);
        alert.set_preview_enabled(true);
        let out = render(&alert);
        assert!(out.contains("Sound: OFF"));
        assert!(out.contains("Message Preview: ON"));
    }
}
