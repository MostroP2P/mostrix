use crate::models::{AdminDispute, Order, ORDER_HISTORY_BULK_DELETE_STATUSES};
use crate::shared::permissions::SolverPermission;
use crate::ui::admin_state::AddSolverState;
use crate::ui::helpers::{
    save_order_chat_message, save_user_dispute_chat_message, selected_filtered_book_order,
    selected_filtered_dispute, selected_pending_dispute,
};
use crate::ui::key_handler::chat_helpers::{
    build_order_action_view_state, handle_enter_finalize_popup, message_counter,
    scroll_order_chat_after_send, FinalizeDisputePopupButton,
};
use crate::ui::key_handler::input_helpers::{
    prepare_admin_chat_message, send_admin_chat_message_via_shared_key,
};
use crate::ui::orders::{
    invoice_popup_allowed_for_order_status, local_user_must_act_on_invoice_popup,
    message_action_compact_label_for_message, order_message_to_waiting_notification,
    strip_new_order_messages_and_clamp_selected, OrderMessage,
};
use crate::ui::{
    order_message_to_notification, AdminMode, AdminTab, AppState, ChatParty, InvoiceInputState,
    MessageViewState, OperationResult, RatingOrderState, Tab, TakeOrderState, ThreeState, UiMode,
    UserChatChannel, UserChatSender, UserMode, UserOrderChatMessage, UserRole, UserTab,
    ViewingMessageButtonSelection,
};
// User handlers moved to user_handlers.rs
use crate::ui::key_handler::async_tasks::{
    spawn_import_seed_task, spawn_key_rotation_task, spawn_load_seed_words_task,
    spawn_refresh_mostro_info_from_settings_task, spawn_refresh_mostro_info_task,
    spawn_send_new_order_task, spawn_trade_index_sync_and_retry,
    spawn_verify_and_save_ln_address_task,
};
use crate::ui::key_handler::user_handlers::{
    handle_enter_creating_order, handle_enter_taking_order,
};
use crate::ui::pending_trade_index_retry::PendingTradeIndexRetry;
use bip39::Mnemonic;
use mostro_core::prelude::*;
use nostr_sdk::prelude::FromMnemonic;
use nostr_sdk::prelude::ToBech32;
use nostr_sdk::prelude::{Keys, PublicKey, SecretKey};
use std::collections::HashSet;
use std::str::FromStr;
use zeroize::Zeroizing;

use crate::settings::load_settings_from_disk;
use crate::ui::key_handler::admin_handlers::{
    admin_dispute_home_mode, begin_confirm_recover_selection, choose_takeover_candidate,
    execute_delete_admin_dispute_action, execute_finalize_dispute_action,
    execute_recover_taken_disputes_action, execute_take_dispute_action, handle_enter_admin_mode,
};
use crate::ui::key_handler::confirmation::{
    create_key_input_state, handle_confirmation_enter, handle_input_to_confirmation,
};
use crate::ui::key_handler::message_handlers::{
    handle_enter_message_notification, handle_enter_rating_order, handle_enter_viewing_message,
    submit_add_invoice,
};
use crate::ui::key_handler::settings::{
    clear_currency_filters, clear_ln_address_from_settings, handle_mode_switch,
    load_blossom_servers_for_ui, plan_relay_reconcile, remove_blossom_server_from_settings,
    remove_relay_from_settings, restore_default_blossom_servers_in_settings,
    restore_default_relays_in_settings, save_blossom_server_to_settings, save_currency_to_settings,
    save_mostro_pubkey_to_settings, save_relay_to_settings, test_notification, toggle_alert_switch,
    toggle_notifications, validate_ln_address_format, AlertSwitch,
};
use crate::ui::key_handler::validation::{
    normalize_blossom_server_url, normalize_mostro_pubkey, normalize_relay_url,
    validate_blossom_server, validate_currency, validate_relay,
};
use crate::ui::tabs::settings_tab::{settings_action_for_index, SettingsMenuAction};
use crate::util::chat_utils::{
    derive_shared_keys, fetch_observer_chat, keys_from_shared_hex, observer_known_signer_roles,
    send_user_order_chat_message_via_shared_key,
};
use crate::util::dm_utils::{apply_saved_ln_address_invoice_choice, present_add_invoice_popup};
use crate::util::order_utils::{
    execute_restore_session, restore_completion_result, BondSlashChoice,
};

fn invoice_popup_action_for_message_action(action: &Action) -> Option<Action> {
    match action {
        Action::AddInvoice | Action::WaitingBuyerInvoice => Some(Action::AddInvoice),
        Action::AddBondInvoice => Some(Action::AddBondInvoice),
        Action::PayInvoice | Action::WaitingSellerToPay => Some(Action::PayInvoice),
        Action::PayBondInvoice => Some(Action::PayBondInvoice),
        _ => None,
    }
}

/// Whether Messages-tab Enter should reopen the post-retry AddInvoice popup.
///
/// Mostro accepts a replacement buyer invoice while the order is
/// `settled-hold-invoice`, and will not resend `add-invoice` after Esc.
///
/// Reopen only when the order is in [`AppState::orders_needing_replacement_invoice`]
/// (set when the post-retry AddInvoice arrives or on Esc). Rows whose action is
/// already [`Action::AddInvoice`] use the normal invoice Enter path instead.
#[must_use]
pub(crate) fn should_reopen_replacement_invoice(app: &AppState, msg: &OrderMessage) -> bool {
    if !local_user_must_act_on_invoice_popup(msg, &Action::AddInvoice) {
        return false;
    }
    msg.order_id
        .is_some_and(|id| app.orders_needing_replacement_invoice.contains(&id))
}

fn generate_mnemonic_12_words() -> std::result::Result<String, String> {
    Mnemonic::generate(bip39::WordCount::Words12)
        .map(|m| m.to_string())
        .map_err(|e| e.to_string())
}

/// Normalize whitespace and validate a BIP-39 mnemonic for seed import.
pub(crate) fn normalize_and_parse_mnemonic(raw: &str) -> std::result::Result<String, String> {
    let normalized = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if normalized.is_empty() {
        return Err("Seed words cannot be empty.".to_string());
    }
    let mnemonic = Mnemonic::parse(&normalized).map_err(|e| format!("Invalid seed words: {e}"))?;
    Ok(mnemonic.to_string())
}

fn derive_identity_nsec_from_mnemonic(mnemonic: &str) -> std::result::Result<String, String> {
    let account: u32 = mostro_core::prelude::NOSTR_ORDER_EVENT_KIND as u32;
    let identity_keys =
        Keys::from_mnemonic_advanced(mnemonic, None, Some(account), Some(0), Some(0))
            .map_err(|e| e.to_string())?;

    identity_keys
        .secret_key()
        .to_bech32()
        .map_err(|e| e.to_string())
}

#[derive(Clone)]
struct DisputeChatTarget {
    dispute_id_key: String,
    shared_key_hex: Option<String>,
    recipient_pubkey: Option<String>,
}

/// Trade pubkey the push server should wake for a dispute chat message to `party`.
fn dispute_wake_recipient(dispute: &AdminDispute, party: ChatParty) -> Option<String> {
    match party {
        ChatParty::Buyer => dispute.buyer_pubkey.clone(),
        ChatParty::Seller => dispute.seller_pubkey.clone(),
    }
}

#[derive(Clone)]
struct OrderChatTarget {
    order_id: String,
    channel: UserChatChannel,
}

struct EnterChatSendConfig {
    mode_after_send: UiMode,
    input_enabled: bool,
    content: String,
}

/// Generic Enter-to-send pipeline used by dispute and user order chat.
fn run_enter_chat_send_flow<T, ResolveTarget, ApplyLocal, SpawnRemote, ResetInput>(
    app: &mut AppState,
    config: EnterChatSendConfig,
    resolve_target: ResolveTarget,
    apply_local: ApplyLocal,
    spawn_remote: SpawnRemote,
    reset_input: ResetInput,
) where
    ResolveTarget: FnOnce(&mut AppState) -> Option<T>,
    ApplyLocal: FnOnce(&mut AppState, &T, &str) -> bool,
    SpawnRemote: FnOnce(T, String),
    ResetInput: FnOnce(&mut AppState),
{
    let EnterChatSendConfig {
        mode_after_send,
        input_enabled,
        content,
    } = config;

    app.mode = mode_after_send.clone();
    if content.is_empty() || !input_enabled {
        return;
    }

    let Some(target) = resolve_target(app) else {
        return;
    };

    if !apply_local(app, &target, &content) {
        return;
    }
    reset_input(app);
    app.mode = mode_after_send;
    spawn_remote(target, content);
}

fn persist_local_user_chat_message(
    app: &mut AppState,
    target: &OrderChatTarget,
    local_msg: UserOrderChatMessage,
) -> bool {
    let persisted = match target.channel {
        UserChatChannel::Peer => save_order_chat_message(&target.order_id, &local_msg),
        UserChatChannel::Solver => save_user_dispute_chat_message(&target.order_id, &local_msg),
    };
    if !persisted {
        app.mode = UiMode::operation_result(OperationResult::Error(format!(
            "Failed to save {channel} chat message locally. The message was not sent.",
            channel = target.channel
        )));
        return false;
    }

    match target.channel {
        UserChatChannel::Peer => {
            app.order_chats
                .entry(target.order_id.clone())
                .or_default()
                .push(local_msg);
        }
        UserChatChannel::Solver => {
            app.user_dispute_chats
                .entry(target.order_id.clone())
                .or_default()
                .push(local_msg);
        }
    }
    scroll_order_chat_after_send(app, &target.order_id, target.channel);
    true
}

