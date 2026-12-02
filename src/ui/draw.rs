use std::sync::{Arc, Mutex};

use mostro_core::prelude::*;
use ratatui::layout::Alignment;
use ratatui::layout::{Constraint, Direction, Layout};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Wrap};

use crate::shared::permissions::SolverPermission;
use crate::ui::key_handler::chat_copy;
use crate::ui::orders::strip_new_order_messages_and_clamp_selected;
use crate::ui::takeover_picker::{handoff_candidates, TakeoverCandidate};
use crate::ui::*;
use crate::util::blossom::default_blossom_servers;
use crate::util::fatal::request_fatal_restart;

/// Preferred content height so bordered tab panels can still show one data row
/// (top border + row + bottom border) after the panel drops its own header.
const MIN_SHELL_CONTENT_HEIGHT: u16 = 3;
const FULL_TAB_BAR_HEIGHT: u16 = 3;
const FULL_STATUS_BAR_HEIGHT: u16 = 3;

/// Tab-bar and status-bar heights for the main shell.
///
/// On short terminals, shrink the status bar first, then the tab bar, so the
/// active tab keeps at least [`MIN_SHELL_CONTENT_HEIGHT`] rows whenever the
/// terminal is tall enough to allow it.
fn shell_chrome_heights(total_height: u16, show_status: bool) -> (u16, u16) {
    let status_full = if show_status {
        FULL_STATUS_BAR_HEIGHT
    } else {
        0
    };
    if total_height >= FULL_TAB_BAR_HEIGHT + status_full + MIN_SHELL_CONTENT_HEIGHT {
        return (FULL_TAB_BAR_HEIGHT, status_full);
    }

    let mut tabs = FULL_TAB_BAR_HEIGHT.min(total_height);
    let mut status = status_full.min(total_height.saturating_sub(tabs));
    let mut content = total_height.saturating_sub(tabs).saturating_sub(status);

    if content < MIN_SHELL_CONTENT_HEIGHT {
        let need = MIN_SHELL_CONTENT_HEIGHT - content;
        let take_status = status.min(need);
        status -= take_status;
        content += take_status;
    }
    if content < MIN_SHELL_CONTENT_HEIGHT {
        let need = MIN_SHELL_CONTENT_HEIGHT - content;
        let take_tabs = tabs.min(need);
        tabs -= take_tabs;
    }

    (tabs, status)
}

/// Disputes Serbero handed to a person, worked out once per frame for the tab
/// badge and the Disputes Pending banner. Empty outside admin mode, and while
/// the fatal restart prompt is up (it takes no further locks).
fn frame_handoffs(app: &AppState, disputes: &Arc<Mutex<Vec<Dispute>>>) -> Vec<TakeoverCandidate> {
    if app.fatal_exit_on_close || app.user_role != UserRole::Admin || app.solver_dms.is_empty() {
        return Vec::new();
    }
    match disputes.lock() {
        Ok(relay) => handoff_candidates(app, &relay, chrono::Utc::now().timestamp()),
        Err(e) => {
            request_fatal_restart(format!(
                "Mostrix encountered an internal error (poisoned disputes lock: {e}). Please restart the app."
            ));
            Vec::new()
        }
    }
}

