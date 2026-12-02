use std::collections::{BTreeMap, HashMap, HashSet};

use std::sync::{Arc, Mutex};
use std::time::Instant;
use uuid::Uuid;

use mostro_core::prelude::{Action, Transport, UserInfo};
use ratatui::widgets::TableState;
use zeroize::{Zeroize, Zeroizing};

use crate::models::AdminDispute;
use crate::ui::admin_state::AdminMode;
use crate::ui::chat::{
    AdminChatLastSeen, ChatParty, DisputeChatMessage, DisputeFilter, OrderChatLastSeen,
    UserChatChannel, UserOrderChatMessage,
};
use crate::ui::helpers::OrderChatListItem;
use crate::ui::key_handler::chat_copy::{ChatCopyFeedback, ChatCopySession};
use crate::ui::navigation::{AdminTab, Tab, UserRole};
use crate::ui::order_info_popup::FinalizationOrderCheck;
use crate::ui::orders::{
    BuyerInvoicePreference, FormState, InvoiceInputState, KeyInputState, MessageNotification,
    MessageViewState, OperationResult, OrderBookFilterState, OrderBookFilters, OrderBookSort,
    OrderChatStaticHeader, OrderMessage, RatingOrderState,
};
use crate::ui::terminal_alert::TerminalAlertState;
use crate::ui::user_state::UserMode;
use crate::util::MostroInstanceInfo;
use nostr_sdk::prelude::{Keys, PublicKey};

#[derive(Debug)]
pub enum UiMode {
    // Shared modes (available to both user and admin)
    Normal,
    ViewingMessage(MessageViewState), // Simple message popup with yes/no options
    /// Rate the trade counterparty (1–5); Mostro resolves peer from order id.
    RatingOrder(RatingOrderState),
    NewMessageNotification(MessageNotification, Action, InvoiceInputState), // Popup for new message with invoice input state
    OperationResult(Box<OperationResult>), // Show operation result (success or error)
    HelpPopup(Tab, Box<UiMode>), // Context-aware shortcuts (Ctrl+H); 2nd = mode to restore on close
    /// Full descriptions for every Settings menu item (Shift+H on Settings); 2nd = mode to restore on close
    SettingsInstructionsPopup(UserRole, Box<UiMode>),
    /// My Trades Ctrl+K trade-action list; Esc restores `previous_mode`.
    /// `order_id` is pinned at open so sidebar rebuilds cannot retarget money actions.
    /// Letter keys move the highlight only; Enter confirms.
    TradeActionsPopup {
        selected_index: usize,
        order_id: uuid::Uuid,
        previous_mode: Box<UiMode>,
    },
    /// Disputes in Progress Ctrl+K action list; Esc restores `previous_mode`.
    /// `dispute_id` is pinned at open so list refreshes cannot retarget Resolve/Remove.
    /// Letter keys move the highlight only; Enter confirms.
    DisputeActionsPopup {
        selected_index: usize,
        dispute_id: Option<String>,
        previous_mode: Box<UiMode>,
    },
    /// Observer Ctrl+K action list; Esc restores `previous_mode`.
    /// Letter keys move the highlight only; Enter confirms (so `L` cannot wipe alone).
    ObserverActionsPopup {
        selected_index: usize,
        previous_mode: Box<UiMode>,
    },
    /// Save attachment popup: list index of selected attachment (Ctrl+S in dispute chat).
    SaveAttachmentPopup(usize),
    /// Observer save attachment popup: list index of selected attachment (Ctrl+S in observer tab).
    ObserverSaveAttachmentPopup(usize),
    /// User order chat save attachment popup: pinned order id + list index (Ctrl+S on My Trades tab).
    UserSaveAttachmentPopup(String, usize),
    /// User order chat send attachment file picker: pinned order id (Ctrl+O on My Trades tab).
    UserSendAttachmentPicker(String),
    /// Settings: enter Mostro pubkey (`npub` or hex) — legacy free-text path.
    AddMostroPubkey(KeyInputState),
    /// Settings: pick a trusted Mostro instance or type a custom pubkey.
    SelectMostroInstance(crate::ui::mostro_instances::MostroInstancePicker),
    /// Settings: confirm Mostro pubkey (hex string, Yes/No).
    ConfirmMostroPubkey(String, bool),
    AddRelay(KeyInputState),
    ConfirmRelay(String, bool), // (relay_string, selected_button: true=Yes, false=No)
    /// Settings: pick a relay to remove (list index into the snapshot of
    /// configured relays taken when the picker opened — no per-frame disk reads).
    RemoveRelay(usize, Vec<String>),
    /// Settings → Background Alerts submenu; selected row index.
    AlertSettings(usize),
    /// Settings: confirm removing a relay (relay_url, picker index to restore
    /// on cancel, selected_button).
    ConfirmRemoveRelay(String, usize, bool),
    /// Settings: confirm restoring the built-in default relays (selected_button).
    ConfirmRestoreDefaultRelays(bool),
    /// Settings: enter a Blossom server HTTPS base.
    AddBlossomServer(KeyInputState),
    /// Settings (admin): enter the mostro-watchdog key to link.
    LinkWatchdogKey(KeyInputState),
    /// Settings (admin): enter the `/link` code for the watchdog (hex key).
    LinkWatchdogCode(String, KeyInputState),
    /// Settings: confirm adding a Blossom server (url, selected_button).
    ConfirmBlossomServer(String, bool),
    /// Settings: pick a Blossom server to remove (snapshot taken at open).
    RemoveBlossomServer(usize, Vec<String>),
    /// Settings: confirm removing a Blossom server (url, picker index, selected_button).
    ConfirmRemoveBlossomServer(String, usize, bool),
    /// Settings: confirm restoring the built-in default Blossom servers.
    ConfirmRestoreDefaultBlossomServers(bool),
    /// User-mode Settings: buyer Lightning address (`user@domain.com`).
    AddLnAddress(KeyInputState),
    ConfirmLnAddress(String, bool), // (address, selected_button)
    /// User-mode Settings: clear saved buyer Lightning address.
    ConfirmClearLnAddress(bool),
    /// Before AddInvoice: ask whether to use the saved buyer Lightning address from settings.
    ConfirmSavedLnAddressForInvoice(MessageNotification, bool), // selected_button: true = Yes
    AddCurrency(KeyInputState),
    ConfirmCurrency(String, bool), // (currency_string, selected_button: true=Yes, false=No)
    ConfirmClearCurrencies(bool),  // (selected_button: true=Yes, false=No)
    /// Orders tab local filters. Enter applies, Esc cancels.
    OrderFilters(OrderBookFilterState),
    ConfirmDeleteHistoryOrder(uuid::Uuid, bool), // (order_id, selected_button)
    ConfirmBulkDeleteHistory(bool),              // (selected_button)
    /// User Settings: ask Mostro to restore this identity's orders and disputes.
    ConfirmRestoreSession(bool), // (selected_button: true=Yes, false=No)
    ConfirmExit(bool),                           // (selected_button: true=Yes, false=No)

