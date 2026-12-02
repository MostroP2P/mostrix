use ratatui::layout::{Constraint, Flex, Layout};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Wrap};

use super::constants::*;
use super::{AppState, DisputeFilter, BACKGROUND_COLOR, PRIMARY_COLOR};
use crate::ui::navigation::{AdminTab, Tab, UserRole, UserTab};

const NOTIFICATIONS_HELP_USER: &str = "Toggle ON/OFF all out-of-focus alerts (bell, badge, sound, popup) for new trade messages and chats. Saves notifications_enabled in settings.toml.";
/// Admins are also alerted when Serbero hands a dispute to a person or
/// could not start mediating it.
const NOTIFICATIONS_HELP_ADMIN: &str = "Toggle ON/OFF all out-of-focus alerts (bell, badge, sound, popup) for new trade messages, chats, Serbero handoffs and failed openings. Saves notifications_enabled in settings.toml.";
const TEST_NOTIFICATION_HELP: &str = "Ring the bell, play the urgent sound and show a desktop notification once, to check alerts reach you. Needs Background Alerts ON; the popup also needs Desktop Popups ON.";
const DESKTOP_NOTIFICATIONS_HELP: &str = "Toggle ON/OFF the desktop popup (\"A trade needs your action\", ...) shown with each background alert. It never includes amounts, invoices or chat text, but it can appear on the lock screen and in notification history. Saves notification_desktop in settings.toml.";
const MY_TRADES_FULL_HELP_MIN_WIDTH: u16 = 60;
const ORDERS_FULL_HELP_MIN_HEIGHT: u16 = 11;
const ORDERS_FULL_HELP_MIN_WIDTH: u16 = 48;

