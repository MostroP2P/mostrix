use ratatui::layout::{Constraint, Direction, Layout};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Borders, Clear, List, ListItem, ListState, Paragraph, Scrollbar,
    ScrollbarOrientation, ScrollbarState,
};

use super::helpers::create_centered_popup;
use super::{BACKGROUND_COLOR, PRIMARY_COLOR};

/// Centered dropdown-style popup to pick a URL from a list (relays, Blossom servers).
pub fn render_remove_url_list_popup(
    f: &mut ratatui::Frame,
    title: &str,
    empty_message: &str,
    urls: &[String],
    selected: usize,
) {
    render_list_popup(
        f,
        title,
        empty_message,
        urls,
        selected,
        "\u{2191}\u{2193} move \u{2022} Enter remove \u{2022} Esc close",
    );
}

/// Centered dropdown-style list popup (List + scrollbar + `hint` line).
pub fn render_list_popup(
    f: &mut ratatui::Frame,
    title: &str,
    empty_message: &str,
    urls: &[String],
    selected: usize,
    hint: &str,
) {
    let area = f.area();
    let content_rows = urls.len().clamp(1, 8) as u16;
    let width = 60u16.min(area.width).max(1);
    // Size to available height (borders + rows); never subtract a margin that
    // could starve the single row on short terminals (e.g. 20x4).
    let height = (content_rows + 3).min(area.height).max(3.min(area.height));
    let popup = create_centered_popup(area, width, height);

    f.render_widget(Clear, popup);

    let block = Block::default()
        .title(title.to_string())
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(PRIMARY_COLOR))
        .style(Style::default().bg(BACKGROUND_COLOR));
    let inner = block.inner(popup);
    f.render_widget(block, popup);

    // Drop the hint line when height is tight so at least one row stays visible.
    let show_hint = inner.height >= 2;
    let (list_area, hint_area) = if show_hint {
        let split = Layout::new(
            Direction::Vertical,
            [Constraint::Min(1), Constraint::Length(1)],
        )
        .split(inner);
        (split[0], Some(split[1]))
    } else {
        (inner, None)
    };

    if urls.is_empty() {
        f.render_widget(
            Paragraph::new(Span::styled(
                empty_message.to_string(),
                Style::default().fg(Color::DarkGray),
            ))
            .style(Style::default().bg(BACKGROUND_COLOR)),
            list_area,
        );
    } else {
        let selected = selected.min(urls.len() - 1);
        let items: Vec<ListItem> = urls
            .iter()
            .map(|url| ListItem::new(Line::from(Span::raw(url.clone()))))
            .collect();

        let list = List::new(items)
            .style(Style::default().fg(Color::White).bg(BACKGROUND_COLOR))
            .highlight_style(
                Style::default()
                    .fg(Color::Black)
                    .bg(PRIMARY_COLOR)
                    .add_modifier(Modifier::BOLD),
            )
            .highlight_symbol("\u{203a} ");
        let mut state = ListState::default().with_selected(Some(selected));
        f.render_stateful_widget(list, list_area, &mut state);

        if urls.len() > list_area.height as usize {
            let mut sb_state = ScrollbarState::new(urls.len()).position(selected);
            f.render_stateful_widget(
                Scrollbar::default().orientation(ScrollbarOrientation::VerticalRight),
                list_area,
                &mut sb_state,
            );
        }
    }

    if let Some(hint_area) = hint_area {
        f.render_widget(
            Paragraph::new(Span::styled(
                hint.to_string(),
                Style::default().fg(Color::DarkGray),
            ))
            .style(Style::default().bg(BACKGROUND_COLOR)),
            hint_area,
        );
    }
}

/// Centered dropdown-style popup to pick a relay to remove, mirroring the
/// create-order currency picker (List + scrollbar + hint line).
pub fn render_remove_relay_popup(f: &mut ratatui::Frame, relays: &[String], selected: usize) {
    render_remove_url_list_popup(
        f,
        " \u{1f4e1} Remove Relay ",
        "  no relays configured",
        relays,
        selected,
    );
}

/// Same picker as [`render_remove_relay_popup`], for Blossom server HTTPS bases.
pub fn render_remove_blossom_popup(f: &mut ratatui::Frame, servers: &[String], selected: usize) {
    render_remove_url_list_popup(
        f,
        " \u{1f338} Remove Blossom Server ",
        "  no blossom servers configured",
        servers,
        selected,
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
    fn render_lists_relays_and_chrome() {
        let relays = vec![
            "wss://relay.mostro.network".to_string(),
            "wss://relay.shadowbip.com".to_string(),
        ];
        let backend = TestBackend::new(100, 30);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|f| render_remove_relay_popup(f, &relays, 0))
            .unwrap();
        let buf = terminal.backend().buffer();
        assert!(buffer_contains(buf, "Remove Relay"));
        assert!(buffer_contains(buf, "relay.mostro.network"));
        assert!(buffer_contains(buf, "relay.shadowbip.com"));
        assert!(buffer_contains(buf, "Enter remove"));
    }

    #[test]
    fn render_highlights_selected_relay() {
        let relays = vec![
            "wss://relay.mostro.network".to_string(),
            "wss://relay.shadowbip.com".to_string(),
        ];
        let backend = TestBackend::new(100, 30);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|f| render_remove_relay_popup(f, &relays, 1))
            .unwrap();
        let buf = terminal.backend().buffer();
        // The selected row is painted with the primary color background.
        let mut highlighted = false;
        for y in 0..buf.area.height {
            for x in 0..buf.area.width {
                let cell = &buf[(x, y)];
                if cell.symbol().contains('s') && cell.bg == PRIMARY_COLOR {
                    highlighted = true;
                }
            }
        }
        assert!(highlighted, "selected relay row should use the primary bg");
    }

    #[test]
    fn render_empty_shows_placeholder() {
        let relays: Vec<String> = Vec::new();
        let backend = TestBackend::new(100, 30);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|f| render_remove_relay_popup(f, &relays, 0))
            .unwrap();
        let buf = terminal.backend().buffer();
        assert!(buffer_contains(buf, "no relays configured"));
    }

    #[test]
    fn render_keeps_relay_row_on_short_terminal() {
        // On a 20x4 terminal the hint line is dropped but a relay row stays visible.
        let relays = vec!["wss://relay.mostro.network".to_string()];
        let backend = TestBackend::new(20, 4);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|f| render_remove_relay_popup(f, &relays, 0))
            .unwrap();
        let buf = terminal.backend().buffer();
        assert!(
            buffer_contains(buf, "relay"),
            "a relay row must remain visible on short terminals"
        );
    }

    #[test]
    fn render_blossom_popup_lists_servers() {
        let servers = vec![
            "https://cdn.hzrd149.com".to_string(),
            "https://nostr.download".to_string(),
        ];
        let backend = TestBackend::new(100, 30);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|f| render_remove_blossom_popup(f, &servers, 0))
            .unwrap();
        let buf = terminal.backend().buffer();
        assert!(buffer_contains(buf, "Remove Blossom Server"));
        assert!(buffer_contains(buf, "cdn.hzrd149.com"));
        assert!(buffer_contains(buf, "nostr.download"));
    }
}
