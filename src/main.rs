pub mod db;
pub mod models;
pub mod settings;
pub mod shared;
pub mod startup;
pub mod ui;
pub mod util;

use crate::models::AdminDispute;
use crate::models::User;
use crate::settings::{init_settings, Settings};
use crate::ui::helpers::{
    active_peer_chat_order_ids_for_restore, admin_chat_keys_clone_for_role,
    apply_admin_chat_updates, apply_restored_peer_order_chats_from_disk,
    apply_user_order_chat_updates, clear_session_chat_projection, expire_attachment_toast,
    load_admin_disputes_at_startup, merge_refreshed_orders_into_history,
    prepare_post_restore_trade_dm_replay, refresh_my_trades_maker_book_cache,
    spawn_post_restore_hydrate, status_bar_reputation_segment,
    sync_user_order_history_messages_from_db, track_startup_chats,
};
use crate::ui::key_handler::{
    append_paste_to_admin_dispute_chat, append_paste_to_order_chat,
    apply_paste_to_focused_key_input, apply_pending_runtime_reloads, create_app_channels,
    handle_key_event, handle_mouse_invoice_paste_fallback, reload_runtime_session_after_reconnect,
    respawn_admin_protocol_dm_listener, respawn_chat_listener, respawn_solver_dm_listener,
    respawn_trade_dm_listener, AppChannels, RuntimeReconnectContext,
};
use crate::ui::{
    terminal, LnAddressVerifyResult, MessageNotification, MostroInfoFetchResult, OperationResult,
};
use crate::util::solver_dms::apply_live_dm;
use crate::util::{
    apply_own_reputation_update_if_current, blossom_servers_from_settings, execute_restore_session,
    handle_message_notification, handle_operation_result, install_background_panic_hook,
    order_utils::validate_range_amount, restore_completion_result, set_chat_router_cmd_tx,
    set_dm_router_cmd_tx, set_fatal_error_tx, set_order_result_tx,
    should_retry_own_reputation_after_mostro_info, spawn_fetch_user_info, spawn_save_attachment,
    spawn_send_order_chat_attachment, try_spawn_fetch_own_reputation, untrack_dispute_chat_parties,
    FatalNotify, OWN_REPUTATION_REFRESH_AFTER_SUCCESS_DELAY,
};
use crossterm::event::EventStream;
use mostro_core::prelude::*;

use std::str::FromStr;
use std::sync::Arc;

use chrono::Local;
use crossterm::event::{Event, KeyEvent, MouseButton, MouseEventKind};
use fern::Dispatch;
use futures::StreamExt;
use nostr_sdk::prelude::*;
use std::sync::OnceLock;
use tokio::time::{interval, Duration};

/// Constructs (or copies) the configuration file and loads it.
pub static SETTINGS: OnceLock<Settings> = OnceLock::new();

/// Results that must re-run the startup DB-to-UI sync (maker book cache +
/// order history messages) because background work changed SQLite rows the
/// in-memory projections are built from.
fn requires_db_projection_resync(result: &OperationResult) -> bool {
    matches!(
        result,
        OperationResult::OrderHistoryDeleted { .. } | OperationResult::SessionRestored { .. }
    )
}

/// Re-enter the main loop after `delay` so the delayed refetch also reads live instance info.
fn schedule_own_reputation_refresh_request(tx: UnboundedSender<OperationResult>, delay: Duration) {
    tokio::spawn(async move {
        tokio::time::sleep(delay).await;
        let _ = tx.send(OperationResult::OwnReputationRefreshRequested { delayed: false });
    });
}

/// Applies one [`OperationResult`] from the background task channel (save attachment, orders, etc.).
///
/// [`OperationResult::SessionRestored`] clears stale chat projection, resyncs DB-backed
/// Messages/My Trades rows, and spawns background post-restore hydrate (trade DMs + peer chat).
/// [`OperationResult::PostRestoreHydrateCompleted`] loads rebuilt peer transcripts from disk
/// and re-runs [`track_startup_chats`].
async fn apply_order_result(
    pool: &SqlitePool,
    app: &mut AppState,
    result: OperationResult,
    client: &Client,
    mostro_pubkey: PublicKey,
    message_notification_tx: &UnboundedSender<MessageNotification>,
    order_result_tx: &UnboundedSender<OperationResult>,
) {
    if let OperationResult::PostRestoreHydrateCompleted { report } = &result {
        apply_restored_peer_order_chats_from_disk(app, &report.peer_hydrated_order_ids);
        track_startup_chats(pool, app).await;
        return;
    }

    if let OperationResult::OwnReputationUpdated {
        info,
        mostro_pubkey: fetched_mostro,
        identity_pubkey: fetched_identity,
        generation,
    } = result
    {
        match User::get(pool).await {
            Ok(user) => match PublicKey::from_str(&user.i0_pubkey) {
                Ok(current_identity) => {
                    let _ = apply_own_reputation_update_if_current(
                        app,
                        &mostro_pubkey,
                        &current_identity,
                        fetched_mostro,
                        fetched_identity,
                        generation,
                        info,
                    );
                }
                Err(e) => {
                    log::warn!("Own reputation update skipped: invalid session identity: {e}");
                }
            },
            Err(e) => {
                log::warn!("Own reputation update skipped: identity unavailable: {e}");
            }
        }
        return;
    }

    if let OperationResult::OwnReputationRefreshRequested { delayed } = result {
        if app.user_role == UserRole::User {
            if delayed {
                schedule_own_reputation_refresh_request(
                    order_result_tx.clone(),
                    OWN_REPUTATION_REFRESH_AFTER_SUCCESS_DELAY,
                );
            } else {
                spawn_fetch_user_info(
                    pool.clone(),
                    client.clone(),
                    mostro_pubkey,
                    app.mostro_info.clone(),
                    order_result_tx.clone(),
                );
            }
        }
        return;
    }

    let is_dispute_related = match &result {
        OperationResult::AdminDisputeDeleted { .. }
        | OperationResult::DisputeTaken { .. }
        | OperationResult::DisputeClosedByUsers { .. } => true,
        OperationResult::Info(msg) => {
            (msg.contains("Dispute") && msg.contains("taken successfully"))
                || msg.contains("Dispute finalized")
                || msg.contains("closed by the users")
        }
        _ => false,
    };
    let is_session_restored = matches!(&result, OperationResult::SessionRestored { .. });
    let resync_my_trades_from_db = requires_db_projection_resync(&result);
    // A one-order refresh must not run the history-wide rebuild: that replaces
    // every order's live message/action with a synthetic DB one.
    let refreshed_order_ids = match &result {
        OperationResult::OrdersRefreshed { order_ids, .. } => order_ids.clone(),
        _ => Vec::new(),
    };
    let refresh_maker_book_cache = matches!(
        &result,
        OperationResult::MyTradesMakerBookChanged
            | OperationResult::Success(_)
            | OperationResult::SessionRestored { .. }
            | OperationResult::OrdersRefreshed { .. }
    );

    if is_session_restored && app.user_role == UserRole::User {
        clear_session_chat_projection(app);
    }

    if refresh_maker_book_cache && app.user_role == UserRole::User {
        refresh_my_trades_maker_book_cache(pool, app).await;
    }

    if !matches!(
        result,
        OperationResult::MyTradesMakerBookChanged
            | OperationResult::PostRestoreHydrateCompleted { .. }
    ) {
        handle_operation_result(result, app);
    }
    if resync_my_trades_from_db && app.user_role == UserRole::User {
        sync_user_order_history_messages_from_db(pool, app).await;
    }
    if !refreshed_order_ids.is_empty() && app.user_role == UserRole::User {
        merge_refreshed_orders_into_history(pool, app, &refreshed_order_ids).await;
    }

    if is_session_restored && app.user_role == UserRole::User {
        let trade_dm_job = prepare_post_restore_trade_dm_replay(pool, app).await;
        let peer_order_ids = active_peer_chat_order_ids_for_restore(pool).await;
        spawn_post_restore_hydrate(
            pool.clone(),
            client.clone(),
            mostro_pubkey,
            trade_dm_job,
            peer_order_ids,
            message_notification_tx.clone(),
            order_result_tx.clone(),
        );
    }

    if is_dispute_related && app.user_role == UserRole::Admin {
        match AdminDispute::get_all(pool).await {
            Ok(all_disputes) => {
                app.admin_disputes_in_progress = all_disputes;
                log::info!(
                    "Refreshed admin disputes list: {} total disputes",
                    app.admin_disputes_in_progress.len()
                );
            }
            Err(e) => {
                log::warn!("Failed to refresh admin disputes: {}", e);
            }
        }
    }
}