/// Renders the context-aware keyboard shortcuts popup (Ctrl+H, and Shift+H on My Trades).
pub fn render_help_popup(f: &mut ratatui::Frame, app: &AppState, tab: Tab) {
    let area = f.area();
    let (title, plain_lines) = help_content(app, tab);
    let narrow_my_trades =
        matches!(tab, Tab::User(UserTab::MyTrades)) && area.width < MY_TRADES_FULL_HELP_MIN_WIDTH;
    let narrow_orders =
        matches!(tab, Tab::User(UserTab::Orders)) && area.width < ORDERS_FULL_HELP_MIN_WIDTH;
    let compact_orders = matches!(tab, Tab::User(UserTab::Orders))
        && (area.height < ORDERS_FULL_HELP_MIN_HEIGHT || narrow_orders);

    // Match Settings Shift+H: compact rows, styled shortcut + description, full viewport height.
    let compact_chrome = matches!(
        tab,
        Tab::Admin(AdminTab::DisputesInProgress)
            | Tab::Admin(AdminTab::Observer)
            | Tab::User(UserTab::Orders)
            | Tab::User(UserTab::MyTrades)
    );

    let (popup_width, popup_height) = if compact_chrome {
        (78u16.min(area.width), area.height.saturating_sub(2).max(6))
    } else {
        // Size from wrapped rows so narrow terminals keep the close hint (AGENTS.md).
        let width = 64u16.min(area.width);
        let inner_width = width.saturating_sub(2);
        let rows: usize = plain_lines
            .iter()
            .map(|s| wrapped_rows(&Line::raw(s.clone()), inner_width))
            .sum::<usize>()
            .max(1)
            + 1
            + wrapped_rows(&Line::raw(HELP_CLOSE_HINT), inner_width);
        let rows = u16::try_from(rows).unwrap_or(u16::MAX);
        (
            width,
            rows.saturating_add(2).min(area.height.saturating_sub(2)),
        )
    };

    let popup = {
        let [p] = Layout::horizontal([Constraint::Length(popup_width)])
            .flex(Flex::Center)
            .areas(area);
        let [p] = Layout::vertical([Constraint::Length(popup_height)])
            .flex(Flex::Center)
            .areas(p);
        p
    };

    f.render_widget(Clear, popup);

    let block = Block::default()
        .title(Span::styled(
            title,
            Style::default()
                .fg(PRIMARY_COLOR)
                .add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .style(Style::default().bg(BACKGROUND_COLOR));
    let inner = block.inner(popup);
    f.render_widget(block, popup);

    let compact_my_trades = if matches!(tab, Tab::User(UserTab::MyTrades)) {
        let full_lines: Vec<_> = std::iter::once(help_my_trades_intro())
            .chain(plain_lines.iter().map(|line| help_shortcut_line(line)))
            .chain(std::iter::once(Line::raw(HELP_CLOSE_HINT)))
            .collect();
        narrow_my_trades
            || Paragraph::new(full_lines)
                .wrap(Wrap { trim: true })
                .line_count(inner.width.max(1))
                > usize::from(inner.height)
    } else {
        false
    };

    if compact_chrome {
        let mut lines: Vec<Line<'static>> = Vec::new();
        if matches!(tab, Tab::Admin(AdminTab::DisputesInProgress)) {
            lines.push(help_disputes_in_progress_intro());
        } else if matches!(tab, Tab::Admin(AdminTab::Observer)) {
            lines.extend(compact_observer_help(inner.width, inner.height));
        } else if compact_orders {
            lines.extend(compact_orders_help(
                narrow_orders,
                inner.width,
                inner.height,
            ));
        } else if compact_my_trades {
            lines.extend(compact_my_trades_help(
                narrow_my_trades,
                inner.width,
                inner.height,
            ));
        } else if matches!(tab, Tab::User(UserTab::Orders)) {
            for s in &plain_lines {
                lines.push(help_shortcut_line(s));
            }
        } else {
            lines.push(help_my_trades_intro());
        }
        if matches!(tab, Tab::Admin(AdminTab::DisputesInProgress)) {
            // Close hint takes the last rows; fit the rest (AGENTS.md short terminals).
            let close_rows = wrapped_rows(&Line::raw(HELP_CLOSE_HINT), inner.width);
            lines = fit_disputes_in_progress_help(
                lines,
                plain_lines,
                inner.width,
                usize::from(inner.height).saturating_sub(close_rows),
            );
        } else if !compact_my_trades
            && !matches!(
                tab,
                Tab::User(UserTab::Orders) | Tab::Admin(AdminTab::Observer)
            )
        {
            for s in plain_lines {
                lines.push(help_shortcut_line(&s));
            }
        }
        let close_hint = if compact_orders {
            compact_orders_close_hint(inner.width)
        } else {
            HELP_CLOSE_HINT
        };
        lines.push(Line::from(Span::styled(
            close_hint,
            Style::default().fg(Color::DarkGray),
        )));
        let paragraph = Paragraph::new(Text::from(lines)).wrap(Wrap { trim: true });
        f.render_widget(paragraph, inner);
    } else {
        // Close hint (and its spacer) take the last rows; trailing shortcuts give
        // way to a "…" line on short terminals (AGENTS.md).
        let close = Line::from(Span::styled(
            HELP_CLOSE_HINT,
            Style::default().fg(Color::DarkGray),
        ));
        let more = Line::from(Span::styled(
            HELP_MORE_ON_TALLER_TERMINAL,
            Style::default().fg(Color::DarkGray),
        ));
        let width = inner.width.max(1);
        let rows = usize::from(inner.height);
        let close_rows = wrapped_rows(&close, width);
        let content: Vec<Line<'static>> = plain_lines
            .into_iter()
            .map(|s| Line::from(Span::styled(s, Style::default().fg(Color::White))))
            .collect();
        let content_rows: usize = content.iter().map(|l| wrapped_rows(l, width)).sum();
        let mut all = if content_rows + 1 + close_rows <= rows {
            let mut all = content;
            all.push(Line::from(""));
            all
        } else {
            // Real shortcuts first; the "…" hint only if a row is left for it.
            let budget = rows.saturating_sub(close_rows);
            let mut used = 0;
            let mut kept: Vec<Line<'static>> = content
                .into_iter()
                .take_while(|l| {
                    used += wrapped_rows(l, width);
                    used <= budget
                })
                .collect();
            let kept_rows: usize = kept.iter().map(|l| wrapped_rows(l, width)).sum();
            if kept_rows + wrapped_rows(&more, width) <= budget {
                kept.push(more);
            }
            kept
        };
        all.push(close);
        let paragraph = Paragraph::new(all).wrap(Wrap { trim: true });
        f.render_widget(paragraph, inner);
    }
}

/// Full reference for every Settings menu row (Shift+H on Settings).
pub fn render_settings_instructions_popup(f: &mut ratatui::Frame, user_role: UserRole) {
    let area = f.area();
    let (title, mut lines) = settings_instruction_lines(user_role);

    let intro = Line::from(vec![
        Span::styled(
            "Each row below matches one Settings list item. ",
            Style::default().fg(Color::DarkGray),
        ),
        Span::styled("↑/↓", Style::default().fg(PRIMARY_COLOR)),
        Span::styled(" move · ", Style::default().fg(Color::DarkGray)),
        Span::styled("Enter", Style::default().fg(PRIMARY_COLOR)),
        Span::styled(" runs it.", Style::default().fg(Color::DarkGray)),
    ]);
    lines.insert(0, intro);

    lines.push(Line::from(Span::styled(
        SETTINGS_INSTRUCTIONS_CLOSE_HINT,
        Style::default().fg(Color::DarkGray),
    )));

    // Use (nearly) the full viewport height so wrapped text has room on short terminals. A naive
    // `line_count + borders` cap undersizes the block when there are few logical lines but long
    // wrapped rows, which made content clip on e.g. 24-row terminals.
    let popup_width = 78u16.min(area.width);
    let popup_height = area.height.saturating_sub(2).max(6);

    let popup = {
        let [p] = Layout::horizontal([Constraint::Length(popup_width)])
            .flex(Flex::Center)
            .areas(area);
        let [p] = Layout::vertical([Constraint::Length(popup_height)])
            .flex(Flex::Center)
            .areas(p);
        p
    };

    f.render_widget(Clear, popup);

    let block = Block::default()
        .title(Span::styled(
            title,
            Style::default()
                .fg(PRIMARY_COLOR)
                .add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .style(Style::default().bg(BACKGROUND_COLOR));
    let inner = block.inner(popup);
    f.render_widget(block, popup);

    let text = Text::from(lines);
    let paragraph = Paragraph::new(text).wrap(Wrap { trim: true });
    f.render_widget(paragraph, inner);
}

fn settings_instruction_block_style() -> (Style, Style) {
    let title = Style::default()
        .fg(PRIMARY_COLOR)
        .add_modifier(Modifier::BOLD);
    let body = Style::default().fg(Color::Gray);
    (title, body)
}

/// Rows `line` takes once wrapped to `width` (same wrap as the popup body).
fn wrapped_rows(line: &Line<'static>, width: u16) -> usize {
    Paragraph::new(line.clone())
        .wrap(Wrap { trim: true })
        .line_count(width)
}

/// Disputes in Progress help within `rows` rendered rows at `width`: the
/// intro goes first when space is short, then trailing shortcuts, replaced by
/// a "…" line so the user knows a taller terminal shows the rest.
fn fit_disputes_in_progress_help(
    intro: Vec<Line<'static>>,
    shortcuts: Vec<String>,
    width: u16,
    rows: usize,
) -> Vec<Line<'static>> {
    let height =
        |lines: &[Line<'static>]| -> usize { lines.iter().map(|l| wrapped_rows(l, width)).sum() };
    let shortcut_lines: Vec<Line<'static>> =
        shortcuts.iter().map(|s| help_shortcut_line(s)).collect();
    if height(&intro) + height(&shortcut_lines) <= rows {
        return intro.into_iter().chain(shortcut_lines).collect();
    }
    if height(&shortcut_lines) <= rows {
        return shortcut_lines;
    }
    let more = Line::from(Span::styled(
        HELP_MORE_ON_TALLER_TERMINAL,
        Style::default().fg(Color::DarkGray),
    ));
    let budget = rows.saturating_sub(wrapped_rows(&more, width));
    let mut used = 0;
    let mut lines: Vec<Line<'static>> = shortcut_lines
        .into_iter()
        .take_while(|l| {
            used += wrapped_rows(l, width);
            used <= budget
        })
        .collect();
    if height(&lines) + wrapped_rows(&more, width) <= rows {
        lines.push(more);
    }
    lines
}

fn help_disputes_in_progress_intro() -> Line<'static> {
    Line::from(vec![
        Span::styled(
            "Sidebar: pick a dispute · ",
            Style::default().fg(Color::DarkGray),
        ),
        Span::styled("↑/↓", Style::default().fg(PRIMARY_COLOR)),
        Span::styled(" · ", Style::default().fg(Color::DarkGray)),
        Span::styled("Tab", Style::default().fg(PRIMARY_COLOR)),
        Span::styled(" party · ", Style::default().fg(Color::DarkGray)),
        Span::styled("Shift+C", Style::default().fg(PRIMARY_COLOR)),
        Span::styled(" filter.", Style::default().fg(Color::DarkGray)),
    ])
}

fn help_my_trades_intro() -> Line<'static> {
    Line::from(vec![
        Span::styled(
            "Sidebar: pick an order · ",
            Style::default().fg(Color::DarkGray),
        ),
        Span::styled("Ctrl+I", Style::default().fg(PRIMARY_COLOR)),
        Span::styled(" INSERT · ", Style::default().fg(Color::DarkGray)),
        Span::styled("Esc", Style::default().fg(PRIMARY_COLOR)),
        Span::styled(" COMMAND · ", Style::default().fg(Color::DarkGray)),
        Span::styled("Ctrl+H", Style::default().fg(PRIMARY_COLOR)),
        Span::styled(" / ", Style::default().fg(Color::DarkGray)),
        Span::styled("Shift+H", Style::default().fg(PRIMARY_COLOR)),
        Span::styled(" for this panel.", Style::default().fg(Color::DarkGray)),
    ])
}

fn compact_observer_help(inner_width: u16, inner_height: u16) -> Vec<Line<'static>> {
    let width = inner_width.max(1);
    let close_rows = wrapped_rows(&Line::raw(HELP_CLOSE_HINT), width);
    let mut available_rows = usize::from(inner_height).saturating_sub(close_rows);

    let full_lines: Vec<_> = [
        HELP_OBS_ENTER_LOAD,
        HELP_OBS_CTRL_K_ACTIONS,
        HELP_CHAT_COPY,
        HELP_CHAT_COPY_KEYS,
        HELP_OBS_CTRL_L_CLEAR,
        HELP_OBS_CTRL_S_ATTACH,
        HELP_OBS_ESC_CLEAR_ERR,
        HELP_OBS_SCROLL_LINE,
        HELP_OBS_SCROLL_PAGE,
        HELP_OBS_PASTE_SHARED_KEY,
    ]
    .into_iter()
    .map(help_shortcut_line)
    .collect();
    if full_lines
        .iter()
        .map(|line| wrapped_rows(line, width))
        .sum::<usize>()
        <= available_rows
    {
        return full_lines;
    }

    let (title_style, _) = settings_instruction_block_style();
    // Essentials first (fit on 20x8), then fill remaining height with feasible extras.
    let candidate_rows: &[&str] = if width < 36 {
        // Keep each row short enough for ~20-col terminals (no mid-row wrap).
        &[
            "Enter Ctrl+K",
            "Ctrl+L Ctrl+C",
            "Esc Ctrl+S",
            "↑↓ PgUp/PgDn",
            HELP_OBS_PASTE_SHARED_KEY,
        ]
    } else {
        &[
            "Enter: Load Shared key",
            "Ctrl+K: Actions",
            "Ctrl+C: Copy; Copy: ↑↓ Enter Esc",
            "Ctrl+L: Clear all",
            "Ctrl+S: Save attachment",
            "Esc: Dismiss error",
            "↑↓ PgUp/PgDn: Scroll",
            HELP_OBS_PASTE_SHARED_KEY,
        ]
    };
    candidate_rows
        .iter()
        .map(|row| Line::from(Span::styled((*row).to_string(), title_style)))
        .take_while(|line| {
            let rows = wrapped_rows(line, width);
            if rows > available_rows {
                return false;
            }
            available_rows -= rows;
            true
        })
        .collect()
}

fn compact_my_trades_help(narrow: bool, inner_width: u16, inner_height: u16) -> Vec<Line<'static>> {
    let width = inner_width.max(1);
    let close_rows = wrapped_rows(&Line::raw(HELP_CLOSE_HINT), width);
    let mut available_rows = usize::from(inner_height).saturating_sub(close_rows);
    if !narrow {
        let lines: Vec<_> = [
            "↑↓ / Enter: Select order / send message",
            "Ctrl+C: Copy; ↑↓: Select; Enter: Copy; Esc: Cancel",
            "Ctrl+I / Esc: INSERT typing / COMMAND shortcuts",
            "Tab / Ctrl+K: Peer-Solver chat / trade actions",
            "Shift+C / Shift+F: Cancel / fiat sent (COMMAND)",
            "Shift+R / Shift+D: Release / dispute (COMMAND)",
            "Shift+U: Refresh order details from Mostro (COMMAND)",
        ]
        .into_iter()
        .map(help_shortcut_line)
        .collect();
        if lines
            .iter()
            .map(|line| wrapped_rows(line, width))
            .sum::<usize>()
            <= available_rows
        {
            return lines;
        }
    }

    let (title_style, _) = settings_instruction_block_style();
    // Copy rows come first so they survive the smallest popup; the rest are packed to the width.
    let mut rows = vec![
        String::from("↑↓ Enter Ctrl+C"),
        String::from("Copy: ↑↓ Enter Esc"),
    ];
    let mut packed = String::new();
    for key in [
        "Tab", "Ctrl+I", "Esc", "Ctrl+K", "Shift+C", "Shift+F", "Shift+R", "Shift+D", "Shift+U",
    ] {
        if !packed.is_empty() && packed.len() + 2 + key.len() > usize::from(width) {
            rows.push(std::mem::take(&mut packed));
        }
        if !packed.is_empty() {
            packed.push_str("  ");
        }
        packed.push_str(key);
    }
    rows.push(packed);
    rows.into_iter()
        .map(|row| Line::from(Span::styled(row, title_style)))
        .take_while(|line| {
            let rows = wrapped_rows(line, width);
            if rows > available_rows {
                return false;
            }
            available_rows -= rows;
            true
        })
        .collect()
}