    // Generate new keys flow (Settings tab)
    ConfirmGenerateNewKeys(bool), // (selected_button: true=Yes, false=No)
    /// Seed words display (View Seed Words / Generate New Keys backup).
    /// `copied_to_clipboard` drives the same "Press C to copy" UX as PayInvoice.
    BackupNewKeys {
        mnemonic: Zeroizing<String>,
        copied_to_clipboard: bool,
    },

    /// User Settings: paste/type BIP-39 words to import an identity from another client.
    ImportSeedWords(KeyInputState),
    /// Confirm destructive wipe + import (mnemonic held until Yes/No; cleared on clone).
    ConfirmImportSeed(Zeroizing<String>, bool), // (mnemonic, selected_button: true=Yes)
    /// Mostro rejected a command with invalid trade index — sync from daemon and retry.
    ConfirmTradeIndexSync(
        crate::ui::pending_trade_index_retry::PendingTradeIndexRetry,
        bool,
    ), // (retry payload, selected_button: true=Sync&Retry)

    // User-specific modes
    UserMode(UserMode),

    // Admin-specific modes
    AdminMode(AdminMode),
}

impl UiMode {
    pub fn operation_result(result: OperationResult) -> Self {
        Self::OperationResult(Box::new(result))
    }

    /// Default interactive mode after startup or role switch.
    pub fn default_for_role(user_role: UserRole) -> Self {
        match user_role {
            UserRole::User => UiMode::UserMode(UserMode::Normal),
            UserRole::Admin => UiMode::AdminMode(AdminMode::Normal),
        }
    }

    /// Whether My Trades chat input, Ctrl+S, and scroll shortcuts should be active.
    #[must_use]
    pub fn user_my_trades_interactive(&self) -> bool {
        matches!(self, UiMode::Normal | UiMode::UserMode(UserMode::Normal))
    }
}

impl Clone for UiMode {
    fn clone(&self) -> Self {
        match self {
            UiMode::Normal => UiMode::Normal,
            UiMode::ViewingMessage(view_state) => UiMode::ViewingMessage(view_state.clone()),
            UiMode::RatingOrder(state) => UiMode::RatingOrder(state.clone()),
            UiMode::NewMessageNotification(notification, action, invoice_state) => {
                UiMode::NewMessageNotification(
                    notification.clone(),
                    action.clone(),
                    invoice_state.clone(),
                )
            }
            UiMode::OperationResult(result) => {
                UiMode::OperationResult(Box::new((**result).clone()))
            }
            UiMode::HelpPopup(tab, previous_mode) => {
                UiMode::HelpPopup(*tab, Box::new((**previous_mode).clone()))
            }
            UiMode::SettingsInstructionsPopup(role, previous_mode) => {
                UiMode::SettingsInstructionsPopup(*role, Box::new((**previous_mode).clone()))
            }
            UiMode::TradeActionsPopup {
                selected_index,
                order_id,
                previous_mode,
            } => UiMode::TradeActionsPopup {
                selected_index: *selected_index,
                order_id: *order_id,
                previous_mode: Box::new((**previous_mode).clone()),
            },
            UiMode::DisputeActionsPopup {
                selected_index,
                dispute_id,
                previous_mode,
            } => UiMode::DisputeActionsPopup {
                selected_index: *selected_index,
                dispute_id: dispute_id.clone(),
                previous_mode: Box::new((**previous_mode).clone()),
            },
            UiMode::ObserverActionsPopup {
                selected_index,
                previous_mode,
            } => UiMode::ObserverActionsPopup {
                selected_index: *selected_index,
                previous_mode: Box::new((**previous_mode).clone()),
            },
            UiMode::SaveAttachmentPopup(idx) => UiMode::SaveAttachmentPopup(*idx),
            UiMode::ObserverSaveAttachmentPopup(idx) => UiMode::ObserverSaveAttachmentPopup(*idx),
            UiMode::UserSaveAttachmentPopup(order_id, idx) => {
                UiMode::UserSaveAttachmentPopup(order_id.clone(), *idx)
            }
            UiMode::UserSendAttachmentPicker(order_id) => {
                UiMode::UserSendAttachmentPicker(order_id.clone())
            }
            UiMode::AddMostroPubkey(state) => UiMode::AddMostroPubkey(state.clone()),
            UiMode::SelectMostroInstance(state) => UiMode::SelectMostroInstance(state.clone()),
            UiMode::ConfirmMostroPubkey(key, selected) => {
                UiMode::ConfirmMostroPubkey(key.clone(), *selected)
            }
            UiMode::AddRelay(state) => UiMode::AddRelay(state.clone()),
            UiMode::ConfirmRelay(relay, selected) => UiMode::ConfirmRelay(relay.clone(), *selected),
            UiMode::RemoveRelay(idx, relays) => UiMode::RemoveRelay(*idx, relays.clone()),
            UiMode::AlertSettings(idx) => UiMode::AlertSettings(*idx),
            UiMode::ConfirmRemoveRelay(relay, idx, selected) => {
                UiMode::ConfirmRemoveRelay(relay.clone(), *idx, *selected)
            }
            UiMode::ConfirmRestoreDefaultRelays(selected) => {
                UiMode::ConfirmRestoreDefaultRelays(*selected)
            }
            UiMode::AddBlossomServer(state) => UiMode::AddBlossomServer(state.clone()),
            UiMode::LinkWatchdogKey(state) => UiMode::LinkWatchdogKey(state.clone()),
            UiMode::LinkWatchdogCode(watchdog, state) => {
                UiMode::LinkWatchdogCode(watchdog.clone(), state.clone())
            }
            UiMode::ConfirmBlossomServer(url, selected) => {
                UiMode::ConfirmBlossomServer(url.clone(), *selected)
            }
            UiMode::RemoveBlossomServer(idx, servers) => {
                UiMode::RemoveBlossomServer(*idx, servers.clone())
            }
            UiMode::ConfirmRemoveBlossomServer(url, idx, selected) => {
                UiMode::ConfirmRemoveBlossomServer(url.clone(), *idx, *selected)
            }
            UiMode::ConfirmRestoreDefaultBlossomServers(selected) => {
                UiMode::ConfirmRestoreDefaultBlossomServers(*selected)
            }
            UiMode::AddLnAddress(state) => UiMode::AddLnAddress(state.clone()),
            UiMode::ConfirmLnAddress(addr, selected) => {
                UiMode::ConfirmLnAddress(addr.clone(), *selected)
            }
            UiMode::ConfirmClearLnAddress(selected) => UiMode::ConfirmClearLnAddress(*selected),
            UiMode::ConfirmSavedLnAddressForInvoice(notification, selected) => {
                UiMode::ConfirmSavedLnAddressForInvoice(notification.clone(), *selected)
            }
            UiMode::AddCurrency(state) => UiMode::AddCurrency(state.clone()),
            UiMode::ConfirmCurrency(currency, selected) => {
                UiMode::ConfirmCurrency(currency.clone(), *selected)
            }
            UiMode::ConfirmClearCurrencies(selected) => UiMode::ConfirmClearCurrencies(*selected),
            UiMode::OrderFilters(state) => UiMode::OrderFilters(state.clone()),
            UiMode::ConfirmDeleteHistoryOrder(order_id, selected) => {
                UiMode::ConfirmDeleteHistoryOrder(*order_id, *selected)
            }
            UiMode::ConfirmBulkDeleteHistory(selected) => {
                UiMode::ConfirmBulkDeleteHistory(*selected)
            }
            UiMode::ConfirmRestoreSession(selected) => UiMode::ConfirmRestoreSession(*selected),
            UiMode::ConfirmExit(selected) => UiMode::ConfirmExit(*selected),
            UiMode::ConfirmGenerateNewKeys(selected) => UiMode::ConfirmGenerateNewKeys(*selected),
            // Clamp cloning of secret mnemonic to avoid duplicating sensitive seed words.
            UiMode::BackupNewKeys { .. } => UiMode::BackupNewKeys {
                mnemonic: Zeroizing::new(String::new()),
                copied_to_clipboard: false,
            },
            UiMode::ImportSeedWords(state) => UiMode::ImportSeedWords(state.clone()),
            UiMode::ConfirmImportSeed(_, selected) => {
                UiMode::ConfirmImportSeed(Zeroizing::new(String::new()), *selected)
            }
            UiMode::ConfirmTradeIndexSync(retry, selected) => {
                UiMode::ConfirmTradeIndexSync(retry.clone(), *selected)
            }
            UiMode::UserMode(mode) => UiMode::UserMode(mode.clone()),
            UiMode::AdminMode(mode) => UiMode::AdminMode(mode.clone()),
        }
    }
}

