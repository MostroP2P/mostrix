use ratatui::layout::{Constraint, Direction, Flex, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, List, ListItem, Paragraph};

use crate::ui::{UserRole, BACKGROUND_COLOR, PRIMARY_COLOR};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsMenuAction {
    SwitchMode,
    ChangeMostroPubkey,
    AddRelay,
    RemoveRelay,
    RestoreDefaultRelays,
    AddBlossomServer,
    RemoveBlossomServer,
    RestoreDefaultBlossomServers,
    SetBuyerLnAddress,
    ClearBuyerLnAddress,
    AddCurrencyFilter,
    ClearCurrencyFilters,
    ToggleNotifications,
    ToggleDesktopNotifications,
    TestNotification,
    ViewSeedWords,
    RestoreSession,
    ImportSeedWords,
    AddDisputeSolver,
    ChangeAdminKey,
    LinkWatchdog,
    GenerateNewKeys,
}

type SettingsMenuRow = (SettingsMenuAction, &'static str);

/// Base label for the `notifications_enabled` toggle; rendered with an ON/OFF suffix.
pub const NOTIFICATIONS_LABEL: &str = "Background Alerts";
/// Base label for the `notification_desktop` toggle; rendered with an ON/OFF suffix.
pub const DESKTOP_NOTIFICATIONS_LABEL: &str = "Desktop Popups";
/// Fires bell, sound and desktop notification once, to check they reach the user.
pub const TEST_NOTIFICATION_LABEL: &str = "Test Notification";

/// Single source of truth for Admin Settings rows (action + list label).
///
/// Admin mode intentionally omits **Generate New Keys**: `AdminAddSolver` and
/// other operator actions must be signed with the Mostro daemon nsec, which is
/// set via **Change Admin Key** — generating a fresh keypair would overwrite
/// `admin_privkey` with a key the daemon rejects.
#[allow(clippy::redundant_static_lifetimes)]
const ADMIN_SETTINGS: [SettingsMenuRow; 17] = [
    (SettingsMenuAction::SwitchMode, "Switch Mode (User ↔ Admin)"),
    (
        SettingsMenuAction::ChangeMostroPubkey,
        "Select Mostro Instance",
    ),
    (SettingsMenuAction::AddRelay, "Add Nostr Relay"),
    (SettingsMenuAction::RemoveRelay, "Remove Nostr Relay"),
    (
        SettingsMenuAction::RestoreDefaultRelays,
        "Restore Default Relays",
    ),
    (SettingsMenuAction::AddBlossomServer, "Add Blossom Server"),
    (
        SettingsMenuAction::RemoveBlossomServer,
        "Remove Blossom Server",
    ),
    (
        SettingsMenuAction::RestoreDefaultBlossomServers,
        "Restore Default Blossom Servers",
    ),
    (SettingsMenuAction::AddCurrencyFilter, "Add Currency Filter"),
    (
        SettingsMenuAction::ClearCurrencyFilters,
        "Clear Currency Filters",
    ),
    (SettingsMenuAction::ToggleNotifications, NOTIFICATIONS_LABEL),
    (
        SettingsMenuAction::ToggleDesktopNotifications,
        DESKTOP_NOTIFICATIONS_LABEL,
    ),
    (
        SettingsMenuAction::TestNotification,
        TEST_NOTIFICATION_LABEL,
    ),
    (SettingsMenuAction::ViewSeedWords, "View Seed Words"),
    (SettingsMenuAction::AddDisputeSolver, "Add Dispute Solver"),
    (SettingsMenuAction::ChangeAdminKey, "Change Admin Key"),
    (
        SettingsMenuAction::LinkWatchdog,
        "Link Watchdog (Telegram notifications)",
    ),
];

/// Single source of truth for User Settings rows (action + list label).
#[allow(clippy::redundant_static_lifetimes)]
const USER_SETTINGS: [SettingsMenuRow; 19] = [
    (SettingsMenuAction::SwitchMode, "Switch Mode (User ↔ Admin)"),
    (
        SettingsMenuAction::ChangeMostroPubkey,
        "Select Mostro Instance",
    ),
    (SettingsMenuAction::AddRelay, "Add Nostr Relay"),
    (SettingsMenuAction::RemoveRelay, "Remove Nostr Relay"),
    (
        SettingsMenuAction::RestoreDefaultRelays,
        "Restore Default Relays",
    ),
    (SettingsMenuAction::AddBlossomServer, "Add Blossom Server"),
    (
        SettingsMenuAction::RemoveBlossomServer,
        "Remove Blossom Server",
    ),
    (
        SettingsMenuAction::RestoreDefaultBlossomServers,
        "Restore Default Blossom Servers",
    ),
    (
        SettingsMenuAction::SetBuyerLnAddress,
        "Set Lightning Address (buyer)",
    ),
    (
        SettingsMenuAction::ClearBuyerLnAddress,
        "Clear Lightning Address",
    ),
    (SettingsMenuAction::AddCurrencyFilter, "Add Currency Filter"),
    (
        SettingsMenuAction::ClearCurrencyFilters,
        "Clear Currency Filters",
    ),
    (SettingsMenuAction::ToggleNotifications, NOTIFICATIONS_LABEL),
    (
        SettingsMenuAction::ToggleDesktopNotifications,
        DESKTOP_NOTIFICATIONS_LABEL,
    ),
    (
        SettingsMenuAction::TestNotification,
        TEST_NOTIFICATION_LABEL,
    ),
    (SettingsMenuAction::ViewSeedWords, "View Seed Words"),
    (SettingsMenuAction::ImportSeedWords, "Import Seed Words"),
    (SettingsMenuAction::RestoreSession, "Restore Session"),
    (SettingsMenuAction::GenerateNewKeys, "Generate New Keys"),
];

pub const ADMIN_SETTINGS_OPTIONS_COUNT: usize = ADMIN_SETTINGS.len();

pub const USER_SETTINGS_OPTIONS_COUNT: usize = USER_SETTINGS.len();

fn settings_rows(role: UserRole) -> &'static [SettingsMenuRow] {
    match role {
        UserRole::Admin => &ADMIN_SETTINGS,
        UserRole::User => &USER_SETTINGS,
    }
}

