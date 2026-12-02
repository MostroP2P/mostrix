use ratatui::style::Color;

pub const PRIMARY_COLOR: Color = Color::Rgb(177, 204, 51); // #b1cc33
pub const BACKGROUND_COLOR: Color = Color::Rgb(29, 33, 44); // #1D212C

pub mod admin_key_confirm;
pub mod admin_state;
pub mod alert_settings_popup;
pub(crate) mod app_state;
pub(crate) mod chat;
pub mod constants;
pub mod currencies;
pub mod dispute_actions_popup;
pub mod dispute_bond_slash_popup;
pub mod dispute_finalization_confirm;
pub mod dispute_finalization_popup;
pub mod draw;
pub mod exit_confirm;
pub mod generate_keys_popup;
pub mod help_popup;
pub mod helpers;
pub mod import_seed_popup;
pub mod key_handler;
pub mod key_input_popup;
pub mod message_notification;
pub mod mostro_instance_picker;
pub mod mostro_instances;
pub(crate) mod navigation;
pub mod network_status;
pub mod observer_actions_popup;
pub mod offline_overlay;
pub mod operation_result;
pub mod order_confirm;
pub mod order_form;
pub mod order_info_popup;
pub mod order_take;
pub(crate) mod orders;
pub mod payment_methods;
pub mod pending_trade_index_retry;
pub mod recover_disputes_picker;
pub mod remove_relay_popup;
pub mod save_attachment_popup;
pub mod send_attachment_picker;
pub mod startup_splash;
pub mod state;
pub mod status;
pub mod tabs;
pub mod takeover_picker;
pub mod task_alarm_overlay;
pub mod terminal;
pub mod terminal_alert;
pub mod trade_actions_popup;
pub mod trade_index_sync_popup;
pub mod user_state;
pub mod waiting;

pub use admin_state::{AddSolverState, AdminMode};
pub use draw::ui_draw;
pub use network_status::NetworkStatus;
pub use state::{
    apply_kind_color, order_message_to_notification, AdminChatLastSeen, AdminChatUpdate, AdminTab,
    AppState, BuyerInvoicePreference, ChatAttachment, ChatAttachmentType, ChatParty, ChatSender,
    DecodedChatMessage, DisputeChatMessage, DisputeFilter, FormState, InvoiceClipboardFeedback,
    InvoiceInputState, InvoiceNotificationActionSelection, KeyInputState, LnAddressVerifyResult,
    MessageNotification, MessageViewState, MostroInfoFetchResult, OperationResult,
    OrderChatLastSeen, OrderChatStaticHeader, OrderChatUpdate, OrderMessage, RatingOrderState, Tab,
    TakeOrderState, ThreeState, UiMode, UserChatChannel, UserChatSender, UserOrderChatMessage,
    UserRole, UserTab, ViewingMessageButtonSelection,
};
pub use user_state::UserMode;
