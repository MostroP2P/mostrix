use crate::ui::helpers::{
    active_order_chat_list_len, active_order_chat_list_snapshot, move_book_order_selection,
    move_dispute_selection, move_pending_dispute_selection,
};
use crate::ui::orders::strip_new_order_messages_and_clamp_selected;
use crate::ui::{
    AdminMode, AdminTab, AppState, FormState, Tab, UiMode, UserChatChannel, UserMode, UserRole,
    UserTab, ViewingMessageButtonSelection,
};
use crossterm::event::KeyCode;
use mostro_core::prelude::*;
use std::sync::{Arc, Mutex};

/// Handle navigation keys (Left, Right, Up, Down)
pub fn handle_navigation(
    code: KeyCode,
    app: &mut AppState,
    orders: &Arc<Mutex<Vec<SmallOrder>>>,
    disputes: &Arc<Mutex<Vec<mostro_core::prelude::Dispute>>>,
) {
    match code {
        KeyCode::Left => handle_left_key(app, orders),
        KeyCode::Right => handle_right_key(app, orders),
        KeyCode::Up => handle_up_key(app, orders, disputes),
        KeyCode::Down => handle_down_key(app, orders, disputes),
        _ => {}
    }
}

fn handle_left_key(app: &mut AppState, _orders: &Arc<Mutex<Vec<SmallOrder>>>) {
    // Leaving Create New Order silently keeps the draft for when the user returns.
    if let UiMode::UserMode(UserMode::CreatingOrder(form)) = &app.mode {
        if matches!(app.active_tab, Tab::User(UserTab::CreateNewOrder)) {
            let form = form.clone();
            save_and_leave_creating_order(app, form, true);
            return;
        }
    }
    match &mut app.mode {
        // In order confirmation popup, Left should only move the selection to YES,
        // not switch tabs.
        UiMode::UserMode(UserMode::ConfirmingOrder {
            ref mut selected_button,
            ..
        }) => {
            *selected_button = true;
        }
        UiMode::Normal
        | UiMode::UserMode(UserMode::Normal)
        | UiMode::AdminMode(AdminMode::Normal)
        | UiMode::AdminMode(AdminMode::ManagingDispute) => {
            let prev_tab = app.active_tab;
            app.active_tab = app.active_tab.prev(app.user_role);
            handle_tab_switch(app, prev_tab);
            // Auto-initialize form when switching to Create New Order tab (user mode only)
            if let Tab::User(UserTab::CreateNewOrder) = app.active_tab {
                app.mode = UiMode::UserMode(UserMode::CreatingOrder(restore_or_new_form(app)));
            }
        }
        UiMode::UserMode(UserMode::TakingOrder(ref mut take_state)) => {
            // Switch to YES button (left side)
            take_state.selected_button = true;
        }
        UiMode::ViewingMessage(ref mut view_state) => match &mut view_state.button_selection {
            ViewingMessageButtonSelection::Two { yes_selected } => {
                *yes_selected = true;
            }
            selection @ ViewingMessageButtonSelection::Three(_) => {
                selection.cycle_three_prev();
            }
        },
        UiMode::AdminMode(AdminMode::ConfirmAddSolver {
            ref mut selected_button,
            ..
        })
        | UiMode::AdminMode(AdminMode::ConfirmAdminKey(_, ref mut selected_button))
        | UiMode::AdminMode(AdminMode::ConfirmTakeDispute {
            ref mut selected_button,
            ..
        })
        | UiMode::AdminMode(AdminMode::ConfirmRecoverTakenDisputes {
            ref mut selected_button,
            ..
        })
        | UiMode::AdminMode(AdminMode::ConfirmDeleteAdminDispute {
            ref mut selected_button,
            ..
        })
        | UiMode::AdminMode(AdminMode::ConfirmFinalizeDispute {
            ref mut selected_button,
            ..
        })
        | UiMode::ConfirmMostroPubkey(_, ref mut selected_button)
        | UiMode::ConfirmRelay(_, ref mut selected_button)
        | UiMode::ConfirmLnAddress(_, ref mut selected_button)
        | UiMode::ConfirmSavedLnAddressForInvoice(_, ref mut selected_button)
        | UiMode::ConfirmClearLnAddress(ref mut selected_button)
        | UiMode::ConfirmCurrency(_, ref mut selected_button)
        | UiMode::ConfirmClearCurrencies(ref mut selected_button)
        | UiMode::ConfirmDeleteHistoryOrder(_, ref mut selected_button)
        | UiMode::ConfirmBulkDeleteHistory(ref mut selected_button)
        | UiMode::ConfirmGenerateNewKeys(ref mut selected_button)
        | UiMode::ConfirmRestoreSession(ref mut selected_button)
        | UiMode::ConfirmImportSeed(_, ref mut selected_button)
        | UiMode::ConfirmTradeIndexSync(_, ref mut selected_button)
        | UiMode::ConfirmRemoveRelay(.., ref mut selected_button)
        | UiMode::ConfirmRestoreDefaultRelays(ref mut selected_button)
        | UiMode::ConfirmBlossomServer(_, ref mut selected_button)
        | UiMode::ConfirmRemoveBlossomServer(.., ref mut selected_button)
        | UiMode::ConfirmRestoreDefaultBlossomServers(ref mut selected_button)
        | UiMode::ConfirmExit(ref mut selected_button) => {
            // Switch to YES button (left side)
            *selected_button = true;
        }
        UiMode::NewMessageNotification(_, _, _) => {
            // No action in notification mode
        }
        _ => {}
    }
}