pub fn settings_action_for_index(user_role: UserRole, idx: usize) -> Option<SettingsMenuAction> {
    settings_rows(user_role).get(idx).map(|(action, _)| *action)
}

/// Package version from `Cargo.toml` (`CARGO_PKG_VERSION`).
pub const MOSTRIX_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Display label for a row; toggles show their current state.
fn row_label(
    action: SettingsMenuAction,
    label: &str,
    notifications_enabled: bool,
    desktop_enabled: bool,
) -> String {
    let on_off = |on: bool| if on { "ON" } else { "OFF" };
    match action {
        SettingsMenuAction::ToggleNotifications => {
            format!("{label}: {}", on_off(notifications_enabled))
        }
        SettingsMenuAction::ToggleDesktopNotifications => {
            format!("{label}: {}", on_off(desktop_enabled))
        }
        _ => label.to_string(),
    }
}

/// Render the Settings tab UI
///
/// Displays settings options based on user role (User or Admin).
/// The options list is centered when terminal width allows, otherwise uses full width
/// to prevent text clipping on narrow terminals.
pub fn render_settings_tab(
    f: &mut ratatui::Frame,
    area: Rect,
    user_role: UserRole,
    selected_option: usize,
    notifications_enabled: bool,
    desktop_enabled: bool,
) {
    let block = Block::default()
        .title("⚙️  Settings")
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(PRIMARY_COLOR))
        .style(Style::default().bg(BACKGROUND_COLOR));

    let inner_area = block.inner(area);
    f.render_widget(block, area);

    // On short terminals, keep mode + list + nav; drop the version row first.
    let show_version = inner_area.height >= 8;
    let chunks = if show_version {
        Layout::new(
            Direction::Vertical,
            [
                Constraint::Length(1), // spacer
                Constraint::Length(1), // mode
                Constraint::Length(1), // version
                Constraint::Length(1), // spacer
                Constraint::Min(0),    // list area
                Constraint::Length(1), // footer
            ],
        )
        .split(inner_area)
    } else {
        Layout::new(
            Direction::Vertical,
            [
                Constraint::Length(1), // spacer
                Constraint::Length(1), // mode
                Constraint::Length(1), // spacer
                Constraint::Min(0),    // list area
                Constraint::Length(1), // footer
            ],
        )
        .split(inner_area)
    };

    // Current mode display
    f.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("Current Mode: ", Style::default()),
            Span::styled(
                match user_role {
                    UserRole::User => "User",
                    UserRole::Admin => "Admin",
                },
                Style::default()
                    .fg(PRIMARY_COLOR)
                    .add_modifier(Modifier::BOLD),
            ),
        ]))
        .alignment(ratatui::layout::Alignment::Center),
        chunks[1],
    );

    let (list_chunk, footer_chunk) = if show_version {
        f.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(
                    "Mostrix ",
                    Style::default()
                        .fg(Color::DarkGray)
                        .add_modifier(Modifier::ITALIC),
                ),
                Span::styled(
                    format!("v{MOSTRIX_VERSION}"),
                    Style::default()
                        .fg(PRIMARY_COLOR)
                        .add_modifier(Modifier::BOLD),
                ),
            ]))
            .alignment(ratatui::layout::Alignment::Center),
            chunks[2],
        );
        (chunks[4], chunks[5])
    } else {
        (chunks[3], chunks[4])
    };

    let rows = settings_rows(user_role);
    let visible_rows = list_chunk.height.max(1) as usize;
    let offset = if rows.len() > visible_rows {
        selected_option.saturating_sub(visible_rows.saturating_sub(1))
    } else {
        0
    };

    let list_items: Vec<ListItem> = rows
        .iter()
        .enumerate()
        .skip(offset)
        .take(visible_rows)
        .map(|(i, (action, label))| {
            // `enumerate` runs before `skip`, so `i` is already the absolute row index.
            let style = if i == selected_option {
                Style::default()
                    .fg(PRIMARY_COLOR)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            };
            ListItem::new(Line::from(Span::styled(
                row_label(*action, label, notifications_enabled, desktop_enabled),
                style,
            )))
        })
        .collect();

    // Determine the list width based on terminal width to keep it readable
    let list_width = if inner_area.width > 60 {
        // center the list for wide terminals
        let centered = Layout::new(
            Direction::Horizontal,
            [
                Constraint::Fill(1),
                Constraint::Length(50),
                Constraint::Fill(1),
            ],
        )
        .flex(Flex::Center)
        .split(list_chunk);
        centered[1]
    } else {
        // use full width on narrow terminals
        list_chunk
    };

    let list = List::new(list_items)
        .block(
            Block::default()
                .borders(Borders::NONE)
                .style(Style::default().bg(BACKGROUND_COLOR)),
        )
        .highlight_style(
            Style::default()
                .fg(Color::White)
                .bg(PRIMARY_COLOR)
                .add_modifier(Modifier::BOLD),
        );

    f.render_widget(list, list_width);

    // Footer hint
    f.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("↑/↓", Style::default().fg(PRIMARY_COLOR)),
            Span::styled(" navigate · ", Style::default().fg(Color::White)),
            Span::styled("Enter", Style::default().fg(PRIMARY_COLOR)),
            Span::styled(" select · ", Style::default().fg(Color::White)),
            Span::styled("Shift+H", Style::default().fg(PRIMARY_COLOR)),
            Span::styled(" all options", Style::default().fg(Color::White)),
        ]))
        .alignment(ratatui::layout::Alignment::Center),
        footer_chunk,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    fn buffer_contains(buf: &ratatui::buffer::Buffer, needle: &str) -> bool {
        let mut flat = String::new();
        for y in 0..buf.area.height {
            for x in 0..buf.area.width {
                flat.push_str(buf[(x, y)].symbol());
            }
            flat.push('\n');
        }
        flat.contains(needle)
    }

    #[test]
    fn admin_settings_omit_generate_new_keys() {
        assert_eq!(ADMIN_SETTINGS_OPTIONS_COUNT, 17);
        assert!(ADMIN_SETTINGS
            .iter()
            .all(|(action, _)| *action != SettingsMenuAction::GenerateNewKeys));
        assert!(matches!(
            settings_action_for_index(UserRole::Admin, 15),
            Some(SettingsMenuAction::ChangeAdminKey)
        ));
        assert!(settings_action_for_index(UserRole::Admin, 17).is_none());
    }

    #[test]
    fn only_admins_can_link_the_watchdog() {
        // Solver notifications follow the admin key's dispute chats.
        assert_eq!(
            settings_action_for_index(UserRole::Admin, 16),
            Some(SettingsMenuAction::LinkWatchdog)
        );
        assert!(USER_SETTINGS
            .iter()
            .all(|(action, _)| *action != SettingsMenuAction::LinkWatchdog));
    }

    #[test]
    fn user_settings_keep_generate_new_keys() {
        assert!(USER_SETTINGS
            .iter()
            .any(|(action, _)| *action == SettingsMenuAction::GenerateNewKeys));
        assert_eq!(
            settings_action_for_index(UserRole::User, USER_SETTINGS_OPTIONS_COUNT - 1),
            Some(SettingsMenuAction::GenerateNewKeys)
        );
    }

    #[test]
    fn render_shows_mostrix_version_on_tall_terminal() {
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|f| {
                render_settings_tab(f, f.area(), UserRole::User, 0, true, false);
            })
            .unwrap();
        let buf = terminal.backend().buffer();
        assert!(buffer_contains(buf, "Mostrix"));
        assert!(buffer_contains(buf, &format!("v{MOSTRIX_VERSION}")));
        assert!(buffer_contains(buf, "Current Mode"));
        assert!(buffer_contains(buf, "navigate"));
    }

    #[test]
    fn render_hides_version_on_short_terminal() {
        let backend = TestBackend::new(80, 6);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|f| {
                render_settings_tab(f, f.area(), UserRole::User, 0, true, false);
            })
            .unwrap();
        let buf = terminal.backend().buffer();
        // Outer frame is 6 rows; after borders inner height is 4 (< 8), so version is omitted.
        assert!(!buffer_contains(buf, "Mostrix"));
        assert!(buffer_contains(buf, "Current Mode"));
    }

    #[test]
    fn restore_session_is_a_user_option_but_not_an_admin_one() {
        assert!(USER_SETTINGS
            .iter()
            .any(|(a, _)| *a == SettingsMenuAction::RestoreSession));
        // Admin mode signs with admin_privkey, not the identity mnemonic Mostro
        // indexes users by, so a restore there would recover nothing.
        assert!(!ADMIN_SETTINGS
            .iter()
            .any(|(a, _)| *a == SettingsMenuAction::RestoreSession));
    }

    #[test]
    fn user_menu_keeps_restore_next_to_the_key_management_rows() {
        let labels: Vec<&str> = USER_SETTINGS.iter().map(|(_, l)| *l).collect();
        let seed = labels.iter().position(|l| *l == "View Seed Words").unwrap();
        let import = labels
            .iter()
            .position(|l| *l == "Import Seed Words")
            .unwrap();
        let restore = labels.iter().position(|l| *l == "Restore Session").unwrap();
        let generate = labels
            .iter()
            .position(|l| *l == "Generate New Keys")
            .unwrap();
        assert!(seed < import && import < restore && restore < generate);
    }

    #[test]
    fn import_seed_words_is_user_only() {
        assert!(USER_SETTINGS
            .iter()
            .any(|(a, _)| *a == SettingsMenuAction::ImportSeedWords));
        assert!(!ADMIN_SETTINGS
            .iter()
            .any(|(a, _)| *a == SettingsMenuAction::ImportSeedWords));
    }

    #[test]
    fn blossom_server_rows_follow_relay_rows_in_both_menus() {
        for rows in [ADMIN_SETTINGS.as_slice(), USER_SETTINGS.as_slice()] {
            let labels: Vec<&str> = rows.iter().map(|(_, l)| *l).collect();
            let restore_relays = labels
                .iter()
                .position(|l| *l == "Restore Default Relays")
                .unwrap();
            let add_blossom = labels
                .iter()
                .position(|l| *l == "Add Blossom Server")
                .unwrap();
            let remove_blossom = labels
                .iter()
                .position(|l| *l == "Remove Blossom Server")
                .unwrap();
            let restore_blossom = labels
                .iter()
                .position(|l| *l == "Restore Default Blossom Servers")
                .unwrap();
            assert_eq!(add_blossom, restore_relays + 1);
            assert_eq!(remove_blossom, add_blossom + 1);
            assert_eq!(restore_blossom, remove_blossom + 1);
        }
    }

    #[test]
    fn render_keeps_selected_import_seed_visible_on_short_terminal() {
        let import_idx = USER_SETTINGS
            .iter()
            .position(|(a, _)| *a == SettingsMenuAction::ImportSeedWords)
            .expect("import row");
        let backend = TestBackend::new(80, 8);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|f| {
                render_settings_tab(f, f.area(), UserRole::User, import_idx, true, false);
            })
            .unwrap();
        let buf = terminal.backend().buffer();
        assert!(buffer_contains(buf, "Import Seed Words"));
    }

    #[test]
    fn scrolled_list_highlights_the_selected_row() {
        let last = USER_SETTINGS_OPTIONS_COUNT - 1;
        let mut terminal = Terminal::new(TestBackend::new(80, 10)).unwrap();
        terminal
            .draw(|f| render_settings_tab(f, f.area(), UserRole::User, last, true, true))
            .unwrap();
        let buf = terminal.backend().buffer();
        let bold_rows: Vec<String> = (0..buf.area.height)
            .filter_map(|y| {
                let line: String = (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect();
                let highlighted = (0..buf.area.width).any(|x| {
                    let c = &buf[(x, y)];
                    c.fg == PRIMARY_COLOR
                        && c.modifier.contains(Modifier::BOLD)
                        && c.symbol().chars().all(char::is_alphanumeric)
                });
                (highlighted && line.contains(USER_SETTINGS[last].1)).then_some(line)
            })
            .collect();
        assert_eq!(bold_rows.len(), 1, "selected last row must be highlighted");
        let previous = USER_SETTINGS[last - 1].1;
        let prev_highlighted = (0..buf.area.height).any(|y| {
            let line: String = (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect();
            line.contains(previous)
                && (0..buf.area.width).any(|x| buf[(x, y)].modifier.contains(Modifier::BOLD))
        });
        assert!(
            !prev_highlighted,
            "row above the selection must not be highlighted"
        );
    }

    #[test]
    fn notifications_toggle_follows_currency_filters_in_both_menus() {
        for rows in [ADMIN_SETTINGS.as_slice(), USER_SETTINGS.as_slice()] {
            let clear = rows
                .iter()
                .position(|(a, _)| *a == SettingsMenuAction::ClearCurrencyFilters)
                .unwrap();
            assert_eq!(rows[clear + 1].0, SettingsMenuAction::ToggleNotifications);
            assert_eq!(
                rows[clear + 2].0,
                SettingsMenuAction::ToggleDesktopNotifications
            );
            assert_eq!(rows[clear + 3].0, SettingsMenuAction::TestNotification);
        }
    }

    fn render_toggle_row(role: UserRole, enabled: bool) -> ratatui::buffer::Buffer {
        let idx = settings_rows(role)
            .iter()
            .position(|(a, _)| *a == SettingsMenuAction::ToggleNotifications)
            .expect("toggle row");
        let mut terminal = Terminal::new(TestBackend::new(80, 30)).unwrap();
        terminal
            .draw(|f| render_settings_tab(f, f.area(), role, idx, enabled, !enabled))
            .unwrap();
        terminal.backend().buffer().clone()
    }

    #[test]
    fn render_shows_notifications_toggle_state() {
        for role in [UserRole::User, UserRole::Admin] {
            let on = render_toggle_row(role, true);
            assert!(buffer_contains(&on, "Background Alerts: ON"));
            assert!(buffer_contains(&on, "Desktop Popups: OFF"));
            let off = render_toggle_row(role, false);
            assert!(buffer_contains(&off, "Background Alerts: OFF"));
            assert!(buffer_contains(&off, "Desktop Popups: ON"));
        }
    }
}