pub struct AppState {
    pub user_role: UserRole,
    pub active_tab: Tab,
    /// Orders tab selection by **order UUID**, resolved through the currency-filtered
    /// book projection (`helpers/order_selection.rs`). Not a raw index into the
    /// unfiltered in-memory order vec — highlight, ↑↓, and Enter share this id.
    pub selected_order_id: Option<uuid::Uuid>,
    /// Persistent scroll state for the Orders tab table
    pub orders_table_state: TableState,
    /// Disputes Pending selection by **dispute UUID**, resolved against the
    /// initiated-status projection (`helpers/dispute_selection.rs`).
    pub selected_pending_dispute_id: Option<uuid::Uuid>,
    /// Persistent scroll state for the Disputes Pending table
    pub disputes_table_state: TableState,
    /// Disputes In Progress / Finalized selection is by **dispute id**, not a raw
    /// index into `admin_disputes_in_progress` (see `helpers/dispute_selection.rs`).
    pub selected_dispute_id: Option<String>, // Selected dispute (by dispute id) in Disputes in Progress tab
    pub active_chat_party: ChatParty, // Which party the admin is currently chatting with
    pub admin_chat_input: String,     // Current message being typed by admin
    /// `(dispute_id, party)` this admin composer draft belongs to. Cleared with the
    /// draft when the live sidebar/party selection no longer matches (nav or take-over).
    pub admin_chat_draft_owner: Option<(String, ChatParty)>,
    /// INSERT vs COMMAND for Disputes in Progress (`true` = INSERT typing; `i` / Esc).
    pub admin_chat_input_enabled: bool,
    pub(crate) chat_copy_session: Option<ChatCopySession>,
    pub(crate) chat_copy_feedback: Option<ChatCopyFeedback>,
    pub(crate) chat_copy_cancelled: bool,
    pub(crate) chat_copy_block_enter: bool,
    pub admin_dispute_chats: HashMap<String, Vec<DisputeChatMessage>>, // Chat messages per dispute ID
    pub admin_chat_scrollview_state: tui_scrollview::ScrollViewState,
    /// Selected message index for chat navigation (Up/Down) and footer hint; Save Attachment popup uses its own selection.
    pub admin_chat_selected_message_idx: Option<usize>,
    /// Line start index per visible message; updated each frame when rendering chat (for scroll sync)
    pub admin_chat_line_starts: Vec<usize>,
    /// Tracks (dispute_id, party, visible_count) for auto-scroll when new messages arrive
    pub admin_chat_scroll_tracker: Option<(String, ChatParty, usize)>,
    /// Cached last-seen timestamps per (dispute_id, party) for admin chat.
    pub admin_chat_last_seen: HashMap<(String, ChatParty), AdminChatLastSeen>,
    /// Messages from trusted assistants (Serbero), by dispute id.
    pub solver_dms: crate::util::solver_dms::SolverDmsByDispute,
    /// Admin key and senders whose live messages the inbox accepts; `None`
    /// outside admin mode or without an admin key.
    pub solver_dm_scope: Option<crate::util::solver_dms::InboxScope>,
    /// Disputes In Progress shows the assistant's messages instead of a party chat.
    pub admin_show_solver_dms: bool,
    /// Line offset of the assistant messages view.
    pub solver_dm_scroll: u16,
    /// Dispute the scroll offset belongs to; another dispute starts at the top.
    pub solver_dm_scroll_dispute: Option<String>,
    /// Wrapped row start per Serbero message; updated each frame for copy selection.
    pub solver_dm_line_starts: Vec<usize>,
    pub selected_settings_option: usize, // Selected option in Settings tab (admin mode)
    pub mode: UiMode,
    pub messages: Arc<Mutex<Vec<OrderMessage>>>, // Messages related to orders
    pub active_order_trade_indices: Arc<Mutex<HashMap<uuid::Uuid, i64>>>, // Map order_id -> trade_index
    /// Orders the user removed from local history this session; trade DMs for these ids are ignored
    /// so relays cannot re-upsert deleted rows back into the UI.
    pub dropped_user_history_order_ids: Arc<Mutex<HashSet<uuid::Uuid>>>,
    /// Per-order startup floor for invoice popups: notifications at or below this rumor timestamp
    /// are treated as historical and must not auto-open AddInvoice/PayInvoice/PayBondInvoice modal.
    pub startup_popup_floor_ts: HashMap<uuid::Uuid, i64>,
    /// Per-order buyer invoice preference when we are taker on a SELL listing.
    /// In-memory only; used by Messages/AddInvoice flows to decide how to
    /// source the buyer invoice for a specific trade.
    pub buyer_invoice_preference: HashMap<uuid::Uuid, BuyerInvoicePreference>,
    /// Orders where Mostro asked for a **replacement** invoice after payout retries
    /// failed. Sticky until the buyer submits (or cancels the trade) so Enter on
    /// Messages can reopen the AddInvoice popup even if the sidebar row did not
    /// update to `AddInvoice` (out-of-order protocol DM timestamps).
    pub orders_needing_replacement_invoice: HashSet<uuid::Uuid>,
    pub selected_message_idx: usize, // Selected message in Messages tab
    pub selected_order_chat_idx: usize, // Selected order in Order Chat sidebar
    /// My Trades composer text. Ownership is tracked in [`Self::order_chat_draft_owner`]
    /// so async sidebar reorders cannot send this text to another counterparty.
    pub order_chat_input: String,
    /// `(order_id, channel)` this composer draft belongs to. Cleared with the draft
    /// when the live My Trades selection no longer matches (nav or async reorder).
    pub order_chat_draft_owner: Option<(uuid::Uuid, crate::ui::UserChatChannel)>,
    /// INSERT vs COMMAND layer for My Trades (`true` = INSERT typing).
    pub order_chat_input_enabled: bool,
    /// Per-order static header (id, kind, created_at, trade index, initiator) from take/create and DB.
    pub order_chat_static: HashMap<Uuid, OrderChatStaticHeader>,
    /// Maker `pending` listings on the book without a trade-DM row in Messages (refreshed on events).
    pub my_trades_maker_book: Vec<OrderChatListItem>,
    pub order_chats: HashMap<String, Vec<UserOrderChatMessage>>, // Chat messages per order id
    /// User-to-solver dispute messages per order id.
    pub user_dispute_chats: HashMap<String, Vec<UserOrderChatMessage>>,
    /// Active My Trades conversation for the selected order.
    pub active_user_chat_channel: UserChatChannel,
    pub order_chat_scrollview_state: tui_scrollview::ScrollViewState,
    pub order_chat_selected_message_idx: Option<usize>,
    pub order_chat_line_starts: Vec<usize>,
    pub order_chat_scroll_tracker: Option<(String, UserChatChannel, usize)>,
    pub order_chat_last_seen: HashMap<String, OrderChatLastSeen>,
    pub user_dispute_chat_last_seen: HashMap<String, OrderChatLastSeen>,
    pub pending_notifications: Arc<Mutex<usize>>, // Count of pending notifications (non-critical)
    pub admin_disputes_in_progress: Vec<AdminDispute>, // Taken disputes
    /// Dispute ids for which the "closed by users" Info popup was already shown
    /// this session (DM listener and/or kind-38386 relay fallback).
    pub notified_user_closed_dispute_ids: HashSet<String>,
    pub dispute_filter: DisputeFilter, // Filter for viewing InProgress or Finalized disputes
    /// Transient toast when a new attachment is received (message text, expiry time). Cleared when expired or on key press.
    pub attachment_toast: Option<(String, Instant)>,
    /// Upload succeeded but chat DM failed; retry via `SendOrderAttachmentJob::RetryPrepared`.
    pub pending_order_attachment_sends:
        HashMap<String, crate::ui::helpers::PreparedOrderChatAttachment>,
    /// Active `ratatui-explorer` instance while `UserSendAttachmentPicker` is open.
    pub user_send_attachment_explorer: Option<ratatui_explorer::FileExplorer>,
    /// Order id with an outbound attachment send in progress (blocks duplicate Ctrl+O).
    pub sending_attachment_order_id: Option<String>,
    /// Observer mode: disclosed `K_conv` as 64-char hex (read-only grant).
    pub observer_shared_key_input: String,
    /// `K_conv` hex that loaded the current Observer transcript (pinned for attachment
    /// decrypt). Cleared when the Shared key field diverges or on full Clear.
    pub observer_loaded_shared_key: String,
    /// Observer mode: chat messages fetched from relays for the pasted `K_conv`.
    pub observer_messages: Vec<DisputeChatMessage>,
    /// Observer mode: scroll state for chat messages.
    pub observer_scrollview_state: tui_scrollview::ScrollViewState,
    /// Wrapped row start per Observer message; updated each frame for copy selection.
    pub observer_line_starts: Vec<usize>,
    /// Observer mode: last seen message count for auto-scroll.
    pub observer_scroll_tracker: Option<usize>,
    /// Observer mode: true while an async fetch is in flight.
    pub observer_loading: bool,
    /// Observer mode: last error message (if any).
    pub observer_error: Option<String>,
    /// Bumped on each Observer fetch and on [`Self::clear_observer_secrets`].
    /// Async `ObserverChatLoaded` / `ObserverChatError` results with an older
    /// generation are ignored so a slow relay reply cannot overwrite a newer
    /// transcript or restored-empty state.
    pub observer_fetch_generation: u64,
    /// Parsed `admin_privkey` from settings (dispute chat, classification). Updated on save / reload.
    pub admin_keys: Option<Keys>,
    /// After switching to admin mode (Settings → Switch Mode) or saving admin key: reload disputes from DB in main.
    pub pending_admin_disputes_reload: bool,
    /// Last `AdminOrderInfo` request number; replies carrying another number
    /// (cancelled or superseded requests) are dropped.
    pub admin_order_info_seq: u64,
    /// Escrow check shown in the Resolve review (keyed by order id).
    pub finalization_order_check: Option<FinalizationOrderCheck>,
    /// Cached copy of currencies filter from settings (used for UI-side filtering).
    pub currencies_filter: Vec<String>,
    /// Orders-tab local filters, applied after the settings currency filter.
    pub order_filters: OrderBookFilters,
    /// Orders-tab local sort, applied after currency and local filters.
    pub order_sort: OrderBookSort,
    /// Cached Mostro instance info (kind 38385), if available.
    /// Populated only from client-authenticated fetches; apply via [`Self::set_mostro_info`].
    pub mostro_info: Option<MostroInstanceInfo>,
    /// Own identity reputation on the connected Mostro (`Action::UserInfo`).
    ///
    /// `None` until the first successful fetch (status bar omits the segment).
    /// After a fetch, `reviews == 0` is “no reputation yet” (same as a new or
    /// unknown identity); the status bar shows `reputation: none` and does not
    /// display a star average.
    pub own_reputation: Option<UserInfo>,
    /// Fetch generation of the last applied [`Self::own_reputation`] (0 = none yet).
    pub own_reputation_generation: u64,
    /// Wire transport resolved from [`Self::mostro_info`] (`protocol_version` tag).
    /// Kept in sync by [`Self::set_mostro_info`] (including stale-revision ignore).
    pub transport: Transport,
    /// Non-blocking overlay shown when relays are unreachable.
    pub offline_overlay_message: Option<String>,
    /// Non-blocking overlay when background task(s) panicked/exited and are respawning.
    /// Keyed by stable supervisor label so one task resuming does not clear another’s alarm.
    pub background_task_alarms: BTreeMap<String, String>,
    /// True only when BackupNewKeys was opened after runtime key rotation.
    /// In that case, app must restart to reload in-memory keys safely.
    pub backup_requires_restart: bool,
    /// Set when the user dismisses BackupNewKeys after runtime rotation.
    /// Main loop performs an in-process runtime reload and clears session state.
    pub pending_key_reload: bool,
    /// Set after a successful seed import so the main loop auto-runs restore
    /// once [`Self::pending_key_reload`] completes.
    pub pending_import_restore: bool,
    /// True while `spawn_import_seed_task` is in flight (distinguishes
    /// [`crate::ui::key_handler::async_tasks::spawn_key_rotation_task`] results
    /// from import results on the shared key-rotation channel).
    pub awaiting_seed_import: bool,
    /// Set when Mostro pubkey or currency filters change: respawn order/dispute subscriptions and
    /// DM listener without rotating identity keys or clearing the Messages tab.
    pub pending_fetch_scheduler_reload: bool,
    /// When `take_order` completes while an AddInvoice/PayInvoice/PayBondInvoice popup is open, we
    /// stash the [`OperationResult`] here so the invoice UI is not replaced by the success screen
    /// (race). Applied when the user dismisses the popup (Esc), or cleared when they submit the
    /// invoice.
    pub pending_post_take_operation_result: Option<OperationResult>,
    /// When set, closing an OperationResult popup (ESC/ENTER) will exit the app.
    /// Used for fatal errors that require a clean restart.
    pub fatal_exit_on_close: bool,
    /// Preserved New Order form draft so leaving/returning to the tab keeps input.
    /// Cleared on explicit cancel (Esc) or successful submit.
    pub order_form_draft: Option<FormState>,
    /// Bell / window-title badge for events that arrive while the terminal is in the background.
    pub terminal_alert: TerminalAlertState,
}