fn compact_orders_help(narrow: bool, inner_width: u16, inner_height: u16) -> Vec<Line<'static>> {
    if narrow {
        let (title_style, _) = settings_instruction_block_style();
        let close_rows = if inner_width <= 13 { 1 } else { 2 };
        let available_shortcut_rows = inner_height.saturating_sub(close_rows);
        if available_shortcut_rows <= 2 {
            return ["Shift+F", "Shift+X"]
                .into_iter()
                .map(|row| Line::from(Span::styled(row, title_style)))
                .collect();
        }
        if available_shortcut_rows <= 3 {
            // Prefer Tab over ↑↓/Enter when only one extra row fits so filter/sort
            // field cycling stays discoverable after Shift+F.
            return ["Shift+F", "Shift+X", "Tab"]
                .into_iter()
                .map(|row| Line::from(Span::styled(row, title_style)))
                .collect();
        }
        return ["↑↓", "Enter", "Shift+F", "Shift+X"]
            .into_iter()
            .map(|row| Line::from(Span::styled(row, title_style)))
            .collect();
    }

    [
        "↑↓ / Enter: Select / take order",
        "Shift+F / Shift+X: Edit filters/sort / clear filters",
        "Fields: Kind, Fiat, Premium, Sort by, Direction",
    ]
    .into_iter()
    .map(help_shortcut_line)
    .collect()
}