fn spawn_user_order_chat_send_task(
    ctx: &super::EnterKeyContext<'_>,
    order_id: String,
    channel: UserChatChannel,
    content: String,
) {
    let client = ctx.client.clone();
    let pool = ctx.pool.clone();
    let mostro_info = ctx.mostro_info.clone();
    tokio::spawn(async move {
        let order = match Order::get_by_id(&pool, &order_id).await {
            Ok(o) => o,
            Err(e) => {
                log::warn!("order chat send skipped (order not found): {}", e);
                return;
            }
        };
        let trade_sk = match order
            .trade_keys
            .as_deref()
            .and_then(|h| SecretKey::from_str(h).ok())
        {
            Some(sk) => sk,
            None => return,
        };
        let trade_keys = Keys::new(trade_sk);
        let shared_keys = match channel {
            UserChatChannel::Peer => order
                .order_chat_shared_key_hex
                .as_deref()
                .and_then(keys_from_shared_hex)
                .or_else(|| {
                    let cp = order.counterparty_pubkey.as_deref()?;
                    let pk = PublicKey::parse(cp).ok()?;
                    derive_shared_keys(Some(&trade_keys), Some(&pk))
                }),
            UserChatChannel::Solver => order
                .dispute_chat_shared_key_hex
                .as_deref()
                .and_then(keys_from_shared_hex)
                .or_else(|| {
                    let solver = order.solver_pubkey.as_deref()?;
                    let pk = PublicKey::parse(solver).ok()?;
                    derive_shared_keys(Some(&trade_keys), Some(&pk))
                }),
        };
        let Some(shared_keys) = shared_keys else {
            return;
        };
        match send_user_order_chat_message_via_shared_key(
            &client,
            &trade_keys,
            &shared_keys,
            &content,
            mostro_info.as_ref(),
        )
        .await
        {
            // Wake the counterparty only on the peer channel and only once a relay
            // accepted; the solver is not a push client, so the Solver channel is skipped.
            Ok(accepted) => {
                let recipient = matches!(channel, UserChatChannel::Peer)
                    .then(|| order.counterparty_pubkey.as_deref())
                    .flatten();
                if let Some(pubkey) = crate::util::wake_target(accepted, recipient) {
                    crate::util::wake_recipient_via_settings(pubkey);
                }
            }
            Err(e) => log::warn!("Failed to send user {channel} chat: {e}"),
        }
    });
}

fn spawn_delete_single_terminal_order_task(
    pool: sqlx::SqlitePool,
    order_id: uuid::Uuid,
    order_result_tx: tokio::sync::mpsc::UnboundedSender<OperationResult>,
) {
    tokio::spawn(async move {
        match Order::delete_terminal_order_by_id(&pool, &order_id.to_string()).await {
            Ok(affected) if affected > 0 => {
                let _ = order_result_tx.send(OperationResult::OrderHistoryDeleted {
                    deleted_order_ids: vec![order_id],
                    message: format!("Deleted order {} from local history.", order_id),
                });
            }
            Ok(_) => {
                let _ = order_result_tx.send(OperationResult::Error(
                    "Selected order is not terminal or no longer exists in local database."
                        .to_string(),
                ));
            }
            Err(e) => {
                let _ = order_result_tx.send(OperationResult::Error(format!(
                    "Failed to delete selected order from local history: {}",
                    e
                )));
            }
        }
    });
}

fn spawn_bulk_history_cleanup_task(
    pool: sqlx::SqlitePool,
    order_result_tx: tokio::sync::mpsc::UnboundedSender<OperationResult>,
) {
    tokio::spawn(async move {
        let mut ids_to_remove = Vec::new();
        let allowed: HashSet<&str> = ORDER_HISTORY_BULK_DELETE_STATUSES.iter().copied().collect();
        if let Ok(rows) = Order::get_user_history_orders(&pool).await {
            ids_to_remove = rows
                .iter()
                .filter(|row| {
                    row.status
                        .as_deref()
                        .map(|status| allowed.contains(&status.to_lowercase().as_str()))
                        .unwrap_or(false)
                })
                .filter_map(|row| {
                    row.id
                        .as_deref()
                        .and_then(|id| uuid::Uuid::parse_str(id).ok())
                })
                .collect();
        }

        match Order::delete_bulk_history_cleanup_orders(&pool).await {
            Ok(affected) => {
                let message = format!(
                    "Removed {} success/canceled orders from local history.",
                    affected
                );
                let _ = order_result_tx.send(OperationResult::OrderHistoryDeleted {
                    deleted_order_ids: ids_to_remove,
                    message,
                });
            }
            Err(e) => {
                let _ = order_result_tx.send(OperationResult::Error(format!(
                    "Failed to clean up order history: {}",
                    e
                )));
            }
        }
    });
}

fn handle_enter_admin_managing_dispute_chat(app: &mut AppState, ctx: &super::EnterKeyContext<'_>) {
    let mode_after_send = UiMode::AdminMode(AdminMode::ManagingDispute);
    // `handle_enter_key` replaces mode with Normal before matching ManagingDispute.
    // Restore Managing before ownership resolve, or live_admin_chat_draft_target
    // returns None and clears the draft (no send).
    app.mode = mode_after_send.clone();
    // Serbero's pane is read-only: nothing to send.
    if !matches!(app.active_tab, Tab::Admin(AdminTab::DisputesInProgress))
        || app.admin_show_solver_dms
    {
        return;
    }

    // Resolve + validate draft ownership against the displayed dispute/party.
    let owned = crate::ui::key_handler::chat_helpers::resolve_admin_chat_send_target(app);
    let content = app.admin_chat_input.trim().to_string();
    let input_enabled = app.admin_chat_input_enabled;
    run_enter_chat_send_flow(
        app,
        EnterChatSendConfig {
            mode_after_send,
            input_enabled,
            content,
        },
        move |app| {
            let (owned_id, owned_party) = owned?;
            let selected_dispute = selected_filtered_dispute(app)?;
            if selected_dispute.dispute_id != owned_id || app.active_chat_party != owned_party {
                return None;
            }
            let shared_key_hex = match owned_party {
                ChatParty::Buyer => selected_dispute.buyer_shared_key_hex.clone(),
                ChatParty::Seller => selected_dispute.seller_shared_key_hex.clone(),
            };
            let recipient_pubkey = dispute_wake_recipient(&selected_dispute, owned_party);
            Some(DisputeChatTarget {
                dispute_id_key: owned_id,
                shared_key_hex,
                recipient_pubkey,
            })
        },
        |app, target, content| {
            prepare_admin_chat_message(&target.dispute_id_key, content, app);
            message_counter(app, &target.dispute_id_key);
            true
        },
        |target, content| {
            send_admin_chat_message_via_shared_key(
                &target.dispute_id_key,
                target.shared_key_hex.as_deref(),
                target.recipient_pubkey.clone(),
                &content,
                ctx.client,
                ctx.admin_chat_keys,
            );
        },
        |app| {
            crate::ui::key_handler::chat_helpers::clear_admin_chat_draft(app);
            app.admin_chat_input_enabled = true;
        },
    );
}

fn handle_enter_user_order_chat(app: &mut AppState, ctx: &super::EnterKeyContext<'_>) {
    let mode_after_send = app.mode.clone();
    // Resolve + validate the draft owner from one snapshot: two separate
    // snapshots let the background DM listener reorder rows in between and
    // send order A's draft to order B.
    let target = crate::ui::key_handler::chat_helpers::resolve_order_chat_send_target(app).map(
        |(order_id, channel)| OrderChatTarget {
            order_id: order_id.to_string(),
            channel,
        },
    );
    let content = app.order_chat_input.trim().to_string();
    let input_enabled = app.order_chat_input_enabled;
    run_enter_chat_send_flow(
        app,
        EnterChatSendConfig {
            mode_after_send,
            input_enabled,
            content,
        },
        move |_app| target,
        |app, target, content| {
            let local_msg = UserOrderChatMessage {
                sender: UserChatSender::You,
                content: content.to_string(),
                timestamp: chrono::Utc::now().timestamp(),
                attachment: None,
            };
            persist_local_user_chat_message(app, target, local_msg)
        },
        |target, content| {
            spawn_user_order_chat_send_task(ctx, target.order_id, target.channel, content);
        },
        |app| {
            crate::ui::key_handler::chat_helpers::clear_order_chat_draft(app);
            app.order_chat_input_enabled = true;
        },
    );
}