/// Drains pending save-attachment jobs and spawns download tasks.
fn drain_save_attachment_queue(
    save_attachment_rx: &mut UnboundedReceiver<(String, ChatAttachment)>,
    order_result_tx: &UnboundedSender<OperationResult>,
) {
    while let Ok((dispute_id, attachment)) = save_attachment_rx.try_recv() {
        spawn_save_attachment(dispute_id, attachment, order_result_tx.clone());
    }
}

/// Drains pending send-attachment jobs (encrypt → Blossom → order chat DM).
fn drain_send_order_attachment_queue(
    send_attachment_rx: &mut UnboundedReceiver<crate::util::SendOrderAttachmentJob>,
    client: &Client,
    pool: &SqlitePool,
    settings: &Settings,
    mostro_info: &Option<crate::util::MostroInstanceInfo>,
    order_result_tx: &UnboundedSender<OperationResult>,
) {
    let servers = blossom_servers_from_settings(settings);
    while let Ok(job) = send_attachment_rx.try_recv() {
        spawn_send_order_chat_attachment(
            job,
            client.clone(),
            pool.clone(),
            servers.clone(),
            mostro_info.clone(),
            order_result_tx.clone(),
        );
    }
}

/// Drains completed background tasks so the UI can show popups without waiting for input.
async fn drain_order_result_queue(
    order_result_rx: &mut UnboundedReceiver<OperationResult>,
    pool: &SqlitePool,
    app: &mut AppState,
    client: &Client,
    mostro_pubkey: PublicKey,
    message_notification_tx: &UnboundedSender<MessageNotification>,
    order_result_tx: &UnboundedSender<OperationResult>,
) {
    while let Ok(result) = order_result_rx.try_recv() {
        apply_order_result(
            pool,
            app,
            result,
            client,
            mostro_pubkey,
            message_notification_tx,
            order_result_tx,
        )
        .await;
    }
}

use crate::ui::orders::{OrderBookFilterField, OrderBookFilterState};
use crate::ui::{AppState, ChatAttachment, UiMode, UserRole};
use sqlx::SqlitePool;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};

/// Initialize logger function
fn setup_logger(level: &str) -> Result<(), fern::InitError> {
    let log_level = match level.to_lowercase().as_str() {
        "trace" => log::LevelFilter::Trace,
        "debug" => log::LevelFilter::Debug,
        "info" => log::LevelFilter::Info,
        "warn" => log::LevelFilter::Warn,
        "error" => log::LevelFilter::Error,
        _ => log::LevelFilter::Info, // Default to Info for invalid values
    };
    Dispatch::new()
        .format(|out, message, record| {
            out.finish(format_args!(
                "[{}] [{}] - {}",
                Local::now().format("%Y-%m-%d %H:%M:%S"),
                record.level(),
                message
            ))
        })
        .level(log_level)
        .chain(fern::log_file("app.log")?) // Guarda en logs/app.log
        .apply()?;
    Ok(())
}

fn apply_pasted_text_to_active_input(app: &mut AppState, pasted_text: &str) {
    if app.chat_copy_session.is_some() || app.chat_copy_cancelled {
        return;
    }
    if !pasted_text.is_empty() {
        app.chat_copy_block_enter = false;
        app.chat_copy_feedback = None;
    }
    let filtered_text: String = pasted_text.chars().filter(|c| !c.is_control()).collect();

    if let UiMode::OrderFilters(ref mut state) = app.mode {
        append_paste_to_order_filter(state, &filtered_text);
        return;
    }

    // Handle paste for invoice input
    if let UiMode::NewMessageNotification(_, Action::AddInvoice, ref mut invoice_state) = app.mode {
        if invoice_state.focused {
            let filtered_text: String = pasted_text
                .chars()
                .filter(|c| !c.is_control() || *c == '\t')
                .collect();
            invoice_state.invoice_input.push_str(&filtered_text);
            // Do not set `just_pasted`: Enter must submit on the first press.
            // Newlines are already stripped from `Event::Paste` content above.
        }
    }

    // Settings / admin / Import Seed key-input popups (incl. multi-line seed normalize).
    let _ = apply_paste_to_focused_key_input(app, pasted_text);

    // Handle paste for the Observer Shared key field
    if app.observer_inputs_editable() {
        app.observer_shared_key_input.push_str(&filtered_text);
        app.invalidate_observer_transcript_if_key_diverged();
    }

    // Disputes in Progress chatbox (admin) — keeps newlines for multi-line drafts
    let _ = append_paste_to_admin_dispute_chat(app, pasted_text);

    // My Trades order chat (INSERT) — same filter / newline behavior
    let _ = append_paste_to_order_chat(app, pasted_text);
}

fn append_paste_to_order_filter(state: &mut OrderBookFilterState, text: &str) {
    // Only Fiat accepts free-text paste (opens as filter when typing); Kind/Premium cycle.
    if state.focused == OrderBookFilterField::FiatCurrency {
        let filtered: String = text.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
        if !filtered.is_empty() {
            state
                .filters
                .fiat_code
                .push_str(&filtered.to_ascii_uppercase());
        }
    }
}