fn compact_orders_close_hint(inner_width: u16) -> &'static str {
    if inner_width <= 13 {
        "Esc"
    } else {
        HELP_CLOSE_HINT
    }
}

/// Split `Key: description` help strings into bold key + gray body (same as Settings Shift+H rows).
fn help_shortcut_line(s: &str) -> Line<'static> {
    let (title_style, body_style) = settings_instruction_block_style();
    match s.split_once(": ") {
        Some((key, rest)) => Line::from(vec![
            Span::styled(format!("▸ {key}: "), title_style),
            Span::styled(rest.to_string(), body_style),
        ]),
        None => Line::from(Span::styled(
            s.to_string(),
            Style::default().fg(Color::White),
        )),
    }
}

/// One menu option as a single wrapped line: bold title prefix + body (compact for small terminals).
fn push_settings_instruction_line(lines: &mut Vec<Line<'static>>, name: &str, description: &str) {
    let (title_style, body_style) = settings_instruction_block_style();
    lines.push(Line::from(vec![
        Span::styled(format!("▸ {name}: "), title_style),
        Span::styled(description.to_string(), body_style),
    ]));
}

fn settings_instruction_lines(user_role: UserRole) -> (String, Vec<Line<'static>>) {
    let mut lines: Vec<Line<'static>> = Vec::new();
    let title = match user_role {
        UserRole::Admin => "Settings (Admin) — All options",
        UserRole::User => "Settings (User) — All options",
    }
    .to_string();

    let admin_entries: &[(&str, &str)] = &[
        (
            "Switch Mode (User ↔ Admin)",
            "Toggle User vs Admin UI. Saves user_mode in settings.toml, reloads tabs, and may reload admin disputes.",
        ),
        (
            "Select Mostro Instance",
            "Set the Mostro daemon pubkey (npub or hex) used for subscriptions and orders.",
        ),
        (
            "Add Nostr Relay",
            "Append a relay (a bare host gets wss://); duplicates are skipped.",
        ),
        (
            "Remove Nostr Relay",
            "Pick a relay and confirm: it is removed from settings.toml and the running client. The last relay cannot be removed.",
        ),
        (
            "Restore Default Relays",
            "Replace your relay list with the built-in defaults after confirmation; the running client is updated to match.",
        ),
        (
            "Add Blossom Server",
            "Append an HTTPS Blossom host (a bare host gets https://). If the list was empty, built-in defaults are saved first so one add does not replace them.",
        ),
        (
            "Remove Blossom Server",
            "Pick a Blossom server and confirm: it is removed from settings.toml. The last server cannot be removed.",
        ),
        (
            "Restore Default Blossom Servers",
            "Replace your Blossom list with the built-in defaults (same hosts as Mostro Mobile) after confirmation.",
        ),
        (
            "Add Currency Filter",
            "Add a fiat code (e.g. USD). The order book only shows matching orders.",
        ),
        (
            "Clear Currency Filters",
            "Remove all filters so every configured currency can appear again.",
        ),
        (
            "Background Alerts",
            NOTIFICATIONS_HELP_ADMIN,
        ),
        ("Desktop Popups", DESKTOP_NOTIFICATIONS_HELP),
        ("Test Notification", TEST_NOTIFICATION_HELP),
        (
            "View Seed Words",
            "Show your BIP-39 mnemonic from the local database. Press C to copy. Treat as highly sensitive.",
        ),
        (
            "Add Dispute Solver",
            "Enter solver npub, use Left/Right to choose read or read-write, then confirm",
        ),
        (
            "Change Admin Key",
            "Set admin_privkey to the Mostro daemon nsec (operator actions + dispute chat).",
        ),
    ];

    let user_entries: &[(&str, &str)] = &[
        (
            "Switch Mode (User ↔ Admin)",
            "Switch to Admin when you need dispute tools. Saves user_mode and reloads tabs.",
        ),
        (
            "Select Mostro Instance",
            "Set the Mostro daemon pubkey (npub or hex) used for subscriptions and orders.",
        ),
        (
            "Add Nostr Relay",
            "Append a relay (a bare host gets wss://); duplicates are skipped.",
        ),
        (
            "Remove Nostr Relay",
            "Pick a relay and confirm: it is removed from settings.toml and the running client. The last relay cannot be removed.",
        ),
        (
            "Restore Default Relays",
            "Replace your relay list with the built-in defaults after confirmation; the running client is updated to match.",
        ),
        (
            "Add Blossom Server",
            "Append an HTTPS Blossom host (a bare host gets https://). If the list was empty, built-in defaults are saved first so one add does not replace them.",
        ),
        (
            "Remove Blossom Server",
            "Pick a Blossom server and confirm: it is removed from settings.toml. The last server cannot be removed.",
        ),
        (
            "Restore Default Blossom Servers",
            "Replace your Blossom list with the built-in defaults (same hosts as Mostro Mobile) after confirmation.",
        ),
        (
            "Set Lightning Address (buyer)",
            "User mode only. Confirms save after fetching LNURL metadata (payRequest). On failure, settings are not updated.",
        ),
        (
            "Clear Lightning Address",
            "User mode only. Remove the saved buyer Lightning address from settings.toml.",
        ),
        (
            "Add Currency Filter",
            "Add a fiat code (e.g. USD). The order book only shows matching orders.",
        ),
        (
            "Clear Currency Filters",
            "Remove all filters so every configured currency can appear again.",
        ),
        (
            "Background Alerts",
            NOTIFICATIONS_HELP_USER,
        ),
        ("Desktop Popups", DESKTOP_NOTIFICATIONS_HELP),
        ("Test Notification", TEST_NOTIFICATION_HELP),
        (
            "View Seed Words",
            "Show your BIP-39 mnemonic from the local database. Press C to copy. Treat as highly sensitive.",
        ),
        (
            "Import Seed Words",
            "Wipe local session state and import a 12-word seed from another Mostro client, then restore orders from Mostro.",
        ),
        (
            "Restore Session",
            "Recover this identity's orders and disputes from Mostro after a reinstall or on a new machine.",
        ),
        (
            "Generate New Keys",
            "Rotate identity/trade keys. Confirm prompts and back up any new mnemonic.",
        ),
    ];

    let entries = match user_role {
        UserRole::Admin => admin_entries,
        UserRole::User => user_entries,
    };
    for (name, desc) in entries.iter() {
        push_settings_instruction_line(&mut lines, name, desc);
    }

    (title, lines)
}