fn handle_right_key(app: &mut AppState, _orders: &Arc<Mutex<Vec<SmallOrder>>>) {
    // Leaving Create New Order silently keeps the draft for when the user returns.
    if let UiMode::UserMode(UserMode::CreatingOrder(form)) = &app.mode {
        if matches!(app.active_tab, Tab::User(UserTab::CreateNewOrder)) {
            let form = form.clone();
            save_and_leave_creating_order(app, form, false);
            return;
        }
    }
    match &mut app.mode {
        // In order confirmation popup, Right should only move the selection to NO,
        // not switch tabs.
        UiMode::UserMode(UserMode::ConfirmingOrder {
            ref mut selected_button,
            ..
        }) => {
            *selected_button = false;
        }
        UiMode::Normal
        | UiMode::UserMode(UserMode::Normal)
        | UiMode::AdminMode(AdminMode::Normal)
        | UiMode::AdminMode(AdminMode::ManagingDispute) => {
            let prev_tab = app.active_tab;
            app.active_tab = app.active_tab.next(app.user_role);
            handle_tab_switch(app, prev_tab);
            // Auto-initialize form when switching to Create New Order tab (user mode only)
            if let Tab::User(UserTab::CreateNewOrder) = app.active_tab {
                app.mode = UiMode::UserMode(UserMode::CreatingOrder(restore_or_new_form(app)));
            }
        }
        UiMode::UserMode(UserMode::TakingOrder(ref mut take_state)) => {
            // Switch to NO button (right side)
            take_state.selected_button = false;
        }
        UiMode::ViewingMessage(ref mut view_state) => match &mut view_state.button_selection {
            ViewingMessageButtonSelection::Two { yes_selected } => {
                *yes_selected = false;
            }
            selection @ ViewingMessageButtonSelection::Three(_) => {
                selection.cycle_three_next();
            }
        },
        UiMode::AdminMode(AdminMode::ConfirmAddSolver {
            ref mut selected_button,
            ..
        })
        | UiMode::AdminMode(AdminMode::ConfirmAdminKey(_, ref mut selected_button))
        | UiMode::AdminMode(AdminMode::ConfirmTakeDispute {
            ref mut selected_button,
            ..
        })
        | UiMode::AdminMode(AdminMode::ConfirmRecoverTakenDisputes {
            ref mut selected_button,
            ..
        })
        | UiMode::AdminMode(AdminMode::ConfirmDeleteAdminDispute {
            ref mut selected_button,
            ..
        })
        | UiMode::AdminMode(AdminMode::ConfirmFinalizeDispute {
            ref mut selected_button,
            ..
        })
        | UiMode::ConfirmMostroPubkey(_, ref mut selected_button)
        | UiMode::ConfirmRelay(_, ref mut selected_button)
        | UiMode::ConfirmLnAddress(_, ref mut selected_button)
        | UiMode::ConfirmSavedLnAddressForInvoice(_, ref mut selected_button)
        | UiMode::ConfirmClearLnAddress(ref mut selected_button)
        | UiMode::ConfirmCurrency(_, ref mut selected_button)
        | UiMode::ConfirmClearCurrencies(ref mut selected_button)
        | UiMode::ConfirmDeleteHistoryOrder(_, ref mut selected_button)
        | UiMode::ConfirmBulkDeleteHistory(ref mut selected_button)
        | UiMode::ConfirmGenerateNewKeys(ref mut selected_button)
        | UiMode::ConfirmRestoreSession(ref mut selected_button)
        | UiMode::ConfirmImportSeed(_, ref mut selected_button)
        | UiMode::ConfirmTradeIndexSync(_, ref mut selected_button)
        | UiMode::ConfirmRemoveRelay(.., ref mut selected_button)
        | UiMode::ConfirmRestoreDefaultRelays(ref mut selected_button)
        | UiMode::ConfirmBlossomServer(_, ref mut selected_button)
        | UiMode::ConfirmRemoveBlossomServer(.., ref mut selected_button)
        | UiMode::ConfirmRestoreDefaultBlossomServers(ref mut selected_button)
        | UiMode::ConfirmExit(ref mut selected_button) => {
            // Switch to NO button (right side)
            *selected_button = false;
        }
        UiMode::NewMessageNotification(_, _, _) => {
            // No action in notification mode
        }
        _ => {}
    }
}