/// Main UI draw function, extracted from `ui::mod`.
pub fn ui_draw(
    f: &mut ratatui::Frame,
    app: &mut AppState,
    orders: &Arc<Mutex<Vec<SmallOrder>>>,
    disputes: &Arc<Mutex<Vec<mostro_core::prelude::Dispute>>>,
    status_line: Option<&[String]>,
) {
    let (tab_h, status_h) = shell_chrome_heights(f.area().height, status_line.is_some());
    chat_copy::validate_selection(app);
    let chunks = Layout::new(
        Direction::Vertical,
        [
            Constraint::Length(tab_h),
            Constraint::Min(0),
            Constraint::Length(status_h),
        ],
    )
    .split(f.area());

    let handoffs = frame_handoffs(app, disputes);
    if tab_h > 0 {
        tabs::render_tabs(f, chunks[0], app.active_tab, app.user_role, handoffs.len());
    }

    // Fatal restart prompt: render only the popup overlay (no additional locks).
    if app.fatal_exit_on_close {
        if let UiMode::OperationResult(result) = &app.mode {
            operation_result::render_operation_result(f, result);
        }
        return;
    }

    // Keep the Create New Order tab in a usable form instead of a dead
    // placeholder when the user rests here in Normal mode (e.g. after
    // submitting or clearing an order). Restores a saved draft if present.
    if app.user_role == UserRole::User
        && matches!(app.active_tab, Tab::User(UserTab::CreateNewOrder))
        && matches!(app.mode, UiMode::UserMode(UserMode::Normal))
    {
        let form = app
            .order_form_draft
            .take()
            .unwrap_or_else(FormState::new_default_form);
        app.mode = UiMode::UserMode(UserMode::CreatingOrder(form));
    }

    // Render content based on active tab and role
    let content_area = chunks[1];
    match (&app.active_tab, app.user_role) {
        (Tab::User(UserTab::Orders), UserRole::User) => {
            tabs::orders_tab::render_orders_tab(f, content_area, orders, app)
        }
        (Tab::User(UserTab::MyTrades), UserRole::User) => {
            tabs::order_in_progress_tab::render_order_in_progress(f, content_area, app)
        }
        (Tab::User(UserTab::Messages), UserRole::User) => {
            let mut messages = match app.messages.lock() {
                Ok(g) => g,
                Err(e) => {
                    request_fatal_restart(format!(
                        "Mostrix encountered an internal error (poisoned messages lock: {e}). Please restart the app."
                    ));
                    return;
                }
            };
            strip_new_order_messages_and_clamp_selected(
                &mut messages,
                &mut app.selected_message_idx,
            );
            tabs::message_flow_tab::render_messages_tab(
                f,
                content_area,
                &messages,
                app.selected_message_idx,
                &app.orders_needing_replacement_invoice,
            )
        }
        (Tab::User(UserTab::MostroInfo), UserRole::User) => {
            tabs::mostro_info_tab::render_mostro_info_tab(f, content_area, app)
        }
        (Tab::User(UserTab::Settings), UserRole::User) => tabs::settings_tab::render_settings_tab(
            f,
            content_area,
            app.user_role,
            app.selected_settings_option,
            app.terminal_alert.enabled(),
        ),
        (Tab::User(UserTab::CreateNewOrder), UserRole::User) => {
            if let UiMode::UserMode(UserMode::CreatingOrder(form)) = &app.mode {
                order_form::render_order_form(f, content_area, form, app.mostro_info.as_ref());
            } else {
                order_form::render_form_initializing(f, content_area);
            }
        }
        (Tab::Admin(AdminTab::DisputesPending), UserRole::Admin) => {
            tabs::disputes_tab::render_disputes_tab(f, content_area, disputes, app, &handoffs)
        }
        (Tab::Admin(AdminTab::DisputesInProgress), UserRole::Admin) => {
            tabs::disputes_in_progress_tab::render_disputes_in_progress(f, content_area, app)
        }
        (Tab::Admin(AdminTab::Observer), UserRole::Admin) => {
            tabs::observer_tab::render_observer_tab(f, content_area, app)
        }
        (Tab::Admin(AdminTab::MostroInfo), UserRole::Admin) => {
            tabs::mostro_info_tab::render_mostro_info_tab(f, content_area, app)
        }
        (Tab::Admin(AdminTab::Settings), UserRole::Admin) => {
            tabs::settings_tab::render_settings_tab(
                f,
                content_area,
                app.user_role,
                app.selected_settings_option,
                app.terminal_alert.enabled(),
            )
        }
        (Tab::User(UserTab::Exit), UserRole::User)
        | (Tab::Admin(AdminTab::Exit), UserRole::Admin) => {
            tabs::tab_content::render_exit_tab(f, content_area)
        }
        _ => {
            // Fallback for invalid combinations
            tabs::tab_content::render_coming_soon(f, content_area, "Unknown")
        }
    }

    // Bottom status bar (omitted when shell chrome shrinks it to height 0)
    if status_h > 0 {
        if let Some(lines) = status_line {
            let pending_count = match app.pending_notifications.lock() {
                Ok(g) => *g,
                Err(e) => {
                    request_fatal_restart(format!(
                        "Mostrix encountered an internal error (poisoned pending notifications lock: {e}). Please restart the app."
                    ));
                    0
                }
            };
            status::render_status_bar(f, chunks[2], lines, pending_count);
        }
    }

    // Confirmation popup overlay (user mode only)
    if let UiMode::UserMode(UserMode::ConfirmingOrder {
        form,
        selected_button,
    }) = &app.mode
    {
        order_confirm::render_order_confirm(f, form, *selected_button);
    }

    // Waiting for Mostro popup overlay (user mode only)
    if let UiMode::UserMode(UserMode::WaitingForMostro(_)) = &app.mode {
        waiting::render_waiting(f);
    }

    // Waiting for take order popup overlay (user mode only)
    if let UiMode::UserMode(UserMode::WaitingTakeOrder(_)) = &app.mode {
        waiting::render_waiting(f);
    }

    // Waiting for AddInvoice popup overlay (user mode only)
    if let UiMode::UserMode(UserMode::WaitingAddInvoice) = &app.mode {
        waiting::render_waiting(f);
    }

    // Waiting for take dispute popup overlay (admin mode only)
    if let UiMode::AdminMode(AdminMode::WaitingTakeDispute(_)) = &app.mode {
        waiting::render_waiting(f);
    }
    if let UiMode::AdminMode(AdminMode::WaitingRecoverTakenDisputes) = &app.mode {
        waiting::render_waiting_with_message(
            f,
            "Recovering selected dispute(s)...\nWaiting for Mostro reply...",
        );
    }
    if let UiMode::AdminMode(AdminMode::WaitingDeleteAdminDispute) = &app.mode {
        waiting::render_waiting_with_message(f, "Deleting dispute from local database...");
    }
    if let UiMode::AdminMode(AdminMode::WaitingOrderInfo { order_id, .. }) = &app.mode {
        waiting::render_waiting_with_message(
            f,
            &format!("Asking Mostro for the state of order {order_id}...\nEsc to cancel"),
        );
    }
    if let UiMode::AdminMode(AdminMode::OrderInfoView { info, scroll, .. }) = &mut app.mode {
        order_info_popup::render_order_info_popup(f, info, scroll);
    }
    // Waiting for add solver popup overlay (admin mode only)
    if let UiMode::AdminMode(AdminMode::WaitingAddSolver) = &app.mode {
        waiting::render_waiting_with_message(f, "Adding solver and waiting for confirmation...");
    }

    // Operation result popup overlay (shared)
    if let UiMode::OperationResult(result) = &app.mode {
        operation_result::render_operation_result(f, result);
    }

    // Generate new keys flow popups
    if let UiMode::ConfirmGenerateNewKeys(selected_button) = &app.mode {
        generate_keys_popup::render_confirm_generate_new_keys(
            f,
            app.user_role == UserRole::Admin,
            *selected_button,
        );
    }
    if let UiMode::BackupNewKeys {
        mnemonic,
        copied_to_clipboard,
    } = &app.mode
    {
        generate_keys_popup::render_backup_new_keys(f, mnemonic.as_str(), *copied_to_clipboard);
    }
    if let UiMode::ImportSeedWords(key_state) = &app.mode {
        crate::ui::import_seed_popup::render_import_seed_input(f, key_state);
    }
    if let UiMode::ConfirmImportSeed(_, selected_button) = &app.mode {
        crate::ui::import_seed_popup::render_confirm_import_seed(f, *selected_button);
    }
    if let UiMode::ConfirmTradeIndexSync(_, selected_button) = &app.mode {
        crate::ui::trade_index_sync_popup::render_trade_index_sync_confirm(f, *selected_button);
    }

    // Help popup (Ctrl+H)
    if let UiMode::HelpPopup(tab, _) = &app.mode {
        help_popup::render_help_popup(f, app, *tab);
    }

    // Settings: full option reference (Shift+H)
    if let UiMode::SettingsInstructionsPopup(role, _) = &app.mode {
        help_popup::render_settings_instructions_popup(f, *role);
    }

    // My Trades Ctrl+K trade-actions list
    if let UiMode::TradeActionsPopup { selected_index, .. } = &app.mode {
        trade_actions_popup::render_trade_actions_popup(f, *selected_index);
    }

    // Disputes in Progress Ctrl+K action list
    if let UiMode::DisputeActionsPopup { selected_index, .. } = &app.mode {
        dispute_actions_popup::render_dispute_actions_popup(f, *selected_index);
    }

    // Observer Ctrl+K action list
    if let UiMode::ObserverActionsPopup { selected_index, .. } = &app.mode {
        observer_actions_popup::render_observer_actions_popup(f, *selected_index);
    }

    // Save attachment popup (Ctrl+S in dispute chat)
    if let UiMode::SaveAttachmentPopup(selected_idx) = &app.mode {
        save_attachment_popup::render_save_attachment_popup(f, app, *selected_idx);
    }

    // Observer save attachment popup (Ctrl+S in observer tab)
    if let UiMode::ObserverSaveAttachmentPopup(selected_idx) = &app.mode {
        save_attachment_popup::render_observer_save_attachment_popup(f, app, *selected_idx);
    }

    // User order chat save attachment popup (Ctrl+S on My Trades tab)
    if let UiMode::UserSaveAttachmentPopup(order_id, selected_idx) = &app.mode {
        save_attachment_popup::render_user_save_attachment_popup(f, app, order_id, *selected_idx);
    }

    // User order chat send attachment picker (Ctrl+O on My Trades tab)
    if matches!(app.mode, UiMode::UserSendAttachmentPicker(_)) {
        crate::ui::send_attachment_picker::render_user_send_attachment_picker(f, app);
    }

    // Shared settings popups
    if let UiMode::SelectMostroInstance(picker) = &app.mode {
        let current = crate::settings::load_settings_from_disk()
            .map(|s| s.mostro_pubkey)
            .unwrap_or_default();
        mostro_instance_picker::render_mostro_instance_picker(f, picker, &current);
    }
    if let UiMode::AddMostroPubkey(key_state) = &app.mode {
        key_input_popup::render_key_input_popup(
            f,
            "🌐 Add Mostro Pubkey",
            "Enter Mostro public key (npub... or hex):",
            "npub... / hex...",
            key_state,
            false,
        );
    }
    if let UiMode::ConfirmMostroPubkey(key_string, selected_button) = &app.mode {
        let title = crate::ui::mostro_instances::region_for_pubkey(key_string)
            .map(|region| format!("🌐 Confirm Mostro — {region}"))
            .unwrap_or_else(|| "🌐 Confirm Mostro Pubkey".to_string());
        admin_key_confirm::render_admin_key_confirm(f, &title, key_string, *selected_button);
    }
    if let UiMode::AddRelay(key_state) = &app.mode {
        key_input_popup::render_key_input_popup(
            f,
            "📡 Add Relay",
            "Enter relay URL (e.g. relay.example.com):",
            "relay.example.com",
            key_state,
            false,
        );
    }
    if let UiMode::ConfirmRelay(relay_string, selected_button) = &app.mode {
        admin_key_confirm::render_admin_key_confirm(
            f,
            "📡 Confirm Relay",
            relay_string,
            *selected_button,
        );
    }
    if let UiMode::AlertSettings(selected) = &app.mode {
        alert_settings_popup::render_alert_settings_popup(f, &app.terminal_alert, *selected);
    }
    if let UiMode::RemoveRelay(selected, relays) = &app.mode {
        remove_relay_popup::render_remove_relay_popup(f, relays, *selected);
    }
    if let UiMode::ConfirmRemoveRelay(relay_string, _, selected_button) = &app.mode {
        // Identity first so a short terminal that only fits one body row still
        // shows which relay is being removed (key line is hidden with custom messages).
        let message = format!("{relay_string}\nRemove this relay from settings?");
        admin_key_confirm::render_admin_key_confirm_with_message(
            f,
            "📡 Remove Relay",
            relay_string,
            *selected_button,
            Some(&message),
        );
    }
    if let UiMode::ConfirmRestoreDefaultRelays(selected_button) = &app.mode {
        let hosts = crate::settings::default_relays()
            .iter()
            .map(|r| r.trim_start_matches("wss://").trim_start_matches("ws://"))
            .collect::<Vec<_>>()
            .join(", ");
        // Hosts first so short terminals keep the identity visible.
        let message = format!("{hosts}\nReplace your relay list with the built-in defaults?");
        admin_key_confirm::render_admin_key_confirm_with_message(
            f,
            "📡 Restore Default Relays",
            "",
            *selected_button,
            Some(&message),
        );
    }
    if let UiMode::LinkWatchdogKey(key_state) = &app.mode {
        key_input_popup::render_key_input_popup(
            f,
            "📩 Link Watchdog",
            "Enter the watchdog key the Telegram bot sent on /link:",
            "npub1...",
            key_state,
            false,
        );
    }
    if let UiMode::LinkWatchdogCode(_, key_state) = &app.mode {
        key_input_popup::render_key_input_popup(
            f,
            "📩 Link Watchdog",
            "Enter the code the Telegram bot sent on /link:",
            "K7QM-2XPA",
            key_state,
            false,
        );
    }
    if let UiMode::AddBlossomServer(key_state) = &app.mode {
        key_input_popup::render_key_input_popup(
            f,
            "🌸 Add Blossom Server",
            "Enter Blossom URL (e.g. blossom.example.com):",
            "blossom.example.com",
            key_state,
            false,
        );
    }
    if let UiMode::ConfirmBlossomServer(server, selected_button) = &app.mode {
        admin_key_confirm::render_admin_key_confirm(
            f,
            "🌸 Confirm Blossom Server",
            server,
            *selected_button,
        );
    }
    if let UiMode::RemoveBlossomServer(selected, servers) = &app.mode {
        remove_relay_popup::render_remove_blossom_popup(f, servers, *selected);
    }
    if let UiMode::ConfirmRemoveBlossomServer(server, _, selected_button) = &app.mode {
        let message = format!("{server}\nRemove this Blossom server from settings?");
        admin_key_confirm::render_admin_key_confirm_with_message(
            f,
            "🌸 Remove Blossom Server",
            server,
            *selected_button,
            Some(&message),
        );
    }
    if let UiMode::ConfirmRestoreDefaultBlossomServers(selected_button) = &app.mode {
        let hosts = default_blossom_servers()
            .iter()
            .map(|s| {
                s.trim_start_matches("https://")
                    .trim_start_matches("http://")
            })
            .collect::<Vec<_>>()
            .join(", ");
        let message =
            format!("{hosts}\nReplace your Blossom server list with the built-in defaults?");
        admin_key_confirm::render_admin_key_confirm_with_message(
            f,
            "🌸 Restore Default Blossom Servers",
            "",
            *selected_button,
            Some(&message),
        );
    }
    if let UiMode::AddLnAddress(key_state) = &app.mode {
        key_input_popup::render_key_input_popup(
            f,
            "⚡ Lightning Address (buyer)",
            "Enter Lightning address (user@domain.com):",
            "you@wallet.example.com",
            key_state,
            false,
        );
    }
    if let UiMode::ConfirmLnAddress(addr, selected_button) = &app.mode {
        admin_key_confirm::render_admin_key_confirm_with_message(
            f,
            "⚡ Confirm Lightning Address",
            addr,
            *selected_button,
            Some("Verify LNURL endpoint and save this address to settings.toml?"),
        );
    }
    if let UiMode::ConfirmClearLnAddress(selected_button) = &app.mode {
        admin_key_confirm::render_admin_key_confirm_with_message(
            f,
            "⚡ Clear Lightning Address",
            "",
            *selected_button,
            Some("Remove the saved buyer Lightning address from settings?"),
        );
    }
    if let UiMode::ConfirmSavedLnAddressForInvoice(_, selected_button) = &app.mode {
        let addr_display = crate::settings::load_settings_from_disk()
            .ok()
            .map(|s| s.ln_address.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "(none)".to_string());
        let body = format!(
            "Saved Lightning address:\n{addr_display}\n\n\
Confirm using this address from Settings as your invoice?\n\n\
Yes: fill invoice from Settings.\n\
No: paste BOLT11 or Lightning address manually."
        );
        admin_key_confirm::render_saved_ln_address_invoice_confirm(f, *selected_button, &body);
    }
    if let UiMode::AddCurrency(key_state) = &app.mode {
        key_input_popup::render_key_input_popup(
            f,
            "💱 Add Currency Filter",
            "Enter currency code (e.g., USD, EUR):",
            "USD",
            key_state,
            false,
        );
    }
    if let UiMode::ConfirmCurrency(currency_string, selected_button) = &app.mode {
        admin_key_confirm::render_admin_key_confirm_with_message(
            f,
            "💱 Confirm Currency Filter",
            currency_string,
            *selected_button,
            Some("Do you want to add this currency filter?"),
        );
    }
    if let UiMode::ConfirmClearCurrencies(selected_button) = &app.mode {
        admin_key_confirm::render_admin_key_confirm_with_message(
            f,
            "💱 Clear Currency Filters",
            "",
            *selected_button,
            Some("Are you sure you want to clear all currencies filters?"),
        );
    }
    if let UiMode::OrderFilters(state) = &app.mode {
        if !state.inline {
            tabs::orders_tab::render_order_filter_popup(f, state);
        }
    }
    if let UiMode::ConfirmDeleteHistoryOrder(order_id, selected_button) = &app.mode {
        admin_key_confirm::render_admin_key_confirm_with_message(
            f,
            "🗑 Delete Order History",
            &order_id.to_string(),
            *selected_button,
            Some("Delete selected terminal order from local database history?"),
        );
    }
    if let UiMode::ConfirmRestoreSession(selected_button) = &app.mode {
        admin_key_confirm::render_admin_key_confirm_with_message(
            f,
            "\u{1F504} Restore Session",
            "",
            *selected_button,
            Some("Ask Mostro to restore this identity's orders and disputes into the local database?"),
        );
    }
    if let UiMode::ConfirmBulkDeleteHistory(selected_button) = &app.mode {
        admin_key_confirm::render_admin_key_confirm_with_message(
            f,
            "🧹 Clean Up Terminal History",
            "",
            *selected_button,
            Some("Delete all success/canceled orders from local database history?"),
        );
    }

    // Admin key input popup overlay
    if let UiMode::AdminMode(AdminMode::AddSolver(add_solver_state)) = &app.mode {
        render_add_solver_popup(f, add_solver_state);
    }
    if let UiMode::AdminMode(AdminMode::SetupAdminKey(key_state)) = &app.mode {
        key_input_popup::render_key_input_popup(
            f,
            "🔐 Setup Admin Key",
            "Enter admin private key (nsec... or hex):",
            "nsec... / hex...",
            key_state,
            true,
        );
    }

    // Admin confirmation popups
    if let UiMode::AdminMode(AdminMode::ConfirmTakeDispute {
        dispute_id,
        takeover,
        selected_button,
    }) = &app.mode
    {
        let (title, question) = if *takeover {
            (
                "🛟 Take Over Dispute",
                format!("Take over dispute {dispute_id} from the solver holding it?"),
            )
        } else {
            (
                "👑 Take Dispute",
                format!("Do you want to take the dispute with id: {dispute_id}?"),
            )
        };
        admin_key_confirm::render_admin_key_confirm_with_message(
            f,
            title,
            &dispute_id.to_string(),
            *selected_button,
            Some(&question),
        );
    }
    if let UiMode::AdminMode(AdminMode::SelectTakeoverDispute { candidates, cursor }) = &app.mode {
        crate::ui::takeover_picker::render_takeover_picker(
            f,
            candidates,
            *cursor,
            chrono::Utc::now().timestamp(),
        );
    }
    if let UiMode::AdminMode(AdminMode::SelectRecoverTakenDisputes {
        candidates,
        cursor,
        checked,
    }) = &app.mode
    {
        recover_disputes_picker::render_recover_taken_disputes_picker(
            f, candidates, *cursor, checked,
        );
    }
    if let UiMode::AdminMode(AdminMode::ConfirmRecoverTakenDisputes {
        recover_ids,
        selected_button,
        ..
    }) = &app.mode
    {
        admin_key_confirm::render_recover_taken_disputes_confirm(f, recover_ids, *selected_button);
    }
    if let UiMode::AdminMode(AdminMode::ConfirmDeleteAdminDispute {
        dispute_id,
        selected_button,
    }) = &app.mode
    {
        admin_key_confirm::render_admin_key_confirm_with_message(
            f,
            "🗑 Delete Local Dispute",
            dispute_id,
            *selected_button,
            Some(
                "Remove this dispute from local database and the In Progress list?\nDoes not cancel/settle on Mostro. Shift+R can re-fetch if still assigned.",
            ),
        );
    }
    if let UiMode::AdminMode(AdminMode::ConfirmAddSolver {
        solver_pubkey,
        permission,
        selected_button,
    }) = &app.mode
    {
        admin_key_confirm::render_admin_key_confirm_with_message(
            f,
            "Add Solver",
            solver_pubkey,
            *selected_button,
            Some(&format!(
                "Add this pubkey as dispute solver with '{}' permission?",
                permission.as_label()
            )),
        );
    }
    if let UiMode::AdminMode(AdminMode::ConfirmAdminKey(key_string, selected_button)) = &app.mode {
        admin_key_confirm::render_admin_key_confirm(
            f,
            "🔐 Confirm Admin Key",
            key_string,
            *selected_button,
        );
    }

    // Exit confirmation popup
    if let UiMode::ConfirmExit(selected_button) = &app.mode {
        exit_confirm::render_exit_confirm(f, *selected_button);
    }

    // Dispute finalization popup (bond slash submenu overlays when open)
    if let UiMode::AdminMode(AdminMode::ReviewingDisputeForFinalization {
        dispute_id,
        selected_button_index,
        bond,
        slash_submenu_open,
        slash_submenu_index,
    }) = &app.mode
    {
        dispute_finalization_popup::render_finalization_popup(
            f,
            app,
            dispute_id,
            *selected_button_index,
            *bond,
            *slash_submenu_open,
            *slash_submenu_index,
        );
    }

    // Dispute finalization confirmation popup
    if let UiMode::AdminMode(AdminMode::ConfirmFinalizeDispute {
        dispute_id,
        is_settle,
        bond,
        selected_button,
    }) = &app.mode
    {
        dispute_finalization_confirm::render_finalization_confirm(
            f,
            app,
            dispute_id,
            *is_settle,
            *bond,
            *selected_button,
        );
    }

    // Waiting for dispute finalization
    if let UiMode::AdminMode(AdminMode::WaitingDisputeFinalization(_)) = &app.mode {
        waiting::render_waiting(f);
    }

    // Taking order popup overlay (user mode only)
    if let UiMode::UserMode(UserMode::TakingOrder(take_state)) = &app.mode {
        order_take::render_order_take(f, take_state);
    }

    // New message notification popup overlay
    if let UiMode::NewMessageNotification(notification, action, invoice_state) = &app.mode {
        message_notification::render_message_notification(
            f,
            notification,
            action.clone(),
            invoice_state,
        );
    }

    // Viewing message popup overlay
    if let UiMode::ViewingMessage(view_state) = &app.mode {
        tabs::tab_content::render_message_view(f, view_state);
    }

    if let UiMode::RatingOrder(state) = &app.mode {
        tabs::tab_content::render_rating_order(f, state);
    }

    // Non-blocking offline overlay (does not affect current mode).
    if let Some(message) = app.offline_overlay_message.as_deref() {
        offline_overlay::render_offline_overlay(f, message);
    }

    // Recoverable background-task failure (per-task respawn; other workers stay up).
    if let Some(message) = app.background_task_alarm_message() {
        task_alarm_overlay::render_task_alarm_overlay(f, &message);
    }
}