impl AppState {
    pub fn new(user_role: UserRole) -> Self {
        let initial_tab = Tab::first(user_role);
        Self {
            user_role,
            active_tab: initial_tab,
            selected_order_id: None,
            orders_table_state: TableState::default(),
            selected_pending_dispute_id: None,
            disputes_table_state: TableState::default(),
            selected_dispute_id: None,
            active_chat_party: ChatParty::Buyer,
            admin_chat_input: String::new(),
            admin_chat_draft_owner: None,
            admin_chat_input_enabled: true, // INSERT by default when ManagingDispute
            chat_copy_session: None,
            chat_copy_feedback: None,
            chat_copy_cancelled: false,
            chat_copy_block_enter: false,
            admin_dispute_chats: HashMap::new(),
            admin_chat_scrollview_state: tui_scrollview::ScrollViewState::default(),
            admin_chat_selected_message_idx: None,
            admin_chat_line_starts: Vec::new(),
            admin_chat_scroll_tracker: None,
            admin_chat_last_seen: HashMap::new(),
            solver_dms: HashMap::new(),
            solver_dm_scope: None,
            admin_show_solver_dms: false,
            solver_dm_scroll: 0,
            solver_dm_scroll_dispute: None,
            solver_dm_line_starts: Vec::new(),
            selected_settings_option: 0,
            mode: UiMode::default_for_role(user_role),
            messages: Arc::new(Mutex::new(Vec::new())),
            active_order_trade_indices: Arc::new(Mutex::new(HashMap::new())),
            dropped_user_history_order_ids: Arc::new(Mutex::new(HashSet::new())),
            startup_popup_floor_ts: HashMap::new(),
            buyer_invoice_preference: HashMap::new(),
            orders_needing_replacement_invoice: HashSet::new(),
            selected_message_idx: 0,
            selected_order_chat_idx: 0,
            order_chat_input: String::new(),
            order_chat_draft_owner: None,
            order_chat_input_enabled: false, // COMMAND layer until Ctrl+I / i
            order_chat_static: HashMap::new(),
            my_trades_maker_book: Vec::new(),
            order_chats: HashMap::new(),
            user_dispute_chats: HashMap::new(),
            active_user_chat_channel: UserChatChannel::Peer,
            order_chat_scrollview_state: tui_scrollview::ScrollViewState::default(),
            order_chat_selected_message_idx: None,
            order_chat_line_starts: Vec::new(),
            order_chat_scroll_tracker: None,
            order_chat_last_seen: HashMap::new(),
            user_dispute_chat_last_seen: HashMap::new(),
            pending_notifications: Arc::new(Mutex::new(0)),
            admin_disputes_in_progress: Vec::new(),
            notified_user_closed_dispute_ids: HashSet::new(),
            dispute_filter: DisputeFilter::InProgress, // Default to InProgress view
            attachment_toast: None,
            pending_order_attachment_sends: HashMap::new(),
            user_send_attachment_explorer: None,
            sending_attachment_order_id: None,
            observer_shared_key_input: String::new(),
            observer_loaded_shared_key: String::new(),
            observer_messages: Vec::new(),
            observer_scrollview_state: tui_scrollview::ScrollViewState::default(),
            observer_line_starts: Vec::new(),
            observer_scroll_tracker: None,
            observer_loading: false,
            observer_error: None,
            observer_fetch_generation: 0,
            admin_keys: None,
            pending_admin_disputes_reload: false,
            admin_order_info_seq: 0,
            finalization_order_check: None,
            currencies_filter: Vec::new(),
            order_filters: OrderBookFilters::default(),
            order_sort: OrderBookSort::default(),
            mostro_info: None,
            own_reputation: None,
            own_reputation_generation: 0,
            transport: Transport::Nip44Direct,
            offline_overlay_message: None,
            background_task_alarms: BTreeMap::new(),
            backup_requires_restart: false,
            pending_key_reload: false,
            pending_import_restore: false,
            awaiting_seed_import: false,
            pending_fetch_scheduler_reload: false,
            pending_post_take_operation_result: None,
            fatal_exit_on_close: false,
            order_form_draft: None,
            terminal_alert: {
                let mut alert = TerminalAlertState::new(chrono::Utc::now().timestamp());
                let channel = crate::util::desktop_notify::detect_channel_from_env();
                log::info!("Desktop notifications route: {channel:?}");
                alert.set_desktop_channel(channel);
                alert
            },
        }
    }