fn handle_up_key(
    app: &mut AppState,
    orders: &Arc<Mutex<Vec<SmallOrder>>>,
    disputes: &Arc<Mutex<Vec<Dispute>>>,
) {
    if let UiMode::AdminMode(AdminMode::SelectRecoverTakenDisputes {
        candidates,
        ref mut cursor,
        ..
    }) = &mut app.mode
    {
        crate::ui::recover_disputes_picker::move_recover_cursor(cursor, candidates.len(), false);
        return;
    }
    if let UiMode::AdminMode(AdminMode::SelectTakeoverDispute {
        candidates,
        ref mut cursor,
    }) = &mut app.mode
    {
        crate::ui::takeover_picker::move_takeover_cursor(cursor, candidates.len(), false);
        return;
    }
    match &mut app.mode {
        UiMode::Normal
        | UiMode::UserMode(UserMode::Normal)
        | UiMode::AdminMode(AdminMode::Normal)
        | UiMode::AdminMode(AdminMode::ManagingDispute) => {
            if let Tab::User(UserTab::Orders) = app.active_tab {
                let orders_lock = match orders.lock() {
                    Ok(g) => g,
                    Err(e) => {
                        crate::util::request_fatal_restart(format!(
                            "Mostrix encountered an internal error (poisoned orders lock: {e}). Please restart the app."
                        ));
                        return;
                    }
                };
                move_book_order_selection(app, &orders_lock, -1);
            } else if let Tab::Admin(AdminTab::DisputesPending) = app.active_tab {
                let disputes_lock = match disputes.lock() {
                    Ok(g) => g,
                    Err(e) => {
                        crate::util::request_fatal_restart(format!(
                            "Mostrix encountered an internal error (poisoned disputes lock: {e}). Please restart the app."
                        ));
                        return;
                    }
                };
                move_pending_dispute_selection(app, &disputes_lock, -1);
            } else if let Tab::Admin(AdminTab::DisputesInProgress) = app.active_tab {
                move_dispute_selection(app, -1);
            } else if let Tab::User(UserTab::Messages) = app.active_tab {
                let mut messages = match app.messages.lock() {
                    Ok(g) => g,
                    Err(e) => {
                        crate::util::request_fatal_restart(format!(
                            "Mostrix encountered an internal error (poisoned messages lock: {e}). Please restart the app."
                        ));
                        return;
                    }
                };
                strip_new_order_messages_and_clamp_selected(
                    &mut messages,
                    &mut app.selected_message_idx,
                );
                let messages_len = messages.len();
                if messages_len == 0 {
                    app.selected_message_idx = 0;
                } else {
                    if app.selected_message_idx >= messages_len {
                        app.selected_message_idx = messages_len.saturating_sub(1);
                    } else if app.selected_message_idx > 0 {
                        app.selected_message_idx -= 1;
                    }
                    if let Some(msg) = messages.get_mut(app.selected_message_idx) {
                        msg.read = true;
                    }
                }
            } else if let Tab::User(UserTab::MyTrades) = app.active_tab {
                let n = active_order_chat_list_len(app);
                if n > 0 && app.selected_order_chat_idx > 0 {
                    crate::ui::key_handler::chat_helpers::select_my_trades_order(
                        app,
                        app.selected_order_chat_idx - 1,
                    );
                }
            } else if matches!(
                app.active_tab,
                Tab::Admin(AdminTab::Settings) | Tab::User(UserTab::Settings)
            ) {
                let options_count = match app.user_role {
                    UserRole::Admin => crate::ui::tabs::settings_tab::ADMIN_SETTINGS_OPTIONS_COUNT,
                    UserRole::User => crate::ui::tabs::settings_tab::USER_SETTINGS_OPTIONS_COUNT,
                };
                let max_index = options_count.saturating_sub(1);
                if app.selected_settings_option == 0 {
                    // At the top: wrap around to the last option
                    app.selected_settings_option = max_index;
                } else {
                    app.selected_settings_option -= 1;
                }
            }
        }
        UiMode::UserMode(UserMode::CreatingOrder(form)) => {
            form.focused = form.focused.prev(form.use_range);
        }
        UiMode::RemoveRelay(ref mut selected, ref relays)
        | UiMode::RemoveBlossomServer(ref mut selected, ref relays) => {
            let count = relays.len();
            if count > 0 {
                *selected = (*selected + count - 1) % count;
            }
        }
        UiMode::AlertSettings(ref mut selected) => {
            let count = crate::ui::alert_settings_popup::ALERT_SETTINGS_ROWS.len();
            *selected = (*selected + count - 1) % count;
        }
        UiMode::SelectMostroInstance(ref mut picker) => {
            let count = crate::ui::mostro_instances::picker_rows(&picker.filter).len();
            if count > 0 {
                picker.selected = (picker.selected + count - 1) % count;
            }
        }
        UiMode::UserMode(UserMode::ConfirmingOrder { .. })
        | UiMode::UserMode(UserMode::TakingOrder(_))
        | UiMode::UserMode(UserMode::WaitingForMostro(_))
        | UiMode::UserMode(UserMode::WaitingTakeOrder(_))
        | UiMode::UserMode(UserMode::WaitingAddInvoice)
        | UiMode::HelpPopup(..)
        | UiMode::SettingsInstructionsPopup(..)
        | UiMode::OrderFilters(_)
        | UiMode::OperationResult(_)
        | UiMode::NewMessageNotification(_, _, _)
        | UiMode::ViewingMessage(_)
        | UiMode::RatingOrder(_)
        | UiMode::AdminMode(AdminMode::AddSolver(_))
        | UiMode::AdminMode(AdminMode::ConfirmAddSolver { .. })
        | UiMode::AdminMode(AdminMode::SetupAdminKey(_))
        | UiMode::AdminMode(AdminMode::ConfirmAdminKey(_, _))
        | UiMode::AdminMode(AdminMode::ConfirmTakeDispute { .. })
        | UiMode::AdminMode(AdminMode::WaitingTakeDispute(_))
        | UiMode::AdminMode(AdminMode::SelectRecoverTakenDisputes { .. })
        | UiMode::AdminMode(AdminMode::SelectTakeoverDispute { .. })
        | UiMode::AdminMode(AdminMode::ConfirmRecoverTakenDisputes { .. })
        | UiMode::AdminMode(AdminMode::ConfirmDeleteAdminDispute { .. })
        | UiMode::AdminMode(AdminMode::WaitingRecoverTakenDisputes)
        | UiMode::AdminMode(AdminMode::WaitingDeleteAdminDispute)
        | UiMode::AdminMode(AdminMode::WaitingAddSolver)
        | UiMode::AdminMode(AdminMode::ReviewingDisputeForFinalization { .. })
        | UiMode::AdminMode(AdminMode::ConfirmFinalizeDispute { .. })
        | UiMode::AdminMode(AdminMode::WaitingDisputeFinalization(_))
        | UiMode::SaveAttachmentPopup(_)
        | UiMode::ObserverSaveAttachmentPopup(_)
        | UiMode::UserSaveAttachmentPopup(_, _)
        | UiMode::UserSendAttachmentPicker(_)
        | UiMode::AddMostroPubkey(_)
        | UiMode::ConfirmMostroPubkey(_, _)
        | UiMode::AddRelay(_)
        | UiMode::ConfirmRelay(_, _)
        | UiMode::AddBlossomServer(_)
        | UiMode::LinkWatchdogKey(_)
        | UiMode::LinkWatchdogCode(..)
        | UiMode::ConfirmBlossomServer(_, _)
        | UiMode::AddLnAddress(_)
        | UiMode::ConfirmLnAddress(_, _)
        | UiMode::ConfirmSavedLnAddressForInvoice(_, _)
        | UiMode::ConfirmClearLnAddress(_)
        | UiMode::AddCurrency(_)
        | UiMode::ConfirmCurrency(_, _)
        | UiMode::ConfirmClearCurrencies(_)
        | UiMode::ConfirmRemoveRelay(..)
        | UiMode::ConfirmRestoreDefaultRelays(_)
        | UiMode::ConfirmRemoveBlossomServer(..)
        | UiMode::ConfirmRestoreDefaultBlossomServers(_)
        | UiMode::ConfirmDeleteHistoryOrder(_, _)
        | UiMode::ConfirmBulkDeleteHistory(_)
        | UiMode::ConfirmRestoreSession(_)
        | UiMode::ConfirmGenerateNewKeys(_)
        | UiMode::ImportSeedWords(_)
        | UiMode::ConfirmImportSeed(_, _)
        | UiMode::ConfirmTradeIndexSync(_, _)
        | UiMode::BackupNewKeys { .. }
        | UiMode::TradeActionsPopup { .. }
        | UiMode::DisputeActionsPopup { .. }
        | UiMode::ObserverActionsPopup { .. }
        | UiMode::ConfirmExit(_) => {
            // No navigation in these modes
        }
    }
}
fn handle_down_key(
    app: &mut AppState,
    orders: &Arc<Mutex<Vec<SmallOrder>>>,
    disputes: &Arc<Mutex<Vec<Dispute>>>,
) {
    if let UiMode::AdminMode(AdminMode::SelectRecoverTakenDisputes {
        candidates,
        ref mut cursor,
        ..
    }) = &mut app.mode
    {
        crate::ui::recover_disputes_picker::move_recover_cursor(cursor, candidates.len(), true);
        return;
    }
    if let UiMode::AdminMode(AdminMode::SelectTakeoverDispute {
        candidates,
        ref mut cursor,
    }) = &mut app.mode
    {
        crate::ui::takeover_picker::move_takeover_cursor(cursor, candidates.len(), true);
        return;
    }
    match &mut app.mode {
        UiMode::Normal
        | UiMode::UserMode(UserMode::Normal)
        | UiMode::AdminMode(AdminMode::Normal) => {
            if let Tab::User(UserTab::Orders) = app.active_tab {
                let orders_lock = match orders.lock() {
                    Ok(g) => g,
                    Err(e) => {
                        crate::util::request_fatal_restart(format!(
                            "Mostrix encountered an internal error (poisoned orders lock: {e}). Please restart the app."
                        ));
                        return;
                    }
                };
                move_book_order_selection(app, &orders_lock, 1);
            } else if let Tab::Admin(AdminTab::DisputesPending) = app.active_tab {
                let disputes_lock = match disputes.lock() {
                    Ok(g) => g,
                    Err(e) => {
                        crate::util::request_fatal_restart(format!(
                            "Mostrix encountered an internal error (poisoned disputes lock: {e}). Please restart the app."
                        ));
                        return;
                    }
                };
                move_pending_dispute_selection(app, &disputes_lock, 1);
            } else if let Tab::Admin(AdminTab::DisputesInProgress) = app.active_tab {
                move_dispute_selection(app, 1);
            } else if let Tab::User(UserTab::Messages) = app.active_tab {
                let mut messages = match app.messages.lock() {
                    Ok(g) => g,
                    Err(e) => {
                        crate::util::request_fatal_restart(format!(
                            "Mostrix encountered an internal error (poisoned messages lock: {e}). Please restart the app."
                        ));
                        return;
                    }
                };
                strip_new_order_messages_and_clamp_selected(
                    &mut messages,
                    &mut app.selected_message_idx,
                );
                let messages_len = messages.len();
                if messages_len == 0 {
                    app.selected_message_idx = 0;
                } else {
                    if app.selected_message_idx >= messages_len {
                        app.selected_message_idx = messages_len.saturating_sub(1);
                    } else if app.selected_message_idx < messages_len.saturating_sub(1) {
                        app.selected_message_idx += 1;
                    }
                    if let Some(msg) = messages.get_mut(app.selected_message_idx) {
                        msg.read = true;
                    }
                }
            } else if let Tab::User(UserTab::MyTrades) = app.active_tab {
                let n = active_order_chat_list_len(app);
                if n > 0 && app.selected_order_chat_idx < n.saturating_sub(1) {
                    crate::ui::key_handler::chat_helpers::select_my_trades_order(
                        app,
                        app.selected_order_chat_idx + 1,
                    );
                }
            } else if matches!(
                app.active_tab,
                Tab::Admin(AdminTab::Settings) | Tab::User(UserTab::Settings)
            ) {
                // Derive max index from actual options count (max_index = count - 1)
                let options_count = match app.user_role {
                    UserRole::Admin => crate::ui::tabs::settings_tab::ADMIN_SETTINGS_OPTIONS_COUNT,
                    UserRole::User => crate::ui::tabs::settings_tab::USER_SETTINGS_OPTIONS_COUNT,
                };
                let max_index = options_count.saturating_sub(1);
                if options_count == 0 {
                    app.selected_settings_option = 0;
                } else if app.selected_settings_option >= max_index {
                    // Reached the bottom: wrap around to the first option
                    app.selected_settings_option = 0;
                } else {
                    app.selected_settings_option += 1;
                }
            }
        }
        UiMode::UserMode(UserMode::CreatingOrder(form)) => {
            form.focused = form.focused.next(form.use_range);
        }
        UiMode::RemoveRelay(ref mut selected, ref relays)
        | UiMode::RemoveBlossomServer(ref mut selected, ref relays) => {
            let count = relays.len();
            if count > 0 {
                *selected = (*selected + 1) % count;
            }
        }
        UiMode::AlertSettings(ref mut selected) => {
            let count = crate::ui::alert_settings_popup::ALERT_SETTINGS_ROWS.len();
            *selected = (*selected + 1) % count;
        }
        UiMode::SelectMostroInstance(ref mut picker) => {
            let count = crate::ui::mostro_instances::picker_rows(&picker.filter).len();
            if count > 0 {
                picker.selected = (picker.selected + 1) % count;
            }
        }
        UiMode::AdminMode(AdminMode::ManagingDispute) => {
            // Navigate within disputes in progress list
            if let Tab::Admin(AdminTab::DisputesInProgress) = app.active_tab {
                move_dispute_selection(app, 1);
            }
        }
        UiMode::UserMode(UserMode::ConfirmingOrder { .. })
        | UiMode::UserMode(UserMode::TakingOrder(_))
        | UiMode::UserMode(UserMode::WaitingForMostro(_))
        | UiMode::UserMode(UserMode::WaitingTakeOrder(_))
        | UiMode::UserMode(UserMode::WaitingAddInvoice)
        | UiMode::HelpPopup(..)
        | UiMode::SettingsInstructionsPopup(..)
        | UiMode::OrderFilters(_)
        | UiMode::OperationResult(_)
        | UiMode::NewMessageNotification(_, _, _)
        | UiMode::ViewingMessage(_)
        | UiMode::RatingOrder(_)
        | UiMode::AdminMode(AdminMode::AddSolver(_))
        | UiMode::AdminMode(AdminMode::ConfirmAddSolver { .. })
        | UiMode::AdminMode(AdminMode::SetupAdminKey(_))
        | UiMode::AdminMode(AdminMode::ConfirmAdminKey(_, _))
        | UiMode::AdminMode(AdminMode::ConfirmTakeDispute { .. })
        | UiMode::AdminMode(AdminMode::WaitingTakeDispute(_))
        | UiMode::AdminMode(AdminMode::SelectRecoverTakenDisputes { .. })
        | UiMode::AdminMode(AdminMode::SelectTakeoverDispute { .. })
        | UiMode::AdminMode(AdminMode::ConfirmRecoverTakenDisputes { .. })
        | UiMode::AdminMode(AdminMode::ConfirmDeleteAdminDispute { .. })
        | UiMode::AdminMode(AdminMode::WaitingRecoverTakenDisputes)
        | UiMode::AdminMode(AdminMode::WaitingDeleteAdminDispute)
        | UiMode::AdminMode(AdminMode::WaitingAddSolver)
        | UiMode::AdminMode(AdminMode::ReviewingDisputeForFinalization { .. })
        | UiMode::AdminMode(AdminMode::ConfirmFinalizeDispute { .. })
        | UiMode::AdminMode(AdminMode::WaitingDisputeFinalization(_))
        | UiMode::SaveAttachmentPopup(_)
        | UiMode::ObserverSaveAttachmentPopup(_)
        | UiMode::UserSaveAttachmentPopup(_, _)
        | UiMode::UserSendAttachmentPicker(_)
        | UiMode::AddMostroPubkey(_)
        | UiMode::ConfirmMostroPubkey(_, _)
        | UiMode::AddRelay(_)
        | UiMode::ConfirmRelay(_, _)
        | UiMode::AddBlossomServer(_)
        | UiMode::LinkWatchdogKey(_)
        | UiMode::LinkWatchdogCode(..)
        | UiMode::ConfirmBlossomServer(_, _)
        | UiMode::AddLnAddress(_)
        | UiMode::ConfirmLnAddress(_, _)
        | UiMode::ConfirmSavedLnAddressForInvoice(_, _)
        | UiMode::ConfirmClearLnAddress(_)
        | UiMode::AddCurrency(_)
        | UiMode::ConfirmCurrency(_, _)
        | UiMode::ConfirmClearCurrencies(_)
        | UiMode::ConfirmRemoveRelay(..)
        | UiMode::ConfirmRestoreDefaultRelays(_)
        | UiMode::ConfirmRemoveBlossomServer(..)
        | UiMode::ConfirmRestoreDefaultBlossomServers(_)
        | UiMode::ConfirmDeleteHistoryOrder(_, _)
        | UiMode::ConfirmBulkDeleteHistory(_)
        | UiMode::ConfirmRestoreSession(_)
        | UiMode::ConfirmGenerateNewKeys(_)
        | UiMode::ImportSeedWords(_)
        | UiMode::ConfirmImportSeed(_, _)
        | UiMode::ConfirmTradeIndexSync(_, _)
        | UiMode::BackupNewKeys { .. }
        | UiMode::TradeActionsPopup { .. }
        | UiMode::DisputeActionsPopup { .. }
        | UiMode::ObserverActionsPopup { .. }
        | UiMode::ConfirmExit(_) => {
            // No navigation in these modes
        }
    }
}