fn render_add_solver_popup(f: &mut ratatui::Frame, add_solver_state: &AddSolverState) {
    let area = f.area();
    let popup = crate::ui::helpers::create_centered_popup(area, 84, 13);
    f.render_widget(Clear, popup);

    let block = Block::default()
        .title("Add Solver")
        .borders(Borders::ALL)
        .style(Style::default().bg(BACKGROUND_COLOR).fg(PRIMARY_COLOR));
    f.render_widget(block, popup);

    let chunks = Layout::new(
        Direction::Vertical,
        [
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(3),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
        ],
    )
    .split(popup);

    f.render_widget(
        Paragraph::new("Enter solver pubkey (npub... or hex):")
            .style(
                Style::default()
                    .fg(PRIMARY_COLOR)
                    .add_modifier(Modifier::BOLD),
            )
            .alignment(Alignment::Center),
        chunks[1],
    );

    let input_display: &str = if add_solver_state.key_input.key_input.is_empty() {
        "npub... / hex..."
    } else {
        add_solver_state.key_input.key_input.as_str()
    };

    f.render_widget(
        Paragraph::new(input_display)
            .style(
                Style::default()
                    .fg(PRIMARY_COLOR)
                    .bg(Color::Black)
                    .add_modifier(Modifier::BOLD),
            )
            .wrap(Wrap { trim: true })
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .style(Style::default().fg(PRIMARY_COLOR)),
            ),
        chunks[2],
    );

    let is_read_selected = add_solver_state.permission == SolverPermission::Read;
    let read_style = if is_read_selected {
        Style::default()
            .fg(Color::Black)
            .bg(PRIMARY_COLOR)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(Color::Gray)
    };
    let read_write_style = if is_read_selected {
        Style::default().fg(Color::Gray)
    } else {
        Style::default()
            .fg(Color::Black)
            .bg(PRIMARY_COLOR)
            .add_modifier(Modifier::BOLD)
    };

    let permission_line = Line::from(vec![
        Span::styled("Permission: ", Style::default().fg(Color::White)),
        Span::styled(" [ Read ] ", read_style),
        Span::styled("   ", Style::default()),
        Span::styled(" [ Read-Write ] ", read_write_style),
    ]);
    f.render_widget(
        Paragraph::new(permission_line).alignment(Alignment::Center),
        chunks[4],
    );

    f.render_widget(
        Paragraph::new(Line::from(Span::styled(
            "(Left/Right to switch)",
            Style::default().fg(Color::DarkGray),
        )))
        .alignment(Alignment::Center),
        chunks[5],
    );

    f.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("Press ", Style::default()),
            Span::styled(
                "Enter",
                Style::default()
                    .fg(PRIMARY_COLOR)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(" to continue", Style::default()),
        ]))
        .alignment(Alignment::Center),
        chunks[6],
    );

    crate::ui::helpers::render_help_text(f, chunks[7], "Press ", "Esc", " to cancel");
}