    /// Replace cached instance info and keep [`Self::transport`] in sync.
    ///
    /// Fail-closed on stale revisions **for the same Mostro pubkey**: when both the
    /// incoming and cached values share an author and carry `last_updated`, an older
    /// `created_at` is ignored so a lagging or malicious relay cannot roll transport /
    /// fee / PoW display back (MOSTRO-075 monotonicity).
    ///
    /// Switching coordinators always replaces the cache (different `pubkey`), even if
    /// the new kind-38385 event is older than the previous instance's revision.
    /// Explicit `None` still clears (invalid pubkey, hard fetch errors, instance switch).
    pub fn set_mostro_info(&mut self, info: Option<MostroInstanceInfo>) {
        if let (Some(new), Some(old)) = (info.as_ref(), self.mostro_info.as_ref()) {
            let same_instance = match (new.pubkey, old.pubkey) {
                (Some(a), Some(b)) => a == b,
                // Legacy / test values without author: keep monotonicity.
                _ => true,
            };
            if same_instance {
                if let (Some(new_ts), Some(old_ts)) = (new.last_updated, old.last_updated) {
                    if new_ts < old_ts {
                        log::warn!(
                            "Ignoring stale Mostro instance info (created_at {new_ts} < cached {old_ts})"
                        );
                        return;
                    }
                }
            }
        }
        self.transport = Transport::Nip44Direct;
        if info.as_ref().and_then(|i| i.protocol_version) == Some(1) {
            log::warn!(
                "Mostro instance advertises protocol_version=1 (GiftWrap); Mostrix speaks NIP-44 (protocol v2) only"
            );
        }
        self.mostro_info = info;
    }