/// Draws the TUI interface with tabs and active content.
/// The "Orders" tab shows a table of pending orders and highlights the selected row.
use crate::ui::ui_draw;

#[tokio::main]
async fn main() -> Result<(), anyhow::Error> {
    // Install ring as the rustls crypto provider before any TLS clients are built
    // (reqwest uses `rustls-no-provider`; without this, Client::new panics).
    rustls::crypto::ring::default_provider()
        .install_default()
        .expect("rustls default crypto provider");

    log::info!("MostriX started");
    let pool = db::init_db().await?;
    // Derive the user's `nsec` from the DB identity/index-0 key (mnemonic-backed),
    // so DB keys and settings stay in sync on first launch.
    let identity_keys = User::get_identity_keys(&pool)
        .await
        .map_err(|e| anyhow::anyhow!("Error deriving identity keys: {}", e))?;
    let init = init_settings(Some(identity_keys))
        .map_err(|e| anyhow::anyhow!("Error loading settings: {}", e))?;
    let settings = init.settings;
    // Initialize logger
    setup_logger(&settings.log_level).expect("Can't initialize logger");
    let (mut terminal, _keyboard_enhancement) = terminal::enter()?;

    let AppChannels {
        order_result_tx,
        mut order_result_rx,
        key_rotation_tx,
        mut key_rotation_rx,
        seed_words_tx,
        mut seed_words_rx,
        message_notification_tx,
        mut message_notification_rx,
        admin_chat_updates_tx,
        mut admin_chat_updates_rx,
        user_order_chat_updates_tx,
        mut user_order_chat_updates_rx,
        save_attachment_tx,
        mut save_attachment_rx,

        send_order_attachment_tx,
        mut send_order_attachment_rx,
        mostro_info_tx,
        mut mostro_info_rx,
        mut dm_subscription_tx,
        dm_subscription_rx,
        mut chat_router_cmd_tx,
        chat_router_cmd_rx,
        network_status_tx,
        mut network_status_rx,
        fatal_error_tx,
        mut fatal_error_rx,
        ln_address_result_tx,
        mut ln_address_result_rx,
        solver_dm_tx,
        mut solver_dm_rx,
    } = create_app_channels();

    // Set fatal error tx for the app channels
    set_fatal_error_tx(fatal_error_tx).map_err(|msg| anyhow::anyhow!(msg))?;
    install_background_panic_hook();

    // Set dm subscription tx for the app channels
    set_dm_router_cmd_tx(dm_subscription_tx.clone()).map_err(|msg| {
        anyhow::anyhow!("{msg}: DM router sender was not registered; restart the application.")
    })?;
    // Set chat router tx (shared-key order + dispute chat subscriptions).
    set_chat_router_cmd_tx(chat_router_cmd_tx.clone()).map_err(|msg| {
        anyhow::anyhow!("{msg}: chat router sender was not registered; restart the application.")
    })?;
    set_order_result_tx(order_result_tx.clone()).map_err(|msg| anyhow::anyhow!(msg))?;

    let configured_relays: Vec<String> = settings
        .relays
        .iter()
        .map(|relay| relay.trim())
        .filter(|relay| !relay.is_empty())
        .map(|relay| relay.to_owned())
        .collect();

    let user_role = UserRole::from_str(&settings.user_mode)?;

    let startup::StartupBootstrap {
        mut client,
        mut mostro_pubkey,
        current_mostro_pubkey,
        orders,
        disputes,
        mut order_task,
        mut dispute_task,
        mut app,
        mut message_listener_handle,
        mut chat_listener_handle,
        ..
    } = startup::run_startup_with_splash(
        &mut terminal,
        startup::PostTerminalStartupInput {
            pool: &pool,
            settings,
            did_generate_new_settings_file: init.did_generate_new_settings_file,
            user_role,
            configured_relays,
            dm_subscription_rx,
            chat_router_cmd_rx,
            mostro_info_tx: mostro_info_tx.clone(),
            network_status_tx: network_status_tx.clone(),
            message_notification_tx: message_notification_tx.clone(),
            admin_chat_updates_tx: admin_chat_updates_tx.clone(),
            user_order_chat_updates_tx: user_order_chat_updates_tx.clone(),
        },
    )
    .await?;

    // Trusted-assistant (Serbero) DMs: show what is stored, then listen for more.
    let mut solver_dm_listener_handle = None;
    respawn_solver_dm_listener(
        &mut app,
        &client,
        &pool,
        &mut solver_dm_listener_handle,
        &solver_dm_tx,
    )
    .await;
    // Mostro → admin protocol DMs (user-resolved dispute notices).
    let mut admin_protocol_dm_listener_handle = None;
    respawn_admin_protocol_dm_listener(
        &mut app,
        &client,
        mostro_pubkey,
        &pool,
        &mut admin_protocol_dm_listener_handle,
        &order_result_tx,
    )
    .await;

    // Event handling: keyboard input and periodic UI refresh.
    let mut events = EventStream::new();
    let mut refresh_interval = interval(Duration::from_millis(150));

    loop {
        tokio::select! {
            fatal = fatal_error_rx.recv() => {
                if let Some(notify) = fatal {
                    match notify {
                        FatalNotify::TaskAlarm { task, message } => {
                            app.background_task_alarms.insert(task, message);
                        }
                        FatalNotify::TaskResumed(task) => {
                            app.background_task_alarms.remove(&task);
                        }
                        FatalNotify::DmRouterSender(tx) => {
                            dm_subscription_tx = tx;
                        }
                        FatalNotify::ChatRouterSender(tx) => {
                            chat_router_cmd_tx = tx;
                            // In-memory chat `targets` died with the router; re-emit durable tracks
                            // onto the fresh channel (buffered until the worker finishes backoff).
                            track_startup_chats(&pool, &app).await;
                        }
                        FatalNotify::RestartRequired(msg) => {
                            // Unrecoverable: stop background work and prompt the user to restart.
                            order_task.abort();
                            dispute_task.abort();
                            message_listener_handle.abort();
                            chat_listener_handle.abort();
                            if let Some(handle) = solver_dm_listener_handle.take() {
                                handle.abort();
                            }
                            if let Some(handle) = admin_protocol_dm_listener_handle.take() {
                                handle.abort();
                            }
                            app.fatal_exit_on_close = true;
                            app.background_task_alarms.clear();
                            app.mode = UiMode::operation_result(OperationResult::Error(msg));
                        }
                    }
                }
            }
            net = network_status_rx.recv() => {
                if let Some(status) = net {
                    match status {
                        crate::ui::NetworkStatus::Offline(msg) => {
                            app.offline_overlay_message = Some(format!(
                                "{msg}. Mostrix will retry connection every 5 seconds."
                            ));
                        }
                        crate::ui::NetworkStatus::Online(_msg) => {
                            // Reachability is back: never keep the offline overlay while TCP works.
                            // (Reconnect may still fail; we retry below without claiming "offline".)
                            app.offline_overlay_message = None;
                            // Attempt reconnect + full runtime reload (mirrors key reload path).
                            let latest_settings = crate::settings::load_settings_from_disk()
                                .unwrap_or_else(|_| settings.clone());
                            match reload_runtime_session_after_reconnect(
                                RuntimeReconnectContext {
                                    app: &mut app,
                                    client: &mut client,
                                    mostro_pubkey: &mut mostro_pubkey,
                                    current_mostro_pubkey: &current_mostro_pubkey,
                                    pool: &pool,
                                    message_listener_handle: &mut message_listener_handle,
                                    message_notification_tx: &message_notification_tx,
                                    orders: Arc::clone(&orders),
                                    disputes: Arc::clone(&disputes),
                                    order_fetch_task: &mut order_task,
                                    dispute_fetch_task: &mut dispute_task,
                                    dm_subscription_tx: &mut dm_subscription_tx,
                                    settings: &latest_settings,
                                },
                            )
                            .await
                            {
                                Ok(()) => {
                                    // Reconnect ran `unsubscribe_all`; rebuild the chat subscription.
                                    respawn_solver_dm_listener(&mut app, &client, &pool, &mut solver_dm_listener_handle, &solver_dm_tx).await;
                                    respawn_admin_protocol_dm_listener(
                                        &mut app,
                                        &client,
                                        mostro_pubkey,
                                        &pool,
                                        &mut admin_protocol_dm_listener_handle,
                                        &order_result_tx,
                                    )
                                    .await;
                                    if let Err(e) = respawn_chat_listener(
                                        &app,
                                        &client,
                                        &pool,
                                        &mut chat_listener_handle,
                                        &mut chat_router_cmd_tx,
                                        &admin_chat_updates_tx,
                                        &user_order_chat_updates_tx,
                                    )
                                    .await
                                    {
                                        log::error!(
                                            "Failed to respawn chat listener after reconnect: {e}"
                                        );
                                    }
                                }
                                Err(e) => {
                                    // Monitor only emits Online on reachability *transitions*, so a
                                    // failed reconnect while still reachable would never retry and
                                    // would leave a sticky overlay if we set one here.
                                    log::error!(
                                        "Reconnect after network restore failed: {e}. Retrying in 5s."
                                    );
                                    let retry_tx = network_status_tx.clone();
                                    tokio::spawn(async move {
                                        tokio::time::sleep(Duration::from_secs(5)).await;
                                        let _ = retry_tx.send(crate::ui::NetworkStatus::Online(
                                            "Retrying reconnect".to_string(),
                                        ));
                                    });
                                }
                            }
                        }
                    }
                }
            }
            result = order_result_rx.recv() => {
                if let Some(result) = result {
                    apply_order_result(
                        &pool,
                        &mut app,
                        result,
                        &client,
                        mostro_pubkey,
                        &message_notification_tx,
                        &order_result_tx,
                    )
                    .await;
                }
            }
            ln_address_verify = ln_address_result_rx.recv() => {
                if let Some(ln_res) = ln_address_verify {
                    let op = match ln_res {
                        LnAddressVerifyResult::Verified { message } => {
                            OperationResult::Info(message)
                        }
                        LnAddressVerifyResult::Err(e) => OperationResult::Error(e),
                    };
                    handle_operation_result(op, &mut app);
                }
            }
            key_rotation_result = key_rotation_rx.recv() => {
                if let Some(res) = key_rotation_result {
                    match res {
                        Ok(mnemonic) => {
                            if app.awaiting_seed_import {
                                app.awaiting_seed_import = false;
                                app.pending_key_reload = true;
                                app.pending_import_restore = true;
                                apply_pending_runtime_reloads(
                                    &mut app,
                                    &mut client,
                                    &mut mostro_pubkey,
                                    &current_mostro_pubkey,
                                    &pool,
                                    &mut message_listener_handle,
                                    &message_notification_tx,
                                    &orders,
                                    &disputes,
                                    &mut order_task,
                                    &mut dispute_task,
                                    &mut dm_subscription_tx,
                                    settings,
                                )
                                .await;
                                if !app.pending_key_reload && !app.pending_fetch_scheduler_reload {
                                    respawn_solver_dm_listener(&mut app, &client, &pool, &mut solver_dm_listener_handle, &solver_dm_tx).await;
                                    respawn_admin_protocol_dm_listener(
                                        &mut app,
                                        &client,
                                        mostro_pubkey,
                                        &pool,
                                        &mut admin_protocol_dm_listener_handle,
                                        &order_result_tx,
                                    )
                                    .await;
                                    if let Err(e) = respawn_chat_listener(
                                        &app,
                                        &client,
                                        &pool,
                                        &mut chat_listener_handle,
                                        &mut chat_router_cmd_tx,
                                        &admin_chat_updates_tx,
                                        &user_order_chat_updates_tx,
                                    )
                                    .await
                                    {
                                        log::error!(
                                            "Failed to respawn chat listener after seed import: {e}"
                                        );
                                    }
                                }
                                if app.pending_import_restore {
                                    app.pending_import_restore = false;
                                    let reload_failed = matches!(
                                        &app.mode,
                                        UiMode::OperationResult(result)
                                            if matches!(result.as_ref(), OperationResult::Error(_))
                                    );
                                    if !reload_failed {
                                        app.mode = UiMode::operation_result(OperationResult::Info(
                                            "Restoring session from Mostro...".to_string(),
                                        ));
                                        let pool = pool.clone();
                                        let client = client.clone();
                                        let mostro_pubkey = mostro_pubkey;
                                        let mostro_info = app.mostro_info.clone();
                                        let result_tx = order_result_tx.clone();
                                        let dm_subscription_tx = dm_subscription_tx.clone();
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
                                                log::error!(
                                                    "Session restore after seed import failed: {e}"
                                                );
                                            }
                                            let _ = result_tx
                                                .send(restore_completion_result(&outcome));
                                        });
                                    }
                                }
                            } else {
                                app.backup_requires_restart = true;
                                app.mode = UiMode::BackupNewKeys {
                                    mnemonic,
                                    copied_to_clipboard: false,
                                };
                            }
                        }
                        Err(error_msg) => {
                            app.awaiting_seed_import = false;
                            app.pending_import_restore = false;
                            app.mode = UiMode::operation_result(OperationResult::Error(error_msg));
                        }
                    }
                }
            }
            seed_words_result = seed_words_rx.recv() => {
                if let Some(res) = seed_words_result {
                    match res {
                        Ok(mnemonic) => {
                            app.backup_requires_restart = false;
                            app.mode = UiMode::BackupNewKeys {
                                mnemonic,
                                copied_to_clipboard: false,
                            };
                        }
                        Err(error_msg) => {
                            app.mode = UiMode::operation_result(OperationResult::Error(error_msg));
                        }
                    }
                }
            }
            notification = message_notification_rx.recv() => {
                if let Some(notification) = notification {
                    handle_message_notification(notification, &mut app);
                }
            }
            admin_chat_result = admin_chat_updates_rx.recv() => {
                if let Some(result) = admin_chat_result {
                    match result {
                        Ok(updates) => {
                            let admin_pk = app.admin_keys.as_ref().map(|k| k.public_key());
                            if let Err(e) = apply_admin_chat_updates(
                                &mut app,
                                updates,
                                admin_pk.as_ref(),
                                &pool,
                            )
                            .await
                            {
                                log::warn!("Failed to apply admin chat updates: {}", e);
                            }
                        }
                        Err(e) => {
                            log::warn!("Failed to fetch admin chat updates: {}", e);
                        }
                    }
                }
            }
            solver_dm = solver_dm_rx.recv() => {
                if let Some(dm) = solver_dm {
                    apply_live_dm(&mut app, dm);
                }
            }
            user_order_chat_result = user_order_chat_updates_rx.recv() => {
                if let Some(result) = user_order_chat_result {
                    match result {
                        Ok(updates) => {
                            apply_user_order_chat_updates(&mut app, updates);
                        }
                        Err(e) => {
                            log::warn!("Failed to fetch user order chat updates: {}", e);
                        }
                    }
                }
            }
            mostro_info_result = mostro_info_rx.recv() => {
                if let Some(res) = mostro_info_result {
                    let active_mostro = match current_mostro_pubkey.lock() {
                        Ok(pk) => *pk,
                        Err(_) => mostro_pubkey,
                    };
                    match res {
                        MostroInfoFetchResult::Ok { info, message } => {
                            // Drop late replies from a previous coordinator after a switch.
                            if info.pubkey.is_some_and(|pk| pk != active_mostro) {
                                log::warn!(
                                    "Ignoring Mostro instance info for a non-active pubkey (stale switch race)"
                                );
                                continue;
                            }
                            let old_transport = app.transport;
                            app.set_mostro_info(Some(*info));
                            if old_transport != app.transport {
                                log::warn!(
                                    "Mostro protocol transport changed {:?} -> {:?}; restarting DM listener",
                                    old_transport,
                                    app.transport
                                );
                                if let Err(e) = respawn_trade_dm_listener(
                                    &mut app,
                                    &client,
                                    active_mostro,
                                    &pool,
                                    &mut message_listener_handle,
                                    &message_notification_tx,
                                    &mut dm_subscription_tx,
                                    "Mostro info refresh",
                                )
                                .await
                                {
                                    log::error!(
                                        "Failed to restart DM listener after transport change: {e}"
                                    );
                                }
                            }
                            // Startup may have skipped UserInfo (or sent with zero PoW)
                            // when instance info was missing; retry once info lands.
                            if should_retry_own_reputation_after_mostro_info(
                                app.user_role == UserRole::User,
                                app.own_reputation.is_none(),
                                app.mostro_info.is_some(),
                            ) {
                                try_spawn_fetch_own_reputation(
                                    pool.clone(),
                                    client.clone(),
                                    active_mostro,
                                    app.mostro_info.clone(),
                                );
                            }
                            app.mode = crate::ui::UiMode::operation_result(
                                crate::ui::OperationResult::Info(message),
                            );
                        }
                        MostroInfoFetchResult::NotFound { message }
                        | MostroInfoFetchResult::Rejected { message } => {
                            // After a switch, do not keep the previous instance's name/fees
                            // when the new pubkey has no usable kind-38385 event.
                            app.clear_mostro_info_if_not_for(active_mostro);
                            app.mode = crate::ui::UiMode::operation_result(
                                crate::ui::OperationResult::Info(message),
                            );
                        }
                        MostroInfoFetchResult::FetchFailed { message } => {
                            app.mode = crate::ui::UiMode::operation_result(
                                crate::ui::OperationResult::Error(message),
                            );
                        }
                        MostroInfoFetchResult::Err(e) => {
                            app.set_mostro_info(None);
                            app.mode = crate::ui::UiMode::operation_result(
                                crate::ui::OperationResult::Error(e),
                            );
                        }
                    }
                }
            }
            maybe_event = events.next() => {
                // Handle errors in event stream
                let event = match maybe_event {
                    Some(Ok(event)) => event,
                    Some(Err(e)) => {
                        log::error!("Error reading event: {}", e);
                        continue;
                    }
                    None => {
                        // Event stream ended, exit gracefully
                        break;
                    }
                };

                match &event {
                    Event::FocusGained => {
                        app.terminal_alert.set_focus(true);
                        continue;
                    }
                    Event::FocusLost => {
                        app.terminal_alert.set_focus(false);
                        continue;
                    }
                    Event::Mouse(m) if matches!(m.kind, MouseEventKind::Moved) => {}
                    Event::Key(_) | Event::Mouse(_) | Event::Paste(_) => {
                        app.terminal_alert.note_input(std::time::Instant::now());
                    }
                    _ => {}
                }

                // Handle paste events (bracketed paste mode)
                if let Event::Paste(pasted_text) = event {
                    apply_pasted_text_to_active_input(&mut app, &pasted_text);
                    continue;
                }

                // Handle right-click paste when mouse capture is enabled.
                // Some terminals do not emit Event::Paste for mouse paste.
                if let Event::Mouse(mouse_event) = event {
                    if matches!(mouse_event.kind, MouseEventKind::Down(MouseButton::Right)) {
                        if let Ok(mut clipboard) = arboard::Clipboard::new() {
                            if let Ok(text) = clipboard.get_text() {
                                apply_pasted_text_to_active_input(&mut app, &text);
                            }
                        }
                    }
                    continue;
                }

                if handle_mouse_invoice_paste_fallback(&event, &mut app) {
                    continue;
                }


                // Handle key events
                if let Event::Key(key_event @ KeyEvent { kind: crossterm::event::KeyEventKind::Press, .. }) = event {
                    let admin_chat_keys_owned = admin_chat_keys_clone_for_role(&app);
                    let admin_chat_keys = admin_chat_keys_owned.as_ref();
                    match handle_key_event(
                        key_event,
                        &mut app,
                        &orders,
                        &disputes,
                        &pool,
                        &client,
                        mostro_pubkey,
                        &current_mostro_pubkey,
                        &order_result_tx,
                        &ln_address_result_tx,
                        &key_rotation_tx,
                        &seed_words_tx,
                        &mostro_info_tx,
                        &validate_range_amount,
                        admin_chat_keys,
                        Some(&save_attachment_tx),
                        Some(&send_order_attachment_tx),
                        &dm_subscription_tx,
                    ) {
                        Some(true) => {
                            let needs_chat_respawn =
                                app.pending_key_reload || app.pending_fetch_scheduler_reload;
                            if needs_chat_respawn {
                                apply_pending_runtime_reloads(
                                    &mut app,
                                    &mut client,
                                    &mut mostro_pubkey,
                                    &current_mostro_pubkey,
                                    &pool,
                                    &mut message_listener_handle,
                                    &message_notification_tx,
                                    &orders,
                                    &disputes,
                                    &mut order_task,
                                    &mut dispute_task,
                                    &mut dm_subscription_tx,
                                    settings,
                                )
                                .await;
                                // Reloads replace the client / run `unsubscribe_all`, dropping the
                                // chat subscription; respawn once the reload actually completed.
                                if !app.pending_key_reload && !app.pending_fetch_scheduler_reload {
                                    respawn_solver_dm_listener(&mut app, &client, &pool, &mut solver_dm_listener_handle, &solver_dm_tx).await;
                                    respawn_admin_protocol_dm_listener(
                                        &mut app,
                                        &client,
                                        mostro_pubkey,
                                        &pool,
                                        &mut admin_protocol_dm_listener_handle,
                                        &order_result_tx,
                                    )
                                    .await;
                                    if let Err(e) = respawn_chat_listener(
                                        &app,
                                        &client,
                                        &pool,
                                        &mut chat_listener_handle,
                                        &mut chat_router_cmd_tx,
                                        &admin_chat_updates_tx,
                                        &user_order_chat_updates_tx,
                                    )
                                    .await
                                    {
                                        log::error!(
                                            "Failed to respawn chat listener after reload: {e}"
                                        );
                                    }
                                }
                            }
                            if app.pending_admin_disputes_reload {
                                app.pending_admin_disputes_reload = false;
                                load_admin_disputes_at_startup(&pool, &mut app).await;
                                // Admin key or role changed: start the Serbero listener for
                                // the new key's inbox, or stop it outside admin mode.
                                respawn_solver_dm_listener(
                                    &mut app,
                                    &client,
                                    &pool,
                                    &mut solver_dm_listener_handle,
                                    &solver_dm_tx,
                                )
                                .await;
                                respawn_admin_protocol_dm_listener(
                                    &mut app,
                                    &client,
                                    mostro_pubkey,
                                    &pool,
                                    &mut admin_protocol_dm_listener_handle,
                                    &order_result_tx,
                                )
                                .await;
                            }
                        }
                        Some(false) => break,   // Exit requested (q key)
                        None => {
                            // Key not handled by handler - this shouldn't happen with current implementation
                            continue;
                        }
                    }
                }
            },
            _ = refresh_interval.tick() => {
                // Refresh the UI even if there is no input.
            }
        }

        // Ensure the selected order id is still on the book when the list changes.
        {
            let still_present = match orders.lock() {
                Ok(g) => {
                    if g.is_empty() {
                        app.selected_order_id = None;
                        true
                    } else if let Some(id) = app.selected_order_id {
                        g.iter().any(|o| o.id == Some(id))
                    } else {
                        true
                    }
                }
                Err(e) => {
                    let msg = format!(
                        "Mostrix encountered an internal error (poisoned orders lock: {e}). Please restart the app."
                    );
                    order_task.abort();
                    dispute_task.abort();
                    message_listener_handle.abort();
                    chat_listener_handle.abort();
                    if let Some(handle) = solver_dm_listener_handle.take() {
                        handle.abort();
                    }
                    if let Some(handle) = admin_protocol_dm_listener_handle.take() {
                        handle.abort();
                    }
                    app.fatal_exit_on_close = true;
                    app.mode = UiMode::operation_result(OperationResult::Error(msg));
                    true
                }
            };
            if !still_present {
                app.selected_order_id = None;
            }
        }

        // Ensure Pending dispute selection stays valid when the list changes.
        {
            let disputes_lock = match disputes.lock() {
                Ok(g) => g,
                Err(e) => {
                    let msg = format!(
                        "Mostrix encountered an internal error (poisoned disputes lock: {e}). Please restart the app."
                    );
                    order_task.abort();
                    dispute_task.abort();
                    message_listener_handle.abort();
                    chat_listener_handle.abort();
                    if let Some(handle) = solver_dm_listener_handle.take() {
                        handle.abort();
                    }
                    if let Some(handle) = admin_protocol_dm_listener_handle.take() {
                        handle.abort();
                    }
                    app.fatal_exit_on_close = true;
                    app.mode = UiMode::operation_result(OperationResult::Error(msg));
                    continue;
                }
            };
            crate::ui::helpers::clamp_pending_dispute_selection(&mut app, &disputes_lock);
            if app.user_role == UserRole::Admin {
                let displayed_before =
                    crate::ui::helpers::selected_filtered_dispute(&app).map(|d| d.dispute_id);
                let closed =
                    crate::util::order_utils::apply_terminal_relay_statuses_to_admin_disputes(
                        &mut app.admin_disputes_in_progress,
                        &disputes_lock,
                    );
                crate::ui::helpers::retain_closed_displayed_dispute(
                    &mut app,
                    displayed_before.as_deref(),
                    &closed,
                );
                let admin_keys = admin_chat_keys_clone_for_role(&app);
                for dispute_id in closed {
                    untrack_dispute_chat_parties(&dispute_id);
                    if let Some(admin_keys) = admin_keys.as_ref() {
                        crate::util::watchdog::spawn_unwatch(&client, admin_keys, &dispute_id);
                    }
                    // Kind-38386 fallback when the Mostro→solver DM was missed.
                    crate::util::admin_protocol_dms::notify_admin_if_users_closed_dispute(
                        &mut app,
                        &dispute_id,
                    );
                }
            }
        }

        // Process async completions before draw so popups appear without extra keypresses.
        let current_settings =
            crate::settings::load_settings_from_disk().unwrap_or_else(|_| settings.clone());
        drain_save_attachment_queue(&mut save_attachment_rx, &order_result_tx);
        drain_send_order_attachment_queue(
            &mut send_order_attachment_rx,
            &client,
            &pool,
            &current_settings,
            &app.mostro_info,
            &order_result_tx,
        );
        drain_order_result_queue(
            &mut order_result_rx,
            &pool,
            &mut app,
            &client,
            mostro_pubkey,
            &message_notification_tx,
            &order_result_tx,
        )
        .await;

        // Expire transient UI timers/toasts before rendering.
        expire_attachment_toast(&mut app);

        // Status bar text - 3 separate lines
        // Reload settings from disk so newly added relays are reflected immediately.
        let current_settings =
            crate::settings::load_settings_from_disk().unwrap_or_else(|_| settings.clone());
        let relays_str = current_settings.relays.join(" - ");
        // Mostro instance currencies string
        let mostro_instance_currencies = match app.mostro_info.as_ref() {
            Some(info) if !info.fiat_currencies_accepted.is_empty() => {
                info.fiat_currencies_accepted.join(", ")
            }
            _ => "All (from Mostro instance)".to_string(),
        };
        // Currencies filters string (settings allow-list; Order book Shift+F/X
        // hints live only in the Orders filter bar so long currency lists are
        // not truncated by a duplicate shortcut strip).
        let currencies_filter_str = match current_settings.currencies_filter.is_empty() {
            true => "All currencies are accepted".to_string(),
            false => current_settings.currencies_filter.join(", "),
        };
        // Mostro instance name from the kind-38385 `y` tag.
        let mostro_alias = match app.mostro_info.as_ref() {
            Some(info) => info.name.as_deref().unwrap_or("unknown").to_string(),
            None => "unknown".to_string(),
        };
        let reputation_segment = status_bar_reputation_segment(
            app.user_role == UserRole::User,
            app.own_reputation.as_ref(),
        );
        let status_lines = vec![
            format!(
                "🧌 Mostro name: {}{} | Pubkey: {}",
                mostro_alias, reputation_segment, &current_settings.mostro_pubkey
            ),
            format!("🔗 Relays: {}", relays_str),
            format!(
                "💱 Currencies: {} - Filters: {}",
                mostro_instance_currencies, currencies_filter_str
            ),
        ];
        app.terminal_alert
            .set_enabled(current_settings.notifications_enabled);
        app.terminal_alert
            .set_desktop_enabled(current_settings.notification_desktop);
        app.terminal_alert
            .set_sound_enabled(current_settings.notification_sound);
        app.terminal_alert
            .set_preview_enabled(current_settings.notification_preview);
        terminal.draw(|f| ui_draw(f, &mut app, &orders, &disputes, Some(&status_lines)))?;
        if let Err(e) = app
            .terminal_alert
            .flush(terminal.backend_mut(), std::time::Instant::now())
        {
            log::debug!("Failed to write terminal alert: {e}");
        }
        if let Some(kind) = app.terminal_alert.take_sound_request() {
            crate::util::alert_sound::play_alert_sound(kind);
        }
        if let Some((kind, body)) = app.terminal_alert.take_desktop_request() {
            crate::util::desktop_notify::notify_external(kind, body);
        }
    }

    // Restore terminal to its original state.
    // Keyboard enhancement is popped by `_keyboard_enhancement` Drop (even if
    // `disable_raw_mode` fails inside `leave`).
    terminal::leave(&mut terminal)?;

    Ok(())
}