fn help_content(app: &AppState, tab: Tab) -> (String, Vec<String>) {
    match tab {
        Tab::Admin(AdminTab::DisputesInProgress) => {
            let is_finalized = crate::ui::helpers::selected_filtered_dispute(app)
                .and_then(|d| crate::ui::helpers::is_dispute_finalized(&d))
                .unwrap_or(false);
            let filter_hint = match app.dispute_filter {
                DisputeFilter::InProgress => FILTER_VIEW_FINALIZED,
                DisputeFilter::Finalized => FILTER_VIEW_IN_PROGRESS,
            };
            let mut lines = vec![
                filter_hint.to_string(),
                HELP_DIP_TAB_PARTY.to_string(),
                HELP_DIP_SELECT_DISPUTE.to_string(),
                HELP_DIP_SCROLL_CHAT.to_string(),
                HELP_DIP_END_BOTTOM.to_string(),
                HELP_DIP_CTRL_K_ACTIONS.to_string(),
                HELP_DIP_SHIFT_F_RESOLVE.to_string(),
                HELP_DIP_SHIFT_R_RECOVER.to_string(),
                HELP_DIP_SHIFT_U_ORDER_STATE.to_string(),
                HELP_CTRL_T_TAKEOVER.to_string(),
                // Secondary hint: after the action shortcuts so the compact
                // fitter on short terminals never drops Ctrl+K in its favour.
                HELP_DIP_SELECT_MESSAGE.to_string(),
            ];
            if !is_finalized {
                lines.push(HELP_DIP_SHIFT_I_INPUT.to_string());
                lines.push(HELP_DIP_ENTER_SEND.to_string());
                lines.push(HELP_DIP_PASTE_CHAT.to_string());
                lines.push(HELP_DIP_DELETE_LOCAL.to_string());
                lines.push(HELP_DIP_CTRL_S_ATTACH.to_string());
                lines.push(HELP_CHAT_COPY.to_string());
                lines.push(HELP_CHAT_COPY_KEYS.to_string());
            } else {
                lines.push(HELP_DIP_DELETE_LOCAL.to_string());
            }
            (HELP_TITLE_DISPUTES_IN_PROGRESS.to_string(), lines)
        }
        Tab::Admin(AdminTab::DisputesPending) => (
            HELP_TITLE_DISPUTES_PENDING.to_string(),
            vec![
                HELP_DP_ENTER_TAKE.to_string(),
                HELP_DP_SELECT_DISPUTE.to_string(),
                HELP_CTRL_T_TAKEOVER.to_string(),
            ],
        ),
        Tab::Admin(AdminTab::Observer) => (
            HELP_TITLE_OBSERVER.to_string(),
            vec![
                HELP_OBS_ENTER_LOAD.to_string(),
                HELP_OBS_CTRL_K_ACTIONS.to_string(),
                HELP_CHAT_COPY.to_string(),
                HELP_CHAT_COPY_KEYS.to_string(),
                HELP_OBS_PASTE_SHARED_KEY.to_string(),
                HELP_OBS_SCROLL_LINE.to_string(),
                HELP_OBS_SCROLL_PAGE.to_string(),
                HELP_OBS_CTRL_L_CLEAR.to_string(),
                HELP_OBS_ESC_CLEAR_ERR.to_string(),
                HELP_OBS_CTRL_S_ATTACH.to_string(),
            ],
        ),
        Tab::Admin(AdminTab::Settings) => (
            HELP_TITLE_SETTINGS_ADMIN.to_string(),
            vec![
                HELP_SETTINGS_SWITCH_FROM_MENU.to_string(),
                HELP_SETTINGS_SHIFT_H_FULL.to_string(),
                HELP_SETTINGS_SELECT_OPTION.to_string(),
                HELP_SETTINGS_ENTER_OPEN.to_string(),
            ],
        ),
        Tab::Admin(AdminTab::Exit) => (
            HELP_TITLE_EXIT.to_string(),
            vec![HELP_EXIT_ENTER_CONFIRM.to_string()],
        ),
        Tab::User(UserTab::Orders) => (
            HELP_TITLE_ORDERS.to_string(),
            vec![
                HELP_ORDERS_ENTER_TAKE.to_string(),
                HELP_ORDERS_SELECT.to_string(),
                HELP_ORDERS_SHIFT_F_FILTERS.to_string(),
                HELP_ORDERS_SHIFT_X_CLEAR_FILTERS.to_string(),
            ],
        ),
        Tab::User(UserTab::MyTrades) => (
            HELP_TITLE_MY_TRADES.to_string(),
            vec![
                HELP_MY_TRADES_NAV.to_string(),
                HELP_MY_TRADES_ENTER_SEND.to_string(),
                HELP_MY_TRADES_TAB_CHAT.to_string(),
                HELP_MY_TRADES_CTRL_I_INSERT.to_string(),
                HELP_MY_TRADES_ESC_COMMAND.to_string(),
                HELP_MY_TRADES_CTRL_K_ACTIONS.to_string(),
                HELP_MY_TRADES_COPY_ORDER_ID.to_string(),
                HELP_MY_TRADES_PASTE.to_string(),
                HELP_CHAT_COPY.to_string(),
                HELP_CHAT_COPY_KEYS.to_string(),
                HELP_MY_TRADES_SHIFT_C_CANCEL.to_string(),
                HELP_MY_TRADES_SHIFT_F_FIAT_SENT.to_string(),
                HELP_MY_TRADES_SHIFT_R_RELEASE.to_string(),
                HELP_MY_TRADES_SHIFT_V_RATE.to_string(),
                HELP_MY_TRADES_SHIFT_D_DISPUTE.to_string(),
                HELP_MY_TRADES_SHIFT_U_REFRESH.to_string(),
                HELP_MY_TRADES_SHIFT_K_KCONV.to_string(),
                HELP_MY_TRADES_CTRL_S_ATTACH.to_string(),
                HELP_MY_TRADES_CTRL_O_SEND.to_string(),
                HELP_MY_TRADES_CTRL_SHIFT_O_RETRY.to_string(),
                HELP_MY_TRADES_SHIFT_H_HELP.to_string(),
            ],
        ),
        Tab::User(UserTab::Messages) => (
            HELP_TITLE_MESSAGES.to_string(),
            vec![HELP_MSG_ENTER_OPEN.to_string(), HELP_MSG_SELECT.to_string()],
        ),
        Tab::User(UserTab::MostroInfo) | Tab::Admin(AdminTab::MostroInfo) => (
            "Mostro instance info".to_string(),
            vec!["View Mostro daemon status and accepted fiat currencies.".to_string()],
        ),
        Tab::User(UserTab::CreateNewOrder) => (
            HELP_TITLE_CREATE_NEW_ORDER.to_string(),
            vec![
                HELP_CNO_CHANGE_FIELD.to_string(),
                HELP_CNO_TAB_NEXT.to_string(),
                HELP_CNO_ENTER_CONFIRM.to_string(),
            ],
        ),
        Tab::User(UserTab::Settings) => (
            HELP_TITLE_SETTINGS_USER.to_string(),
            vec![
                HELP_SETTINGS_SWITCH_FROM_MENU.to_string(),
                HELP_SETTINGS_SHIFT_H_FULL.to_string(),
                HELP_SETTINGS_SELECT_OPTION.to_string(),
                HELP_SETTINGS_ENTER_OPEN.to_string(),
            ],
        ),
        Tab::User(UserTab::Exit) => (
            HELP_TITLE_EXIT.to_string(),
            vec![HELP_EXIT_ENTER_CONFIRM.to_string()],
        ),
    }
}