    /// Drop cached instance info when it does not belong to `active_mostro`.
    ///
    /// Used after a coordinator switch when a fetch returns NotFound/Rejected so the
    /// previous instance's name/fees are not left on screen.
    pub fn clear_mostro_info_if_not_for(&mut self, active_mostro: PublicKey) {
        let keep = self
            .mostro_info
            .as_ref()
            .and_then(|i| i.pubkey)
            .is_none_or(|pk| pk == active_mostro);
        if !keep {
            self.set_mostro_info(None);
        }
    }

    /// True when the Observer Shared key field should accept typing and paste.
    ///
    /// False while a modal (`HelpPopup`, `ObserverActionsPopup`, `OperationResult`,
    /// save-attachment, …) owns input.
    pub fn observer_inputs_editable(&self) -> bool {
        matches!(self.active_tab, Tab::Admin(AdminTab::Observer))
            && matches!(
                self.mode,
                UiMode::Normal | UiMode::AdminMode(AdminMode::Normal)
            )
    }

    /// Combined recoverable-task alarm text for the non-blocking overlay, if any.
    pub fn background_task_alarm_message(&self) -> Option<String> {
        match self.background_task_alarms.len() {
            0 => None,
            1 => self.background_task_alarms.values().next().cloned(),
            n => {
                let mut lines = vec![format!("{n} background tasks restarting:")];
                for (task, message) in &self.background_task_alarms {
                    lines.push(format!("• {task}: {message}"));
                }
                Some(lines.join("\n"))
            }
        }
    }

    fn bump_observer_fetch_generation(&mut self) -> u64 {
        self.observer_fetch_generation = self.observer_fetch_generation.saturating_add(1);
        self.observer_fetch_generation
    }

    /// Invalidate in-flight Observer fetches, then mark a new fetch as current.
    /// Pins the Shared key field as the loaded `K_conv` for attachment decrypt.
    pub fn begin_observer_fetch(&mut self) -> u64 {
        let generation = self.bump_observer_fetch_generation();
        self.zeroize_observer_messages();
        // Wipe the previous pin before replacing so old K_conv bytes do not linger.
        self.observer_loaded_shared_key.zeroize();
        self.observer_loaded_shared_key.clear();
        self.observer_loaded_shared_key = self.observer_shared_key_input.trim().to_string();
        self.observer_error = None;
        self.observer_loading = true;
        generation
    }