#[cfg(test)]
mod tests {
    use super::{shell_chrome_heights, ui_draw, FULL_STATUS_BAR_HEIGHT, FULL_TAB_BAR_HEIGHT};
    use crate::ui::{AppState, UserRole};
    use mostro_core::prelude::*;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;
    use std::sync::{Arc, Mutex};
    use uuid::Uuid;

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

    fn initiated_dispute(nibble: u8) -> Dispute {
        let mut dispute = Dispute::new(Uuid::new_v4(), "active".to_string());
        dispute.id = Uuid::from_bytes([nibble * 0x11; 16]);
        dispute
    }

    #[test]
    fn shell_chrome_keeps_full_bars_when_tall_enough() {
        assert_eq!(
            shell_chrome_heights(9, true),
            (FULL_TAB_BAR_HEIGHT, FULL_STATUS_BAR_HEIGHT)
        );
        assert_eq!(shell_chrome_heights(8, false), (FULL_TAB_BAR_HEIGHT, 0));
    }

    #[test]
    fn shell_chrome_shrinks_status_before_tabs_on_short_terminals() {
        // 8 rows: free 1 from status → tabs stay bordered (3), content gets 3.
        assert_eq!(shell_chrome_heights(8, true), (3, 2));
        assert_eq!(shell_chrome_heights(7, true), (3, 1));
        assert_eq!(shell_chrome_heights(6, true), (3, 0));
        // Below that, tabs shrink too so content still reaches 3 when possible.
        assert_eq!(shell_chrome_heights(5, true), (2, 0));
        assert_eq!(shell_chrome_heights(4, true), (1, 0));
        assert_eq!(shell_chrome_heights(3, true), (0, 0));
    }