#[cfg(test)]
mod help_content_tests {
    use super::*;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    fn buffer_text(buf: &ratatui::buffer::Buffer) -> String {
        let mut flat = String::new();
        for y in 0..buf.area.height {
            for x in 0..buf.area.width {
                flat.push_str(buf[(x, y)].symbol());
            }
            flat.push('\n');
        }
        flat
    }

    fn buffer_contains(buf: &ratatui::buffer::Buffer, needle: &str) -> bool {
        buffer_text(buf).contains(needle)
    }

    #[test]
    fn my_trades_help_lists_the_dispute_shortcut() {
        let app = AppState::new(UserRole::User);
        let (_, lines) = help_content(&app, Tab::User(UserTab::MyTrades));
        assert!(
            lines.iter().any(|l| l == HELP_MY_TRADES_SHIFT_D_DISPUTE),
            "Shift+D missing from My Trades help: {lines:?}"
        );
        assert!(
            lines.iter().any(|l| l == HELP_MY_TRADES_SHIFT_U_REFRESH),
            "Shift+U missing from My Trades help: {lines:?}"
        );
        assert!(
            lines.iter().any(|l| l == HELP_MY_TRADES_SHIFT_K_KCONV),
            "Shift+K missing from My Trades help: {lines:?}"
        );
    }

    #[test]
    fn observer_help_lists_shared_key_load() {
        let app = AppState::new(UserRole::Admin);
        let (_, lines) = help_content(&app, Tab::Admin(AdminTab::Observer));
        assert!(
            lines.iter().any(|l| l == HELP_OBS_ENTER_LOAD),
            "Shared key load missing from Observer help: {lines:?}"
        );
        assert!(
            !lines.iter().any(|l| l.contains("Tab: Switch")),
            "Tab focus shortcut should be removed from Observer help now that only one field exists: {lines:?}"
        );
    }

    #[test]
    fn short_observer_help_keeps_essential_controls_and_close_hint_visible() {
        let app = AppState::new(UserRole::Admin);
        for (width, height) in [(80, 10), (80, 12), (40, 10), (60, 12), (20, 8)] {
            let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
            terminal
                .draw(|frame| render_help_popup(frame, &app, Tab::Admin(AdminTab::Observer)))
                .unwrap();
            let buffer = terminal.backend().buffer();
            let essentials = if width <= 20 && height <= 8 {
                // Tiny: two short rows fit Enter/Ctrl+K and Ctrl+L/Ctrl+C.
                &["Enter", "Ctrl+K", "Ctrl+L", "Ctrl+C"][..]
            } else {
                &["Ctrl+L", "Ctrl+S", "Ctrl+C", "Enter"][..]
            };
            for expected in essentials {
                assert!(
                    buffer_contains(buffer, expected),
                    "missing {expected} at {width}x{height}: {}",
                    buffer_text(buffer)
                );
            }
            assert!(
                buffer_contains(buffer, HELP_CLOSE_HINT)
                    || (buffer_contains(buffer, "Ctrl+H") && buffer_contains(buffer, "close")),
                "close hint missing at {width}x{height}: {}",
                buffer_text(buffer)
            );
        }
    }

    #[test]
    fn tiny_observer_help_keeps_copy_nav_and_cancel_guidance() {
        let app = AppState::new(UserRole::Admin);
        let mut terminal = Terminal::new(TestBackend::new(20, 8)).unwrap();
        terminal
            .draw(|frame| render_help_popup(frame, &app, Tab::Admin(AdminTab::Observer)))
            .unwrap();
        let buffer = terminal.backend().buffer();
        assert!(
            buffer_contains(buffer, "Enter Ctrl+K") || buffer_contains(buffer, "Ctrl+K"),
            "Actions guidance missing at 20x8: {}",
            buffer_text(buffer)
        );
        assert!(
            buffer_contains(buffer, "Ctrl+L Ctrl+C")
                || (buffer_contains(buffer, "Ctrl+L") && buffer_contains(buffer, "Ctrl+C")),
            "clear/copy guidance missing at 20x8: {}",
            buffer_text(buffer)
        );
    }

    #[test]
    fn tall_narrow_observer_help_fills_available_rows_with_scroll_and_paste() {
        let app = AppState::new(UserRole::Admin);
        let mut terminal = Terminal::new(TestBackend::new(20, 24)).unwrap();
        terminal
            .draw(|frame| render_help_popup(frame, &app, Tab::Admin(AdminTab::Observer)))
            .unwrap();
        let buffer = terminal.backend().buffer();
        for expected in ["Ctrl+C", "Ctrl+L", "Ctrl+S", "PgUp", "PgDn", "Paste"] {
            assert!(
                buffer_contains(buffer, expected),
                "missing {expected} at 20x24: {}",
                buffer_text(buffer)
            );
        }
    }