    /// Reduce the Shared key field to the bare 64-char hex `K_conv`, dropping any
    /// pasted label (e.g. `Shared key: <hex>` from Mostro mobile). Returns `false`
    /// and leaves the field untouched when no single 64-char hex key is present.
    pub fn normalize_observer_shared_key_input(&mut self) -> bool {
        let Some(hex) =
            crate::util::chat_utils::extract_shared_key_hex(&self.observer_shared_key_input)
                .map(|hex| Zeroizing::new(hex.to_string()))
        else {
            return false;
        };
        if *hex != self.observer_shared_key_input {
            self.observer_shared_key_input.zeroize();
            self.observer_shared_key_input = hex.as_str().to_string();
        }
        true
    }

    /// Drop the displayed transcript (and attachment keys) when the Shared key
    /// field no longer matches the pinned loaded key. Keeps the edited input.
    pub fn invalidate_observer_transcript_if_key_diverged(&mut self) {
        if self.observer_loaded_shared_key.is_empty() {
            return;
        }
        if self.observer_shared_key_input.trim() == self.observer_loaded_shared_key.trim() {
            return;
        }
        self.bump_observer_fetch_generation();
        self.zeroize_observer_messages();
        self.observer_loaded_shared_key.zeroize();
        self.observer_loaded_shared_key.clear();
        self.observer_loading = false;
        if let Some(err) = &mut self.observer_error {
            err.zeroize();
        }
        self.observer_error = None;
    }

    fn zeroize_observer_messages(&mut self) {
        for msg in &mut self.observer_messages {
            msg.content.zeroize();
            if let Some(att) = msg.attachment.as_mut() {
                att.zeroize_secrets();
            }
        }
        self.observer_messages.clear();
        self.observer_line_starts.clear();
    }

    /// Securely wipe all observer inputs and fetched content (Ctrl+L Clear /
    /// Observer Actions → Clear all). Zeroizes Shared key input, the loaded
    /// `K_conv` pin, message content, and attachment decryption keys; invalidates
    /// in-flight fetches; resets error/loading to safe defaults.
    pub fn clear_observer_secrets(&mut self) {
        self.bump_observer_fetch_generation();
        self.observer_shared_key_input.zeroize();
        self.observer_shared_key_input.clear();
        self.observer_loaded_shared_key.zeroize();
        self.observer_loaded_shared_key.clear();

        self.zeroize_observer_messages();
        self.observer_loading = false;

        if let Some(err) = &mut self.observer_error {
            err.zeroize();
        }
        self.observer_error = None;
    }