/// Handle Enter key - dispatches to mode-specific handlers
pub fn handle_enter_key(app: &mut AppState, ctx: &super::EnterKeyContext<'_>) -> bool {
    let default_mode = match app.user_role {
        UserRole::User => UiMode::UserMode(UserMode::Normal),
        UserRole::Admin => UiMode::AdminMode(AdminMode::Normal),
    };
    let current_mode = std::mem::replace(&mut app.mode, default_mode.clone());
    match current_mode {
        UiMode::Normal
        | UiMode::UserMode(UserMode::Normal)
        | UiMode::AdminMode(AdminMode::Normal) => {
            handle_enter_normal_mode(app, ctx);
            true
        }
        UiMode::UserMode(UserMode::CreatingOrder(ref form)) => {
            handle_enter_creating_order(app, form);
            true
        }
        UiMode::UserMode(UserMode::ConfirmingOrder {
            form,
            selected_button,
        }) => {
            if selected_button {
                // YES selected - send the order
                let form_clone = form.clone();
                // Keep the draft until the async submit succeeds; on failure the
                // user can return to Create New Order and resume editing.
                app.order_form_draft = Some(form_clone.clone());
                app.mode = UiMode::UserMode(UserMode::WaitingForMostro(form_clone.clone()));
                spawn_send_new_order_task(ctx, form_clone);
            } else {
                // NO selected - go back to form
                app.mode = UiMode::UserMode(UserMode::CreatingOrder(form.clone()));
            }
            true
        }
        UiMode::UserMode(UserMode::TakingOrder(take_state)) => {
            handle_enter_taking_order(app, take_state, ctx);
            true
        }
        mode @ (UiMode::UserMode(UserMode::WaitingForMostro(_))
        | UiMode::UserMode(UserMode::WaitingTakeOrder(_))
        | UiMode::UserMode(UserMode::WaitingAddInvoice)) => {
            // No action while waiting — restore the waiting mode that
            // `mem::replace` swapped out at the start of this handler.
            app.mode = mode;
            true
        }
        UiMode::ConfirmSavedLnAddressForInvoice(notification, selected_button) => {
            if selected_button {
                let Some(order_id) = notification.order_id else {
                    app.mode = UiMode::operation_result(OperationResult::Error(
                        "No order ID for AddInvoice".to_string(),
                    ));
                    return true;
                };

                let trimmed = match load_settings_from_disk() {
                    Ok(s) => s.ln_address.trim().to_string(),
                    Err(e) => {
                        log::error!("Failed to load settings from disk: {}", e);
                        app.mode = UiMode::operation_result(OperationResult::Error(format!(
                            "Failed to load settings from disk: {}",
                            e
                        )));
                        return true;
                    }
                };
                if trimmed.is_empty() {
                    app.mode = UiMode::operation_result(OperationResult::Error(
                        "No saved Lightning address in settings".to_string(),
                    ));
                    return true;
                }

                // Auto-submit: send to Mostro immediately (one-Enter flow).
                // `UseSavedLnAddress` is recorded only after successful send (`InvoiceSubmitted` → main loop).
                submit_add_invoice(app, ctx, order_id, trimmed, Some(order_id));
            } else {
                apply_saved_ln_address_invoice_choice(app, notification, false);
            }
            true
        }
        UiMode::HelpPopup(..) | UiMode::SettingsInstructionsPopup(..) => {
            // Close help / settings reference (mode restored in key_handler/mod.rs)
            true
        }
        UiMode::TradeActionsPopup { previous_mode, .. }
        | UiMode::DisputeActionsPopup { previous_mode, .. }
        | UiMode::ObserverActionsPopup { previous_mode, .. } => {
            // Enter is handled in key_handler/mod.rs; restore if we somehow land here.
            app.mode = *previous_mode;
            true
        }
        UiMode::OrderFilters(state) => {
            app.mode = UiMode::OrderFilters(state);
            true
        }
        UiMode::SaveAttachmentPopup(_) => {
            // Up/Down/Enter/Esc handled in key_handler/mod.rs
            app.mode = UiMode::AdminMode(AdminMode::ManagingDispute);
            true
        }
        UiMode::ObserverSaveAttachmentPopup(_) => {
            // Handled in key_handler/mod.rs
            app.mode = default_mode;
            true
        }
        UiMode::UserSaveAttachmentPopup(_, _) => {
            app.mode = UiMode::UserMode(UserMode::Normal);
            true
        }
        UiMode::UserSendAttachmentPicker(_) => {
            // Enter handled in key_handler/mod.rs while picker is open
            true
        }
        UiMode::OperationResult(_) => {
            if app.fatal_exit_on_close {
                return false;
            }
            // Close result popup. If on Disputes in Progress, stay there and return to ManagingDispute.
            if matches!(app.active_tab, Tab::Admin(AdminTab::DisputesInProgress)) {
                app.mode = UiMode::AdminMode(AdminMode::ManagingDispute);
            } else if !matches!(
                app.active_tab,
                Tab::Admin(AdminTab::Settings)
                    | Tab::User(UserTab::Settings)
                    | Tab::Admin(AdminTab::Observer)
                    | Tab::User(UserTab::MyTrades)
                    | Tab::User(UserTab::MostroInfo)
                    | Tab::Admin(AdminTab::MostroInfo)
                    | Tab::User(UserTab::Messages)
            ) {
                app.active_tab = Tab::first(app.user_role);
            }
            true
        }
        UiMode::NewMessageNotification(notification, action, mut invoice_state) => {
            handle_enter_message_notification(
                app,
                ctx,
                &action,
                &mut invoice_state,
                notification.order_id,
            );
            // Mode is updated inside handle_enter_message_notification
            true
        }
        UiMode::ViewingMessage(view_state) => {
            // Enter confirms the selected button (YES or NO)
            handle_enter_viewing_message(app, &view_state, ctx);
            // Mode is updated inside handle_enter_viewing_message
            true
        }
        UiMode::RatingOrder(state) => {
            handle_enter_rating_order(app, &state, ctx);
            true
        }
        UiMode::AdminMode(AdminMode::AddSolver(_))
        | UiMode::AdminMode(AdminMode::ConfirmAddSolver { .. })
        | UiMode::AdminMode(AdminMode::SetupAdminKey(_))
        | UiMode::AdminMode(AdminMode::ConfirmAdminKey(_, _)) => {
            handle_enter_admin_mode(app, current_mode, default_mode, ctx);
            true
        }
        UiMode::AddMostroPubkey(_)
        | UiMode::SelectMostroInstance(_)
        | UiMode::ConfirmMostroPubkey(_, _)
        | UiMode::AddRelay(_)
        | UiMode::ConfirmRelay(_, _)
        | UiMode::RemoveRelay(..)
        | UiMode::AlertSettings(_)
        | UiMode::ConfirmRemoveRelay(..)
        | UiMode::ConfirmRestoreDefaultRelays(_)
        | UiMode::AddBlossomServer(_)
        | UiMode::LinkWatchdogKey(_)
        | UiMode::LinkWatchdogCode(..)
        | UiMode::ConfirmBlossomServer(_, _)
        | UiMode::RemoveBlossomServer(..)
        | UiMode::ConfirmRemoveBlossomServer(..)
        | UiMode::ConfirmRestoreDefaultBlossomServers(_)
        | UiMode::AddLnAddress(_)
        | UiMode::ConfirmLnAddress(_, _)
        | UiMode::ConfirmClearLnAddress(_)
        | UiMode::AddCurrency(_)
        | UiMode::ConfirmCurrency(_, _)
        | UiMode::ConfirmClearCurrencies(_)
        | UiMode::ConfirmExit(_) => {
            let should_continue = handle_enter_settings_mode(app, current_mode, default_mode, ctx);
            if !should_continue {
                return false; // Exit application
            }
            true
        }
        UiMode::ConfirmDeleteHistoryOrder(order_id, selected_button) => {
            if selected_button {
                app.mode = UiMode::operation_result(OperationResult::Info(
                    "Deleting selected terminal order from local history...".to_string(),
                ));
                spawn_delete_single_terminal_order_task(
                    ctx.pool.clone(),
                    order_id,
                    ctx.order_result_tx.clone(),
                );
            } else {
                app.mode = default_mode;
            }
            true
        }
        UiMode::ConfirmBulkDeleteHistory(selected_button) => {
            if selected_button {
                app.mode = UiMode::operation_result(OperationResult::Info(
                    "Cleaning up success/canceled orders from local history...".to_string(),
                ));
                spawn_bulk_history_cleanup_task(ctx.pool.clone(), ctx.order_result_tx.clone());
            } else {
                app.mode = default_mode;
            }
            true
        }
        UiMode::ConfirmRestoreSession(selected_button) => {
            if selected_button {
                app.mode = UiMode::operation_result(OperationResult::Info(
                    "Restoring session from Mostro...".to_string(),
                ));
                let pool = ctx.pool.clone();
                let client = ctx.client.clone();
                // Live key, not the settings snapshot: the request and the
                // sender validation must both target the instance that is
                // configured right now, not the one from app start.
                let mostro_pubkey = match ctx.current_mostro_pubkey.lock() {
                    Ok(pubkey) => *pubkey,
                    Err(_) => {
                        crate::util::request_fatal_restart(
                            "Mostrix encountered an internal error (poisoned Mostro pubkey lock). Please restart the app."
                                .to_string(),
                        );
                        return true;
                    }
                };
                let mostro_info = ctx.mostro_info.clone();
                let result_tx = ctx.order_result_tx.clone();
                let dm_subscription_tx = ctx.dm_subscription_tx.clone();
                tokio::spawn(async move {
                    let outcome = execute_restore_session(
                        &pool,
                        &client,
                        mostro_pubkey,
                        mostro_info.as_ref(),
                        dm_subscription_tx,
                    )
                    .await;
                    if let Err(e) = &outcome {
                        log::error!("Session restore failed: {e}");
                    }
                    let _ = result_tx.send(restore_completion_result(&outcome));
                });
            } else {
                app.mode = default_mode;
            }
            true
        }
        UiMode::ConfirmGenerateNewKeys(selected_button) => {
            if !selected_button {
                // NO: just close warning popup.
                app.mode = default_mode;
                return true;
            }

            // Admin Settings no longer offers Generate New Keys; refuse if reached somehow.
            if matches!(app.user_role, UserRole::Admin) {
                app.mode = UiMode::operation_result(OperationResult::Error(
                    "Generate New Keys is User-mode only. Use Change Admin Key to set the Mostro daemon nsec.".to_string(),
                ));
                return true;
            }

            // YES: generate mnemonic + derived key, persist in background, then show backup popup.
            let mnemonic = match generate_mnemonic_12_words() {
                Ok(m) => m,
                Err(e) => {
                    app.mode = UiMode::operation_result(OperationResult::Error(format!(
                        "Failed to generate mnemonic: {}",
                        e
                    )));
                    return true;
                }
            };

            let derived_nsec = match derive_identity_nsec_from_mnemonic(&mnemonic) {
                Ok(nsec) => nsec,
                Err(e) => {
                    app.mode = UiMode::operation_result(OperationResult::Error(format!(
                        "Failed to derive nsec from mnemonic: {}",
                        e
                    )));
                    return true;
                }
            };

            // Persist rotation asynchronously to avoid UI blocking; backup popup
            // will be shown only after successful commit via key_rotation_rx in main.
            spawn_key_rotation_task(
                ctx.pool.clone(),
                true, // user mode only
                mnemonic.clone(),
                derived_nsec,
                ctx.key_rotation_tx.clone(),
            );

            app.mode =
                UiMode::operation_result(OperationResult::Info("Saving new keys...".to_string()));
            true
        }
        UiMode::ImportSeedWords(key_state) => {
            match normalize_and_parse_mnemonic(&key_state.key_input) {
                Ok(mnemonic) => {
                    app.mode = UiMode::ConfirmImportSeed(Zeroizing::new(mnemonic), true);
                }
                Err(e) => {
                    app.mode = UiMode::operation_result(OperationResult::Error(e));
                }
            }
            true
        }
        UiMode::ConfirmImportSeed(mnemonic, selected_button) => {
            if !selected_button {
                app.mode = UiMode::ImportSeedWords(create_key_input_state(mnemonic.as_str()));
                return true;
            }
            if matches!(app.user_role, UserRole::Admin) {
                app.mode = UiMode::operation_result(OperationResult::Error(
                    "Import Seed Words is User-mode only.".to_string(),
                ));
                return true;
            }

            let mnemonic_str = mnemonic.as_str().to_string();
            let derived_nsec = match derive_identity_nsec_from_mnemonic(&mnemonic_str) {
                Ok(nsec) => nsec,
                Err(e) => {
                    app.mode = UiMode::operation_result(OperationResult::Error(format!(
                        "Failed to derive nsec from mnemonic: {}",
                        e
                    )));
                    return true;
                }
            };

            app.awaiting_seed_import = true;
            spawn_import_seed_task(
                ctx.pool.clone(),
                mnemonic_str,
                derived_nsec,
                ctx.key_rotation_tx.clone(),
            );
            app.mode = UiMode::operation_result(OperationResult::Info(
                "Importing seed and wiping local session...".to_string(),
            ));
            true
        }
        UiMode::ConfirmTradeIndexSync(retry, selected_button) => {
            if !selected_button {
                app.mode = UiMode::UserMode(UserMode::Normal);
                return true;
            }
            match &retry {
                PendingTradeIndexRetry::NewOrder { form } => {
                    app.mode = UiMode::UserMode(UserMode::WaitingForMostro(form.clone()));
                }
                PendingTradeIndexRetry::TakeOrder { take_state, .. } => {
                    app.mode = UiMode::UserMode(UserMode::WaitingTakeOrder(take_state.clone()));
                }
            }
            spawn_trade_index_sync_and_retry(ctx, retry);
            true
        }
        UiMode::BackupNewKeys { .. } => {
            if app.backup_requires_restart {
                // Trigger in-process runtime reload handled by main loop.
                app.pending_key_reload = true;
                app.mode = UiMode::operation_result(OperationResult::Info(
                    "Reloading keys and resetting active session...".to_string(),
                ));
                true
            } else {
                // First-launch backup flow / View Seed Words: no runtime key swap.
                app.mode = default_mode;
                true
            }
        }
        UiMode::AdminMode(AdminMode::ConfirmTakeDispute {
            dispute_id,
            takeover,
            selected_button,
        }) => {
            if selected_button {
                // YES selected - take the dispute
                execute_take_dispute_action(app, dispute_id, takeover, ctx);
            } else {
                // NO selected - back to the dispute tab's resting mode
                app.mode = admin_dispute_home_mode(app);
            }
            true
        }
        UiMode::AdminMode(AdminMode::SelectRecoverTakenDisputes {
            candidates,
            cursor,
            checked,
        }) => {
            begin_confirm_recover_selection(app, candidates, cursor, checked);
            true
        }
        UiMode::AdminMode(AdminMode::SelectTakeoverDispute { candidates, cursor }) => {
            choose_takeover_candidate(app, &candidates, cursor);
            true
        }
        UiMode::AdminMode(AdminMode::ConfirmRecoverTakenDisputes {
            candidates,
            cursor,
            checked,
            recover_ids,
            selected_button,
        }) => {
            if selected_button {
                execute_recover_taken_disputes_action(app, recover_ids, ctx);
            } else {
                app.mode = UiMode::AdminMode(AdminMode::SelectRecoverTakenDisputes {
                    candidates,
                    cursor,
                    checked,
                });
            }
            true
        }
        UiMode::AdminMode(AdminMode::ConfirmDeleteAdminDispute {
            dispute_id,
            selected_button,
        }) => {
            if selected_button {
                execute_delete_admin_dispute_action(app, dispute_id, ctx);
            } else {
                app.mode = UiMode::AdminMode(AdminMode::ManagingDispute);
            }
            true
        }
        UiMode::AdminMode(AdminMode::WaitingTakeDispute(_)) => {
            // No action while waiting
            app.mode = default_mode;
            true
        }
        UiMode::AdminMode(AdminMode::WaitingRecoverTakenDisputes) => {
            // Stay on waiting overlay until the async task reports a result.
            app.mode = UiMode::AdminMode(AdminMode::WaitingRecoverTakenDisputes);
            true
        }
        UiMode::AdminMode(AdminMode::WaitingDeleteAdminDispute) => {
            app.mode = UiMode::AdminMode(AdminMode::WaitingDeleteAdminDispute);
            true
        }
        UiMode::AdminMode(mode @ AdminMode::WaitingOrderInfo { .. }) => {
            // Stay on the waiting overlay until the reply (or Esc).
            app.mode = UiMode::AdminMode(mode);
            true
        }
        UiMode::AdminMode(AdminMode::OrderInfoView { return_to, .. }) => {
            app.mode = *return_to;
            true
        }
        UiMode::AdminMode(AdminMode::WaitingAddSolver) => {
            // No action while waiting
            true
        }
        UiMode::AdminMode(AdminMode::ManagingDispute) => {
            handle_enter_admin_managing_dispute_chat(app, ctx);
            true
        }
        UiMode::AdminMode(AdminMode::ReviewingDisputeForFinalization {
            dispute_id,
            selected_button_index,
            bond,
            slash_submenu_open,
            slash_submenu_index,
        }) => {
            if slash_submenu_open {
                let chosen = BondSlashChoice::from_choice_index(slash_submenu_index);
                app.mode = UiMode::AdminMode(AdminMode::ReviewingDisputeForFinalization {
                    dispute_id,
                    selected_button_index,
                    bond: chosen,
                    slash_submenu_open: false,
                    slash_submenu_index,
                });
                return true;
            }

            let dispute_is_finalized = app
                .admin_disputes_in_progress
                .iter()
                .find(|d| d.dispute_id == dispute_id.to_string() || d.id == dispute_id.to_string())
                .is_some_and(|d| d.is_finalized());

            let bond_ui_enabled =
                crate::util::mostro_info::instance_bonds_enabled(ctx.mostro_info.as_ref());
            let mut button_index = selected_button_index;
            if !bond_ui_enabled && button_index > 1 {
                button_index = 0;
            }

            match FinalizeDisputePopupButton::from_index(button_index, bond_ui_enabled) {
                Some(FinalizeDisputePopupButton::BondSlash) => {
                    if dispute_is_finalized {
                        let _ = ctx.order_result_tx.send(OperationResult::Error(
                            "Cannot finalize: dispute is already finalized".to_string(),
                        ));
                        app.mode = UiMode::AdminMode(AdminMode::ManagingDispute);
                    } else {
                        app.mode = UiMode::AdminMode(AdminMode::ReviewingDisputeForFinalization {
                            dispute_id,
                            selected_button_index,
                            bond,
                            slash_submenu_open: true,
                            slash_submenu_index: bond.choice_index(),
                        });
                    }
                    true
                }
                Some(button) => handle_enter_finalize_popup(
                    app,
                    button,
                    dispute_id,
                    bond,
                    dispute_is_finalized,
                    ctx.order_result_tx,
                ),
                None => {
                    app.mode = default_mode;
                    true
                }
            }
        }
        UiMode::AdminMode(AdminMode::ConfirmFinalizeDispute {
            dispute_id,
            is_settle,
            bond,
            selected_button,
        }) => {
            if selected_button {
                execute_finalize_dispute_action(app, dispute_id, ctx, is_settle, bond);
            } else {
                app.mode = UiMode::AdminMode(AdminMode::ReviewingDisputeForFinalization {
                    dispute_id,
                    selected_button_index: if is_settle { 0 } else { 1 },
                    bond,
                    slash_submenu_open: false,
                    slash_submenu_index: bond.choice_index(),
                });
            }
            true
        }
        UiMode::AdminMode(AdminMode::WaitingDisputeFinalization(_)) => {
            // No action while waiting
            app.mode = default_mode;
            true
        }
    }
}