#[cfg(test)]
mod own_reputation_refresh_tests {
    use super::*;

    #[tokio::test]
    async fn delayed_refresh_reenters_main_loop_as_immediate_request() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        schedule_own_reputation_refresh_request(tx, Duration::from_millis(10));
        let result = tokio::time::timeout(Duration::from_secs(2), rx.recv())
            .await
            .expect("request before timeout")
            .expect("channel open");
        assert!(matches!(
            result,
            OperationResult::OwnReputationRefreshRequested { delayed: false }
        ));
    }
}

#[cfg(test)]
mod paste_routing_tests {
    #[test]
    fn chat_copy_post_copy_paste_rearms_enter_without_changing_input_layer() {
        use crate::ui::key_handler::chat_copy;
        use crate::ui::UserChatChannel;
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        for channel in [UserChatChannel::Peer, UserChatChannel::Solver] {
            let mut app = chat_copy::tests::app_with_order_messages(channel);
            app.order_chat_input_enabled = true;
            chat_copy::handle_key_with(
                &mut app,
                &KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL),
                |_| false,
            );
            let enter = KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE);
            chat_copy::handle_key_with(&mut app, &enter, |_| true);
            super::apply_pasted_text_to_active_input(&mut app, "");
            assert!(chat_copy::handle_key_with(&mut app, &enter, |_| panic!(
                "must not copy again"
            )));
            super::apply_pasted_text_to_active_input(&mut app, " pasted");
            assert_eq!(app.order_chat_input, "draft\n  untouched pasted");
            assert!(app.order_chat_input_enabled);
            assert_eq!(
                app.order_chat_draft_owner,
                Some((uuid::Uuid::nil(), channel))
            );
            assert!(!chat_copy::handle_key_with(&mut app, &enter, |_| false));
        }
    }

    #[test]
    fn chat_copy_matrix_blocks_paste_during_selection_and_pending_cancellation() {
        use crate::ui::key_handler::chat_copy;
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        for enabled in [false, true] {
            for mut app in chat_copy::tests::copy_views() {
                app.admin_chat_input_enabled = enabled;
                app.order_chat_input_enabled = enabled;
                let inputs = (
                    app.admin_chat_input.clone(),
                    app.order_chat_input.clone(),
                    app.observer_shared_key_input.clone(),
                    app.order_chat_draft_owner,
                );
                chat_copy::handle_key_with(
                    &mut app,
                    &KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL),
                    |_| panic!("selection must not copy"),
                );
                super::apply_pasted_text_to_active_input(&mut app, "ignored\n");
                assert_eq!(
                    (
                        &app.admin_chat_input,
                        &app.order_chat_input,
                        &app.observer_shared_key_input,
                        app.order_chat_draft_owner
                    ),
                    (&inputs.0, &inputs.1, &inputs.2, inputs.3)
                );
                app.admin_dispute_chats.clear();
                app.order_chats.clear();
                app.user_dispute_chats.clear();
                app.solver_dms.clear();
                app.observer_messages.clear();
                chat_copy::validate_selection(&mut app);
                assert!(app.chat_copy_session.is_none());
                assert!(app.chat_copy_cancelled);
                super::apply_pasted_text_to_active_input(&mut app, "still ignored\n");
                assert_eq!(
                    (
                        app.admin_chat_input,
                        app.order_chat_input,
                        app.observer_shared_key_input,
                        app.order_chat_draft_owner
                    ),
                    inputs
                );
            }
        }
    }

    #[test]
    fn observer_copy_blocks_paste_and_restores_shared_key_input() {
        use crate::ui::key_handler::chat_copy;
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut app = chat_copy::tests::app_with_observer_messages();
        chat_copy::handle_key_with(
            &mut app,
            &KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL),
            |_| false,
        );
        super::apply_pasted_text_to_active_input(&mut app, "bb\n");
        assert_eq!(app.observer_shared_key_input, "a".repeat(64));
        chat_copy::handle_key_with(
            &mut app,
            &KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE),
            |_| false,
        );
        super::apply_pasted_text_to_active_input(&mut app, "bb\n");
        assert_eq!(
            app.observer_shared_key_input,
            format!("{}bb", "a".repeat(64))
        );
    }

    #[test]
    fn my_trades_copy_blocks_paste_and_resumes_original_draft() {
        use crate::ui::key_handler::chat_copy;
        use crate::ui::UserChatChannel;
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        for channel in [UserChatChannel::Peer, UserChatChannel::Solver] {
            let mut app = chat_copy::tests::app_with_order_messages(channel);
            app.order_chat_input_enabled = true;
            chat_copy::handle_key_with(
                &mut app,
                &KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL),
                |_| false,
            );
            super::apply_pasted_text_to_active_input(&mut app, "ignored");
            assert_eq!(app.order_chat_input, "draft\n  untouched");
            chat_copy::handle_key_with(
                &mut app,
                &KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE),
                |_| false,
            );
            super::apply_pasted_text_to_active_input(&mut app, " pasted");
            assert_eq!(app.order_chat_input, "draft\n  untouched pasted");
            assert_eq!(
                app.order_chat_draft_owner,
                Some((uuid::Uuid::nil(), channel))
            );
        }
    }

    #[test]
    fn chat_copy_blocks_bracketed_and_mouse_paste_without_changing_draft() {
        use crate::ui::key_handler::chat_copy;
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut app = chat_copy::tests::app_with_messages();
        chat_copy::handle_key_with(
            &mut app,
            &KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL),
            |_| panic!("entry must not write clipboard"),
        );
        super::apply_pasted_text_to_active_input(&mut app, "replacement\n");
        assert_eq!(app.admin_chat_input, "draft\n  untouched");
        chat_copy::handle_key_with(
            &mut app,
            &KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE),
            |_| false,
        );
        super::apply_pasted_text_to_active_input(&mut app, "paste\n");
        assert_eq!(app.admin_chat_input, "draft\n  untouchedpaste\n");
    }

    use super::*;
    use crate::ui::{KeyInputState, UserRole};

    fn focused_key_input(value: &str) -> KeyInputState {
        KeyInputState {
            key_input: value.to_string(),
            focused: true,
            just_pasted: false,
        }
    }

    #[test]
    fn bracketed_paste_fills_mostro_pubkey_input() {
        let mut app = AppState::new(UserRole::User);
        app.mode = UiMode::AddMostroPubkey(focused_key_input(""));

        apply_pasted_text_to_active_input(&mut app, "npub1abc\n");

        match app.mode {
            UiMode::AddMostroPubkey(ks) => {
                assert_eq!(ks.key_input, "npub1abc");
                assert!(
                    !ks.just_pasted,
                    "Enter must submit on first press after paste"
                );
            }
            other => panic!("unexpected mode: {other:?}"),
        }
    }

    #[test]
    fn bracketed_paste_fills_relay_and_currency_inputs() {
        let mut app = AppState::new(UserRole::User);
        app.mode = UiMode::AddRelay(focused_key_input("wss://"));
        apply_pasted_text_to_active_input(&mut app, "relay.example");
        match &app.mode {
            UiMode::AddRelay(ks) => assert_eq!(ks.key_input, "wss://relay.example"),
            other => panic!("unexpected mode: {other:?}"),
        }

        app.mode = UiMode::AddCurrency(focused_key_input(""));
        apply_pasted_text_to_active_input(&mut app, "usd");
        match &app.mode {
            UiMode::AddCurrency(ks) => assert_eq!(ks.key_input, "usd"),
            other => panic!("unexpected mode: {other:?}"),
        }
    }

    #[test]
    fn bracketed_paste_normalizes_multiline_seed_and_replaces_field() {
        let mut app = AppState::new(UserRole::User);
        app.mode = UiMode::ImportSeedWords(focused_key_input("partial"));

        apply_pasted_text_to_active_input(
            &mut app,
            "abandon abandon abandon\nabandon abandon abandon\nabandon abandon abandon abandon abandon about",
        );

        match app.mode {
            UiMode::ImportSeedWords(ks) => {
                assert_eq!(
                    ks.key_input,
                    "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about"
                );
                assert!(!ks.just_pasted);
            }
            other => panic!("unexpected mode: {other:?}"),
        }
    }

    #[test]
    fn bracketed_paste_ignored_when_input_not_focused() {
        let mut app = AppState::new(UserRole::User);
        let mut ks = focused_key_input("keep");
        ks.focused = false;
        app.mode = UiMode::AddMostroPubkey(ks);

        apply_pasted_text_to_active_input(&mut app, "dropped");

        match &app.mode {
            UiMode::AddMostroPubkey(ks) => {
                assert_eq!(ks.key_input, "keep");
                assert!(!ks.just_pasted);
            }
            other => panic!("unexpected mode: {other:?}"),
        }
    }

    #[test]
    fn bracketed_paste_fills_my_trades_insert_composer() {
        use crate::ui::helpers::OrderChatListItem;
        use mostro_core::prelude::Status;

        let mut app = AppState::new(UserRole::User);
        app.active_tab = crate::ui::Tab::User(crate::ui::UserTab::MyTrades);
        app.mode = UiMode::UserMode(crate::ui::UserMode::Normal);
        app.order_chat_input_enabled = true;
        let order_id = uuid::Uuid::new_v4();
        app.my_trades_maker_book.push(OrderChatListItem {
            order_id: order_id.to_string(),
            status: Some(Status::Active),
            amount: Some(1),
            fiat: Some((1, "USD".to_string())),
            trade_index: Some(1),
            payment_method: Some("cash".to_string()),
            premium: Some(0),
            buyer_trade_pubkey: None,
            seller_trade_pubkey: None,
            buyer_reputation: None,
            seller_reputation: None,
            solver_pubkey: None,
            dispute_id: None,
        });
        app.selected_order_chat_idx = 0;
        app.order_chat_input = "hi ".to_string();
        app.order_chat_draft_owner = Some((order_id, crate::ui::UserChatChannel::Peer));

        apply_pasted_text_to_active_input(&mut app, "peer\n");

        assert_eq!(app.order_chat_input, "hi peer\n");
    }

    #[test]
    fn bracketed_paste_ignored_on_my_trades_command_layer() {
        let mut app = AppState::new(UserRole::User);
        app.active_tab = crate::ui::Tab::User(crate::ui::UserTab::MyTrades);
        app.mode = UiMode::UserMode(crate::ui::UserMode::Normal);
        assert!(!app.order_chat_input_enabled);

        apply_pasted_text_to_active_input(&mut app, "nope");

        assert!(app.order_chat_input.is_empty());
    }
}

#[cfg(test)]
mod apply_order_result_tests {
    use super::requires_db_projection_resync;
    use crate::ui::OperationResult;

    #[test]
    fn db_rewriting_results_trigger_the_startup_resync() {
        // Regression: restore rewrites SQLite from a background task; without
        // the resync the recovered orders stay invisible until app restart.
        assert!(requires_db_projection_resync(
            &OperationResult::SessionRestored {
                message: String::new()
            }
        ));
        // A single-order refresh merges only its own rows instead: the full
        // resync would clobber other orders' live actions.
        assert!(!requires_db_projection_resync(
            &OperationResult::OrdersRefreshed {
                message: String::new(),
                order_ids: vec![uuid::Uuid::new_v4()],
            }
        ));
        assert!(requires_db_projection_resync(
            &OperationResult::OrderHistoryDeleted {
                deleted_order_ids: vec![],
                message: String::new()
            }
        ));
        assert!(!requires_db_projection_resync(&OperationResult::Info(
            String::new()
        )));
    }
}