    pub fn switch_role(&mut self, new_role: UserRole) {
        self.user_role = new_role;
        self.active_tab = Tab::first(new_role);
        self.mode = UiMode::default_for_role(new_role);
        self.selected_pending_dispute_id = None;
        self.disputes_table_state = TableState::default();
        self.selected_settings_option = 0;
        self.selected_order_id = None;
        self.orders_table_state = TableState::default();
        self.selected_dispute_id = None;
        self.active_chat_party = ChatParty::Buyer;
        self.admin_chat_input.clear();
        self.admin_chat_draft_owner = None;
        self.offline_overlay_message = None;
        self.background_task_alarms.clear();
        // Clear observer state when switching roles so sensitive data does not linger
        self.clear_observer_secrets();
        // Note: we intentionally preserve admin_dispute_chats, admin_chat_last_seen,
        // admin_disputes_in_progress, admin_chat_scrollview_state, admin_chat_selected_message_idx,
        // admin_chat_line_starts, admin_chat_scroll_tracker, and dispute_filter across role switches
        // so that admin context is not lost when temporarily viewing user mode.
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::chat::{ChatSender, DisputeChatMessage};
    use mostro_core::prelude::Transport;
    use nostr_sdk::prelude::Timestamp;

    fn dummy_observer_message(content: &str) -> DisputeChatMessage {
        DisputeChatMessage {
            sender: ChatSender::Buyer,
            content: content.to_string(),
            timestamp: 1,
            target_party: None,
            attachment: None,
        }
    }

    #[test]
    fn background_task_alarm_message_is_keyed_per_task() {
        let mut app = AppState::new(UserRole::User);
        assert!(app.background_task_alarm_message().is_none());

        app.background_task_alarms
            .insert("order book scheduler".into(), "orders down".into());
        app.background_task_alarms
            .insert("trade DM listener".into(), "dm down".into());
        let combined = app.background_task_alarm_message().expect("alarms");
        assert!(combined.contains("2 background tasks restarting"));
        assert!(combined.contains("order book scheduler"));
        assert!(combined.contains("trade DM listener"));

        app.background_task_alarms.remove("trade DM listener");
        let one = app.background_task_alarm_message().expect("one alarm");
        assert_eq!(one, "orders down");
        assert!(!one.contains("2 background"));
    }

    #[test]
    fn observer_inputs_editable_only_in_plain_observer_mode() {
        let mut app = AppState::new(UserRole::Admin);
        app.active_tab = Tab::Admin(AdminTab::Observer);
        app.mode = UiMode::AdminMode(AdminMode::Normal);
        assert!(app.observer_inputs_editable());

        app.mode = UiMode::HelpPopup(
            app.active_tab,
            Box::new(UiMode::AdminMode(AdminMode::Normal)),
        );
        assert!(!app.observer_inputs_editable());

        app.mode = UiMode::operation_result(crate::ui::OperationResult::Error("x".into()));
        assert!(!app.observer_inputs_editable());

        app.mode = UiMode::ObserverSaveAttachmentPopup(0);
        assert!(!app.observer_inputs_editable());
    }

    #[test]
    fn clear_observer_secrets_invalidates_in_flight_fetch_generation() {
        let mut app = AppState::new(UserRole::Admin);
        let gen = app.begin_observer_fetch();
        app.observer_messages.push(dummy_observer_message("from-a"));
        app.clear_observer_secrets();
        assert_ne!(app.observer_fetch_generation, gen);
        assert!(app.observer_messages.is_empty());
        assert!(!app.observer_loading);
        assert!(app.observer_loaded_shared_key.is_empty());
    }

    #[test]
    fn editing_shared_key_invalidates_loaded_transcript_and_pins_on_fetch() {
        use crate::ui::chat::{ChatAttachment, ChatAttachmentType};

        let mut app = AppState::new(UserRole::Admin);
        app.observer_shared_key_input = "ab".repeat(32);
        let gen = app.begin_observer_fetch();
        assert_eq!(app.observer_loaded_shared_key, "ab".repeat(32));
        app.observer_messages.push(DisputeChatMessage {
            sender: ChatSender::Buyer,
            content: "secret".into(),
            timestamp: 1,
            target_party: None,
            attachment: Some(ChatAttachment {
                blossom_url: "https://example.com/a".into(),
                filename: "a.bin".into(),
                mime_type: None,
                file_type: ChatAttachmentType::File,
                decryption_key: Some(vec![1, 2, 3, 4]),
            }),
        });
        app.observer_fetch_generation = gen;
        app.observer_loading = false;

        app.observer_shared_key_input.push('z');
        app.invalidate_observer_transcript_if_key_diverged();
        assert!(app.observer_messages.is_empty());
        assert!(app.observer_loaded_shared_key.is_empty());
        assert_ne!(app.observer_fetch_generation, gen);
    }

    #[test]
    fn normalize_observer_shared_key_input_strips_pasted_label() {
        let mut app = AppState::new(UserRole::Admin);
        let hex = "23e9ba260f0e8ba1ea94e6aac24e58b19f0041b9fda33c8f24a7028f0b9df558";
        app.observer_shared_key_input = format!("Shared key: {hex}");

        assert!(app.normalize_observer_shared_key_input());
        assert_eq!(app.observer_shared_key_input, hex);
    }

    #[test]
    fn normalize_observer_shared_key_input_keeps_text_without_key() {
        let mut app = AppState::new(UserRole::Admin);
        app.observer_shared_key_input = "Shared key: abc".to_string();

        assert!(!app.normalize_observer_shared_key_input());
        assert_eq!(app.observer_shared_key_input, "Shared key: abc");
    }

    #[test]
    fn normalize_observer_shared_key_input_rejects_appended_second_key() {
        let mut app = AppState::new(UserRole::Admin);
        let appended = format!("{}Shared key: {}", "aa".repeat(32), "bb".repeat(32));
        app.observer_shared_key_input = appended.clone();

        assert!(!app.normalize_observer_shared_key_input());
        assert_eq!(app.observer_shared_key_input, appended);
    }

    #[test]
    fn begin_observer_fetch_replaces_previous_loaded_pin() {
        let mut app = AppState::new(UserRole::Admin);
        app.observer_shared_key_input = "aa".repeat(32);
        app.begin_observer_fetch();
        assert_eq!(app.observer_loaded_shared_key, "aa".repeat(32));

        app.observer_shared_key_input = "bb".repeat(32);
        app.begin_observer_fetch();
        assert_eq!(
            app.observer_loaded_shared_key,
            "bb".repeat(32),
            "new Load must pin the current Shared key field"
        );
        assert!(!app.observer_loaded_shared_key.contains("aa"));
    }

    /// MOSTRO-075: stale created_at must not roll transport back (same instance).
    #[test]
    fn set_mostro_info_rejects_older_created_at() {
        let mut app = AppState::new(UserRole::User);
        let pk = Keys::generate().public_key();
        let newer = MostroInstanceInfo {
            pubkey: Some(pk),
            last_updated: Some(Timestamp::from(2_000)),
            protocol_version: Some(2),
            ..Default::default()
        };
        app.set_mostro_info(Some(newer));
        assert_eq!(app.transport, Transport::Nip44Direct);

        let older = MostroInstanceInfo {
            pubkey: Some(pk),
            last_updated: Some(Timestamp::from(1_000)),
            protocol_version: Some(1),
            ..Default::default()
        };
        app.set_mostro_info(Some(older));
        assert_eq!(app.transport, Transport::Nip44Direct);
        assert_eq!(
            app.mostro_info.as_ref().and_then(|i| i.protocol_version),
            Some(2)
        );
    }

    #[test]
    fn set_mostro_info_replaces_when_switching_instance_even_if_older() {
        let mut app = AppState::new(UserRole::User);
        let pk_a = Keys::generate().public_key();
        let pk_b = Keys::generate().public_key();
        app.set_mostro_info(Some(MostroInstanceInfo {
            pubkey: Some(pk_a),
            name: Some("InstanceA".into()),
            last_updated: Some(Timestamp::from(5_000)),
            protocol_version: Some(2),
            ..Default::default()
        }));
        app.set_mostro_info(Some(MostroInstanceInfo {
            pubkey: Some(pk_b),
            name: Some("InstanceB".into()),
            last_updated: Some(Timestamp::from(1_000)),
            protocol_version: Some(2),
            ..Default::default()
        }));
        assert_eq!(
            app.mostro_info.as_ref().and_then(|i| i.name.as_deref()),
            Some("InstanceB")
        );
        assert_eq!(app.mostro_info.as_ref().and_then(|i| i.pubkey), Some(pk_b));
    }

    #[test]
    fn clear_mostro_info_if_not_for_drops_other_instance() {
        let mut app = AppState::new(UserRole::User);
        let pk_a = Keys::generate().public_key();
        let pk_b = Keys::generate().public_key();
        app.set_mostro_info(Some(MostroInstanceInfo {
            pubkey: Some(pk_a),
            name: Some("A".into()),
            last_updated: Some(Timestamp::from(1_000)),
            ..Default::default()
        }));
        app.clear_mostro_info_if_not_for(pk_b);
        assert!(app.mostro_info.is_none());
        app.set_mostro_info(Some(MostroInstanceInfo {
            pubkey: Some(pk_b),
            name: Some("B".into()),
            last_updated: Some(Timestamp::from(1_000)),
            ..Default::default()
        }));
        app.clear_mostro_info_if_not_for(pk_b);
        assert_eq!(
            app.mostro_info.as_ref().and_then(|i| i.name.as_deref()),
            Some("B")
        );
    }

    #[test]
    fn set_mostro_info_none_still_clears() {
        let mut app = AppState::new(UserRole::User);
        app.set_mostro_info(Some(MostroInstanceInfo {
            last_updated: Some(Timestamp::from(2_000)),
            protocol_version: Some(2),
            ..Default::default()
        }));
        app.set_mostro_info(None);
        assert!(app.mostro_info.is_none());
        assert_eq!(app.transport, Transport::Nip44Direct);
    }
}