/// Restore a preserved New Order draft (consuming it) or build a fresh form.
fn restore_or_new_form(app: &mut AppState) -> FormState {
    app.order_form_draft
        .take()
        .unwrap_or_else(FormState::new_default_form)
}

/// Save the current form as a draft and switch to the adjacent tab.
fn save_and_leave_creating_order(app: &mut AppState, form: FormState, to_prev: bool) {
    app.order_form_draft = Some(form);
    leave_creating_order_to_adjacent_tab(app, to_prev);
}

/// Leave the Create New Order form for the previous/next tab, returning to Normal mode.
fn leave_creating_order_to_adjacent_tab(app: &mut AppState, to_prev: bool) {
    let prev_tab = app.active_tab;
    app.active_tab = if to_prev {
        app.active_tab.prev(app.user_role)
    } else {
        app.active_tab.next(app.user_role)
    };
    handle_tab_switch(app, prev_tab);
    app.mode = UiMode::UserMode(UserMode::Normal);
}

pub(crate) fn handle_tab_switch(app: &mut AppState, prev_tab: Tab) {
    // Clear pending notifications and mark messages as read when switching to Messages tab (user mode only)
    if let Tab::User(UserTab::Messages) = app.active_tab {
        if let Tab::User(UserTab::Messages) = prev_tab {
            // Already on Messages tab, do nothing
        } else {
            match app.pending_notifications.lock() {
                Ok(mut pending) => {
                    *pending = 0;
                }
                Err(e) => {
                    crate::util::request_fatal_restart(format!(
                        "Mostrix encountered an internal error (poisoned pending notifications lock: {e}). Please restart the app."
                    ));
                    return;
                }
            }
            // Mark all messages as read when entering Messages tab
            match app.messages.lock() {
                Ok(mut messages) => {
                    strip_new_order_messages_and_clamp_selected(
                        &mut messages,
                        &mut app.selected_message_idx,
                    );
                    for msg in messages.iter_mut() {
                        msg.read = true;
                    }
                }
                Err(e) => {
                    crate::util::request_fatal_restart(format!(
                        "Mostrix encountered an internal error (poisoned messages lock: {e}). Please restart the app."
                    ));
                    return;
                }
            }
        }
    }
    // Set mode to ManagingDispute when switching to Disputes in Progress tab
    if let Tab::Admin(AdminTab::DisputesInProgress) = app.active_tab {
        if let Tab::Admin(AdminTab::DisputesInProgress) = prev_tab {
            // Already on Disputes in Progress tab, do nothing
        } else {
            app.mode = UiMode::AdminMode(AdminMode::ManagingDispute);
            app.admin_chat_scroll_tracker = None;
        }
    } else if let Tab::Admin(AdminTab::DisputesInProgress) = prev_tab {
        // Switching away from Disputes in Progress tab, reset to Normal mode
        if matches!(app.mode, UiMode::AdminMode(AdminMode::ManagingDispute)) {
            app.mode = UiMode::AdminMode(AdminMode::Normal);
        }
        // Come back on a party chat, not on the read-only SERBERO pane.
        app.admin_show_solver_dms = false;
    }

    // Clear transient observer state when leaving Observer tab
    if let Tab::Admin(AdminTab::Observer) = prev_tab {
        app.clear_observer_secrets();
    }
}