/// Links the watchdog in the background with `code`, saving its key once the
/// link was sent. The returned mode is shown until the result arrives.
fn start_watchdog_link(watchdog_hex: &str, code: &str, ctx: &super::EnterKeyContext<'_>) -> UiMode {
    use crate::util::watchdog;
    let Some(code) = watchdog::normalize_code(code) else {
        return UiMode::operation_result(OperationResult::Error(
            "Invalid code: enter the 8 characters the bot sent on /link (e.g. K7QM-2XPA)"
                .to_string(),
        ));
    };
    let Some(admin_keys) = ctx.admin_chat_keys.cloned() else {
        return UiMode::operation_result(OperationResult::Error(
            "Admin private key not configured".to_string(),
        ));
    };
    let watchdog = match watchdog::parse_watchdog_pubkey(watchdog_hex) {
        Ok(key) => key,
        Err(e) => return UiMode::operation_result(OperationResult::Error(e)),
    };
    let client = ctx.client.clone();
    let pool = ctx.pool.clone();
    let result_tx = ctx.order_result_tx.clone();
    tokio::spawn(async move {
        let result = match watchdog::link(&client, &pool, &admin_keys, watchdog, &code).await {
            Ok(outcome) => {
                let npub = watchdog.to_bech32().unwrap_or_else(|_| watchdog.to_hex());
                match super::settings::save_watchdog_pubkey_to_settings(&npub) {
                    Ok(()) => OperationResult::Info(watchdog_linked_message(outcome)),
                    Err(e) => OperationResult::Error(format!(
                        "Link sent, but the watchdog key could not be saved; it is used \
                         until Mostrix restarts: {e}"
                    )),
                }
            }
            Err(e) => {
                log::error!("[watchdog] link failed: {e}");
                OperationResult::Error(format!("Could not link the watchdog: {e}"))
            }
        };
        let _ = result_tx.send(result);
    });
    UiMode::operation_result(OperationResult::Info("Linking the watchdog…".to_string()))
}

