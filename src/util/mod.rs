pub mod admin_protocol_dms;
pub mod alert_sound;
pub mod blossom;
pub mod chat_listener;
pub mod chat_security;
pub mod chat_utils;
pub mod db_utils;
pub mod desktop_notify;
pub mod dm_utils;
pub mod fatal;
pub mod file_validation;
pub mod filters;
pub mod ln_address;
pub mod mostro_info;
pub mod network;
pub mod order_utils;
pub mod push;
pub mod send_attachment;
pub mod session_wipe;
pub mod solver_dms;
pub mod supervised_listener;
pub mod sync_trade_index;
pub mod sync_user_info;
pub mod types;
pub mod watchdog;

// Re-export commonly used items
pub use crate::ui::helpers::PreparedOrderChatAttachment;
pub use blossom::{
    blossom_url_to_https, decrypt_blob, encrypt_blob, fetch_blob, save_attachment_to_disk,
    spawn_save_attachment, upload_blob_with_retry, BLOSSOM_MAX_BLOB_SIZE, DEFAULT_BLOSSOM_SERVERS,
};
pub use chat_listener::{
    listen_for_chat_messages, set_chat_router_cmd_tx, track_dispute_chat, track_order_chat,
    track_user_dispute_chat, untrack_dispute_chat, untrack_dispute_chat_parties,
    untrack_order_chat, untrack_user_dispute_chat, ChatKeyId, ChatRouterCmd,
};
pub use chat_utils::send_admin_chat_message_via_shared_key;
pub use db_utils::save_order;
pub use dm_utils::{
    apply_own_reputation_update_if_current, handle_message_notification, handle_operation_result,
    hydrate_startup_active_order_dm_state, listen_for_order_messages, parse_dm_events,
    replay_active_trade_dms, seed_admin_chat_last_seen, send_dm, send_track_order_cmd,
    set_dm_router_cmd_tx, set_order_result_tx, try_notify_my_trades_maker_book_changed,
    try_request_own_reputation_refresh, try_spawn_fetch_own_reputation,
    unsubscribe_dm_listener_subscriptions, wait_for_dm, OrderDmSubscriptionCmd, StartupDmHydration,
    TradeDmReplaySummary, FETCH_EVENTS_TIMEOUT, WAIT_FOR_DM_CANCELED_MSG, WAIT_FOR_DM_TIMEOUT_MSG,
};
pub use fatal::{
    fatal_requested, install_background_panic_hook, next_backoff_secs, request_fatal_restart,
    set_fatal_error_tx, supervise_critical_task, FatalNotify,
};
pub use file_validation::{
    attachment_extension_allowed, validate_attachment_file, AttachmentFileClass,
    ValidatedAttachment, ATTACHMENT_ALLOWED_EXTENSIONS,
};
pub use filters::{
    create_filter, create_mostro_list_fetch_filter, filter_protocol_dm_from_mostro,
    MOSTRO_LIST_FETCH_EVENT_LIMIT,
};
pub use mostro_core::prelude::{unwrap_incoming, wrap_message_with, Transport};
pub use mostro_info::{
    fetch_mostro_instance_info, fetch_mostro_instance_info_from_settings, format_instance_info_age,
    instance_bonds_enabled, instance_info_event_is_authentic, mostro_info_from_authenticated_event,
    mostro_info_from_tags, nostr_pow_from_instance, select_authentic_instance_info_event,
    transport_from_instance, MostroInstanceInfo, MostroInstanceInfoFetch,
    MOSTRO_INSTANCE_INFO_KIND,
};
pub use network::{
    any_relay_reachable, connect_and_wait_for_relay, connect_client_safely, connected_relay_urls,
    fetch_events_connected_only,
};
pub use order_utils::{
    execute_restore_session, fetch_events_list, get_disputes, get_orders,
    restore_completion_result, send_new_order, take_order,
};
pub use push::{
    configured_server_url, notify_allowed, wake_recipient, wake_recipient_via_settings, wake_target,
};
pub use send_attachment::{
    blossom_servers_from_settings, send_prepared_order_chat_attachment,
    spawn_send_order_chat_attachment, SendOrderAttachmentJob,
};
pub use session_wipe::{clear_local_session_state, import_seed_and_wipe_session};
pub use supervised_listener::{spawn_supervised_chat_listener, spawn_supervised_trade_dm_listener};
pub use sync_trade_index::{
    effective_last_trade_index, fetch_last_trade_index_from_mostro,
    sync_trade_index_from_mostro_and_persist, LastTradeIndexSync,
};
pub use sync_user_info::{
    fetch_user_info_from_mostro, should_fetch_own_reputation_at_startup,
    should_refresh_own_reputation_after_action, should_retry_own_reputation_after_mostro_info,
    spawn_fetch_user_info, OWN_REPUTATION_REFRESH_AFTER_SUCCESS_DELAY,
};
pub use types::{
    get_cant_do_description, is_invalid_trade_index_error, Event, ListKind, MostroCantDoError,
};