/// Moves Disputes In Progress to the next (or previous) pane: BUYER, SELLER,
/// SERBERO. Chat selection and the assistant scroll restart in the new pane.
fn switch_dispute_pane(app: &mut AppState, forward: bool) {
    let (party, serbero) = crate::ui::tabs::solver_dms_view::next_dispute_pane(
        app.active_chat_party,
        app.admin_show_solver_dms,
        forward,
    );
    let party_changed = party != app.active_chat_party || serbero != app.admin_show_solver_dms;
    app.active_chat_party = party;
    app.admin_show_solver_dms = serbero;
    app.solver_dm_scroll = 0;
    // Reset scroll/selection when switching parties (will be set in render)
    app.admin_chat_selected_message_idx = None;
    app.admin_chat_scroll_tracker = None;
    // Draft belonged to the previous party (or SERBERO is read-only): drop it.
    if party_changed {
        crate::ui::key_handler::chat_helpers::clear_admin_chat_draft(app);
        if serbero {
            app.admin_chat_input_enabled = false;
        }
    }
}

/// Handle Tab and BackTab keys
pub fn handle_tab_navigation(code: KeyCode, app: &mut AppState) {
    match code {
        KeyCode::Tab => {
            if let Tab::Admin(AdminTab::DisputesInProgress) = app.active_tab {
                switch_dispute_pane(app, true);
            } else if matches!(app.active_tab, Tab::User(UserTab::MyTrades)) {
                let rows = active_order_chat_list_snapshot(app);
                let solver_available = rows
                    .get(app.selected_order_chat_idx)
                    .is_some_and(|row| row.solver_pubkey.is_some())
                    || rows.get(app.selected_order_chat_idx).is_some_and(|row| {
                        uuid::Uuid::parse_str(&row.order_id)
                            .ok()
                            .and_then(|id| app.order_chat_static.get(&id))
                            .and_then(|header| header.solver_pubkey.as_ref())
                            .is_some()
                    });
                if solver_available {
                    app.active_user_chat_channel = match app.active_user_chat_channel {
                        UserChatChannel::Peer => UserChatChannel::Solver,
                        UserChatChannel::Solver => UserChatChannel::Peer,
                    };
                    crate::ui::key_handler::chat_helpers::clear_order_chat_draft(app);
                    app.order_chat_selected_message_idx = None;
                    app.order_chat_scroll_tracker = None;
                }
            } else if let UiMode::UserMode(UserMode::CreatingOrder(ref mut form)) = app.mode {
                form.focused = form.focused.next(form.use_range);
            }
        }
        KeyCode::BackTab => {
            if let Tab::Admin(AdminTab::DisputesInProgress) = app.active_tab {
                switch_dispute_pane(app, false);
            } else if matches!(app.active_tab, Tab::User(UserTab::MyTrades)) {
                handle_tab_navigation(KeyCode::Tab, app);
            } else if let UiMode::UserMode(UserMode::CreatingOrder(ref mut form)) = app.mode {
                form.focused = form.focused.prev(form.use_range);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod confirm_toggle_tests {
    use super::*;
    use crate::ui::UserRole;

    fn app_in(mode: UiMode) -> AppState {
        let mut app = AppState::new(UserRole::User);
        app.mode = mode;
        app
    }

    fn selected(app: &AppState) -> bool {
        match app.mode {
            UiMode::ConfirmGenerateNewKeys(v)
            | UiMode::ConfirmRestoreSession(v)
            | UiMode::ConfirmImportSeed(_, v)
            | UiMode::ConfirmTradeIndexSync(_, v) => v,
            _ => panic!("unexpected mode"),
        }
    }

    #[test]
    fn generate_new_keys_confirmation_can_be_moved_to_no() {
        // Regression: this destructive confirmation (rotating keys wipes the
        // identity and the orders table) was missing from the Left/Right
        // groups, so arrowing to NO did nothing and Enter still rotated.
        let orders = Arc::new(Mutex::new(Vec::new()));
        let mut app = app_in(UiMode::ConfirmGenerateNewKeys(true));
        handle_right_key(&mut app, &orders);
        assert!(!selected(&app), "Right must select NO");
        handle_left_key(&mut app, &orders);
        assert!(selected(&app), "Left must select YES");
    }

    #[test]
    fn restore_session_confirmation_toggles_too() {
        let orders = Arc::new(Mutex::new(Vec::new()));
        let mut app = app_in(UiMode::ConfirmRestoreSession(true));
        handle_right_key(&mut app, &orders);
        assert!(!selected(&app));
    }
}

#[cfg(test)]
mod dispute_pane_tab_tests {
    use super::*;
    use crate::ui::{ChatParty, UserRole};

    fn app_on_disputes_in_progress() -> AppState {
        let mut app = AppState::new(UserRole::Admin);
        app.active_tab = Tab::Admin(AdminTab::DisputesInProgress);
        app
    }

    #[test]
    fn tab_goes_buyer_seller_serbero_and_back() {
        let mut app = app_on_disputes_in_progress();

        handle_tab_navigation(KeyCode::Tab, &mut app);
        assert_eq!(app.active_chat_party, ChatParty::Seller);
        assert!(!app.admin_show_solver_dms);

        handle_tab_navigation(KeyCode::Tab, &mut app);
        assert!(app.admin_show_solver_dms);

        handle_tab_navigation(KeyCode::Tab, &mut app);
        assert_eq!(app.active_chat_party, ChatParty::Buyer);
        assert!(!app.admin_show_solver_dms);
    }

    #[test]
    fn leaving_the_tab_returns_to_a_party_chat() {
        let mut app = app_on_disputes_in_progress();
        app.admin_show_solver_dms = true;
        app.active_tab = Tab::Admin(AdminTab::Observer);

        handle_tab_switch(&mut app, Tab::Admin(AdminTab::DisputesInProgress));

        assert!(!app.admin_show_solver_dms);
    }

    #[test]
    fn back_tab_reaches_serbero_from_buyer() {
        let mut app = app_on_disputes_in_progress();

        handle_tab_navigation(KeyCode::BackTab, &mut app);

        assert!(app.admin_show_solver_dms);
    }

    #[test]
    fn entering_serbero_starts_at_the_newest_message() {
        let mut app = app_on_disputes_in_progress();
        app.active_chat_party = ChatParty::Seller;
        app.solver_dm_scroll = 30;

        handle_tab_navigation(KeyCode::Tab, &mut app);

        assert_eq!(app.solver_dm_scroll, 0);
    }
}