/// What to tell the solver once the link was sent.
fn watchdog_linked_message(outcome: crate::util::watchdog::LinkOutcome) -> String {
    let mut message = format!(
        "Link sent to the watchdog: check Telegram for its confirmation. \
         Watching {} held dispute chat(s).",
        outcome.watched
    );
    if outcome.failed > 0 {
        message.push_str(&format!(
            " {} could not be sent and will be watched when you take them again.",
            outcome.failed
        ));
    }
    message
}

/// Enter in the Background Alerts submenu: flip the selected switch (staying in
/// the submenu) or run the test.
fn handle_enter_alert_settings(app: &mut AppState, selected: usize) {
    use crate::ui::alert_settings_popup::{alert_settings_row, AlertSettingsRow};
    let result = match alert_settings_row(selected) {
        Some(AlertSettingsRow::Alerts) => toggle_notifications(app),
        Some(AlertSettingsRow::Sound) => toggle_alert_switch(app, AlertSwitch::Sound),
        Some(AlertSettingsRow::Desktop) => toggle_alert_switch(app, AlertSwitch::Desktop),
        Some(AlertSettingsRow::Preview) => toggle_alert_switch(app, AlertSwitch::Preview),
        Some(AlertSettingsRow::Test) => {
            test_notification(app);
            return;
        }
        None => Ok(()),
    };
    app.mode = match result {
        Ok(()) => UiMode::AlertSettings(selected),
        Err(e) => UiMode::operation_result(OperationResult::Error(e)),
    };
}

/// Handle Enter key for settings-related modes (Mostro pubkey, relay, currency, etc.).
///
/// Mostro pubkey input accepts npub or hex; [`normalize_mostro_pubkey`] converts to hex
/// before the confirmation dialog so settings persistence stays hex-encoded.
fn handle_enter_settings_mode(
    app: &mut AppState,
    mode: UiMode,
    default_mode: UiMode,
    ctx: &super::EnterKeyContext<'_>,
) -> bool {
    match mode {
        UiMode::SelectMostroInstance(picker) => {
            use crate::ui::mostro_instances::{picker_rows, MostroInstancePickerRow};
            let rows = picker_rows(&picker.filter);
            if rows.is_empty() {
                app.mode = UiMode::operation_result(OperationResult::Error(
                    "No match. Type a full npub or hex pubkey for a custom instance.".to_string(),
                ));
                return true;
            }
            let idx = picker.selected.min(rows.len() - 1);
            let raw = match &rows[idx] {
                MostroInstancePickerRow::Trusted(n) => n.pubkey.clone(),
                MostroInstancePickerRow::Custom(s) => s.clone(),
            };
            match normalize_mostro_pubkey(&raw) {
                Ok(normalized) => {
                    app.mode = UiMode::ConfirmMostroPubkey(normalized, true);
                }
                Err(e) => {
                    app.mode = UiMode::operation_result(OperationResult::Error(e));
                }
            }
        }
        UiMode::AddMostroPubkey(key_state) => {
            // Accept npub or hex; normalize to hex before confirmation (settings store hex).
            match normalize_mostro_pubkey(&key_state.key_input) {
                Ok(normalized) => {
                    app.mode = handle_input_to_confirmation(&normalized, default_mode, |input| {
                        UiMode::ConfirmMostroPubkey(input, true)
                    });
                }
                Err(e) => {
                    // Show error popup
                    app.mode = UiMode::operation_result(OperationResult::Error(e));
                }
            }
        }
        UiMode::ConfirmMostroPubkey(key_string, selected_button) => {
            match handle_confirmation_enter(
                selected_button,
                &key_string,
                default_mode,
                save_mostro_pubkey_to_settings,
                |_input| {
                    UiMode::SelectMostroInstance(
                        crate::ui::mostro_instances::MostroInstancePicker::default(),
                    )
                },
            ) {
                Ok(mode) => {
                    app.mode = mode;
                    // Persist succeeded (or YES was not selected). Only then switch
                    // the live pubkey / fetch — a failed save must not take effect.
                    if selected_button {
                        let new_pubkey = match PublicKey::from_str(&key_string) {
                            Ok(pk) => pk,
                            Err(e) => {
                                log::error!("Invalid pubkey after confirmation: {}", e);
                                return false;
                            }
                        };
                        match ctx.current_mostro_pubkey.lock() {
                            Ok(mut active_pubkey) => {
                                *active_pubkey = new_pubkey;
                            }
                            Err(e) => {
                                crate::util::request_fatal_restart(format!(
                                    "Mostrix encountered an internal error (poisoned Mostro pubkey lock: {e}). Please restart the app."
                                ));
                                return false;
                            }
                        }
                        // Drop the previous coordinator's kind-38385 cache immediately so the
                        // status bar / Mostro Info tab cannot keep showing the old name while
                        // the new fetch is in flight (and so stale created_at from A cannot
                        // block applying B — see AppState::set_mostro_info).
                        app.set_mostro_info(None);
                        app.own_reputation = None;
                        app.pending_fetch_scheduler_reload = true;
                        spawn_refresh_mostro_info_task(
                            ctx.client.clone(),
                            new_pubkey,
                            ctx.mostro_info_tx.clone(),
                        );
                        app.mode = UiMode::operation_result(OperationResult::Info(
                            "Fetching Mostro instance info...".to_string(),
                        ));
                    }
                }
                Err(e) => {
                    app.mode = UiMode::operation_result(OperationResult::Error(e));
                }
            }
        }
        UiMode::AddRelay(key_state) => {
            // Default to wss:// so the user can type a bare host, then validate.
            let normalized = normalize_relay_url(&key_state.key_input);
            match validate_relay(&normalized) {
                Ok(_) => {
                    app.mode = handle_input_to_confirmation(&normalized, default_mode, |input| {
                        UiMode::ConfirmRelay(input, true)
                    });
                }
                Err(e) => {
                    // Show error popup
                    app.mode = UiMode::operation_result(OperationResult::Error(e));
                }
            }
        }
        UiMode::ConfirmRelay(relay_string, selected_button) => {
            if selected_button {
                // Persist first; only touch the running client once the relay
                // is durably in settings.toml, otherwise the change would
                // silently revert on restart.
                match save_relay_to_settings(&relay_string) {
                    Ok(()) => {
                        let relay_to_add = relay_string.clone();
                        let client_clone = ctx.client.clone();
                        tokio::spawn(async move {
                            // `and_connect` dials the relay; a bare `add_relay` only pools it.
                            if let Err(e) = client_clone
                                .add_relay(relay_to_add.trim())
                                .and_connect()
                                .await
                            {
                                log::error!("Failed to add relay at runtime: {}", e);
                            }
                        });
                        app.mode = default_mode;
                    }
                    Err(e) => {
                        app.mode = UiMode::operation_result(OperationResult::Error(e));
                    }
                }
            } else {
                app.mode = UiMode::AddRelay(create_key_input_state(&relay_string));
            }
        }
        UiMode::AlertSettings(selected) => {
            handle_enter_alert_settings(app, selected);
        }
        UiMode::RemoveRelay(selected, relays) => {
            if relays.is_empty() {
                // Nothing to pick; close the picker.
                app.mode = default_mode;
            } else if relays.len() == 1 {
                app.mode = UiMode::operation_result(OperationResult::Error(
                    "At least one relay is required; cannot remove the last relay.".to_string(),
                ));
            } else if let Some(relay) = relays.get(selected) {
                app.mode = UiMode::ConfirmRemoveRelay(relay.clone(), selected, true);
            } else {
                app.mode = default_mode;
            }
        }
        UiMode::ConfirmRemoveRelay(relay_string, picker_index, selected_button) => {
            if selected_button {
                // Persist first; only update the running client after the
                // settings write succeeds.
                match remove_relay_from_settings(&relay_string) {
                    Ok(()) => {
                        let relay_to_remove = relay_string.clone();
                        let client_clone = ctx.client.clone();
                        tokio::spawn(async move {
                            if let Err(e) = client_clone.remove_relay(relay_to_remove.trim()).await
                            {
                                log::error!("Failed to remove relay at runtime: {}", e);
                            }
                        });
                        app.mode = default_mode;
                    }
                    Err(e) => {
                        app.mode = UiMode::operation_result(OperationResult::Error(e));
                    }
                }
            } else {
                // NO returns to the relay picker on the same row.
                let relays = crate::settings::load_settings_from_disk()
                    .map(|s| s.relays)
                    .unwrap_or_default();
                app.mode = UiMode::RemoveRelay(picker_index, relays);
            }
        }
        UiMode::ConfirmRestoreDefaultRelays(selected_button) => {
            if selected_button {
                // Load the current list first; if settings are unreadable we
                // must not touch the running client (extras would never be
                // removed and disk state would diverge from the session).
                let prior_relays = crate::settings::load_settings_from_disk()
                    .map(|s| s.relays)
                    .map_err(|e| format!("Failed to load settings: {e}"));
                let persisted =
                    prior_relays.and_then(|old| restore_default_relays_in_settings().map(|()| old));
                match persisted {
                    Ok(old_relays) => {
                        let defaults = crate::settings::default_relays();
                        // Compare by parsed RelayUrl: `wss://host/` and
                        // `wss://host` are the same pool entry, so a kept
                        // default must be neither re-added nor removed.
                        let (to_add, to_remove) = plan_relay_reconcile(&old_relays, &defaults);
                        let client_clone = ctx.client.clone();
                        tokio::spawn(async move {
                            for relay in to_add {
                                // `and_connect` dials the relay; a bare `add_relay` only pools it.
                                if let Err(e) =
                                    client_clone.add_relay(relay.trim()).and_connect().await
                                {
                                    log::error!("Failed to add default relay at runtime: {}", e);
                                }
                            }
                            for relay in to_remove {
                                if let Err(e) = client_clone.remove_relay(relay.trim()).await {
                                    log::error!("Failed to remove relay at runtime: {}", e);
                                }
                            }
                        });
                        app.mode = default_mode;
                    }
                    Err(e) => {
                        app.mode = UiMode::operation_result(OperationResult::Error(e));
                    }
                }
            } else {
                app.mode = default_mode;
            }
        }
        UiMode::LinkWatchdogKey(key_state) => {
            app.mode = match crate::util::watchdog::parse_watchdog_pubkey(&key_state.key_input) {
                Ok(watchdog) => {
                    UiMode::LinkWatchdogCode(watchdog.to_hex(), create_key_input_state(""))
                }
                Err(e) => UiMode::operation_result(OperationResult::Error(e)),
            };
        }
        UiMode::LinkWatchdogCode(watchdog, key_state) => {
            app.mode = start_watchdog_link(&watchdog, &key_state.key_input, ctx);
        }
        UiMode::AddBlossomServer(key_state) => {
            let normalized = normalize_blossom_server_url(&key_state.key_input);
            match validate_blossom_server(&normalized) {
                Ok(_) => {
                    app.mode = handle_input_to_confirmation(&normalized, default_mode, |input| {
                        UiMode::ConfirmBlossomServer(input, true)
                    });
                }
                Err(e) => {
                    app.mode = UiMode::operation_result(OperationResult::Error(e));
                }
            }
        }
        UiMode::ConfirmBlossomServer(server, selected_button) => {
            if selected_button {
                match save_blossom_server_to_settings(&server) {
                    Ok(()) => {
                        app.mode = default_mode;
                    }
                    Err(e) => {
                        app.mode = UiMode::operation_result(OperationResult::Error(e));
                    }
                }
            } else {
                app.mode = UiMode::AddBlossomServer(create_key_input_state(&server));
            }
        }
        UiMode::RemoveBlossomServer(selected, servers) => {
            if servers.is_empty() {
                app.mode = default_mode;
            } else if servers.len() == 1 {
                app.mode = UiMode::operation_result(OperationResult::Error(
                    "At least one Blossom server is required; cannot remove the last server."
                        .to_string(),
                ));
            } else if let Some(server) = servers.get(selected) {
                app.mode = UiMode::ConfirmRemoveBlossomServer(server.clone(), selected, true);
            } else {
                app.mode = default_mode;
            }
        }
        UiMode::ConfirmRemoveBlossomServer(server, picker_index, selected_button) => {
            if selected_button {
                match remove_blossom_server_from_settings(&server) {
                    Ok(()) => {
                        app.mode = default_mode;
                    }
                    Err(e) => {
                        app.mode = UiMode::operation_result(OperationResult::Error(e));
                    }
                }
            } else {
                let servers = load_blossom_servers_for_ui();
                app.mode = UiMode::RemoveBlossomServer(picker_index, servers);
            }
        }
        UiMode::ConfirmRestoreDefaultBlossomServers(selected_button) => {
            if selected_button {
                match restore_default_blossom_servers_in_settings() {
                    Ok(()) => {
                        app.mode = default_mode;
                    }
                    Err(e) => {
                        app.mode = UiMode::operation_result(OperationResult::Error(e));
                    }
                }
            } else {
                app.mode = default_mode;
            }
        }
        UiMode::AddLnAddress(key_state) => match validate_ln_address_format(&key_state.key_input) {
            Ok(()) => {
                let trimmed = key_state.key_input.trim().to_string();
                app.mode = handle_input_to_confirmation(&trimmed, default_mode.clone(), |input| {
                    UiMode::ConfirmLnAddress(input, true)
                });
            }
            Err(e) => {
                app.mode = UiMode::operation_result(OperationResult::Error(e));
            }
        },
        UiMode::ConfirmLnAddress(addr, selected_button) => {
            if selected_button {
                let addr_clone = addr.clone();
                spawn_verify_and_save_ln_address_task(addr_clone, ctx.ln_address_result_tx.clone());
                app.mode = UiMode::operation_result(OperationResult::Info(
                    "Verifying Lightning address...".to_string(),
                ));
            } else {
                app.mode = UiMode::AddLnAddress(create_key_input_state(addr.as_str()));
            }
        }
        UiMode::ConfirmClearLnAddress(selected_button) => {
            if selected_button {
                clear_ln_address_from_settings();
            }
            app.mode = default_mode;
        }
        UiMode::AddCurrency(key_state) => {
            // Validate currency code before proceeding to confirmation
            match validate_currency(&key_state.key_input) {
                Ok(_) => {
                    app.mode =
                        handle_input_to_confirmation(&key_state.key_input, default_mode, |input| {
                            UiMode::ConfirmCurrency(input, true)
                        });
                }
                Err(e) => {
                    // Show error popup
                    app.mode = UiMode::operation_result(OperationResult::Error(e));
                }
            }
        }
        UiMode::ConfirmCurrency(currency_string, selected_button) => {
            if selected_button {
                // Persist to settings and update in-memory cache.
                save_currency_to_settings(&currency_string);
                app.pending_fetch_scheduler_reload = true;
                let upper = currency_string.trim().to_uppercase();
                if !upper.is_empty() && !app.currencies_filter.contains(&upper) {
                    app.currencies_filter.push(upper);
                }
            }
            app.mode = default_mode;
        }
        UiMode::ConfirmClearCurrencies(selected_button) => {
            if selected_button {
                // YES selected - clear currency filters (both on disk and in cache)
                app.pending_fetch_scheduler_reload = true;
                clear_currency_filters();
                app.currencies_filter.clear();
            }
            app.mode = default_mode;
        }
        UiMode::ConfirmExit(selected_button) => {
            if selected_button {
                // YES selected - exit the application
                // Return false to break the main loop
                return false;
            } else {
                // NO selected - cancel and return to normal mode
                app.mode = default_mode;
                return true;
            }
        }
        _ => {
            // This should not happen, but handle gracefully
            app.mode = default_mode;
        }
    }
    true // Continue the loop by default
}