    /// Regression (Hermeme on #125): fixed 3+3 shell chrome left only 2 content
    /// rows on an 8-row terminal, so Disputes Pending showed borders and no data.
    #[test]
    fn ui_draw_keeps_pending_dispute_visible_on_8_row_terminal() {
        let dispute = initiated_dispute(1);
        assert!(
            dispute.id.to_string().starts_with("11111111"),
            "fixture must use the 11111111- id prefix"
        );
        let dispute_id = dispute.id;
        let disputes = Arc::new(Mutex::new(vec![dispute]));
        let orders = Arc::new(Mutex::new(Vec::new()));
        let mut app = AppState::new(UserRole::Admin);
        app.selected_pending_dispute_id = Some(dispute_id);
        let status = [
            "status line 1".to_string(),
            "status line 2".to_string(),
            "status line 3".to_string(),
        ];

        let backend = TestBackend::new(100, 8);
        let mut terminal = Terminal::new(backend).expect("terminal");
        terminal
            .draw(|f| ui_draw(f, &mut app, &orders, &disputes, Some(&status)))
            .expect("draw");

        let buf = terminal.backend().buffer();
        assert!(
            buffer_contains(buf, "11111111"),
            "pending dispute id must stay visible through ui_draw at 8 rows"
        );
        assert!(
            buffer_contains(buf, "initiated"),
            "pending dispute status must stay visible through ui_draw at 8 rows"
        );
    }