    #[test]
    fn compact_my_trades_help_includes_copy_controls() {
        let app = AppState::new(UserRole::User);
        for width in [20, 40, 60, 80, 120] {
            for height in (6..=12).chain([24]) {
                let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
                terminal
                    .draw(|frame| render_help_popup(frame, &app, Tab::User(UserTab::MyTrades)))
                    .unwrap();
                let buffer = terminal.backend().buffer();
                for expected in ["Ctrl+C", "↑↓", "Enter", "Ctrl+H", "close"] {
                    assert!(
                        buffer_contains(buffer, expected),
                        "missing {expected} at {width}x{height}: {}",
                        buffer_text(buffer)
                    );
                }
                // The close hint also contains `Esc`, so require the copy-cancel phrase itself.
                assert!(
                    buffer_contains(buffer, "Copy: ↑↓ Enter Esc")
                        || buffer_contains(buffer, "Esc: Cancel"),
                    "copy-mode Esc guidance missing at {width}x{height}: {}",
                    buffer_text(buffer)
                );
                if width >= 60 && height >= 12 {
                    for expected in ["↑↓: Select", "Enter: Copy", "Esc: Cancel"] {
                        assert!(
                            buffer_contains(buffer, expected),
                            "missing {expected} at {width}x{height}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn smallest_my_trades_help_keeps_copy_cancel_guidance() {
        let app = AppState::new(UserRole::User);
        for width in 20..=25 {
            for height in 6..=8 {
                let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
                terminal
                    .draw(|frame| render_help_popup(frame, &app, Tab::User(UserTab::MyTrades)))
                    .unwrap();
                let buffer = terminal.backend().buffer();
                assert!(
                    buffer_contains(buffer, "Copy: ↑↓ Enter Esc"),
                    "copy-cancel row missing at {width}x{height}: {}",
                    buffer_text(buffer)
                );
                assert!(
                    buffer_contains(buffer, "Ctrl+C") && buffer_contains(buffer, "close"),
                    "copy start or close hint missing at {width}x{height}: {}",
                    buffer_text(buffer)
                );
            }
        }
    }

    #[test]
    fn short_my_trades_help_keeps_essential_shortcuts_and_close_hint_visible() {
        let app = AppState::new(UserRole::User);
        for width in [80, 60] {
            for height in 10..=12 {
                let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
                terminal
                    .draw(|frame| render_help_popup(frame, &app, Tab::User(UserTab::MyTrades)))
                    .unwrap();

                let buffer = terminal.backend().buffer();
                for expected in [
                    HELP_CLOSE_HINT,
                    "Enter",
                    "Ctrl+C",
                    "Ctrl+I",
                    "Esc",
                    "Ctrl+K",
                    "Tab",
                    "Shift+C",
                    "Shift+F",
                    "Shift+R",
                    "Shift+D",
                    "Shift+U",
                ] {
                    assert!(
                        buffer_contains(buffer, expected),
                        "missing {expected:?} at {width}x{height}: {}",
                        buffer_text(buffer)
                    );
                }
            }
        }
    }

    #[test]
    fn dispute_tabs_help_lists_the_takeover_shortcut() {
        for tab in [
            Tab::Admin(AdminTab::DisputesPending),
            Tab::Admin(AdminTab::DisputesInProgress),
        ] {
            let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
            let app = AppState::new(UserRole::Admin);

            terminal.draw(|f| render_help_popup(f, &app, tab)).unwrap();

            let buf = terminal.backend().buffer();
            assert!(
                buffer_contains(buf, "Ctrl+T"),
                "missing Ctrl+T in {tab:?} help"
            );
            assert!(
                buffer_contains(buf, "handed off"),
                "Ctrl+T help in {tab:?} must cover Serbero handoffs"
            );
        }
    }

    #[test]
    fn narrow_pending_disputes_help_keeps_the_close_hint() {
        for (width, height) in [(40, 12), (30, 12), (80, 12)] {
            let app = AppState::new(UserRole::Admin);
            let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();

            terminal
                .draw(|f| render_help_popup(f, &app, Tab::Admin(AdminTab::DisputesPending)))
                .unwrap();

            let buf = terminal.backend().buffer();
            // The hint may wrap, so check its head and tail separately.
            assert!(
                buffer_contains(buf, "Esc, Enter") && buffer_contains(buf, "close"),
                "close hint clipped at {width}x{height}:\n{}",
                buffer_text(buf)
            );
            assert!(
                buffer_contains(buf, "Ctrl+T"),
                "Ctrl+T shortcut missing at {width}x{height}"
            );
        }
    }

    #[test]
    fn short_disputes_in_progress_help_keeps_the_close_hint() {
        use crate::models::AdminDispute;
        for (width, height) in [(80, 18), (80, 17), (80, 12), (40, 12)] {
            let mut app = AppState::new(UserRole::Admin);
            app.admin_disputes_in_progress = vec![AdminDispute {
                dispute_id: "d1".into(),
                status: Some("in-progress".into()),
                ..Default::default()
            }];
            app.selected_dispute_id = Some("d1".into());
            let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();

            terminal
                .draw(|f| render_help_popup(f, &app, Tab::Admin(AdminTab::DisputesInProgress)))
                .unwrap();

            let buf = terminal.backend().buffer();
            assert!(
                buffer_contains(buf, HELP_CLOSE_HINT),
                "close hint clipped at {width}x{height}:\n{}",
                buffer_text(buf)
            );
            assert!(
                buffer_contains(buf, "Tab:"),
                "first shortcut missing at {width}x{height}"
            );
        }
    }

    #[test]
    fn short_disputes_in_progress_help_keeps_ctrl_k_ahead_of_message_hint() {
        use crate::models::AdminDispute;
        let mut app = AppState::new(UserRole::Admin);
        app.admin_disputes_in_progress = vec![AdminDispute {
            dispute_id: "d1".into(),
            status: Some("in-progress".into()),
            ..Default::default()
        }];
        app.selected_dispute_id = Some("d1".into());
        let mut terminal = Terminal::new(TestBackend::new(80, 13)).unwrap();

        terminal
            .draw(|f| render_help_popup(f, &app, Tab::Admin(AdminTab::DisputesInProgress)))
            .unwrap();

        let buf = terminal.backend().buffer();
        assert!(
            buffer_contains(buf, "Ctrl+K:"),
            "Ctrl+K actions clipped at 80x13:\n{}",
            buffer_text(buf)
        );
    }

    #[test]
    fn disputes_in_progress_help_documents_shift_arrows_for_messages() {
        let (_, lines) = help_content(
            &AppState::new(UserRole::Admin),
            Tab::Admin(AdminTab::DisputesInProgress),
        );
        assert!(
            lines
                .iter()
                .any(|l| l.contains("Shift+↑↓") && l.contains("message")),
            "help omits Shift+↑↓ for message highlight: {lines:?}"
        );
    }

    #[test]
    fn eighty_by_twenty_two_my_trades_help_stays_compact() {
        let backend = TestBackend::new(80, 22);
        let mut terminal = Terminal::new(backend).unwrap();
        let app = AppState::new(UserRole::User);
        terminal
            .draw(|f| render_help_popup(f, &app, Tab::User(UserTab::MyTrades)))
            .unwrap();
        let buf = terminal.backend().buffer();
        assert!(
            buffer_contains(buf, "INSERT typing") && buffer_contains(buf, "Ctrl+K"),
            "80×22 must still show compact essential shortcuts"
        );
        assert!(
            !buffer_contains(buf, "capitals OK"),
            "80×22 must use compact layout, not the full help lines"
        );
    }

    #[test]
    fn my_trades_help_keeps_bottom_controls_across_full_layout_boundary() {
        let app = AppState::new(UserRole::User);
        for width in [60, 80, 120] {
            let mut saw_full = false;
            for height in 24..=50 {
                let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
                terminal
                    .draw(|frame| render_help_popup(frame, &app, Tab::User(UserTab::MyTrades)))
                    .unwrap();
                let buffer = terminal.backend().buffer();
                assert!(
                    buffer_contains(buffer, HELP_CLOSE_HINT),
                    "missing close hint at {width}x{height}: {}",
                    buffer_text(buffer)
                );
                if buffer_contains(buffer, "capitals OK") {
                    saw_full = true;
                    for expected in ["Ctrl+Shift+O", "Shift+H", "Ctrl+C"] {
                        assert!(
                            buffer_contains(buffer, expected),
                            "missing {expected} at {width}x{height}: {}",
                            buffer_text(buffer)
                        );
                    }
                } else {
                    assert!(!saw_full, "full layout must not revert as height increases");
                    assert!(buffer_contains(buffer, "INSERT typing"));
                }
                if width == 80 && height == 25 {
                    assert!(!saw_full, "80x25 must stay compact until full help fits");
                }
            }
            assert!(saw_full, "full help must be available when it fits");
        }
    }

    #[test]
    fn narrow_short_my_trades_help_keeps_shortcuts_and_close_hint_visible() {
        let backend = TestBackend::new(20, 12);
        let mut terminal = Terminal::new(backend).unwrap();
        let app = AppState::new(UserRole::User);

        terminal
            .draw(|f| render_help_popup(f, &app, Tab::User(UserTab::MyTrades)))
            .unwrap();

        let buf = terminal.backend().buffer();
        for expected in [
            "Enter",
            "Tab",
            "Ctrl+I",
            "Esc",
            "Ctrl+K",
            "Shift+C",
            "Shift+F",
            "Shift+R",
            "Shift+D",
            "Shift+U",
            "Esc, Enter or",
            "Ctrl+H to close",
        ] {
            assert!(
                buffer_contains(buf, expected),
                "missing {expected:?} from narrow compact My Trades help"
            );
        }
    }

    #[test]
    fn settings_instructions_list_blossom_server_rows() {
        let backend = TestBackend::new(100, 40);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|f| render_settings_instructions_popup(f, UserRole::User))
            .unwrap();
        let buf = terminal.backend().buffer();
        assert!(buffer_contains(buf, "Add Blossom Server"));
        assert!(buffer_contains(buf, "Remove Blossom Server"));
        assert!(buffer_contains(buf, "Restore Default Blossom Servers"));
    }

    /// Serbero handoffs only reach admins, so only their alerts help names them.
    #[test]
    fn background_alerts_help_names_serbero_handoffs_for_admins_only() {
        for (role, mentioned) in [(UserRole::Admin, true), (UserRole::User, false)] {
            let mut terminal = Terminal::new(TestBackend::new(100, 60)).unwrap();

            terminal
                .draw(|f| render_settings_instructions_popup(f, role))
                .unwrap();

            let buf = terminal.backend().buffer();
            assert!(buffer_contains(buf, "Background Alerts"), "{role:?}");
            assert_eq!(
                buffer_contains(buf, "Serbero handoffs"),
                mentioned,
                "{role:?}"
            );
            // The popup wraps the line, so match one word of the phrase.
            assert_eq!(buffer_contains(buf, "openings"), mentioned, "{role:?}");
        }
    }

    #[test]
    fn short_narrow_orders_help_keeps_filter_shortcuts_and_close_hint_visible() {
        let backend = TestBackend::new(20, 10);
        let mut terminal = Terminal::new(backend).unwrap();
        let app = AppState::new(UserRole::User);

        terminal
            .draw(|f| render_help_popup(f, &app, Tab::User(UserTab::Orders)))
            .unwrap();

        let buf = terminal.backend().buffer();
        for expected in [
            "Enter",
            "Shift+F",
            "Shift+X",
            "Esc, Enter or",
            "Ctrl+H to close",
        ] {
            assert!(
                buffer_contains(buf, expected),
                "missing {expected:?} from compact Orders help"
            );
        }
    }

    #[test]
    fn very_short_narrow_orders_help_keeps_filters_and_close_hint_visible() {
        let backend = TestBackend::new(20, 6);
        let mut terminal = Terminal::new(backend).unwrap();
        let app = AppState::new(UserRole::User);

        terminal
            .draw(|f| render_help_popup(f, &app, Tab::User(UserTab::Orders)))
            .unwrap();

        let buf = terminal.backend().buffer();
        for expected in ["Shift+F", "Shift+X", "Esc, Enter or", "Ctrl+H to close"] {
            assert!(
                buffer_contains(buf, expected),
                "missing {expected:?} from very short Orders help"
            );
        }
    }

    #[test]
    fn tiny_narrow_orders_help_keeps_filters_and_short_close_hint_visible() {
        for (width, height) in [(15, 10), (15, 6)] {
            let backend = TestBackend::new(width, height);
            let mut terminal = Terminal::new(backend).unwrap();
            let app = AppState::new(UserRole::User);

            terminal
                .draw(|f| render_help_popup(f, &app, Tab::User(UserTab::Orders)))
                .unwrap();

            let buf = terminal.backend().buffer();
            let rendered = buffer_text(buf);
            for expected in ["Shift+F", "Shift+X", "Esc"] {
                assert!(
                    rendered.contains(expected),
                    "missing {expected:?} from {width}x{height} Orders help:\n{rendered}"
                );
            }
            if height == 6 {
                assert!(
                    rendered.contains("Tab"),
                    "15×6 Orders help should surface Tab for filter/sort fields:\n{rendered}"
                );
            }
        }
    }
}