/// Whether this order-book id is our maker listing still `pending` (cancel, do not take).
fn is_my_pending_book_order(
    app: &AppState,
    order_id: uuid::Uuid,
    status: Option<mostro_core::order::Status>,
) -> bool {
    let id = order_id.to_string();
    if app
        .my_trades_maker_book
        .iter()
        .any(|row| row.order_id == id)
    {
        return true;
    }
    // Fallback when maker-book cache has not refreshed yet after a successful create.
    let looks_pending = matches!(status, None | Some(mostro_core::order::Status::Pending));
    looks_pending
        && app
            .order_chat_static
            .get(&order_id)
            .is_some_and(|header| header.is_mine)
}

fn handle_enter_normal_mode(app: &mut AppState, ctx: &super::EnterKeyContext<'_>) {
    // Refresh Mostro instance info when Enter is pressed in the Mostro Info tab (spawn, no UI freeze)
    if matches!(
        app.active_tab,
        Tab::User(UserTab::MostroInfo) | Tab::Admin(AdminTab::MostroInfo)
    ) {
        spawn_refresh_mostro_info_from_settings_task(
            ctx.client.clone(),
            ctx.mostro_info_tx.clone(),
        );
        app.mode = UiMode::operation_result(OperationResult::Info(
            "Fetching Mostro instance info...".to_string(),
        ));
    } else if let Tab::User(UserTab::MyTrades) = app.active_tab {
        handle_enter_user_order_chat(app, ctx);
    } else if let Tab::User(UserTab::Orders) = app.active_tab {
        // Enter on Orders: take someone else's listing, or cancel our own pending maker order.
        let orders_lock = match ctx.orders.lock() {
            Ok(g) => g,
            Err(e) => {
                crate::util::request_fatal_restart(format!(
                    "Mostrix encountered an internal error (poisoned orders lock: {e}). Please restart the app."
                ));
                return;
            }
        };
        if let Some(order) = selected_filtered_book_order(app, &orders_lock) {
            if let Some(order_id) = order
                .id
                .filter(|id| is_my_pending_book_order(app, *id, order.status))
            {
                drop(orders_lock);
                let msg = crate::ui::constants::HELP_ORDERS_CANCEL_PENDING_MSG;
                let view_state =
                    build_order_action_view_state(order_id, Action::Cancel, msg.to_string());
                app.mode = UiMode::ViewingMessage(view_state);
                return;
            }
            let is_range_order = order.min_amount.is_some() || order.max_amount.is_some();
            let take_state = TakeOrderState {
                order: order.clone(),
                amount_input: String::new(),
                is_range_order,
                validation_error: None,
                selected_button: true, // Default to YES
                full_privacy: false,
            };
            app.mode = UiMode::UserMode(UserMode::TakingOrder(take_state));
        }
    } else if let Tab::Admin(AdminTab::DisputesPending) = app.active_tab {
        // Show take dispute confirmation popup when Enter is pressed in Disputes tab (admin mode only)
        let disputes_lock = match ctx.disputes.lock() {
            Ok(g) => g,
            Err(e) => {
                crate::util::request_fatal_restart(format!(
                    "Mostrix encountered an internal error (poisoned disputes lock: {e}). Please restart the app."
                ));
                return;
            }
        };
        if let Some(dispute) = selected_pending_dispute(app, &disputes_lock) {
            app.mode = UiMode::AdminMode(AdminMode::ConfirmTakeDispute {
                dispute_id: dispute.id,
                takeover: false,
                selected_button: true,
            });
            // Default to YES
        }
    } else if let Tab::User(UserTab::Messages) = app.active_tab {
        let mut messages_lock = match app.messages.lock() {
            Ok(g) => g,
            Err(e) => {
                crate::util::request_fatal_restart(format!(
                    "Mostrix encountered an internal error (poisoned messages lock: {e}). Please restart the app."
                ));
                return;
            }
        };
        strip_new_order_messages_and_clamp_selected(
            &mut messages_lock,
            &mut app.selected_message_idx,
        );
        if let Some(msg) = messages_lock.get(app.selected_message_idx) {
            let inner_message_kind = msg.message.get_inner_message_kind();
            let action = inner_message_kind.action.clone();
            let needs_replacement_invoice = should_reopen_replacement_invoice(app, msg);

            if let Some(invoice_popup_action) = invoice_popup_action_for_message_action(&action) {
                if invoice_popup_allowed_for_order_status(&invoice_popup_action, msg.order_status) {
                    let invoice_state = InvoiceInputState::display_only();
                    // Acting party: invoice/payment input. Waiting party: read-only trade-status popup.
                    if local_user_must_act_on_invoice_popup(msg, &invoice_popup_action) {
                        let notification = order_message_to_notification(msg);
                        if invoice_popup_action == Action::AddInvoice {
                            app.mode = present_add_invoice_popup(
                                &mut app.buyer_invoice_preference,
                                notification,
                            );
                        } else if invoice_popup_action == Action::AddBondInvoice {
                            app.mode = UiMode::NewMessageNotification(
                                notification,
                                Action::AddBondInvoice,
                                invoice_state,
                            );
                        } else {
                            app.mode = UiMode::NewMessageNotification(
                                notification,
                                invoice_popup_action,
                                invoice_state,
                            );
                        }
                    } else {
                        let notification = order_message_to_waiting_notification(msg);
                        let waiting_action = notification.action.clone();
                        app.mode = UiMode::NewMessageNotification(
                            notification,
                            waiting_action,
                            invoice_state,
                        );
                    }
                } else if matches!(
                    action,
                    Action::AddInvoice
                        | Action::AddBondInvoice
                        | Action::PayInvoice
                        | Action::PayBondInvoice
                        | Action::WaitingBuyerInvoice
                        | Action::WaitingSellerToPay
                ) {
                    // Stale replayed invoice/payment DMs after the trade moved on.
                    let info = if matches!(action, Action::PayInvoice)
                        && matches!(
                            msg.order_status,
                            Some(mostro_core::order::Status::WaitingBuyerInvoice)
                        ) {
                        "Waiting for the buyer to add their invoice. Hold invoice is already paid."
                            .to_string()
                    } else {
                        "Trade already advanced; invoice action no longer required.".to_string()
                    };
                    app.mode = UiMode::operation_result(OperationResult::Info(info));
                }
            } else if needs_replacement_invoice
                && invoice_popup_allowed_for_order_status(&Action::AddInvoice, msg.order_status)
            {
                // Post-retry replacement invoice: Mostro will not resend `add-invoice`.
                // Reopen the popup even if the Messages row still shows Released /
                // "Waiting for Payout" after Esc (out-of-order protocol DM timestamps).
                if let Some(oid) = msg.order_id {
                    app.orders_needing_replacement_invoice.insert(oid);
                }
                let mut notification = order_message_to_notification(msg);
                notification.action = Action::AddInvoice;
                notification.message_preview = "New Invoice After Failed Payment".to_string();
                if notification.body.is_none() {
                    notification.body = Some(
                        "Lightning payout failed after all retries.\nPaste a new invoice to receive your escrow sats."
                            .to_string(),
                    );
                }
                if notification.sat_amount.is_none() {
                    notification.sat_amount = msg.order_snapshot.as_ref().map(|o| o.amount);
                }
                app.mode =
                    present_add_invoice_popup(&mut app.buyer_invoice_preference, notification);
            } else if matches!(
                action,
                Action::HoldInvoicePaymentAccepted
                    | Action::FiatSentOk
                    | Action::CooperativeCancelInitiatedByPeer
                    | Action::BuyerTookOrder
            ) {
                // Only these message types are actionable (send a follow-up message to Mostro).
                let notification = order_message_to_notification(msg);
                let button_selection = if matches!(action, Action::HoldInvoicePaymentAccepted) {
                    ViewingMessageButtonSelection::Three(ThreeState::Yes)
                } else if matches!(
                    action,
                    Action::CooperativeCancelInitiatedByPeer | Action::BuyerTookOrder
                ) {
                    // Safer default: Enter should not send Cancel until the user selects YES.
                    // (handle_enter_viewing_message maps both to Action::Cancel when confirming.)
                    ViewingMessageButtonSelection::Two {
                        yes_selected: false,
                    }
                } else {
                    ViewingMessageButtonSelection::Two { yes_selected: true }
                };
                let view_state = MessageViewState {
                    message_content: notification.message_preview,
                    order_id: notification.order_id,
                    action: notification.action,
                    button_selection,
                };
                app.mode = UiMode::ViewingMessage(view_state);
            } else if matches!(action, Action::Rate) {
                if let Some(oid) = msg.order_id {
                    app.mode = UiMode::RatingOrder(RatingOrderState {
                        order_id: oid,
                        selected_rating: 3,
                    });
                } else {
                    app.mode = UiMode::operation_result(OperationResult::Error(
                        "No order ID for rating".to_string(),
                    ));
                }
            } else {
                // Non-actionable messages: show info popup (no "send" semantics).
                let popup_message = message_action_compact_label_for_message(msg).to_string();
                app.mode = UiMode::operation_result(OperationResult::Info(popup_message));
            }
        }
    } else if let Tab::Admin(AdminTab::Observer) = app.active_tab {
        // Validate the Shared key (K_conv), then fetch observer chat authenticated
        // against known admin/party inner signers from taken disputes.
        // Own a Zeroizing copy in the fetch task so Clear / tab exit / role switch
        // that wipe AppState cannot leave a bare String clone until the task ends.
        if app.observer_shared_key_input.trim().is_empty() {
            let msg = "Shared key is required".to_string();
            app.observer_error = Some(msg.clone());
            app.mode = UiMode::operation_result(OperationResult::Error(msg));
            return;
        }

        // Accept pasted labels like `Shared key: <hex>` (Mostro mobile share text):
        // keep only the 64-char hex so the field shows exactly what gets loaded.
        let has_hex = app.normalize_observer_shared_key_input();
        let key_str = Zeroizing::new(app.observer_shared_key_input.clone());
        if !has_hex || keys_from_shared_hex(key_str.as_str()).is_none() {
            let msg = "Shared key must be a valid 64-char hex secret (32 bytes)".to_string();
            app.observer_error = Some(msg.clone());
            app.mode = UiMode::operation_result(OperationResult::Error(msg));
            return;
        }

        // No UI field feeds an optional Signer pubkey locator at the moment, so the
        // `authors` filter in `fetch_observer_chat` stays unrestricted.
        let sign_pubkey = None;

        // Spawn async fetch via the order_result channel
        let generation = app.begin_observer_fetch();
        let client = ctx.client.clone();
        let admin_pubkey = ctx.admin_chat_keys.map(|k| k.public_key());
        let known_roles =
            observer_known_signer_roles(admin_pubkey.as_ref(), &app.admin_disputes_in_progress);
        let tx = ctx.order_result_tx.clone();

        tokio::spawn(async move {
            match fetch_observer_chat(&client, key_str.as_str(), sign_pubkey, &known_roles).await {
                Ok(messages) => {
                    let _ = tx.send(OperationResult::ObserverChatLoaded {
                        generation,
                        messages,
                    });
                }
                Err(e) => {
                    let _ = tx.send(OperationResult::ObserverChatError {
                        generation,
                        message: e.to_string(),
                    });
                }
            }
            // `key_str` drops here (Zeroizing wipes K_conv hex).
        });
    } else if matches!(
        app.active_tab,
        Tab::Admin(AdminTab::Exit) | Tab::User(UserTab::Exit)
    ) {
        // Show exit confirmation popup
        app.mode = UiMode::ConfirmExit(true); // true = Yes button selected by default
    } else if matches!(
        app.active_tab,
        Tab::Admin(AdminTab::Settings) | Tab::User(UserTab::Settings)
    ) {
        // Open key input popup based on selected option
        let key_state = create_key_input_state("");
        match settings_action_for_index(app.user_role, app.selected_settings_option) {
            Some(SettingsMenuAction::SwitchMode) => handle_mode_switch(app),
            Some(SettingsMenuAction::ChangeMostroPubkey) => {
                app.mode = UiMode::SelectMostroInstance(
                    crate::ui::mostro_instances::MostroInstancePicker::default(),
                );
            }
            Some(SettingsMenuAction::AddRelay) => app.mode = UiMode::AddRelay(key_state),
            Some(SettingsMenuAction::RemoveRelay) => {
                // Snapshot the configured relays once: the picker renders and
                // navigates from this list instead of reading disk per frame.
                let relays = crate::settings::load_settings_from_disk()
                    .map(|s| s.relays)
                    .unwrap_or_default();
                app.mode = UiMode::RemoveRelay(0, relays);
            }
            Some(SettingsMenuAction::RestoreDefaultRelays) => {
                app.mode = UiMode::ConfirmRestoreDefaultRelays(true)
            }
            Some(SettingsMenuAction::AddBlossomServer) => {
                app.mode = UiMode::AddBlossomServer(key_state)
            }
            Some(SettingsMenuAction::LinkWatchdog) => {
                // Prefill the key linked before, so relinking only needs a code.
                let linked = crate::util::watchdog::linked_watchdog()
                    .and_then(|k| k.to_bech32().ok())
                    .unwrap_or_default();
                app.mode = UiMode::LinkWatchdogKey(create_key_input_state(&linked))
            }
            Some(SettingsMenuAction::RemoveBlossomServer) => {
                app.mode = UiMode::RemoveBlossomServer(0, load_blossom_servers_for_ui());
            }
            Some(SettingsMenuAction::RestoreDefaultBlossomServers) => {
                app.mode = UiMode::ConfirmRestoreDefaultBlossomServers(true)
            }
            Some(SettingsMenuAction::SetBuyerLnAddress) => {
                app.mode = UiMode::AddLnAddress(key_state)
            }
            Some(SettingsMenuAction::ClearBuyerLnAddress) => {
                app.mode = UiMode::ConfirmClearLnAddress(true);
            }
            Some(SettingsMenuAction::AddCurrencyFilter) => {
                app.mode = UiMode::AddCurrency(key_state)
            }
            Some(SettingsMenuAction::ClearCurrencyFilters) => {
                app.mode = UiMode::ConfirmClearCurrencies(true);
            }
            Some(SettingsMenuAction::AlertSettings) => app.mode = UiMode::AlertSettings(0),
            Some(SettingsMenuAction::ViewSeedWords) => {
                spawn_load_seed_words_task(ctx.pool.clone(), ctx.seed_words_tx.clone());
                app.mode = UiMode::operation_result(OperationResult::Info(
                    "Loading seed words...".to_string(),
                ));
            }
            Some(SettingsMenuAction::ImportSeedWords) => {
                app.mode = UiMode::ImportSeedWords(create_key_input_state(""));
            }
            Some(SettingsMenuAction::AddDisputeSolver) => {
                app.mode = UiMode::AdminMode(AdminMode::AddSolver(AddSolverState {
                    key_input: key_state,
                    permission: SolverPermission::ReadWrite,
                }));
            }
            Some(SettingsMenuAction::ChangeAdminKey) => {
                app.mode = UiMode::AdminMode(AdminMode::SetupAdminKey(key_state));
            }
            Some(SettingsMenuAction::RestoreSession) => {
                app.mode = UiMode::ConfirmRestoreSession(true);
            }
            Some(SettingsMenuAction::GenerateNewKeys) => {
                app.mode = UiMode::ConfirmGenerateNewKeys(true);
            }
            None => {}
        };
    }
}