    /// Regression (ermeme on #212): a long first status line wrapped and pushed
    /// the currencies line and notification badge out of the 3-row status bar.
    #[test]
    fn ui_draw_status_bar_keeps_reputation_currencies_and_badge() {
        let disputes = Arc::new(Mutex::new(Vec::new()));
        let orders = Arc::new(Mutex::new(Vec::new()));
        let status = [
            format!(
                "🧌 Mostro name: demo | ⭐ 4.8 · 🗳 23 · since Nov 2023 | Pubkey: {}",
                "a".repeat(64)
            ),
            "🔗 Relays: wss://relay.mostro.network, wss://nos.lol".to_string(),
            "💱 Currencies: USD, EUR - Filters: All currencies are accepted".to_string(),
        ];
        for width in [80, 120] {
            let mut app = AppState::new(UserRole::User);
            *app.pending_notifications.lock().expect("pending lock") = 3;
            let backend = TestBackend::new(width, 12);
            let mut terminal = Terminal::new(backend).expect("terminal");
            terminal
                .draw(|f| ui_draw(f, &mut app, &orders, &disputes, Some(&status)))
                .expect("draw");
            let buf = terminal.backend().buffer();
            assert!(buffer_contains(buf, "4.8"), "reputation at {width} cols");
            assert!(
                buffer_contains(buf, "Currencies"),
                "currencies at {width} cols"
            );
            assert!(
                buffer_contains(buf, "3 new notification(s)"),
                "badge at {width} cols"
            );
        }
    }
}