#[cfg(test)]
mod tests {
    use super::{
        dispute_wake_recipient, persist_local_user_chat_message, run_enter_chat_send_flow,
        should_reopen_replacement_invoice, EnterChatSendConfig, OrderChatTarget,
    };
    use crate::models::AdminDispute;
    use crate::ui::orders::OrderMessage;
    use crate::ui::{
        AppState, ChatParty, OperationResult, UiMode, UserChatChannel, UserChatSender,
        UserOrderChatMessage, UserRole,
    };
    use mostro_core::prelude::{Action, Kind, Message, Status};
    use nostr_sdk::prelude::Keys;
    use std::cell::Cell;
    use uuid::Uuid;

    use super::normalize_and_parse_mnemonic;

    #[test]
    fn dispute_wake_recipient_picks_party_trade_pubkey() {
        let dispute = AdminDispute {
            buyer_pubkey: Some("11".repeat(32)),
            seller_pubkey: Some("22".repeat(32)),
            ..Default::default()
        };
        assert_eq!(
            dispute_wake_recipient(&dispute, ChatParty::Buyer).as_deref(),
            Some("11".repeat(32).as_str()),
        );
        assert_eq!(
            dispute_wake_recipient(&dispute, ChatParty::Seller).as_deref(),
            Some("22".repeat(32).as_str()),
        );
    }

    #[test]
    fn dispute_wake_recipient_none_when_party_pubkey_missing() {
        let dispute = AdminDispute {
            buyer_pubkey: None,
            seller_pubkey: Some("22".repeat(32)),
            ..Default::default()
        };
        assert_eq!(dispute_wake_recipient(&dispute, ChatParty::Buyer), None);
    }

    fn sample_order_message(
        action: Action,
        kind: Option<Kind>,
        is_mine: Option<bool>,
        status: Option<Status>,
    ) -> OrderMessage {
        let keys = Keys::generate();
        let order_id = Uuid::new_v4();
        OrderMessage {
            message: Message::new_order(Some(order_id), None, None, action, None),
            timestamp: 1,
            sender: keys.public_key(),
            order_id: Some(order_id),
            trade_index: 1,
            read: false,
            sat_amount: Some(1000),
            buyer_invoice: None,
            order_kind: kind,
            is_mine,
            order_status: status,
            order_snapshot: None,
            buyer_reputation: None,
            seller_reputation: None,
            auto_popup_shown: false,
        }
    }

    #[test]
    fn normalize_and_parse_mnemonic_accepts_extra_whitespace() {
        let raw = "  abandon  abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about  ";
        let parsed = normalize_and_parse_mnemonic(raw).expect("valid mnemonic");
        assert_eq!(
            parsed,
            "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about"
        );
    }

    #[test]
    fn normalize_and_parse_mnemonic_rejects_invalid() {
        assert!(normalize_and_parse_mnemonic("not a real seed phrase here").is_err());
        assert!(normalize_and_parse_mnemonic("").is_err());
        assert!(normalize_and_parse_mnemonic("   ").is_err());
    }

    #[test]
    fn released_at_settled_hold_does_not_reopen_without_sticky_marker() {
        let app = AppState::new(UserRole::User);
        let msg = sample_order_message(
            Action::Released,
            Some(Kind::Sell),
            Some(false),
            Some(Status::SettledHoldInvoice),
        );
        assert!(!should_reopen_replacement_invoice(&app, &msg));
    }

    #[test]
    fn released_at_settled_hold_reopens_when_sticky_marker_set() {
        let mut app = AppState::new(UserRole::User);
        let msg = sample_order_message(
            Action::Released,
            Some(Kind::Sell),
            Some(false),
            Some(Status::SettledHoldInvoice),
        );
        let oid = msg.order_id.unwrap();
        app.orders_needing_replacement_invoice.insert(oid);
        assert!(should_reopen_replacement_invoice(&app, &msg));
    }

    #[test]
    fn payment_failed_row_does_not_reopen_replacement_invoice_by_status_alone() {
        // While Mostro is still retrying, Enter on a PaymentFailed row must not
        // open AddInvoice — that only happens after a real add-invoice ask (or sticky).
        let mut app = AppState::new(UserRole::User);
        let msg = sample_order_message(
            Action::PaymentFailed,
            Some(Kind::Sell),
            Some(false),
            Some(Status::SettledHoldInvoice),
        );
        assert!(!should_reopen_replacement_invoice(&app, &msg));

        // Sticky set still recovers Esc of a real post-retry AddInvoice popup.
        let oid = msg.order_id.unwrap();
        app.orders_needing_replacement_invoice.insert(oid);
        assert!(should_reopen_replacement_invoice(&app, &msg));
    }

    #[test]
    fn reopen_replacement_invoice_respects_sticky_set_for_buyer() {
        let mut app = AppState::new(UserRole::User);
        let msg = sample_order_message(
            Action::Released,
            Some(Kind::Buy),
            Some(false), // buy taker = seller — must not reopen
            Some(Status::SettledHoldInvoice),
        );
        assert!(!should_reopen_replacement_invoice(&app, &msg));
        let oid = msg.order_id.unwrap();
        app.orders_needing_replacement_invoice.insert(oid);
        assert!(!should_reopen_replacement_invoice(&app, &msg));

        let buyer = sample_order_message(
            Action::Released,
            Some(Kind::Sell),
            Some(false),
            Some(Status::Active), // not settled — sticky alone should still reopen for buyer
        );
        let buyer_oid = buyer.order_id.unwrap();
        assert!(!should_reopen_replacement_invoice(&app, &buyer));
        app.orders_needing_replacement_invoice.insert(buyer_oid);
        assert!(should_reopen_replacement_invoice(&app, &buyer));
    }

    #[test]
    fn failed_user_chat_persistence_keeps_input_and_aborts_send() {
        for channel in [UserChatChannel::Peer, UserChatChannel::Solver] {
            let mut app = AppState::new(UserRole::User);
            app.order_chat_input = "retry me".to_string();
            let remote_spawned = Cell::new(false);
            let input_reset = Cell::new(false);
            let mode_after_send = app.mode.clone();

            run_enter_chat_send_flow(
                &mut app,
                EnterChatSendConfig {
                    mode_after_send,
                    input_enabled: true,
                    content: "retry me".to_string(),
                },
                |_| {
                    Some(OrderChatTarget {
                        order_id: "invalid-order-id".to_string(),
                        channel,
                    })
                },
                |app, target, content| {
                    persist_local_user_chat_message(
                        app,
                        target,
                        UserOrderChatMessage {
                            sender: UserChatSender::You,
                            content: content.to_string(),
                            timestamp: 1,
                            attachment: None,
                        },
                    )
                },
                |_, _| remote_spawned.set(true),
                |app| {
                    input_reset.set(true);
                    app.order_chat_input.clear();
                },
            );

            assert_eq!(app.order_chat_input, "retry me");
            assert!(!input_reset.get());
            assert!(!remote_spawned.get());
            assert!(app.order_chats.is_empty());
            assert!(app.user_dispute_chats.is_empty());
            let UiMode::OperationResult(result) = &app.mode else {
                panic!("storage failure should show an operation error");
            };
            assert!(matches!(
                result.as_ref(),
                OperationResult::Error(message) if message.contains("message was not sent")
            ));
        }
    }
}
