use std::str::FromStr;

use mostro_core::prelude::*;
use nostr_sdk::prelude::*;
use ratatui::style::{Color, Style};

use crate::ui::constants::{
    BUY_ORDER_FLOW_STEPS_MAKER, BUY_ORDER_FLOW_STEPS_TAKER, GENERIC_ORDER_FLOW_STEPS_TAKER,
    SELL_ORDER_FLOW_STEPS_MAKER, SELL_ORDER_FLOW_STEPS_TAKER,
    VIEW_MESSAGE_BUYER_TOOK_ORDER_PREVIEW, VIEW_MESSAGE_HOLD_INVOICE_PREVIEW,
};
use crate::ui::PRIMARY_COLOR;

pub use crate::ui::constants::StepLabel;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum OrderBookKindFilter {
    #[default]
    Any,
    Buy,
    Sell,
}

impl OrderBookKindFilter {
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Any => "Any",
            Self::Buy => "Buy",
            Self::Sell => "Sell",
        }
    }

    pub fn cycle_next(&mut self) {
        *self = match self {
            Self::Any => Self::Buy,
            Self::Buy => Self::Sell,
            Self::Sell => Self::Any,
        };
    }

    pub fn cycle_prev(&mut self) {
        *self = match self {
            Self::Any => Self::Sell,
            Self::Buy => Self::Any,
            Self::Sell => Self::Buy,
        };
    }
}

/// Optional exact premium % filter. `None` = Any; ↑↓ step by 1.
///
/// Display color: `0` white, negative red, positive green, unset gray.
#[must_use]
pub fn order_book_premium_label(premium: Option<i64>) -> String {
    match premium {
        None => "Any".to_string(),
        Some(0) => "0%".to_string(),
        Some(v) if v > 0 => format!("+{v}%"),
        Some(v) => format!("{v}%"),
    }
}

#[must_use]
pub fn order_book_premium_color(premium: Option<i64>) -> Color {
    match premium {
        None => Color::Gray,
        Some(0) => Color::White,
        Some(v) if v < 0 => Color::Red,
        Some(_) => Color::Green,
    }
}

/// Step the premium filter by `delta` (±1).
/// From unset (`Any`): ↑ starts at `+1%`, ↓ starts at `-1%`.
pub fn step_order_book_premium(premium: &mut Option<i64>, delta: i64) {
    if delta == 0 {
        return;
    }
    let next = match *premium {
        None if delta > 0 => 1,
        None => -1,
        Some(v) => v.saturating_add(delta),
    };
    *premium = Some(next);
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum OrderBookFilterField {
    #[default]
    Kind,
    FiatCurrency,
    Premium,
    SortBy,
    SortDirection,
}

impl OrderBookFilterField {
    pub const ALL: [Self; 5] = [
        Self::Kind,
        Self::FiatCurrency,
        Self::Premium,
        Self::SortBy,
        Self::SortDirection,
    ];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Kind => "Buy/Sell",
            Self::FiatCurrency => "Fiat currency",
            Self::Premium => "Premium",
            Self::SortBy => "Sort by",
            Self::SortDirection => "Direction",
        }
    }

    #[must_use]
    pub fn next(self) -> Self {
        let idx = Self::ALL.iter().position(|f| *f == self).unwrap_or(0);
        Self::ALL[(idx + 1) % Self::ALL.len()]
    }

    #[must_use]
    pub fn prev(self) -> Self {
        let idx = Self::ALL.iter().position(|f| *f == self).unwrap_or(0);
        Self::ALL[(idx + Self::ALL.len() - 1) % Self::ALL.len()]
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct OrderBookFilters {
    pub kind: OrderBookKindFilter,
    pub fiat_code: String,
    /// Exact premium % match when `Some`; `None` means any premium.
    pub premium: Option<i64>,
}

impl OrderBookFilters {
    #[must_use]
    pub fn has_active_filters(&self) -> bool {
        self.kind != OrderBookKindFilter::Any
            || !self.fiat_code.trim().is_empty()
            || self.premium.is_some()
    }

    #[must_use]
    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if self.kind != OrderBookKindFilter::Any {
            parts.push(format!("kind={}", self.kind.label()));
        }
        if !self.fiat_code.trim().is_empty() {
            parts.push(format!("fiat={}", self.fiat_code.trim().to_uppercase()));
        }
        if self.premium.is_some() {
            parts.push(format!(
                "premium={}",
                order_book_premium_label(self.premium)
            ));
        }
        if parts.is_empty() {
            "none".to_string()
        } else {
            parts.join(" | ")
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum OrderBookSortKey {
    #[default]
    Created,
    FiatAmount,
    Premium,
    FiatCurrency,
    PaymentMethod,
    Kind,
}

impl OrderBookSortKey {
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Created => "Created",
            Self::FiatAmount => "Fiat amount",
            Self::Premium => "Premium",
            Self::FiatCurrency => "Fiat",
            Self::PaymentMethod => "Payment method",
            Self::Kind => "Buy/Sell",
        }
    }

    #[must_use]
    pub fn next(self) -> Self {
        match self {
            Self::Created => Self::FiatAmount,
            Self::FiatAmount => Self::Premium,
            Self::Premium => Self::FiatCurrency,
            Self::FiatCurrency => Self::PaymentMethod,
            Self::PaymentMethod => Self::Kind,
            Self::Kind => Self::Created,
        }
    }

    #[must_use]
    pub fn prev(self) -> Self {
        match self {
            Self::Created => Self::Kind,
            Self::FiatAmount => Self::Created,
            Self::Premium => Self::FiatAmount,
            Self::FiatCurrency => Self::Premium,
            Self::PaymentMethod => Self::FiatCurrency,
            Self::Kind => Self::PaymentMethod,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum OrderBookSortDirection {
    #[default]
    Descending,
    Ascending,
}

impl OrderBookSortDirection {
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Descending => "Descending",
            Self::Ascending => "Ascending",
        }
    }

    #[must_use]
    pub fn toggled(self) -> Self {
        match self {
            Self::Descending => Self::Ascending,
            Self::Ascending => Self::Descending,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct OrderBookSort {
    pub key: OrderBookSortKey,
    pub direction: OrderBookSortDirection,
}

impl OrderBookSort {
    #[must_use]
    pub fn summary(self) -> String {
        format!("{} {}", self.key.label(), self.direction.label())
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct OrderBookFilterState {
    pub filters: OrderBookFilters,
    pub sort: OrderBookSort,
    pub focused: OrderBookFilterField,
    /// Searchable currency dropdown (Create Order style).
    pub currency_picker: CurrencyPicker,
    /// True when the Orders tab shows the editable inline filter bar.
    pub inline: bool,
}

impl OrderBookFilterState {
    /// Draft editor seeded from the applied session filters.
    #[must_use]
    pub fn from_filters(filters: OrderBookFilters, inline: bool) -> Self {
        Self::from_filters_and_sort(filters, OrderBookSort::default(), inline)
    }

    /// Draft editor seeded from the applied session filters and sort.
    #[must_use]
    pub fn from_filters_and_sort(
        filters: OrderBookFilters,
        sort: OrderBookSort,
        inline: bool,
    ) -> Self {
        Self {
            filters,
            sort,
            focused: OrderBookFilterField::Kind,
            currency_picker: CurrencyPicker::default(),
            inline,
        }
    }
}

/// Whether the Orders content area is large enough for an editable inline filter bar.
#[must_use]
pub fn orders_filter_inline_layout(area_width: u16, area_height: u16) -> bool {
    area_width >= 110 && area_height >= 12
}

#[cfg(test)]
mod order_book_filter_helper_tests {
    use super::*;

    #[test]
    fn inline_layout_requires_width_and_height_thresholds() {
        assert!(orders_filter_inline_layout(110, 12));
        assert!(!orders_filter_inline_layout(109, 12));
        assert!(!orders_filter_inline_layout(110, 11));
        assert!(!orders_filter_inline_layout(80, 20));
    }

    #[test]
    fn premium_steps_by_one_from_any() {
        let mut p = None;
        step_order_book_premium(&mut p, 1);
        assert_eq!(p, Some(1));
        step_order_book_premium(&mut p, 1);
        assert_eq!(p, Some(2));
        step_order_book_premium(&mut p, 1);
        assert_eq!(p, Some(3));
        step_order_book_premium(&mut p, -1);
        assert_eq!(p, Some(2));
        step_order_book_premium(&mut p, -1);
        assert_eq!(p, Some(1));
        step_order_book_premium(&mut p, -1);
        assert_eq!(p, Some(0));
        step_order_book_premium(&mut p, -1);
        assert_eq!(p, Some(-1));

        let mut down = None;
        step_order_book_premium(&mut down, -1);
        assert_eq!(down, Some(-1));
        step_order_book_premium(&mut down, -1);
        assert_eq!(down, Some(-2));
    }

    #[test]
    fn premium_label_and_color() {
        assert_eq!(order_book_premium_label(None), "Any");
        assert_eq!(order_book_premium_label(Some(0)), "0%");
        assert_eq!(order_book_premium_label(Some(3)), "+3%");
        assert_eq!(order_book_premium_label(Some(-2)), "-2%");
        assert_eq!(order_book_premium_color(None), Color::Gray);
        assert_eq!(order_book_premium_color(Some(0)), Color::White);
        assert_eq!(order_book_premium_color(Some(1)), Color::Green);
        assert_eq!(order_book_premium_color(Some(-1)), Color::Red);
    }

    #[test]
    fn kind_cycle() {
        let mut k = OrderBookKindFilter::Any;
        k.cycle_next();
        assert_eq!(k, OrderBookKindFilter::Buy);
        k.cycle_prev();
        assert_eq!(k, OrderBookKindFilter::Any);
    }
}

/// Stable My Trades header fields for one trade (maker publish or taker take). Not updated by later DMs.
#[derive(Clone, Debug)]
pub struct OrderChatStaticHeader {
    pub order_id: uuid::Uuid,
    pub kind: Option<mostro_core::order::Kind>,
    pub created_at: Option<i64>,
    pub trade_index: i64,
    /// Local party's trade Nostr pubkey string (for display; matches DM path convention).
    pub initiator_trade_pubkey: String,
    /// `true` = we are maker, `false` = taker.
    pub is_mine: bool,
    /// Local user omitted identity proof for this trade.
    pub full_privacy: bool,
    /// Assigned solver trade pubkey, when available.
    pub solver_pubkey: Option<String>,
    /// Dispute UUID persisted for this order, when available.
    pub dispute_id: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct OrderSuccess {
    pub order_id: Option<uuid::Uuid>,
    pub kind: Option<mostro_core::order::Kind>,
    pub amount: i64,
    pub fiat_code: String,
    pub fiat_amount: i64,
    pub min_amount: Option<i64>,
    pub max_amount: Option<i64>,
    pub payment_method: String,
    pub premium: i64,
    pub status: Option<Status>,
    pub trade_index: Option<i64>, // Trade index used for this order
    /// Filled on successful create/take for My Trades static header.
    pub static_header: Option<OrderChatStaticHeader>,
}

/// `action` for a post-success placeholder [`OrderMessage`] so My Trades has a row before DMs land.
/// Never returns synthetic book-side `take-buy` / `take-sell` (those break Messages-tab Enter).
fn placeholder_action_for_order_success(os: &OrderSuccess) -> Option<Action> {
    let header = os.static_header.as_ref()?;
    if header.is_mine {
        return match os.status {
            Some(Status::WaitingMakerBond) => Some(Action::PayBondInvoice),
            _ => Some(Action::NewOrder),
        };
    }
    match os.status {
        Some(Status::WaitingTakerBond) => Some(Action::PayBondInvoice),
        Some(Status::WaitingPayment) => Some(Action::WaitingSellerToPay),
        Some(Status::WaitingBuyerInvoice) => Some(Action::WaitingBuyerInvoice),
        // Post-release: hold invoice settled, buyer payout in flight.
        Some(Status::SettledHoldInvoice) => Some(Action::Released),
        Some(Status::FiatSent) => Some(Action::FiatSent),
        _ => Some(Action::BuyerTookOrder),
    }
}

fn small_order_from_order_success(os: &OrderSuccess) -> SmallOrder {
    SmallOrder {
        id: os.order_id,
        kind: os.kind,
        status: os.status,
        amount: os.amount,
        fiat_code: os.fiat_code.clone(),
        min_amount: os.min_amount,
        max_amount: os.max_amount,
        fiat_amount: os.fiat_amount,
        payment_method: os.payment_method.clone(),
        premium: os.premium,
        buyer_invoice: None,
        created_at: os.static_header.as_ref().and_then(|h| h.created_at),
        expires_at: None,
        ..Default::default()
    }
}

/// One synthetic [`OrderMessage`] when `Success` arrives before any DM row exists (My Trades sidebar).
pub(crate) fn try_placeholder_order_message_from_success(
    os: &OrderSuccess,
) -> Option<OrderMessage> {
    let header = os.static_header.as_ref()?;
    let order_id = os.order_id?;
    let trade_index = os.trade_index.unwrap_or(header.trade_index);
    let action = placeholder_action_for_order_success(os)?;
    let sender = PublicKey::from_str(header.initiator_trade_pubkey.as_str()).ok()?;
    let small = small_order_from_order_success(os);
    let message = Message::new_order(
        Some(order_id),
        None,
        Some(trade_index),
        action,
        Some(Payload::Order(small.clone())),
    );
    Some(OrderMessage {
        message,
        timestamp: chrono::Utc::now().timestamp(),
        sender,
        order_id: Some(order_id),
        trade_index,
        sat_amount: None,
        buyer_invoice: None,
        order_kind: os.kind,
        is_mine: Some(header.is_mine),
        order_status: os.status,
        order_snapshot: Some(small),
        buyer_reputation: None,
        seller_reputation: None,
        read: true,
        auto_popup_shown: true,
    })
}

/// One synthetic [`OrderMessage`] when `PaymentRequestRequired` arrives before any DM row
/// (take-buy / PayInvoice / PayBondInvoice). Keeps amount/payment/premium on My Trades
/// even though the live payload is `PaymentRequest`, not `Payload::Order`.
pub(crate) fn try_placeholder_order_message_from_payment_request(
    order: &SmallOrder,
    header: &OrderChatStaticHeader,
    trade_index: i64,
    sat_amount: Option<i64>,
    action: Action,
    invoice: &str,
) -> Option<OrderMessage> {
    let order_id = order.id?;
    let sender = PublicKey::from_str(header.initiator_trade_pubkey.as_str()).ok()?;
    let message = Message::new_order(
        Some(order_id),
        None,
        Some(trade_index),
        action,
        Some(Payload::PaymentRequest(
            Some(order.clone()),
            invoice.to_string(),
            sat_amount,
        )),
    );
    Some(OrderMessage {
        message,
        timestamp: chrono::Utc::now().timestamp(),
        sender,
        order_id: Some(order_id),
        trade_index,
        sat_amount,
        buyer_invoice: Some(invoice.to_string()).filter(|s| !s.is_empty()),
        order_kind: order.kind.or(header.kind),
        is_mine: Some(header.is_mine),
        order_status: order.status,
        order_snapshot: Some(order.clone()),
        buyer_reputation: None,
        seller_reputation: None,
        read: true,
        auto_popup_shown: true,
    })
}

/// Per-order buyer invoice preference when we act as taker on a SELL listing.
/// Stored in-memory only (not persisted to DB); later flows can use it to
/// decide how to pre-fill or submit buyer invoices for that specific order.
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum BuyerInvoicePreference {
    /// Prefer using the saved Settings `ln_address` (Lightning address) as
    /// the buyer invoice source when appropriate.
    UseSavedLnAddress,
    /// Always prompt for a manual BOLT11 or Lightning address for this order.
    ManualInvoice,
}

#[derive(Clone, Debug)]
pub enum OperationResult {
    Success(OrderSuccess),
    /// Payment request required - shows invoice popup for buy orders.
    /// `action` discriminates between the trade hold invoice (`Action::PayInvoice`)
    /// and the anti-abuse bond invoice (`Action::PayBondInvoice`); both arrive
    /// with the same `Payload::PaymentRequest` shape and only differ by action.
    PaymentRequestRequired {
        order: mostro_core::prelude::SmallOrder,
        invoice: String,
        sat_amount: Option<i64>,
        trade_index: i64,
        static_header: OrderChatStaticHeader,
        action: mostro_core::prelude::Action,
    },
    /// Generic informational popup (e.g. AddInvoice confirmation)
    Info(String),
    /// AddInvoice (or bond-payout invoice) send succeeded.
    ///
    /// Always includes `order_id` so the operation-result handler can clear sticky
    /// replacement-invoice tracking. When `remember_buyer_saved_ln_address_for_order`
    /// is true, persist [`BuyerInvoicePreference::UseSavedLnAddress`] for that trade
    /// (handler then normalizes to [`Self::Info`] for display).
    InvoiceSubmitted {
        message: String,
        /// Trade that was updated — clear sticky replacement-invoice tracking.
        order_id: uuid::Uuid,
        remember_buyer_saved_ln_address_for_order: bool,
    },
    Error(String),
    /// Local trade index is behind Mostro; offer sync-and-retry (handled before render).
    TradeIndexOutOfSync {
        retry: crate::ui::pending_trade_index_retry::PendingTradeIndexRetry,
    },
    /// Observer chat loaded successfully from relays.
    ObserverChatLoaded {
        generation: u64,
        messages: Vec<crate::ui::chat::DisputeChatMessage>,
    },
    /// Observer chat fetch failed.
    ObserverChatError {
        generation: u64,
        message: String,
    },
    /// Trade ended (e.g. cooperative cancel confirmed); remove order from Messages and show `message`.
    TradeClosed {
        order_id: uuid::Uuid,
        message: String,
    },
    /// Local-only history cleanup result; remove these order rows from in-memory My Trades cache.
    OrderHistoryDeleted {
        deleted_order_ids: Vec<uuid::Uuid>,
        message: String,
    },
    /// Mostro assigned a dispute to this solver (`AdminTookDispute` saved).
    /// A take-over (the dispute was already `in-progress`) also opens it in
    /// Disputes in Progress.
    DisputeTaken {
        dispute_id: uuid::Uuid,
        message: String,
        takeover: bool,
    },
    /// Users closed a taken dispute themselves (cooperative cancel or release).
    /// Mostro DMs the assigned solver; advance local status and show `message`.
    DisputeClosedByUsers {
        dispute_id: uuid::Uuid,
        status: mostro_core::prelude::DisputeStatus,
        message: String,
    },
    /// Reply to an `AdminOrderInfo` request: the snapshot, or a readable error.
    /// Applied only while the UI still waits for request `seq`.
    AdminOrderInfo {
        seq: u64,
        order_id: uuid::Uuid,
        result: Result<Box<OrderInfo>, String>,
    },
    /// Local-only admin dispute removal; drop from In Progress list / chat maps.
    AdminDisputeDeleted {
        dispute_id: String,
        message: String,
    },
    /// Rebuild [`crate::ui::AppState::my_trades_maker_book`] from SQLite (no UI popup).
    MyTradesMakerBookChanged,
    /// Own identity reputation from `Action::UserInfo` (no UI popup).
    ///
    /// Carries the Mostro and identity pubkeys used for the request so the UI
    /// can ignore stale replies after a key reload or Mostro switch.
    OwnReputationUpdated {
        info: mostro_core::prelude::UserInfo,
        mostro_pubkey: PublicKey,
        identity_pubkey: PublicKey,
        /// Fetch issue order; older completions must not overwrite a newer cache.
        generation: u64,
    },
    /// Background trade event asks the main loop to refetch own reputation (no UI popup).
    ///
    /// The main loop spawns the fetch with its live Mostro pubkey and instance info, so
    /// first-contact PoW always follows the current kind-38385 policy.
    OwnReputationRefreshRequested {
        /// Wait [`crate::util::OWN_REPUTATION_REFRESH_AFTER_SUCCESS_DELAY`] before fetching.
        delayed: bool,
    },
    /// Background post-restore hydrate finished (silent). The main loop loads peer transcripts
    /// from disk and re-emits [`crate::ui::helpers::track_startup_chats`].
    PostRestoreHydrateCompleted {
        report: crate::ui::helpers::RestoreHydrateReport,
    },
    /// Session restore finished: clear stale chat projection, resync My Trades/Messages
    /// from SQLite, spawn background trade-DM and peer-chat relay rebuilds, then show
    /// `message`.
    SessionRestored {
        message: String,
    },
    /// Orders refreshed from Mostro (`Action::Orders`): merge the refreshed rows
    /// (`order_ids`) back into the My Trades and Messages projections, then show
    /// `message`.
    OrdersRefreshed {
        message: String,
        order_ids: Vec<uuid::Uuid>,
    },
    /// Open invoice / waiting popup from a synchronous execute reply (e.g. bond payout DM).
    OpenInvoicePopup {
        notification: MessageNotification,
        order_message: Box<OrderMessage>,
    },
    /// User order chat attachment sent successfully (append local row + show info).
    OrderChatAttachmentSent {
        order_id: String,
        chat_message: crate::ui::UserOrderChatMessage,
        info_message: String,
    },
    // User order chat attachment error (show error popup).
    OrderChatAttachmentError {
        order_id: String,
        error: String,
    },
    /// Blossom upload succeeded but order-chat DM failed; prepared payload kept for retry.
    OrderChatAttachmentSendFailed {
        prepared: crate::ui::helpers::PreparedOrderChatAttachment,
        error: String,
    },
    /// My Trades Shift+K result: read-only chat disclosure for a solver.
    ///
    /// `conv_hex` is the disclosed `K_conv` secret (labelled "Shared key" in
    /// the UI) — the only field shown, and the only one copyable (Press `C`).
    /// The signing key itself is never disclosed.
    ConversationDisclosure {
        conv_hex: String,
        copied_to_clipboard: bool,
    },
}

/// Result of async Lightning address LNURL verification and save (settings flow; not order/dispute).
#[derive(Clone, Debug)]
pub enum LnAddressVerifyResult {
    Verified { message: String },
    Err(String),
}

/// Result of an async Mostro instance info fetch (sent from key handlers to main loop).
#[derive(Clone, Debug)]
pub enum MostroInfoFetchResult {
    /// Authentic revision fetched; apply via `set_mostro_info(Some(..))`.
    Ok {
        info: Box<crate::util::MostroInstanceInfo>,
        message: String,
    },
    /// No kind-38385 event on relay; cached instance info is unchanged.
    NotFound { message: String },
    /// Relay returned unauthentic candidates; cached instance info is unchanged.
    Rejected { message: String },
    /// Relay fetch failed (timeout / unreachable); cached instance info is unchanged.
    FetchFailed { message: String },
    /// Hard failure (invalid settings / pubkey); clears cached instance info.
    Err(String),
}

#[derive(Copy, Clone, Debug, Eq, PartialEq, Default)]
pub enum FormField {
    #[default]
    OrderType,
    Currency,
    AmountSats,
    FiatAmount,
    FiatAmountMax,
    PaymentMethod,
    Premium,
    Invoice,
    ExpirationDays,
    /// Reputation (default) vs full privacy (omit identity proof).
    FullPrivacy,
}

impl FormField {
    pub fn next(self, use_range: bool) -> Self {
        use FormField::*;
        match self {
            OrderType => Currency,
            Currency => AmountSats,
            AmountSats => FiatAmount,
            FiatAmount => {
                if use_range {
                    FiatAmountMax
                } else {
                    PaymentMethod
                }
            }
            FiatAmountMax => PaymentMethod,
            PaymentMethod => Premium,
            Premium => Invoice,
            Invoice => ExpirationDays,
            ExpirationDays => FullPrivacy,
            FullPrivacy => OrderType,
        }
    }

    pub fn prev(self, use_range: bool) -> Self {
        use FormField::*;
        match self {
            OrderType => FullPrivacy,
            Currency => OrderType,
            AmountSats => Currency,
            FiatAmount => AmountSats,
            FiatAmountMax => FiatAmount,
            PaymentMethod => {
                if use_range {
                    FiatAmountMax
                } else {
                    FiatAmount
                }
            }
            Premium => PaymentMethod,
            Invoice => Premium,
            ExpirationDays => Invoice,
            FullPrivacy => ExpirationDays,
        }
    }
}

/// State for the searchable currency dropdown on the Currency field.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CurrencyPicker {
    pub open: bool,      // whether the dropdown overlay is visible
    pub filter: String,  // typed query used to narrow the list
    pub selected: usize, // index into the *filtered* option list
}

/// State for the multi-select payment-method dropdown on the Method field.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PaymentMethodPicker {
    pub open: bool,      // whether the dropdown overlay is visible
    pub filter: String,  // typed query used to narrow the list
    pub selected: usize, // index into the filtered list (including optional custom row)
}

#[derive(Clone, Debug, Default)]
pub struct FormState {
    pub kind: String,            // buy | sell
    pub fiat_code: String,       // e.g. USD, EUR, ARS
    pub fiat_amount: String,     // numeric (single amount or min for range)
    pub fiat_amount_max: String, // max amount for range (optional)
    pub amount: String,          // amount in sats (0 for market)
    pub payment_method: String,  // comma separated
    pub premium: String,         // premium percentage
    pub invoice: String,         // optional invoice
    pub expiration_days: String, // expiration days (minimum 1)
    /// Omit identity proof on create (default `false` = reputation mode).
    pub full_privacy: bool,
    pub focused: FormField,                         // which field is focused
    pub use_range: bool,                            // whether to use fiat range
    pub currency_picker: CurrencyPicker,            // searchable currency dropdown state
    pub payment_method_picker: PaymentMethodPicker, // multi-select method dropdown
}

impl FormState {
    /// Create a default order form used when entering the Create New Order tab.
    pub fn new_default_form() -> Self {
        Self {
            kind: "buy".to_string(),
            fiat_code: "USD".to_string(),
            amount: "0".to_string(),
            premium: "0".to_string(),
            expiration_days: "1".to_string(),
            focused: FormField::Currency,
            ..Default::default()
        }
    }
}

#[derive(Clone, Debug)]
pub struct TakeOrderState {
    pub order: SmallOrder,
    pub amount_input: String, // For range orders: the amount user wants to take
    pub is_range_order: bool, // Whether this is a range order (has min/max)
    pub validation_error: Option<String>, // Error message if amount is invalid
    pub selected_button: bool, // true for YES, false for NO
    /// Omit identity proof when taking (default `false` = reputation mode).
    pub full_privacy: bool,
}

/// Represents a message related to an order
#[derive(Clone, Debug)]
pub struct OrderMessage {
    pub message: Message,
    pub timestamp: i64,
    pub sender: PublicKey,
    pub order_id: Option<uuid::Uuid>,
    pub trade_index: i64,
    pub sat_amount: Option<i64>,
    pub buyer_invoice: Option<String>,
    /// Book side (`buy` / `sell`) for this trade, carried across DMs that omit `Payload::Order`.
    pub order_kind: Option<mostro_core::order::Kind>,
    /// `true` = maker (created the order), `false` = taker.
    ///
    /// `None` = role not hydrated yet (e.g. first take-order DM before `save_order(false)`).
    /// Populated from SQLite in the trade-DM listener after upsert (see `util::dm_utils`).
    pub is_mine: Option<bool>,
    /// Last known Mostro order status for this trade (payload or DB).
    pub order_status: Option<mostro_core::order::Status>,
    /// Stable trade receipt fields for the Messages TRADE card. Carried across
    /// DMs that omit `Payload::Order` (e.g. `PaymentRequest`, payload-less
    /// `FiatSent` / `Release`) so Fiat/Premium/Method do not blank mid-trade.
    pub order_snapshot: Option<SmallOrder>,
    /// Buyer/seller reputation from `Payload::Peer`, kept when a later DM replaces the row.
    pub buyer_reputation: Option<UserInfo>,
    pub seller_reputation: Option<UserInfo>,
    pub read: bool, // Whether the message has been read
    /// Whether we've already shown the automatic popup for this message
    pub auto_popup_shown: bool,
}

/// Drop `new-order` rows and fix selection. Those DMs are not shown in the Messages tab
/// (order creation ack is handled via `send_new_order` / waiting UI).
pub fn strip_new_order_messages_and_clamp_selected(
    messages: &mut Vec<OrderMessage>,
    selected_message_idx: &mut usize,
) {
    messages.retain(|m| !matches!(m.message.get_inner_message_kind().action, Action::NewOrder));
    if *selected_message_idx >= messages.len() {
        *selected_message_idx = messages.len().saturating_sub(1);
    }
}

/// Notification for a new message
#[derive(Clone, Debug)]
pub struct MessageNotification {
    pub order_id: Option<uuid::Uuid>,
    pub message_preview: String,
    pub timestamp: i64,
    pub action: Action,
    pub sat_amount: Option<i64>,
    pub invoice: Option<String>,
    /// Long explanatory text for waiting-phase popups.
    pub body: Option<String>,
    /// Maker bond (Phase 5): pay before the order is published to the book.
    pub maker_bond_publish: bool,
    /// Solver announced by an `AdminTookDispute` DM, when present.
    pub solver_pubkey: Option<String>,
    /// Dispute UUID announced by a dispute DM, when present.
    pub dispute_id: Option<String>,
}

/// Whether an invoice modal is appropriate for the current trade phase.
/// `PayInvoice` is only for `waiting-payment`; after the seller pays, status moves to
/// `waiting-buyer-invoice` and a stale replayed `pay-invoice` DM must not reopen the payment popup.
#[must_use]
pub fn invoice_popup_allowed_for_order_status(
    action: &Action,
    order_status: Option<mostro_core::order::Status>,
) -> bool {
    match action {
        // Strict: only `waiting-payment` still requires paying the hold invoice.
        Action::PayInvoice => matches!(
            order_status,
            Some(mostro_core::order::Status::WaitingPayment)
        ),
        // Anti-abuse bond: taker bond (`WaitingTakerBond`) or maker bond (`WaitingMakerBond`).
        // `None` covers fresh DMs that arrive before the local row hydrates.
        // `Pending` is what the daemon actually embeds in the `PayBondInvoice`
        // PaymentRequest payload (it mirrors the public NIP-69 book bucket — the
        // order stays pending until the bond locks), so real bond rows carry
        // `Pending`, not the bond statuses.
        Action::PayBondInvoice => matches!(
            order_status,
            Some(
                mostro_core::order::Status::WaitingTakerBond
                    | mostro_core::order::Status::WaitingMakerBond
                    | mostro_core::order::Status::Pending
            ) | None
        ),
        Action::AddInvoice => matches!(
            order_status,
            Some(
                mostro_core::order::Status::WaitingBuyerInvoice
                    | mostro_core::order::Status::SettledHoldInvoice
                    // `released` used to jump straight to Success; still accept the
                    // post-retry `add-invoice` if local status was already Success.
                    | mostro_core::order::Status::Success
            ) | None
        ),
        Action::AddBondInvoice => !matches!(
            order_status,
            Some(
                mostro_core::order::Status::Canceled | mostro_core::order::Status::CanceledByAdmin
            )
        ),
        _ => false,
    }
}

/// Whether the local user must act on an invoice/payment popup (`AddInvoice`, `PayInvoice`, `PayBondInvoice`).
///
/// Buy/sell listing kind swaps which side is maker vs taker for each action. When [`OrderMessage::is_mine`]
/// is still `None`, we assume **taker** (same as the Messages timeline): safe for the common pre-`save_order`
/// take-order race; once the DM listener hydrates role from SQLite, `Some(true/false)` drives the decision.
#[must_use]
pub fn local_user_must_act_on_invoice_popup(msg: &OrderMessage, popup_action: &Action) -> bool {
    let is_maker = msg.is_mine.unwrap_or(false);
    match (msg.order_kind, popup_action) {
        (Some(mostro_core::order::Kind::Buy), Action::AddInvoice) => is_maker,
        (Some(mostro_core::order::Kind::Buy), Action::PayInvoice) => !is_maker,
        (Some(mostro_core::order::Kind::Sell), Action::AddInvoice) => !is_maker,
        (Some(mostro_core::order::Kind::Sell), Action::PayInvoice) => is_maker,
        (_, Action::PayBondInvoice) => match msg.order_status {
            Some(mostro_core::order::Status::WaitingMakerBond) => is_maker,
            Some(mostro_core::order::Status::WaitingTakerBond) => !is_maker,
            // The daemon embeds `Pending` in bond payloads (public-book bucket), so
            // real bond rows sit at `Pending` while the bond is unpaid. The bond
            // invoice is only ever sent to the party who must pay it, so the local
            // user is always the actor here — maker or taker.
            Some(mostro_core::order::Status::Pending) => true,
            // Create-order sync path: maker is always the actor before status hydrates.
            None => is_maker,
            _ => false,
        },
        (_, Action::AddBondInvoice) => true,
        (None, Action::PayInvoice) => msg
            .buyer_invoice
            .as_ref()
            .map(|s| !s.is_empty())
            .unwrap_or(false),
        (None, Action::AddInvoice) => false,
        _ => false,
    }
}

/// Explanatory text when the local user is waiting on the counterparty (no invoice action required).
#[must_use]
pub fn waiting_phase_description(msg: &OrderMessage) -> &'static str {
    let is_maker = msg.is_mine.unwrap_or(false);
    let action = msg.message.get_inner_message_kind().action.clone();
    match (msg.order_kind, is_maker, action) {
        (
            Some(mostro_core::order::Kind::Buy),
            true,
            Action::WaitingSellerToPay | Action::PayInvoice,
        ) => "Your order was taken. Waiting for the seller to pay the hold invoice. You will be prompted to add your Lightning invoice when it is your turn.",
        (
            Some(mostro_core::order::Kind::Sell),
            false,
            Action::WaitingSellerToPay | Action::PayInvoice,
        ) => "Waiting for the seller to pay the hold invoice.",
        (
            Some(mostro_core::order::Kind::Buy),
            false,
            Action::WaitingBuyerInvoice | Action::AddInvoice,
        ) => "Waiting for the buyer to add their Lightning invoice.",
        (
            Some(mostro_core::order::Kind::Sell),
            true,
            Action::WaitingBuyerInvoice | Action::AddInvoice,
        ) => "Waiting for the buyer to add their Lightning invoice.",
        (_, true, Action::PayBondInvoice) if msg.order_status == Some(Status::WaitingTakerBond) => {
            "Waiting for the taker to pay the anti-abuse bond."
        }
        (_, true, Action::PayBondInvoice) => {
            "Pay the anti-abuse bond to publish your order to the book."
        }
        // Your order was taken: the next actionable prompt (invoice/payment) arrives
        // as a follow-up DM, so this phase is informational, not something to act on.
        (_, _, Action::BuyerTookOrder) => {
            "Your order was taken. Waiting for the trade to proceed."
        }
        _ => "Waiting for the counterparty. No action is required from you right now.",
    }
}

/// Short phase title for waiting-phase popups.
#[must_use]
pub fn waiting_phase_short_label(msg: &OrderMessage) -> &'static str {
    let is_maker = msg.is_mine.unwrap_or(false);
    let action = msg.message.get_inner_message_kind().action.clone();
    match (msg.order_kind, is_maker, action) {
        (_, true, Action::PayBondInvoice) if msg.order_status == Some(Status::WaitingTakerBond) => {
            "Waiting for Taker Bond"
        }
        (_, true, Action::PayBondInvoice) => "Maker Bond Required",
        (
            Some(mostro_core::order::Kind::Buy),
            true,
            Action::WaitingSellerToPay | Action::PayInvoice,
        )
        | (
            Some(mostro_core::order::Kind::Sell),
            false,
            Action::WaitingSellerToPay | Action::PayInvoice,
        ) => "Waiting for Seller to Pay",
        (
            Some(mostro_core::order::Kind::Buy),
            false,
            Action::WaitingBuyerInvoice | Action::AddInvoice,
        )
        | (
            Some(mostro_core::order::Kind::Sell),
            true,
            Action::WaitingBuyerInvoice | Action::AddInvoice,
        ) => "Waiting for Buyer to Add Invoice",
        _ => "Trade status",
    }
}

/// UI action for a waiting-phase popup (preserves phase semantics for rendering).
#[must_use]
pub fn waiting_popup_action_for_message(msg: &OrderMessage) -> Action {
    match msg.message.get_inner_message_kind().action {
        Action::WaitingBuyerInvoice | Action::AddInvoice => Action::WaitingBuyerInvoice,
        _ => Action::WaitingSellerToPay,
    }
}

/// Build a waiting-phase notification from an order message row.
#[must_use]
pub fn order_message_to_waiting_notification(msg: &OrderMessage) -> MessageNotification {
    let mut notification = order_message_to_notification(msg);
    notification.message_preview = waiting_phase_short_label(msg).to_string();
    notification.body = Some(waiting_phase_description(msg).to_string());
    notification.action = waiting_popup_action_for_message(msg);
    notification
}

/// State for handling invoice input in AddInvoice notifications
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum InvoiceNotificationActionSelection {
    Primary,
    Cancel,
}

/// Feedback after a PayInvoice / PayBondInvoice **C** copy attempt.
///
/// Distinguishes confirmed native copy from an OSC 52 write that was only
/// flushed (terminal may ignore it) so the UI does not claim the invoice is
/// on the system clipboard when it may not be.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum InvoiceClipboardFeedback {
    #[default]
    None,
    Copied,
    SentToTerminal,
}

impl InvoiceClipboardFeedback {
    #[must_use]
    pub fn is_active(self) -> bool {
        !matches!(self, Self::None)
    }

    #[must_use]
    pub fn status_line(self) -> Option<&'static str> {
        match self {
            Self::None => None,
            Self::Copied => Some("✓ Invoice copied to clipboard!"),
            Self::SentToTerminal => Some("✓ Invoice sent to terminal clipboard"),
        }
    }
}

/// Invoice popup state: typed input for AddInvoice, or PayInvoice / PayBondInvoice display.
///
/// Pay popups prefer a QR (`show_qr`); SPACE toggles the wrapped bolt11, and
/// render falls back to text when the terminal cannot fit even a compact code.
#[derive(Clone, Debug)]
pub struct InvoiceInputState {
    pub invoice_input: String,
    pub focused: bool,
    pub just_pasted: bool, // Flag to ignore Enter immediately after paste
    /// Copy feedback for **C** (native vs OSC 52).
    pub clipboard_feedback: InvoiceClipboardFeedback,
    /// Vertical scroll offset for long invoice display (PayInvoice popup).
    pub scroll_y: u16,
    /// Selected action in AddInvoice/PayInvoice popup.
    pub action_selection: InvoiceNotificationActionSelection,
    /// Prefer the QR view in PayInvoice / PayBondInvoice popups (SPACE toggles).
    /// Render still falls back to text when the terminal cannot fit the code.
    pub show_qr: bool,
}

impl InvoiceInputState {
    /// Display-only state for PayInvoice / PayBondInvoice (QR on by default).
    pub fn display_only() -> Self {
        Self {
            invoice_input: String::new(),
            focused: false,
            just_pasted: false,
            clipboard_feedback: InvoiceClipboardFeedback::None,
            scroll_y: 0,
            action_selection: InvoiceNotificationActionSelection::Primary,
            show_qr: true,
        }
    }

    /// Text-input state for AddInvoice / AddBondInvoice popups.
    pub fn for_input(invoice_input: String, focused: bool) -> Self {
        Self {
            invoice_input,
            focused,
            ..Self::display_only()
        }
    }
}

impl Default for InvoiceInputState {
    fn default() -> Self {
        Self::display_only()
    }
}

/// State for handling key input (pubkey or privkey) in admin settings
#[derive(Clone, Debug)]
pub struct KeyInputState {
    pub key_input: String,
    pub focused: bool,
    pub just_pasted: bool, // Flag to ignore Enter immediately after paste
}

/// YES/NO selection for `ViewingMessage` popups (FiatSentOk, My Trades actions, etc.).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ThreeState {
    Yes,
    No,
    Cancel,
}

impl ThreeState {
    pub const fn next(self) -> Self {
        match self {
            Self::Yes => Self::No,
            Self::No => Self::Cancel,
            Self::Cancel => Self::Yes,
        }
    }

    pub const fn prev(self) -> Self {
        match self {
            Self::Yes => Self::Cancel,
            Self::No => Self::Yes,
            Self::Cancel => Self::No,
        }
    }

    pub const fn index(self) -> u8 {
        match self {
            Self::Yes => 0,
            Self::No => 1,
            Self::Cancel => 2,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ViewingMessageButtonSelection {
    /// `true` = YES highlighted, `false` = NO.
    Two { yes_selected: bool },
    /// Hold-invoice confirmation only: YES / NO / CANCEL.
    Three(ThreeState),
}

impl ViewingMessageButtonSelection {
    pub fn cycle_three_prev(&mut self) {
        if let Self::Three(selected) = self {
            *selected = selected.prev();
        }
    }

    pub fn cycle_three_next(&mut self) {
        if let Self::Three(selected) = self {
            *selected = selected.next();
        }
    }
}

/// State for viewing a simple message popup
#[derive(Clone, Debug)]
pub struct MessageViewState {
    pub message_content: String, // The message content to display
    pub order_id: Option<uuid::Uuid>,
    pub action: Action,
    pub button_selection: ViewingMessageButtonSelection,
}

/// Rate counterparty after Mostro prompts with `action: rate` (daemon resolves peer by order id).
#[derive(Clone, Debug)]
pub struct RatingOrderState {
    pub order_id: uuid::Uuid,
    /// 1..=5 (`mostro_core::MIN_RATING`..=`MAX_RATING`).
    pub selected_rating: u8,
}

/// Build a `MessageNotification` from an `OrderMessage` for use in popups.
pub fn order_message_to_notification(msg: &OrderMessage) -> MessageNotification {
    let inner_message_kind = msg.message.get_inner_message_kind();
    let action = inner_message_kind.action.clone();

    let action_str = match action {
        Action::NewOrder => "New Order created",
        Action::AddInvoice => {
            if add_invoice_is_after_failed_payment(msg.order_status) {
                "New Invoice After Failed Payment"
            } else {
                "Invoice Request"
            }
        }
        Action::AddBondInvoice => "Bond Payout Invoice",
        Action::PayInvoice => "Payment Request",
        Action::PayBondInvoice => "Bond Invoice",
        Action::TakeSell => "Take Sell",
        Action::TakeBuy => "Take Buy",
        Action::FiatSent => "Fiat Sent",
        Action::FiatSentOk => "Fiat payment completed",
        Action::WaitingBuyerInvoice => "Waiting for Buyer to Add Invoice",
        Action::WaitingSellerToPay => "Waiting for Seller to Pay",
        Action::HoldInvoicePaymentAccepted => VIEW_MESSAGE_HOLD_INVOICE_PREVIEW,
        Action::BuyerTookOrder => VIEW_MESSAGE_BUYER_TOOK_ORDER_PREVIEW,
        Action::Cancel => "Cancel",
        Action::CooperativeCancelInitiatedByPeer => "Peer requested cooperative cancel",
        Action::Canceled => "Order canceled",
        Action::AdminCanceled => "Order canceled by admin",
        Action::Dispute | Action::DisputeInitiatedByYou => "Dispute",
        Action::DisputeInitiatedByPeer => "Your counterpart opened a dispute",
        Action::AdminTookDispute => "A solver joined the dispute",
        Action::Rate => "Rate Counterparty",
        Action::RateReceived | Action::PurchaseCompleted => "Rate Counterparty completed",
        Action::Release | Action::Released => "Release",
        Action::PaymentFailed => "Payment Failed",
        _ => "Message",
    };

    let body = match action {
        Action::AddBondInvoice => match inner_message_kind.payload.as_ref() {
            Some(Payload::BondPayoutRequest(req)) => {
                Some(bond_payout_notification_body(req.slashed_at))
            }
            _ => None,
        },
        // Post-retry `add-invoice`: Mostro exhausted payout attempts and needs a fresh invoice.
        Action::AddInvoice if add_invoice_is_after_failed_payment(msg.order_status) => {
            Some(add_invoice_after_failed_payment_body())
        }
        // `payment-failed` is a notification only (order stays `settled-hold-invoice`);
        // surface the retry configuration so the buyer knows no action is needed yet.
        Action::PaymentFailed => Some(match inner_message_kind.payload.as_ref() {
            Some(Payload::PaymentFailed(info)) => payment_failed_notification_body(Some(info)),
            _ => payment_failed_notification_body(None),
        }),
        _ => None,
    };
    let solver_pubkey = match (&action, inner_message_kind.payload.as_ref()) {
        (Action::AdminTookDispute, Some(Payload::Peer(peer))) => Some(peer.pubkey.clone()),
        _ => None,
    };
    let dispute_id = match inner_message_kind.payload.as_ref() {
        Some(Payload::Dispute(dispute_id, _)) => Some(dispute_id.to_string()),
        _ => None,
    };

    MessageNotification {
        order_id: msg.order_id,
        message_preview: action_str.to_string(),
        timestamp: msg.timestamp,
        action,
        sat_amount: msg.sat_amount,
        invoice: msg.buyer_invoice.clone(),
        body,
        // Maker-bond publish framing: the daemon embeds `Pending` (not
        // `WaitingMakerBond`) in the maker-bond payload, so also detect it by role.
        maker_bond_publish: msg.order_status == Some(Status::WaitingMakerBond)
            || (msg.order_status == Some(Status::Pending) && msg.is_mine == Some(true)),
        solver_pubkey,
        dispute_id,
    }
}

fn bond_payout_notification_body(slashed_at: i64) -> String {
    let anchor = crate::ui::helpers::format_local_timestamp(slashed_at, "%Y-%m-%d %H:%M")
        .unwrap_or_else(|| "unknown".to_string());
    format!("Slash recorded: {anchor}. Claim deadline = anchor + instance payout window.")
}

/// True when order status is in the post-release payout / replacement-invoice phase
/// (`settled-hold-invoice`, or legacy `success` before a post-retry `add-invoice`).
///
/// This is a **status** helper only. Callers that reopen an invoice popup must also
/// require a sticky id and/or a legacy reopen action (`Released` / `AddInvoice`, …) —
/// not [`Action::PaymentFailed`], which is informational while Mostro still retries.
#[must_use]
pub fn add_invoice_is_after_failed_payment(order_status: Option<Status>) -> bool {
    matches!(
        order_status,
        Some(Status::SettledHoldInvoice | Status::Success)
    )
}

fn add_invoice_after_failed_payment_body() -> String {
    "Lightning payout failed after all retries.\nPaste a new invoice to receive your escrow sats."
        .to_string()
}

/// Buyer-facing body for an [`Action::PaymentFailed`] notification. The Lightning payment
/// to the buyer failed; Mostro retries automatically and the order remains
/// `settled-hold-invoice`. If every retry fails, Mostro later sends `add-invoice`.
fn payment_failed_notification_body(info: Option<&PaymentFailedInfo>) -> String {
    let mut lines = vec!["Lightning payout to your invoice failed.".to_string()];

    match info {
        Some(info) => lines.push(format!(
            "\nMostro will retry automatically:\nUp to {} attempt(s), every {} second(s) apart",
            info.payment_attempts, info.payment_retries_interval
        )),
        None => lines.push("\nMostro will retry automatically.".to_string()),
    }

    lines.push("\nYour sats remain locked in escrow.\nNo action needed yet.".to_string());
    lines.push("\nIf all retries fail, you will be asked for a new invoice.".to_string());

    lines.join("")
}

/// Short, UI-friendly action label for the messages sidebar.
pub fn message_action_compact_label(action: &Action) -> &'static str {
    match action {
        Action::AddInvoice => "Invoice Request",
        Action::AddBondInvoice => "Bond Payout Invoice",
        Action::PayInvoice => "Payment Request",
        Action::PayBondInvoice => "Bond Invoice",
        Action::WaitingBuyerInvoice => "Waiting Buyer Invoice",
        Action::WaitingSellerToPay => "Waiting Seller Payment",
        Action::HoldInvoicePaymentAccepted => "Hold Invoice Accepted",
        Action::BuyerTookOrder => "Buyer Took Order",
        Action::FiatSent => "Fiat Sent",
        Action::FiatSentOk => "Fiat Confirmed",
        Action::Release | Action::Released => "Release sats",
        Action::Dispute | Action::DisputeInitiatedByYou => "Dispute",
        Action::DisputeInitiatedByPeer => "Dispute by Peer",
        Action::AdminTookDispute => "Solver Joined Dispute",
        Action::CantDo => "Action Rejected",
        Action::Canceled => "Canceled",
        Action::AdminCanceled => "Admin Canceled",
        Action::Rate => "Rate Counterparty",
        Action::RateReceived => "Rating Received",
        Action::PaymentFailed => "Payment Failed",
        Action::CooperativeCancelInitiatedByPeer => "Cooperative Cancel Initiated by Peer",
        Action::CooperativeCancelInitiatedByYou => "Cooperative Cancel Initiated by You",
        Action::NewOrder => "New Order Created",
        _ => "Unknown Message",
    }
}

/// Status-aware compact label for Messages sidebar/detail.
/// Keeps terminal statuses from showing stale action text after reboot replay.
pub fn message_action_compact_label_for_message(msg: &OrderMessage) -> &'static str {
    match msg.order_status {
        // Bond rows carry `Pending` from the daemon payload (public-book bucket);
        // don't mask the outstanding bond payment as a plain pending book order.
        Some(Status::Pending)
            if matches!(
                msg.message.get_inner_message_kind().action,
                Action::PayBondInvoice
            ) =>
        {
            message_action_compact_label(&Action::PayBondInvoice)
        }
        Some(Status::Pending) => "Pending order",
        Some(Status::Success) => "Trade Completed",
        Some(Status::SettledByAdmin) => "Settled by admin",
        Some(Status::CompletedByAdmin) => "Completed by admin",
        Some(Status::Canceled) => "Canceled",
        Some(Status::CanceledByAdmin) => "Admin Canceled",
        Some(Status::CooperativelyCanceled) => "Cooperatively Canceled",
        Some(Status::Dispute) => "Trade in Dispute",
        Some(Status::WaitingBuyerInvoice) => "Waiting Buyer Invoice",
        Some(Status::WaitingPayment) => "Waiting Seller Payment",
        // Post-release payout phase (Mostro still paying / retrying the buyer).
        Some(Status::SettledHoldInvoice) => match msg.message.get_inner_message_kind().action {
            Action::PaymentFailed => "Payment Failed",
            Action::AddInvoice => "New Invoice Required",
            _ => "Waiting for Payout",
        },
        Some(Status::Expired) => "Expired",
        Some(_) | None => {
            message_action_compact_label(&msg.message.get_inner_message_kind().action)
        }
    }
}

/// Emoji glyph for an [`Action`], used to give Messages-tab rows an at-a-glance icon.
/// Mirrors the action set covered by [`message_action_compact_label`] plus a generic fallback.
pub fn message_action_emoji(action: &Action) -> &'static str {
    match action {
        Action::AddInvoice => "🧾",
        Action::AddBondInvoice => "🔒",
        Action::PayInvoice => "⚡",
        Action::PayBondInvoice => "🔒",
        Action::WaitingBuyerInvoice => "⏳",
        Action::WaitingSellerToPay => "⏳",
        Action::HoldInvoicePaymentAccepted => "🔐",
        Action::BuyerTookOrder => "🤝",
        Action::FiatSent => "💸",
        Action::FiatSentOk => "✅",
        Action::Release | Action::Released => "🔓",
        Action::Dispute | Action::DisputeInitiatedByYou | Action::DisputeInitiatedByPeer => "⚖️",
        Action::Canceled => "❌",
        Action::AdminCanceled => "🛑",
        Action::Rate => "⭐",
        Action::RateReceived => "🌟",
        Action::PaymentFailed => "⚠️",
        Action::CooperativeCancelInitiatedByPeer | Action::CooperativeCancelInitiatedByYou => "✋",
        Action::NewOrder => "🆕",
        _ => "✉️",
    }
}

/// Status-aware emoji for Messages sidebar rows. Prefers [`OrderMessage::order_status`]
/// so terminal/waiting rows do not keep a stale action glyph (e.g. `🆕` after Success).
pub fn message_action_emoji_for_message(msg: &OrderMessage) -> &'static str {
    match msg.order_status {
        Some(Status::Success) => "✅",
        Some(Status::SettledByAdmin) | Some(Status::CompletedByAdmin) => "✅",
        Some(Status::Canceled)
        | Some(Status::CanceledByAdmin)
        | Some(Status::CooperativelyCanceled) => "❌",
        Some(Status::Expired) => "⌛",
        Some(Status::Dispute) => "⚖️",
        Some(Status::FiatSent) => "💸",
        Some(Status::Pending)
        | Some(Status::WaitingPayment)
        | Some(Status::WaitingBuyerInvoice)
        | Some(Status::WaitingTakerBond)
        | Some(Status::WaitingMakerBond) => "⏳",
        // Hold invoice settled: payout in flight, retrying, or awaiting a new invoice.
        Some(Status::SettledHoldInvoice) => match msg.message.get_inner_message_kind().action {
            Action::PaymentFailed => "⚠️",
            Action::AddInvoice => "🧾",
            _ => "⚡",
        },
        Some(Status::InProgress) | Some(Status::Active) => "💬",
        None => message_action_emoji(&msg.message.get_inner_message_kind().action),
    }
}

/// Emoji + color badge summarizing the overall order status (header card, sidebar accents).
/// `None` (status not yet hydrated) renders the same as an active/in-progress trade.
pub fn order_status_badge(status: Option<Status>) -> (&'static str, Color) {
    match status {
        Some(Status::Success) => ("✅", Color::Green),
        Some(Status::SettledByAdmin) | Some(Status::CompletedByAdmin) => ("✅", Color::Green),
        Some(Status::Canceled)
        | Some(Status::CanceledByAdmin)
        | Some(Status::CooperativelyCanceled) => ("❌", Color::Red),
        Some(Status::Expired) => ("⌛", Color::DarkGray),
        Some(Status::Dispute) => ("⚖️", Color::Magenta),
        Some(Status::FiatSent) => ("💸", PRIMARY_COLOR),
        Some(Status::Pending)
        | Some(Status::WaitingPayment)
        | Some(Status::WaitingBuyerInvoice)
        | Some(Status::WaitingTakerBond)
        | Some(Status::WaitingMakerBond) => ("⏳", Color::Yellow),
        Some(Status::SettledHoldInvoice) => ("⚡", Color::Yellow),
        Some(Status::InProgress) | Some(Status::Active) | None => ("💬", PRIMARY_COLOR),
    }
}

/// Own a [`SmallOrder`] from any payload shape that embeds one (standalone order,
/// payment-request with order, or bond-payout request).
pub fn small_order_from_payload(payload: &Option<Payload>) -> Option<SmallOrder> {
    match payload.as_ref()? {
        Payload::Order(o) => Some(o.clone()),
        Payload::PaymentRequest(Some(o), _, _) => Some(o.clone()),
        Payload::BondPayoutRequest(req) => Some(req.order.clone()),
        _ => None,
    }
}

/// Score how useful a snapshot is for the TRADE receipt (higher = richer).
fn snapshot_richness(o: &SmallOrder) -> i32 {
    let mut score = 0;
    if !o.payment_method.trim().is_empty() {
        score += 4;
    }
    if o.fiat_amount > 0 || o.min_amount.is_some() || o.max_amount.is_some() {
        score += 2;
    }
    if !o.fiat_code.trim().is_empty() {
        score += 1;
    }
    if o.amount > 0 {
        score += 1;
    }
    score
}

/// Pick the richest snapshot among payload / prior row / DB-derived candidates.
pub fn merge_order_snapshots(
    incoming: Option<SmallOrder>,
    prior: Option<SmallOrder>,
    from_db: Option<SmallOrder>,
) -> Option<SmallOrder> {
    [incoming, prior, from_db]
        .into_iter()
        .flatten()
        .max_by_key(snapshot_richness)
}

/// STATUS / Next presentation for the Messages detail panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessageStatusPresentation {
    pub emoji: &'static str,
    pub title: &'static str,
    pub color: Color,
    /// `None` for terminal / warning states (no "what's next" callout).
    pub next: Option<&'static str>,
}

/// Single status/role/action-aware mapping for the STATUS banner.
///
/// Prefer persisted [`OrderMessage::order_status`], then fall back to the last
/// DM action. Actionable invoice phases get explicit "do X" copy; waiting phases
/// reuse [`waiting_phase_description`]; terminal/warning states omit Next.
///
/// `replacement_invoice_pending` is true when the order id is in
/// [`AppState::orders_needing_replacement_invoice`] (post-retry AddInvoice received
/// or Esc'd), so the STATUS panel can still prompt after dismiss without treating
/// every `Released` row at `settled-hold-invoice` as a replacement ask.
pub fn message_status_presentation(
    msg: &OrderMessage,
    replacement_invoice_pending: bool,
) -> MessageStatusPresentation {
    let action = msg.message.get_inner_message_kind().action.clone();
    if let Some(text) = message_timeline_warning_for_order_status(msg.order_status)
        .or_else(|| message_timeline_warning(&action))
    {
        let (emoji, color) = if text.contains("dispute") {
            ("⚖️", Color::Magenta)
        } else {
            ("❌", Color::Red)
        };
        return MessageStatusPresentation {
            emoji,
            title: text,
            color,
            next: None,
        };
    }

    match msg.order_status {
        Some(Status::Success) => {
            if matches!(action, Action::Rate) {
                return MessageStatusPresentation {
                    emoji: "⭐",
                    title: "Trade completed",
                    color: Color::Green,
                    next: Some("Rate your counterparty."),
                };
            }
            return MessageStatusPresentation {
                emoji: "✅",
                title: "Trade completed",
                color: Color::Green,
                next: None,
            };
        }
        Some(Status::SettledByAdmin) | Some(Status::CompletedByAdmin) => {
            return MessageStatusPresentation {
                emoji: "✅",
                title: "Trade settled by admin",
                color: Color::Green,
                next: None,
            };
        }
        _ => {}
    }

    // Informational: Mostro failed to pay the buyer and is retrying. Keep the
    // timeline on Wait for Sats; do not look like a normal "no action" wait.
    if matches!(action, Action::PaymentFailed) {
        return MessageStatusPresentation {
            emoji: "⚠️",
            title: "Lightning payout failed",
            color: Color::Yellow,
            next: Some("Mostro is retrying automatically. No action needed yet."),
        };
    }

    // Post-retry replacement invoice: only when Mostro sent `add-invoice` (row
    // action) or Esc marked the order sticky — not for normal payout-in-flight
    // `Released` rows at `settled-hold-invoice`.
    if add_invoice_is_after_failed_payment(msg.order_status)
        && local_user_must_act_on_invoice_popup(msg, &Action::AddInvoice)
        && (matches!(action, Action::AddInvoice) || replacement_invoice_pending)
    {
        return MessageStatusPresentation {
            emoji: "🧾",
            title: "New invoice required",
            color: Color::Yellow,
            next: Some("Press Enter to paste a new Lightning invoice."),
        };
    }

    if let Some(next) = actionable_next_step(msg, &action) {
        let (emoji, title) = match action {
            Action::AddInvoice => ("🧾", "Invoice required"),
            Action::PayInvoice => ("⚡", "Payment required"),
            Action::PayBondInvoice => ("🔒", "Bond payment required"),
            Action::AddBondInvoice => ("🔒", "Bond payout invoice required"),
            Action::Release | Action::FiatSentOk => ("🔓", "Release required"),
            Action::FiatSent | Action::HoldInvoicePaymentAccepted => ("💸", "Confirm fiat sent"),
            Action::CooperativeCancelInitiatedByPeer => ("⚠️", "Cancel requested"),
            Action::Rate => ("⭐", "Rating required"),
            _ => ("👉", "Action required"),
        };
        return MessageStatusPresentation {
            emoji,
            title,
            color: PRIMARY_COLOR,
            next: Some(next),
        };
    }

    MessageStatusPresentation {
        emoji: "✅",
        title: "Trade is on the normal path",
        color: Color::Green,
        next: Some(waiting_phase_description(msg)),
    }
}

/// Explicit next-step copy when the local user must act; `None` when waiting or N/A.
fn actionable_next_step(msg: &OrderMessage, action: &Action) -> Option<&'static str> {
    match action {
        Action::AddInvoice
        | Action::PayInvoice
        | Action::PayBondInvoice
        | Action::AddBondInvoice
            if local_user_must_act_on_invoice_popup(msg, action) =>
        {
            Some(match action {
                Action::AddInvoice => "Add your Lightning invoice to continue.",
                Action::PayInvoice => "Pay the hold invoice to continue.",
                Action::PayBondInvoice => {
                    // Only advertise the Enter-to-reopen shortcut when the row still
                    // carries a payable bond invoice (lost after restart until
                    // persisted; expired invoices are unpayable — cancel instead).
                    let has_invoice = msg.buyer_invoice.as_ref().is_some_and(|s| !s.is_empty());
                    let expired = crate::ui::message_notification::bond_invoice_is_expired(
                        msg.buyer_invoice.as_deref(),
                    );
                    let can_reopen = has_invoice && !expired;
                    let maker_publish = msg.order_status == Some(Status::WaitingMakerBond)
                        || (msg.order_status.is_none() && msg.is_mine == Some(true))
                        // The daemon embeds `Pending` in maker-bond payloads too
                        // (neutral placeholder), so detect the maker bond by role.
                        || (msg.order_status == Some(Status::Pending)
                            && msg.is_mine == Some(true));
                    if has_invoice && expired {
                        "Bond invoice expired — cancel the order to retake."
                    } else {
                        match (maker_publish, can_reopen) {
                            (true, true) => {
                                "Press Enter to reopen the bond QR and publish your order to the book."
                            }
                            (true, false) => {
                                "Pay the anti-abuse bond to publish your order to the book."
                            }
                            (false, true) => {
                                "Press Enter to reopen the bond QR and pay the anti-abuse bond."
                            }
                            (false, false) => "Pay the anti-abuse bond to continue.",
                        }
                    }
                }
                Action::AddBondInvoice => "Add a bond payout invoice to claim your share.",
                _ => "Complete the required payment step.",
            })
        }
        Action::FiatSentOk | Action::Release
            if matches!(
                (msg.order_kind, msg.is_mine),
                (Some(mostro_core::order::Kind::Buy), Some(false))
                    | (Some(mostro_core::order::Kind::Sell), Some(true))
            ) =>
        {
            Some("Release sats to complete the trade.")
        }
        Action::FiatSent
            if matches!(
                (msg.order_kind, msg.is_mine),
                (Some(mostro_core::order::Kind::Buy), Some(true))
                    | (Some(mostro_core::order::Kind::Sell), Some(false))
            ) =>
        {
            Some("Confirm that you sent the fiat payment.")
        }
        // Mostro reports the seller's hold invoice is paid: the Enter router
        // (`enter_handlers.rs`) opens the fiat-confirmation popup that sends
        // `FiatSent`, so this is actionable for the buyer — not a waiting phase.
        // Kept unconditional to match that router's actionability classification.
        Action::HoldInvoicePaymentAccepted => {
            Some("Confirm you sent the fiat payment to continue.")
        }
        // Peer asked to cooperatively cancel: the Enter router opens a decision
        // popup, so surface it as a decision rather than a silent waiting state.
        Action::CooperativeCancelInitiatedByPeer => {
            Some("Your counterparty asked to cooperatively cancel — press Enter to review.")
        }
        Action::Rate => Some("Rate your counterparty."),
        _ => None,
    }
}

/// Whether the Messages tab shows `action` as a step the local user must take
/// (same role-aware rule as the status card's next-step copy).
pub fn local_user_must_act(msg: &OrderMessage, action: &Action) -> bool {
    actionable_next_step(msg, action).is_some()
}

/// Book order kind for sidebar: prefer persisted [`OrderMessage::order_kind`], then payload,
/// then take-action hints when the listing side is implied (`take-sell` → sell listing, etc.).
pub fn message_order_kind_label(msg: &OrderMessage) -> &'static str {
    if let Some(k) = msg.order_kind {
        return match k {
            mostro_core::order::Kind::Buy => "BUY",
            mostro_core::order::Kind::Sell => "SELL",
        };
    }
    let inner = msg.message.get_inner_message_kind();
    if let Some(Payload::Order(order)) = &inner.payload {
        if let Some(kind) = order.kind {
            return match kind {
                mostro_core::order::Kind::Buy => "BUY",
                mostro_core::order::Kind::Sell => "SELL",
            };
        }
    }
    match inner.action {
        Action::TakeSell => "SELL",
        Action::TakeBuy => "BUY",
        _ => "N/A",
    }
}

#[derive(Copy, Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
#[repr(u8)]
#[allow(clippy::enum_variant_names)] // Step* names match UI column semantics
pub enum StepLabelsBuy {
    StepPendingOrder = 0,
    StepSellerPayment = 1,
    StepBuyerInvoice = 2,
    StepChatActiveOrder = 3,
    StepSendFiat = 4,
    StepReleaseSats = 5,
    StepRate = 6,
}

#[derive(Copy, Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
#[repr(u8)]
#[allow(clippy::enum_variant_names)] // Step* names match UI column semantics
pub enum StepLabelsSell {
    StepPendingOrder = 0,
    StepBuyerInvoice = 1,
    StepSellerPayment = 2,
    StepChatActiveOrder = 3,
    StepSendFiat = 4,
    StepReleaseSats = 5,
    StepRate = 6,
}
/// Highlighted column (`1`..=`6`) for the Messages tab stepper; buy vs sell use different label order.
#[derive(Copy, Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
#[repr(u8)]
#[allow(clippy::enum_variant_names)] // Step* names match UI "Step N" labels
pub enum FlowStep {
    BuyFlowStep(StepLabelsBuy),
    SellFlowStep(StepLabelsSell),
}

impl FlowStep {
    /// Step index for UI (`1`..=`6`), aligned with stepper labels.
    #[must_use]
    pub const fn step_number(self) -> usize {
        match self {
            FlowStep::BuyFlowStep(step) => step as usize,
            FlowStep::SellFlowStep(step) => step as usize,
        }
    }
}

/// Resolves the highlighted timeline step for the Messages tab (buy and sell listings).
#[must_use]
pub fn message_trade_timeline_step(msg: &OrderMessage) -> FlowStep {
    let action = msg.message.get_inner_message_kind().action.clone();
    match msg.order_kind {
        Some(mostro_core::order::Kind::Buy) => buy_listing_flow_step(msg),
        Some(mostro_core::order::Kind::Sell) => sell_listing_flow_step(msg),
        None => message_buy_flow_step_fallback(&action),
    }
}

/// Buy-listing timeline step: prefers [`OrderMessage::order_status`] + maker/taker for `Kind::Buy`.
pub fn buy_listing_flow_step(msg: &OrderMessage) -> FlowStep {
    let action = msg.message.get_inner_message_kind().action.clone();
    if msg.order_kind != Some(mostro_core::order::Kind::Buy) {
        return message_buy_flow_step_fallback(&action);
    }
    // Takers often see `is_mine: None` until the local row hydrates; default to taker so the
    // highlighted column matches [`listing_timeline_labels`] (taker wording per kind).
    let is_maker = msg.is_mine.unwrap_or(false);
    // Post-fiat / post-release phases are action-specific. While status is still `FiatSent`,
    // `Release`/`Released` must win so the stepper does not fall back to "Wait for Fiat".
    // Do not override canceled/expired/dispute/admin-settled terminals (or Success for
    // Release, which should land on the Rate column via status).
    //
    // Seller ACK after `release` is `HoldInvoicePaymentSettled` (buyer may see
    // `PurchaseCompleted`); both mean release is done — stay on Rate, not SendFiat.
    if matches!(
        &action,
        Action::Rate
            | Action::RateReceived
            | Action::HoldInvoicePaymentSettled
            | Action::PurchaseCompleted
    ) && !timeline_blocks_post_fiat_action_override(msg.order_status, false)
    {
        return FlowStep::BuyFlowStep(StepLabelsBuy::StepRate);
    }
    if matches!(
        &action,
        Action::FiatSentOk | Action::Release | Action::Released | Action::PaymentFailed
    ) && !timeline_blocks_post_fiat_action_override(msg.order_status, true)
    {
        return FlowStep::BuyFlowStep(StepLabelsBuy::StepReleaseSats);
    }
    if let Some(status) = msg.order_status {
        if let Some(step) = listing_step_from_status(mostro_core::order::Kind::Buy, status) {
            return step;
        }
    }
    buy_listing_flow_step_from_action(&action, is_maker)
}

/// Sell-listing timeline step: same pipeline as buy; action fallback matches [`SELL_ORDER_FLOW_STEPS_*`].
pub fn sell_listing_flow_step(msg: &OrderMessage) -> FlowStep {
    let action = msg.message.get_inner_message_kind().action.clone();
    if msg.order_kind != Some(mostro_core::order::Kind::Sell) {
        return message_buy_flow_step_fallback(&action);
    }
    let is_maker = msg.is_mine.unwrap_or(false);
    // Seller release ACK is `HoldInvoicePaymentSettled` (see mostro.network/protocol/release);
    // without this, status still `FiatSent` would briefly highlight StepSendFiat.
    if matches!(
        &action,
        Action::Rate
            | Action::RateReceived
            | Action::HoldInvoicePaymentSettled
            | Action::PurchaseCompleted
    ) && !timeline_blocks_post_fiat_action_override(msg.order_status, false)
    {
        return FlowStep::SellFlowStep(StepLabelsSell::StepRate);
    }
    if matches!(
        &action,
        Action::FiatSentOk | Action::Release | Action::Released | Action::PaymentFailed
    ) && !timeline_blocks_post_fiat_action_override(msg.order_status, true)
    {
        return FlowStep::SellFlowStep(StepLabelsSell::StepReleaseSats);
    }
    if let Some(status) = msg.order_status {
        if let Some(step) = listing_step_from_status(mostro_core::order::Kind::Sell, status) {
            return step;
        }
    }
    sell_listing_flow_step_from_action(&action, is_maker)
}

/// When true, Rate/Release action-priority branches must defer to [`listing_step_from_status`].
///
/// Always blocks cancel/expire/dispute/admin-settled. `block_success` is for Release only:
/// `Success` + Release should fall through to the Rate column, while `Success` + Rate may
/// still use the Rate action override (same column either way).
fn timeline_blocks_post_fiat_action_override(status: Option<Status>, block_success: bool) -> bool {
    match status {
        Some(
            Status::Canceled
            | Status::CanceledByAdmin
            | Status::CooperativelyCanceled
            | Status::Expired
            | Status::Dispute
            | Status::SettledByAdmin
            | Status::CompletedByAdmin,
        ) => true,
        Some(Status::Success) if block_success => true,
        _ => false,
    }
}

/// Shared Mostro `Status` machine; column indices differ for buy vs sell (see [`StepLabelsBuy`] vs [`StepLabelsSell`]).
fn listing_step_from_status(kind: mostro_core::order::Kind, status: Status) -> Option<FlowStep> {
    match kind {
        mostro_core::order::Kind::Buy => match status {
            // Initial stat of order - no green steps visulized, orders is still pending.
            Status::Pending | Status::WaitingTakerBond | Status::WaitingMakerBond => {
                Some(FlowStep::BuyFlowStep(StepLabelsBuy::StepPendingOrder))
            }
            // `WaitingTakerBond` / `WaitingMakerBond`: pre-active bond phases; treat like `Pending`.
            Status::WaitingPayment => Some(FlowStep::BuyFlowStep(StepLabelsBuy::StepSellerPayment)),
            Status::WaitingBuyerInvoice => {
                Some(FlowStep::BuyFlowStep(StepLabelsBuy::StepBuyerInvoice))
            }
            // After seller release: payout in flight (or retrying / new invoice).
            Status::SettledHoldInvoice => {
                Some(FlowStep::BuyFlowStep(StepLabelsBuy::StepReleaseSats))
            }
            Status::InProgress | Status::Active => {
                Some(FlowStep::BuyFlowStep(StepLabelsBuy::StepChatActiveOrder))
            }
            Status::FiatSent => Some(FlowStep::BuyFlowStep(StepLabelsBuy::StepSendFiat)),
            // On completed trades, keep the timeline in the final column even if the latest
            // replayed action is an older pre-success DM (relay ordering / reboot hydration).
            Status::Success => Some(FlowStep::BuyFlowStep(StepLabelsBuy::StepRate)),
            Status::Canceled
            | Status::CanceledByAdmin
            | Status::CooperativelyCanceled
            | Status::Expired
            | Status::Dispute
            | Status::SettledByAdmin
            | Status::CompletedByAdmin => {
                Some(FlowStep::BuyFlowStep(StepLabelsBuy::StepPendingOrder))
            }
        },
        mostro_core::order::Kind::Sell => match status {
            // Initial stat of order - no green steps visulized, orders is still pending.
            Status::Pending | Status::WaitingTakerBond | Status::WaitingMakerBond => {
                Some(FlowStep::SellFlowStep(StepLabelsSell::StepPendingOrder))
            }
            // `WaitingTakerBond` / `WaitingMakerBond`: pre-active bond phases; treat like `Pending`.
            Status::WaitingPayment => {
                Some(FlowStep::SellFlowStep(StepLabelsSell::StepSellerPayment))
            }
            Status::WaitingBuyerInvoice => {
                Some(FlowStep::SellFlowStep(StepLabelsSell::StepBuyerInvoice))
            }
            // After seller release: payout in flight (or retrying / new invoice).
            Status::SettledHoldInvoice => {
                Some(FlowStep::SellFlowStep(StepLabelsSell::StepReleaseSats))
            }
            Status::InProgress | Status::Active => {
                Some(FlowStep::SellFlowStep(StepLabelsSell::StepChatActiveOrder))
            }
            Status::FiatSent => Some(FlowStep::SellFlowStep(StepLabelsSell::StepSendFiat)),
            // On completed trades, keep the timeline in the final column even if the latest
            // replayed action is an older pre-success DM (relay ordering / reboot hydration).
            Status::Success => Some(FlowStep::SellFlowStep(StepLabelsSell::StepRate)),
            Status::Canceled
            | Status::CanceledByAdmin
            | Status::CooperativelyCanceled
            | Status::Expired
            | Status::Dispute
            | Status::SettledByAdmin
            | Status::CompletedByAdmin => {
                Some(FlowStep::SellFlowStep(StepLabelsSell::StepPendingOrder))
            }
        },
    }
}

/// Sell listing: maker = seller (created the sell order), taker = buyer.
fn sell_listing_flow_step_from_action(action: &Action, is_maker: bool) -> FlowStep {
    if is_maker {
        match action {
            Action::WaitingSellerToPay | Action::PayInvoice => {
                FlowStep::SellFlowStep(StepLabelsSell::StepSellerPayment)
            }
            Action::AddInvoice | Action::WaitingBuyerInvoice => {
                FlowStep::SellFlowStep(StepLabelsSell::StepBuyerInvoice)
            }
            Action::HoldInvoicePaymentAccepted => {
                FlowStep::SellFlowStep(StepLabelsSell::StepChatActiveOrder)
            }
            Action::FiatSent => FlowStep::SellFlowStep(StepLabelsSell::StepSendFiat),
            Action::FiatSentOk | Action::Release | Action::Released | Action::PaymentFailed => {
                FlowStep::SellFlowStep(StepLabelsSell::StepReleaseSats)
            }
            Action::Rate
            | Action::RateReceived
            | Action::HoldInvoicePaymentSettled
            | Action::PurchaseCompleted => FlowStep::SellFlowStep(StepLabelsSell::StepRate),
            Action::TakeBuy | Action::TakeSell => {
                FlowStep::SellFlowStep(StepLabelsSell::StepChatActiveOrder)
            }
            _ => FlowStep::SellFlowStep(StepLabelsSell::StepChatActiveOrder),
        }
    } else {
        match action {
            Action::AddInvoice | Action::WaitingBuyerInvoice => {
                FlowStep::SellFlowStep(StepLabelsSell::StepBuyerInvoice)
            }
            Action::PayInvoice | Action::WaitingSellerToPay => {
                FlowStep::SellFlowStep(StepLabelsSell::StepSellerPayment)
            }
            Action::HoldInvoicePaymentAccepted => {
                FlowStep::SellFlowStep(StepLabelsSell::StepChatActiveOrder)
            }
            Action::FiatSent => FlowStep::SellFlowStep(StepLabelsSell::StepSendFiat),
            Action::FiatSentOk | Action::Release | Action::Released | Action::PaymentFailed => {
                FlowStep::SellFlowStep(StepLabelsSell::StepReleaseSats)
            }
            Action::Rate
            | Action::RateReceived
            | Action::HoldInvoicePaymentSettled
            | Action::PurchaseCompleted => FlowStep::SellFlowStep(StepLabelsSell::StepRate),
            Action::TakeBuy | Action::TakeSell => {
                FlowStep::SellFlowStep(StepLabelsSell::StepChatActiveOrder)
            }
            _ => FlowStep::SellFlowStep(StepLabelsSell::StepChatActiveOrder),
        }
    }
}

fn buy_listing_flow_step_from_action(action: &Action, is_maker: bool) -> FlowStep {
    if is_maker {
        match action {
            Action::WaitingSellerToPay => FlowStep::BuyFlowStep(StepLabelsBuy::StepSellerPayment),
            Action::AddInvoice | Action::WaitingBuyerInvoice => {
                FlowStep::BuyFlowStep(StepLabelsBuy::StepBuyerInvoice)
            }
            Action::PayInvoice => FlowStep::BuyFlowStep(StepLabelsBuy::StepSellerPayment),
            Action::HoldInvoicePaymentAccepted => {
                FlowStep::BuyFlowStep(StepLabelsBuy::StepChatActiveOrder)
            }
            Action::FiatSent => FlowStep::BuyFlowStep(StepLabelsBuy::StepSendFiat),
            Action::FiatSentOk | Action::Release | Action::Released | Action::PaymentFailed => {
                FlowStep::BuyFlowStep(StepLabelsBuy::StepReleaseSats)
            }
            Action::Rate
            | Action::RateReceived
            | Action::HoldInvoicePaymentSettled
            | Action::PurchaseCompleted => FlowStep::BuyFlowStep(StepLabelsBuy::StepRate),
            Action::TakeBuy | Action::TakeSell => {
                FlowStep::BuyFlowStep(StepLabelsBuy::StepChatActiveOrder)
            }
            _ => FlowStep::BuyFlowStep(StepLabelsBuy::StepChatActiveOrder),
        }
    } else {
        match action {
            Action::PayInvoice | Action::WaitingSellerToPay => {
                FlowStep::BuyFlowStep(StepLabelsBuy::StepSellerPayment)
            }
            Action::HoldInvoicePaymentAccepted => {
                FlowStep::BuyFlowStep(StepLabelsBuy::StepChatActiveOrder)
            }
            Action::WaitingBuyerInvoice | Action::AddInvoice => {
                FlowStep::BuyFlowStep(StepLabelsBuy::StepBuyerInvoice)
            }
            Action::FiatSent => FlowStep::BuyFlowStep(StepLabelsBuy::StepSendFiat),
            Action::FiatSentOk | Action::Release | Action::Released | Action::PaymentFailed => {
                FlowStep::BuyFlowStep(StepLabelsBuy::StepReleaseSats)
            }
            Action::Rate
            | Action::RateReceived
            | Action::HoldInvoicePaymentSettled
            | Action::PurchaseCompleted => FlowStep::BuyFlowStep(StepLabelsBuy::StepRate),
            Action::TakeBuy | Action::TakeSell => {
                FlowStep::BuyFlowStep(StepLabelsBuy::StepChatActiveOrder)
            }
            _ => FlowStep::BuyFlowStep(StepLabelsBuy::StepChatActiveOrder),
        }
    }
}

/// Action-only fallback for non-buy listings or unknown role/status.
pub fn message_buy_flow_step_fallback(action: &Action) -> FlowStep {
    match action {
        Action::AddInvoice | Action::WaitingBuyerInvoice => {
            FlowStep::BuyFlowStep(StepLabelsBuy::StepBuyerInvoice)
        }
        Action::PayInvoice | Action::WaitingSellerToPay => {
            FlowStep::BuyFlowStep(StepLabelsBuy::StepSellerPayment)
        }
        Action::HoldInvoicePaymentAccepted => {
            FlowStep::BuyFlowStep(StepLabelsBuy::StepChatActiveOrder)
        }
        Action::TakeBuy | Action::TakeSell => {
            FlowStep::BuyFlowStep(StepLabelsBuy::StepChatActiveOrder)
        }
        Action::FiatSent => FlowStep::BuyFlowStep(StepLabelsBuy::StepSendFiat),
        Action::FiatSentOk | Action::Release | Action::Released | Action::PaymentFailed => {
            FlowStep::BuyFlowStep(StepLabelsBuy::StepReleaseSats)
        }
        Action::Rate
        | Action::RateReceived
        | Action::HoldInvoicePaymentSettled
        | Action::PurchaseCompleted => FlowStep::BuyFlowStep(StepLabelsBuy::StepRate),
        _ => FlowStep::BuyFlowStep(StepLabelsBuy::StepChatActiveOrder),
    }
}

/// Labels for the six timeline steps (wording); column order matches [`StepLabelsBuy`] / [`StepLabelsSell`].
pub fn listing_timeline_labels(msg: &OrderMessage) -> [StepLabel; 6] {
    match msg.order_kind {
        Some(mostro_core::order::Kind::Buy) => match msg.is_mine {
            Some(true) => BUY_ORDER_FLOW_STEPS_MAKER,
            // Unknown role: use buy-listing taker copy (matches default in [`buy_listing_flow_step`]).
            Some(false) | None => BUY_ORDER_FLOW_STEPS_TAKER,
        },
        Some(mostro_core::order::Kind::Sell) => match msg.is_mine {
            Some(true) => SELL_ORDER_FLOW_STEPS_MAKER,
            Some(false) | None => SELL_ORDER_FLOW_STEPS_TAKER,
        },
        None => GENERIC_ORDER_FLOW_STEPS_TAKER,
    }
}

/// Warning text for non-happy path trade actions.
pub fn message_timeline_warning(action: &Action) -> Option<&'static str> {
    match action {
        Action::Canceled => Some("Trade canceled"),
        Action::AdminCanceled => Some("Trade canceled by admin"),
        Action::Dispute | Action::DisputeInitiatedByYou | Action::DisputeInitiatedByPeer => {
            Some("Trade in dispute state")
        }
        _ => None,
    }
}

/// Warning text from persisted [`OrderMessage::order_status`] (preferred over last DM [`Action`] when they disagree).
pub fn message_timeline_warning_for_order_status(
    status: Option<mostro_core::order::Status>,
) -> Option<&'static str> {
    let s = status?;
    match s {
        Status::Canceled => Some("Trade canceled"),
        Status::CanceledByAdmin => Some("Trade canceled by admin"),
        Status::CooperativelyCanceled => Some("Trade cooperatively canceled"),
        Status::Expired => Some("Trade expired"),
        Status::Dispute => Some("Trade in dispute state"),
        _ => None,
    }
}

/// Apply color coding to order kind cells (adapted for ratatui)
pub fn apply_kind_color(kind: &mostro_core::order::Kind) -> Style {
    match kind {
        mostro_core::order::Kind::Buy => Style::default().fg(Color::Green),
        mostro_core::order::Kind::Sell => Style::default().fg(Color::Red),
    }
}

#[cfg(test)]
mod message_emoji_and_badge_tests {
    use super::*;

    #[test]
    fn add_invoice_and_pay_invoice_have_distinct_emoji() {
        assert_eq!(message_action_emoji(&Action::AddInvoice), "🧾");
        assert_eq!(message_action_emoji(&Action::PayInvoice), "⚡");
    }

    #[test]
    fn dispute_actions_share_the_scales_emoji() {
        assert_eq!(message_action_emoji(&Action::Dispute), "⚖️");
        assert_eq!(message_action_emoji(&Action::DisputeInitiatedByYou), "⚖️");
        assert_eq!(message_action_emoji(&Action::DisputeInitiatedByPeer), "⚖️");
    }

    #[test]
    fn peer_initiated_dispute_is_labelled_apart_from_our_own() {
        assert_eq!(
            message_action_compact_label(&Action::DisputeInitiatedByPeer),
            "Dispute by Peer"
        );
        assert_eq!(
            message_action_compact_label(&Action::DisputeInitiatedByYou),
            "Dispute"
        );
    }

    #[test]
    fn payment_failed_is_labelled_and_not_unknown() {
        assert_eq!(
            message_action_compact_label(&Action::PaymentFailed),
            "Payment Failed"
        );
        assert_eq!(message_action_emoji(&Action::PaymentFailed), "⚠️");
        let msg = sample_msg(
            Action::PaymentFailed,
            Some(mostro_core::order::Kind::Sell),
            Some(false),
            Some(Status::SettledHoldInvoice),
        );
        assert_eq!(
            message_action_compact_label_for_message(&msg),
            "Payment Failed"
        );
        assert_eq!(message_action_emoji_for_message(&msg), "⚠️");
        let p = message_status_presentation(&msg, false);
        assert_eq!(p.title, "Lightning payout failed");
        assert!(p.next.is_some_and(|n| n.to_lowercase().contains("retry")));
    }

    #[test]
    fn settled_hold_invoice_stays_on_wait_for_sats_not_add_invoice() {
        let msg = sample_msg(
            Action::PaymentFailed,
            Some(mostro_core::order::Kind::Sell),
            Some(false),
            Some(Status::SettledHoldInvoice),
        );
        assert_eq!(
            message_trade_timeline_step(&msg),
            FlowStep::SellFlowStep(StepLabelsSell::StepReleaseSats)
        );
    }

    #[test]
    fn released_at_settled_hold_status_does_not_advertise_replacement_invoice() {
        let msg = sample_msg(
            Action::Released,
            Some(mostro_core::order::Kind::Sell),
            Some(false),
            Some(Status::SettledHoldInvoice),
        );
        let p = message_status_presentation(&msg, false);
        assert_ne!(p.title, "New invoice required");
    }

    #[test]
    fn add_invoice_at_settled_hold_status_advertises_replacement_invoice() {
        let msg = sample_msg(
            Action::AddInvoice,
            Some(mostro_core::order::Kind::Sell),
            Some(false),
            Some(Status::SettledHoldInvoice),
        );
        let p = message_status_presentation(&msg, false);
        assert_eq!(p.title, "New invoice required");
    }

    #[test]
    fn released_with_sticky_marker_advertises_replacement_invoice() {
        let msg = sample_msg(
            Action::Released,
            Some(mostro_core::order::Kind::Sell),
            Some(false),
            Some(Status::SettledHoldInvoice),
        );
        let p = message_status_presentation(&msg, true);
        assert_eq!(p.title, "New invoice required");
    }

    #[test]
    fn solver_assignment_has_a_readable_label() {
        assert_eq!(
            message_action_compact_label(&Action::AdminTookDispute),
            "Solver Joined Dispute"
        );
    }

    #[test]
    fn cant_do_has_a_readable_label() {
        assert_eq!(
            message_action_compact_label(&Action::CantDo),
            "Action Rejected"
        );
    }

    #[test]
    fn notifications_carry_dispute_metadata() {
        let order_id = uuid::Uuid::new_v4();
        let dispute_id = uuid::Uuid::new_v4();
        let mut solver_msg = sample_msg(Action::AdminTookDispute, None, None, None);
        solver_msg.order_id = Some(order_id);
        solver_msg.message = Message::new_order(
            Some(order_id),
            None,
            None,
            Action::AdminTookDispute,
            Some(Payload::Peer(Peer::new("solver-pubkey".to_string(), None))),
        );
        let solver_notification = order_message_to_notification(&solver_msg);
        assert_eq!(
            solver_notification.solver_pubkey.as_deref(),
            Some("solver-pubkey")
        );

        let mut dispute_msg = sample_msg(Action::DisputeInitiatedByYou, None, None, None);
        dispute_msg.order_id = Some(order_id);
        dispute_msg.message = Message::new_dispute(
            Some(order_id),
            None,
            None,
            Action::DisputeInitiatedByYou,
            Some(Payload::Dispute(dispute_id, None)),
        );
        let dispute_notification = order_message_to_notification(&dispute_msg);
        assert_eq!(
            dispute_notification.dispute_id.as_deref(),
            Some(dispute_id.to_string().as_str())
        );
    }

    #[test]
    fn dispute_status_does_not_fall_back_to_unknown_action() {
        let msg = sample_msg(Action::Orders, None, None, Some(Status::Dispute));

        assert_eq!(
            message_action_compact_label_for_message(&msg),
            "Trade in Dispute"
        );
    }

    #[test]
    fn payment_failed_notification_has_preview_and_retry_body() {
        let order_id = uuid::Uuid::new_v4();
        let mut msg = sample_msg(
            Action::PaymentFailed,
            Some(mostro_core::order::Kind::Buy),
            Some(false),
            // Order stays settled-hold-invoice while Mostro retries.
            Some(Status::SettledHoldInvoice),
        );
        msg.order_id = Some(order_id);
        msg.message = Message::new_order(
            Some(order_id),
            None,
            None,
            Action::PaymentFailed,
            Some(Payload::PaymentFailed(PaymentFailedInfo {
                payment_attempts: 3,
                payment_retries_interval: 5,
            })),
        );

        let notification = order_message_to_notification(&msg);
        assert_eq!(notification.message_preview, "Payment Failed");
        assert_eq!(notification.action, Action::PaymentFailed);

        let body = notification
            .body
            .expect("payment-failed notification should carry an explanatory body");
        assert!(body.contains('3'), "body should mention attempts: {body}");
        assert!(body.contains('5'), "body should mention interval: {body}");
        assert!(
            body.to_lowercase().contains("retry"),
            "body should explain retries: {body}"
        );
        assert!(
            body.to_lowercase().contains("new invoice"),
            "body should tell the buyer a new invoice may be requested: {body}"
        );
    }

    #[test]
    fn payment_failed_notification_has_generic_body_without_payload() {
        // Defensive: a `payment-failed` DM missing its payload still surfaces a body.
        let msg = sample_msg(Action::PaymentFailed, None, Some(false), None);
        let notification = order_message_to_notification(&msg);
        assert_eq!(notification.message_preview, "Payment Failed");
        let body = notification
            .body
            .expect("payment-failed notification should always carry a body");
        assert!(body.to_lowercase().contains("retry"), "{body}");
    }

    #[test]
    fn add_invoice_after_failed_payment_has_distinct_preview_and_body() {
        let msg = sample_msg(
            Action::AddInvoice,
            Some(mostro_core::order::Kind::Sell),
            Some(false),
            Some(Status::SettledHoldInvoice),
        );
        let notification = order_message_to_notification(&msg);
        assert_eq!(
            notification.message_preview,
            "New Invoice After Failed Payment"
        );
        let body = notification
            .body
            .expect("post-retry add-invoice should explain why");
        assert!(
            body.to_lowercase().contains("retries") || body.to_lowercase().contains("retry"),
            "{body}"
        );
        assert!(body.to_lowercase().contains("new invoice"), "{body}");
    }

    #[test]
    fn normal_add_invoice_keeps_generic_preview_without_body() {
        let msg = sample_msg(
            Action::AddInvoice,
            Some(mostro_core::order::Kind::Sell),
            Some(false),
            Some(Status::WaitingBuyerInvoice),
        );
        let notification = order_message_to_notification(&msg);
        assert_eq!(notification.message_preview, "Invoice Request");
        assert!(notification.body.is_none());
    }

    #[test]
    fn peer_initiated_dispute_warns_in_the_timeline() {
        assert_eq!(
            message_timeline_warning(&Action::DisputeInitiatedByPeer),
            Some("Trade in dispute state")
        );
    }

    #[test]
    fn unmapped_action_falls_back_to_envelope() {
        assert_eq!(message_action_emoji(&Action::Orders), "✉️");
    }

    #[test]
    fn success_status_badge_is_green_check() {
        assert_eq!(
            order_status_badge(Some(Status::Success)),
            ("✅", Color::Green)
        );
    }

    #[test]
    fn cancel_variants_badge_as_red_cross() {
        assert_eq!(
            order_status_badge(Some(Status::Canceled)),
            ("❌", Color::Red)
        );
        assert_eq!(
            order_status_badge(Some(Status::CanceledByAdmin)),
            ("❌", Color::Red)
        );
        assert_eq!(
            order_status_badge(Some(Status::CooperativelyCanceled)),
            ("❌", Color::Red)
        );
    }

    #[test]
    fn waiting_phases_badge_as_yellow_hourglass() {
        assert_eq!(
            order_status_badge(Some(Status::WaitingBuyerInvoice)),
            ("⏳", Color::Yellow)
        );
        assert_eq!(
            order_status_badge(Some(Status::WaitingMakerBond)),
            ("⏳", Color::Yellow)
        );
    }

    #[test]
    fn dispute_status_badges_as_magenta_scales() {
        assert_eq!(
            order_status_badge(Some(Status::Dispute)),
            ("⚖️", Color::Magenta)
        );
    }

    #[test]
    fn admin_settled_badge_is_green_check_not_dispute_scales() {
        assert_eq!(
            order_status_badge(Some(Status::SettledByAdmin)),
            ("✅", Color::Green)
        );
    }

    #[test]
    fn none_status_defaults_to_active_chat_badge() {
        assert_eq!(order_status_badge(None), ("💬", PRIMARY_COLOR));
        assert_eq!(
            order_status_badge(Some(Status::InProgress)),
            ("💬", PRIMARY_COLOR)
        );
    }

    fn sample_msg(
        action: Action,
        order_kind: Option<mostro_core::order::Kind>,
        is_mine: Option<bool>,
        order_status: Option<Status>,
    ) -> OrderMessage {
        let keys = Keys::generate();
        OrderMessage {
            message: Message::new_order(None, None, None, action, None),
            timestamp: 0,
            sender: keys.public_key(),
            order_id: None,
            trade_index: 0,
            sat_amount: None,
            buyer_invoice: None,
            order_kind,
            is_mine,
            order_status,
            order_snapshot: None,
            buyer_reputation: None,
            seller_reputation: None,
            read: true,
            auto_popup_shown: true,
        }
    }

    #[test]
    fn sidebar_emoji_prefers_success_status_over_stale_new_order_action() {
        let m = sample_msg(
            Action::NewOrder,
            Some(mostro_core::order::Kind::Buy),
            Some(true),
            Some(Status::Success),
        );
        assert_eq!(message_action_emoji_for_message(&m), "✅");
    }

    #[test]
    fn status_presentation_buy_maker_add_invoice_is_actionable() {
        let m = sample_msg(
            Action::AddInvoice,
            Some(mostro_core::order::Kind::Buy),
            Some(true),
            Some(Status::WaitingBuyerInvoice),
        );
        let p = message_status_presentation(&m, false);
        assert_eq!(p.title, "Invoice required");
        assert_eq!(p.next, Some("Add your Lightning invoice to continue."));
    }

    #[test]
    fn status_presentation_taker_bond_with_invoice_prompts_enter_to_reopen() {
        // Taker on a buy listing at waiting-taker-bond, invoice still on the row:
        // the banner advertises the Enter-to-reopen shortcut for the bond QR.
        let mut m = sample_msg(
            Action::PayBondInvoice,
            Some(mostro_core::order::Kind::Buy),
            Some(false),
            Some(Status::WaitingTakerBond),
        );
        m.buyer_invoice = Some("lnbc1bond".to_string());
        let p = message_status_presentation(&m, false);
        assert_eq!(p.title, "Bond payment required");
        assert_eq!(
            p.next,
            Some("Press Enter to reopen the bond QR and pay the anti-abuse bond.")
        );
    }

    #[test]
    fn status_presentation_taker_bond_without_invoice_omits_reopen_hint() {
        // No invoice on the row (e.g. after restart before persistence): fall back to
        // the generic copy instead of promising a reopen that cannot show a QR.
        let m = sample_msg(
            Action::PayBondInvoice,
            Some(mostro_core::order::Kind::Buy),
            Some(false),
            Some(Status::WaitingTakerBond),
        );
        let p = message_status_presentation(&m, false);
        assert_eq!(p.title, "Bond payment required");
        assert_eq!(p.next, Some("Pay the anti-abuse bond to continue."));
    }

    /// Fully-valid BOLT11 from the lightning-invoice `FromStr` doc example
    /// (timestamp 2021-08-22, 1h expiry): parseable and long expired, so the
    /// expired-bond banner path is deterministic.
    const EXPIRED_BOLT11: &str = "lnbc100p1psj9jhxdqud3jxktt5w46x7unfv9kz6mn0v3jsnp4q0d3p2sfluzdx45tqcsh2pu5qc7lgq0xs578ngs6s0s68ua4h7cvspp5q6rmq35js88zp5dvwrv9m459tnk2zunwj5jalqtyxqulh0l5gflssp5nf55ny5gcrfl30xuhzj3nphgj27rstekmr9fw3ny5989s300gyus9qyysgqcqpcrzjqw2sxwe993h5pcm4dxzpvttgza8zhkqxpgffcrf5v25nwpr3cmfg7z54kuqq8rgqqqqqqqq2qqqqq9qq9qrzjqd0ylaqclj9424x9m8h2vcukcgnm6s56xfgu3j78zyqzhgs4hlpzvznlugqq9vsqqqqqqqlgqqqqqeqq9qrzjqwldmj9dha74df76zhx6l9we0vjdquygcdt3kssupehe64g6yyp5yz5rhuqqwccqqyqqqqlgqqqqjcqq9qrzjqf9e58aguqr0rcun0ajlvmzq3ek63cw2w282gv3z5uupmuwvgjtq2z55qsqqg6qqqyqqqrtnqqqzq3cqygrzjqvphmsywntrrhqjcraumvc4y6r8v4z5v593trte429v4hredj7ms5z52usqq9ngqqqqqqqlgqqqqqqgq9qrzjq2v0vp62g49p7569ev48cmulecsxe59lvaw3wlxm7r982zxa9zzj7z5l0cqqxusqqyqqqqlgqqqqqzsqygarl9fh38s0gyuxjjgux34w75dnc6xp2l35j7es3jd4ugt3lu0xzre26yg5m7ke54n2d5sym4xcmxtl8238xxvw5h5h5j5r6drg6k6zcqj0fcwg";

    #[test]
    fn status_presentation_taker_bond_with_expired_invoice_prompts_cancel_not_reopen() {
        // Expired bond invoice on the row: do not advertise Enter-to-reopen (the QR
        // is unpayable); direct the user to cancel and retake instead.
        let mut m = sample_msg(
            Action::PayBondInvoice,
            Some(mostro_core::order::Kind::Buy),
            Some(false),
            Some(Status::WaitingTakerBond),
        );
        m.buyer_invoice = Some(EXPIRED_BOLT11.to_string());
        let p = message_status_presentation(&m, false);
        assert_eq!(p.title, "Bond payment required");
        assert_eq!(
            p.next,
            Some("Bond invoice expired — cancel the order to retake.")
        );
    }

    #[test]
    fn status_presentation_taker_bond_pending_status_prompts_reopen() {
        // Live-daemon shape: the bond payload embeds `Pending` (public-book bucket),
        // so the row sits at `Pending` while the taker bond is unpaid. The banner
        // must still surface the bond action and the Enter-to-reopen shortcut.
        let mut m = sample_msg(
            Action::PayBondInvoice,
            Some(mostro_core::order::Kind::Sell),
            Some(false),
            Some(Status::Pending),
        );
        m.buyer_invoice = Some("lnbc1bond".to_string());
        let p = message_status_presentation(&m, false);
        assert_eq!(p.title, "Bond payment required");
        assert_eq!(
            p.next,
            Some("Press Enter to reopen the bond QR and pay the anti-abuse bond.")
        );
    }

    #[test]
    fn status_presentation_maker_bond_pending_status_uses_publish_copy() {
        // Maker bond rows also carry `Pending` from the daemon; detect the maker
        // publish framing by role so the copy stays accurate.
        let mut m = sample_msg(
            Action::PayBondInvoice,
            Some(mostro_core::order::Kind::Sell),
            Some(true),
            Some(Status::Pending),
        );
        m.buyer_invoice = Some("lnbc1bond".to_string());
        let p = message_status_presentation(&m, false);
        assert_eq!(p.title, "Bond payment required");
        assert_eq!(
            p.next,
            Some("Press Enter to reopen the bond QR and publish your order to the book.")
        );
    }

    #[test]
    fn sidebar_label_pending_bond_row_shows_bond_invoice() {
        // `Pending` + `PayBondInvoice` is an unpaid bond, not a plain book order.
        let m = sample_msg(
            Action::PayBondInvoice,
            Some(mostro_core::order::Kind::Sell),
            Some(false),
            Some(Status::Pending),
        );
        assert_eq!(message_action_compact_label_for_message(&m), "Bond Invoice");
    }

    #[test]
    fn sidebar_label_pending_non_bond_row_stays_pending_order() {
        let m = sample_msg(
            Action::NewOrder,
            Some(mostro_core::order::Kind::Sell),
            Some(true),
            Some(Status::Pending),
        );
        assert_eq!(
            message_action_compact_label_for_message(&m),
            "Pending order"
        );
    }

    #[test]
    fn notification_maker_bond_publish_detected_by_role_when_pending() {
        let maker = sample_msg(
            Action::PayBondInvoice,
            Some(mostro_core::order::Kind::Sell),
            Some(true),
            Some(Status::Pending),
        );
        assert!(order_message_to_notification(&maker).maker_bond_publish);
        let taker = sample_msg(
            Action::PayBondInvoice,
            Some(mostro_core::order::Kind::Sell),
            Some(false),
            Some(Status::Pending),
        );
        assert!(!order_message_to_notification(&taker).maker_bond_publish);
    }

    #[test]
    fn status_presentation_hold_invoice_accepted_is_actionable() {
        // Mostro reports the hold invoice paid; the Enter router opens the
        // fiat-confirmation popup, so STATUS must prompt the buyer to act rather
        // than fall through to the "no action required" waiting default.
        let m = sample_msg(
            Action::HoldInvoicePaymentAccepted,
            Some(mostro_core::order::Kind::Buy),
            Some(true),
            Some(Status::Active),
        );
        let p = message_status_presentation(&m, false);
        assert_eq!(p.emoji, "💸");
        assert_eq!(p.title, "Confirm fiat sent");
        assert_eq!(
            p.next,
            Some("Confirm you sent the fiat payment to continue.")
        );
    }

    #[test]
    fn status_presentation_cooperative_cancel_peer_is_actionable() {
        // Peer-initiated cooperative cancel: Enter opens a decision popup, so STATUS
        // must surface it rather than showing the generic waiting default.
        let m = sample_msg(
            Action::CooperativeCancelInitiatedByPeer,
            Some(mostro_core::order::Kind::Buy),
            Some(true),
            Some(Status::Active),
        );
        let p = message_status_presentation(&m, false);
        assert_eq!(p.emoji, "⚠️");
        assert_eq!(p.title, "Cancel requested");
        assert_eq!(
            p.next,
            Some("Your counterparty asked to cooperatively cancel — press Enter to review.")
        );
    }

    #[test]
    fn status_presentation_buyer_took_order_is_informational_waiting() {
        // "Order taken" is a waiting phase (the actionable prompt arrives later), so
        // it should read as normal-path waiting with specific copy, not "must act".
        let m = sample_msg(
            Action::BuyerTookOrder,
            Some(mostro_core::order::Kind::Sell),
            Some(true),
            Some(Status::Active),
        );
        let p = message_status_presentation(&m, false);
        assert_eq!(p.title, "Trade is on the normal path");
        assert_eq!(
            p.next,
            Some("Your order was taken. Waiting for the trade to proceed.")
        );
    }

    #[test]
    fn status_presentation_success_has_no_waiting_callout() {
        let m = sample_msg(
            Action::Released,
            Some(mostro_core::order::Kind::Buy),
            Some(true),
            Some(Status::Success),
        );
        let p = message_status_presentation(&m, false);
        assert_eq!(p.title, "Trade completed");
        assert!(p.next.is_none());
    }

    #[test]
    fn payment_request_payload_yields_order_snapshot() {
        let order = SmallOrder {
            fiat_amount: 100,
            fiat_code: "USD".to_string(),
            payment_method: "SEPA".to_string(),
            amount: 50_000,
            premium: 1,
            ..Default::default()
        };
        let payload = Some(Payload::PaymentRequest(
            Some(order.clone()),
            "lnbc1…".to_string(),
            None,
        ));
        let snap = small_order_from_payload(&payload).expect("order");
        assert_eq!(snap.fiat_amount, 100);
        assert_eq!(snap.payment_method, "SEPA");
    }

    #[test]
    fn merge_order_snapshots_keeps_richer_prior_over_sparse_incoming() {
        let rich = SmallOrder {
            fiat_amount: 100,
            fiat_code: "EUR".to_string(),
            payment_method: "Revolut".to_string(),
            amount: 10_000,
            premium: 0,
            ..Default::default()
        };
        let sparse = SmallOrder {
            amount: 10_000,
            ..Default::default()
        };
        let merged = merge_order_snapshots(Some(sparse), Some(rich.clone()), None).unwrap();
        assert_eq!(merged.payment_method, "Revolut");
        assert_eq!(merged.fiat_code, "EUR");
    }
}

#[cfg(test)]
mod order_success_placeholder_tests {
    use super::*;
    use nostr_sdk::prelude::Keys;

    fn sample_order_success(
        is_mine: bool,
        status: Option<Status>,
        kind: Option<mostro_core::order::Kind>,
    ) -> OrderSuccess {
        let keys = Keys::generate();
        let order_id = uuid::Uuid::new_v4();
        OrderSuccess {
            order_id: Some(order_id),
            kind,
            amount: 100,
            fiat_code: "EUR".to_string(),
            fiat_amount: 50,
            min_amount: None,
            max_amount: None,
            payment_method: "SEPA".to_string(),
            premium: 0,
            status,
            trade_index: Some(1),
            static_header: Some(OrderChatStaticHeader {
                order_id,
                kind,
                created_at: Some(1),
                trade_index: 1,
                initiator_trade_pubkey: keys.public_key().to_string(),
                is_mine,
                full_privacy: false,
                solver_pubkey: None,
                dispute_id: None,
            }),
        }
    }

    #[test]
    fn maker_placeholder_uses_new_order_action() {
        let os = sample_order_success(
            true,
            Some(Status::Pending),
            Some(mostro_core::order::Kind::Sell),
        );
        let msg = try_placeholder_order_message_from_success(&os).expect("msg");
        assert_eq!(
            msg.message.get_inner_message_kind().action,
            Action::NewOrder
        );
        assert_eq!(msg.order_status, Some(Status::Pending));
    }

    #[test]
    fn taker_waiting_buyer_invoice_uses_waiting_buyer_invoice_action() {
        let os = sample_order_success(
            false,
            Some(Status::WaitingBuyerInvoice),
            Some(mostro_core::order::Kind::Sell),
        );
        let msg = try_placeholder_order_message_from_success(&os).expect("msg");
        assert_eq!(
            msg.message.get_inner_message_kind().action,
            Action::WaitingBuyerInvoice
        );
    }

    #[test]
    fn skips_without_static_header() {
        let mut os = sample_order_success(
            true,
            Some(Status::Pending),
            Some(mostro_core::order::Kind::Sell),
        );
        os.static_header = None;
        assert!(try_placeholder_order_message_from_success(&os).is_none());
    }
}

#[cfg(test)]
mod timeline_step_tests {
    use super::*;
    use nostr_sdk::prelude::Keys;

    fn sample_order_message(
        action: Action,
        order_kind: Option<mostro_core::order::Kind>,
        is_mine: Option<bool>,
        order_status: Option<mostro_core::order::Status>,
    ) -> OrderMessage {
        let keys = Keys::generate();
        OrderMessage {
            message: Message::new_order(None, None, None, action, None),
            timestamp: 0,
            sender: keys.public_key(),
            order_id: None,
            trade_index: 0,
            sat_amount: None,
            buyer_invoice: None,
            order_kind,
            is_mine,
            order_status,
            order_snapshot: None,
            buyer_reputation: None,
            seller_reputation: None,
            read: false,
            auto_popup_shown: false,
        }
    }

    #[test]
    fn buy_maker_add_invoice_maps_to_invoice_step() {
        let m = sample_order_message(
            Action::AddInvoice,
            Some(mostro_core::order::Kind::Buy),
            Some(true),
            None,
        );
        assert_eq!(
            message_trade_timeline_step(&m),
            FlowStep::BuyFlowStep(StepLabelsBuy::StepBuyerInvoice)
        );
    }

    #[test]
    fn sell_maker_pay_invoice_maps_to_seller_payment_step() {
        let m = sample_order_message(
            Action::PayInvoice,
            Some(mostro_core::order::Kind::Sell),
            Some(true),
            None,
        );
        assert_eq!(
            message_trade_timeline_step(&m),
            FlowStep::SellFlowStep(StepLabelsSell::StepSellerPayment)
        );
    }

    #[test]
    fn sell_taker_add_invoice_maps_to_first_column() {
        let m = sample_order_message(
            Action::AddInvoice,
            Some(mostro_core::order::Kind::Sell),
            Some(false),
            None,
        );
        assert_eq!(
            message_trade_timeline_step(&m),
            FlowStep::SellFlowStep(StepLabelsSell::StepBuyerInvoice)
        );
    }

    #[test]
    fn sell_taker_unknown_role_uses_taker_columns_like_is_mine_false() {
        let m = sample_order_message(
            Action::AddInvoice,
            Some(mostro_core::order::Kind::Sell),
            None,
            None,
        );
        assert_eq!(
            message_trade_timeline_step(&m),
            FlowStep::SellFlowStep(StepLabelsSell::StepBuyerInvoice)
        );
        let labels = listing_timeline_labels(&m);
        assert_eq!(labels[0].as_single_line(), "Add Invoice");
    }

    #[test]
    fn sell_success_and_rate_maps_to_rate_step() {
        let m = sample_order_message(
            Action::Rate,
            Some(mostro_core::order::Kind::Sell),
            Some(true),
            Some(mostro_core::order::Status::Success),
        );
        assert_eq!(
            message_trade_timeline_step(&m),
            FlowStep::SellFlowStep(StepLabelsSell::StepRate)
        );
    }

    #[test]
    fn sell_waiting_payment_uses_status_before_action() {
        let m = sample_order_message(
            Action::FiatSent,
            Some(mostro_core::order::Kind::Sell),
            Some(false),
            Some(mostro_core::order::Status::WaitingPayment),
        );
        assert_eq!(
            message_trade_timeline_step(&m),
            FlowStep::SellFlowStep(StepLabelsSell::StepSellerPayment)
        );
    }

    #[test]
    fn buy_taker_release_while_status_still_fiat_sent_stays_on_release_step() {
        // Regression: Release must not fall back to "Wait for Fiat" while DB/status
        // is still FiatSent (common until Mostro confirms Success).
        let m = sample_order_message(
            Action::Release,
            Some(mostro_core::order::Kind::Buy),
            Some(false),
            Some(mostro_core::order::Status::FiatSent),
        );
        assert_eq!(
            message_trade_timeline_step(&m),
            FlowStep::BuyFlowStep(StepLabelsBuy::StepReleaseSats)
        );
    }

    #[test]
    fn sell_maker_released_while_status_still_fiat_sent_stays_on_release_step() {
        let m = sample_order_message(
            Action::Released,
            Some(mostro_core::order::Kind::Sell),
            Some(true),
            Some(mostro_core::order::Status::FiatSent),
        );
        assert_eq!(
            message_trade_timeline_step(&m),
            FlowStep::SellFlowStep(StepLabelsSell::StepReleaseSats)
        );
    }

    #[test]
    fn sell_maker_hold_invoice_payment_settled_while_fiat_sent_goes_to_rate() {
        // Protocol: after seller `release`, Mostro replies with HoldInvoicePaymentSettled.
        // Must not fall through to Status::FiatSent → StepSendFiat.
        let m = sample_order_message(
            Action::HoldInvoicePaymentSettled,
            Some(mostro_core::order::Kind::Sell),
            Some(true),
            Some(mostro_core::order::Status::FiatSent),
        );
        assert_eq!(
            message_trade_timeline_step(&m),
            FlowStep::SellFlowStep(StepLabelsSell::StepRate)
        );
    }

    #[test]
    fn buy_taker_purchase_completed_while_fiat_sent_goes_to_rate() {
        let m = sample_order_message(
            Action::PurchaseCompleted,
            Some(mostro_core::order::Kind::Buy),
            Some(false),
            Some(mostro_core::order::Status::FiatSent),
        );
        assert_eq!(
            message_trade_timeline_step(&m),
            FlowStep::BuyFlowStep(StepLabelsBuy::StepRate)
        );
    }

    #[test]
    fn release_with_success_status_advances_to_rate_step() {
        let m = sample_order_message(
            Action::Released,
            Some(mostro_core::order::Kind::Buy),
            Some(false),
            Some(mostro_core::order::Status::Success),
        );
        assert_eq!(
            message_trade_timeline_step(&m),
            FlowStep::BuyFlowStep(StepLabelsBuy::StepRate)
        );
    }

    #[test]
    fn stale_release_does_not_override_canceled_expired_or_dispute() {
        for status in [
            Status::Canceled,
            Status::CanceledByAdmin,
            Status::CooperativelyCanceled,
            Status::Expired,
            Status::Dispute,
        ] {
            let m = sample_order_message(
                Action::Release,
                Some(mostro_core::order::Kind::Buy),
                Some(false),
                Some(status),
            );
            assert_eq!(
                message_trade_timeline_step(&m),
                FlowStep::BuyFlowStep(StepLabelsBuy::StepPendingOrder),
                "Release must defer to status {status:?}"
            );
        }
    }

    #[test]
    fn stale_rate_does_not_override_canceled_expired_or_dispute() {
        for status in [
            Status::Canceled,
            Status::CanceledByAdmin,
            Status::CooperativelyCanceled,
            Status::Expired,
            Status::Dispute,
        ] {
            let m = sample_order_message(
                Action::Rate,
                Some(mostro_core::order::Kind::Sell),
                Some(true),
                Some(status),
            );
            assert_eq!(
                message_trade_timeline_step(&m),
                FlowStep::SellFlowStep(StepLabelsSell::StepPendingOrder),
                "Rate must defer to status {status:?}"
            );
        }
    }

    #[test]
    fn stale_release_and_rate_do_not_override_admin_settled_terminals() {
        for status in [Status::SettledByAdmin, Status::CompletedByAdmin] {
            let release = sample_order_message(
                Action::Released,
                Some(mostro_core::order::Kind::Buy),
                Some(false),
                Some(status),
            );
            assert_eq!(
                message_trade_timeline_step(&release),
                FlowStep::BuyFlowStep(StepLabelsBuy::StepPendingOrder),
                "Released must defer to {status:?}"
            );
            let rate = sample_order_message(
                Action::RateReceived,
                Some(mostro_core::order::Kind::Sell),
                Some(true),
                Some(status),
            );
            assert_eq!(
                message_trade_timeline_step(&rate),
                FlowStep::SellFlowStep(StepLabelsSell::StepPendingOrder),
                "RateReceived must defer to {status:?}"
            );
        }
    }

    #[test]
    fn buy_taker_pay_bond_invoice_waiting_taker_bond_maps_to_pending_order_step() {
        let m = sample_order_message(
            Action::PayBondInvoice,
            Some(mostro_core::order::Kind::Buy),
            Some(false),
            Some(mostro_core::order::Status::WaitingTakerBond),
        );
        assert_eq!(
            message_trade_timeline_step(&m),
            FlowStep::BuyFlowStep(StepLabelsBuy::StepPendingOrder)
        );
    }

    #[test]
    fn sell_taker_pay_bond_invoice_waiting_taker_bond_maps_to_pending_order_step() {
        let m = sample_order_message(
            Action::PayBondInvoice,
            Some(mostro_core::order::Kind::Sell),
            Some(false),
            Some(mostro_core::order::Status::WaitingTakerBond),
        );
        assert_eq!(
            message_trade_timeline_step(&m),
            FlowStep::SellFlowStep(StepLabelsSell::StepPendingOrder)
        );
    }

    #[test]
    fn buy_maker_pay_bond_waiting_maker_bond_maps_to_pending_order_step() {
        let m = sample_order_message(
            Action::PayBondInvoice,
            Some(mostro_core::order::Kind::Buy),
            Some(true),
            Some(mostro_core::order::Status::WaitingMakerBond),
        );
        assert_eq!(
            message_trade_timeline_step(&m),
            FlowStep::BuyFlowStep(StepLabelsBuy::StepPendingOrder)
        );
    }
}

#[cfg(test)]
mod placeholder_action_tests {
    use super::*;

    #[test]
    fn placeholder_action_maker_waiting_maker_bond() {
        let keys = Keys::generate();
        let order_id = uuid::Uuid::new_v4();
        let os = OrderSuccess {
            order_id: Some(order_id),
            kind: Some(mostro_core::order::Kind::Buy),
            amount: 1000,
            fiat_code: "USD".to_string(),
            fiat_amount: 100,
            min_amount: None,
            max_amount: None,
            payment_method: "SEPA".to_string(),
            premium: 0,
            status: Some(Status::WaitingMakerBond),
            trade_index: Some(2),
            static_header: Some(OrderChatStaticHeader {
                order_id,
                kind: Some(mostro_core::order::Kind::Buy),
                created_at: Some(1),
                trade_index: 2,
                initiator_trade_pubkey: keys.public_key().to_string(),
                is_mine: true,
                full_privacy: false,
                solver_pubkey: None,
                dispute_id: None,
            }),
        };
        let msg = try_placeholder_order_message_from_success(&os).expect("placeholder");
        assert_eq!(
            msg.message.get_inner_message_kind().action,
            Action::PayBondInvoice
        );
    }
}

#[cfg(test)]
mod invoice_popup_role_tests {
    use super::*;

    fn sample_order_message(
        action: Action,
        order_kind: Option<mostro_core::order::Kind>,
        is_mine: Option<bool>,
        order_status: Option<Status>,
    ) -> OrderMessage {
        let keys = Keys::generate();
        OrderMessage {
            message: Message::new_order(None, None, None, action, None),
            timestamp: 0,
            sender: keys.public_key(),
            order_id: None,
            trade_index: 0,
            sat_amount: None,
            buyer_invoice: None,
            order_kind,
            is_mine,
            order_status,
            order_snapshot: None,
            buyer_reputation: None,
            seller_reputation: None,
            read: false,
            auto_popup_shown: false,
        }
    }

    #[test]
    fn buy_maker_waiting_seller_pay_does_not_act_on_pay_invoice() {
        let m = sample_order_message(
            Action::WaitingSellerToPay,
            Some(mostro_core::order::Kind::Buy),
            Some(true),
            None,
        );
        assert!(!local_user_must_act_on_invoice_popup(
            &m,
            &Action::PayInvoice
        ));
    }

    #[test]
    fn buy_taker_pays_hold_invoice() {
        let m = sample_order_message(
            Action::PayInvoice,
            Some(mostro_core::order::Kind::Buy),
            Some(false),
            None,
        );
        assert!(local_user_must_act_on_invoice_popup(
            &m,
            &Action::PayInvoice
        ));
    }

    #[test]
    fn sell_maker_pays_hold_invoice() {
        let m = sample_order_message(
            Action::PayInvoice,
            Some(mostro_core::order::Kind::Sell),
            Some(true),
            None,
        );
        assert!(local_user_must_act_on_invoice_popup(
            &m,
            &Action::PayInvoice
        ));
    }

    #[test]
    fn sell_taker_waiting_seller_pay_does_not_act_on_pay_invoice() {
        let m = sample_order_message(
            Action::WaitingSellerToPay,
            Some(mostro_core::order::Kind::Sell),
            Some(false),
            None,
        );
        assert!(!local_user_must_act_on_invoice_popup(
            &m,
            &Action::PayInvoice
        ));
    }

    #[test]
    fn buy_maker_adds_invoice() {
        let m = sample_order_message(
            Action::AddInvoice,
            Some(mostro_core::order::Kind::Buy),
            Some(true),
            None,
        );
        assert!(local_user_must_act_on_invoice_popup(
            &m,
            &Action::AddInvoice
        ));
    }

    #[test]
    fn sell_taker_adds_invoice() {
        let m = sample_order_message(
            Action::AddInvoice,
            Some(mostro_core::order::Kind::Sell),
            Some(false),
            None,
        );
        assert!(local_user_must_act_on_invoice_popup(
            &m,
            &Action::AddInvoice
        ));
    }

    #[test]
    fn buy_maker_does_not_pay_taker_bond() {
        let m = sample_order_message(
            Action::PayBondInvoice,
            Some(mostro_core::order::Kind::Buy),
            Some(true),
            Some(Status::WaitingTakerBond),
        );
        assert!(!local_user_must_act_on_invoice_popup(
            &m,
            &Action::PayBondInvoice
        ));
    }

    #[test]
    fn buy_maker_pays_bond_waiting_maker_bond() {
        let m = sample_order_message(
            Action::PayBondInvoice,
            Some(mostro_core::order::Kind::Buy),
            Some(true),
            Some(Status::WaitingMakerBond),
        );
        assert!(local_user_must_act_on_invoice_popup(
            &m,
            &Action::PayBondInvoice
        ));
    }

    #[test]
    fn sell_maker_pays_bond_waiting_maker_bond() {
        let m = sample_order_message(
            Action::PayBondInvoice,
            Some(mostro_core::order::Kind::Sell),
            Some(true),
            Some(Status::WaitingMakerBond),
        );
        assert!(local_user_must_act_on_invoice_popup(
            &m,
            &Action::PayBondInvoice
        ));
    }

    #[test]
    fn sell_taker_pays_bond_waiting_taker_bond() {
        let m = sample_order_message(
            Action::PayBondInvoice,
            Some(mostro_core::order::Kind::Sell),
            Some(false),
            Some(Status::WaitingTakerBond),
        );
        assert!(local_user_must_act_on_invoice_popup(
            &m,
            &Action::PayBondInvoice
        ));
    }

    #[test]
    fn invoice_popup_allowed_waiting_maker_bond() {
        assert!(invoice_popup_allowed_for_order_status(
            &Action::PayBondInvoice,
            Some(Status::WaitingMakerBond),
        ));
    }

    #[test]
    fn add_invoice_popup_allowed_after_premature_success() {
        assert!(invoice_popup_allowed_for_order_status(
            &Action::AddInvoice,
            Some(Status::Success),
        ));
        assert!(invoice_popup_allowed_for_order_status(
            &Action::AddInvoice,
            Some(Status::SettledHoldInvoice),
        ));
    }

    /// When `is_mine` is still `None` (pre-`save_order` hydration), timeline defaults to taker;
    /// buy taker must still see PayInvoice as actionable.
    #[test]
    fn buy_taker_unknown_role_still_acts_on_pay_invoice() {
        let m = sample_order_message(
            Action::PayInvoice,
            Some(mostro_core::order::Kind::Buy),
            None,
            None,
        );
        assert!(local_user_must_act_on_invoice_popup(
            &m,
            &Action::PayInvoice
        ));
    }

    /// Unknown role must not be treated as maker for buy AddInvoice (would block maker popup).
    #[test]
    fn buy_maker_unknown_role_does_not_act_on_add_invoice_via_taker_default() {
        let m = sample_order_message(
            Action::AddInvoice,
            Some(mostro_core::order::Kind::Buy),
            None,
            None,
        );
        assert!(!local_user_must_act_on_invoice_popup(
            &m,
            &Action::AddInvoice
        ));
    }

    /// The daemon embeds `Pending` (public-book bucket) in the `PayBondInvoice`
    /// payload, so a live taker-bond row sits at `Pending`: the taker must still
    /// be the acting party or Messages-tab Enter can never reopen the bond QR.
    #[test]
    fn sell_taker_acts_on_bond_when_status_pending() {
        let m = sample_order_message(
            Action::PayBondInvoice,
            Some(mostro_core::order::Kind::Sell),
            Some(false),
            Some(Status::Pending),
        );
        assert!(local_user_must_act_on_invoice_popup(
            &m,
            &Action::PayBondInvoice
        ));
    }

    /// Same `Pending` embedding applies to the maker bond (create-order path).
    #[test]
    fn maker_acts_on_bond_when_status_pending() {
        let m = sample_order_message(
            Action::PayBondInvoice,
            Some(mostro_core::order::Kind::Sell),
            Some(true),
            Some(Status::Pending),
        );
        assert!(local_user_must_act_on_invoice_popup(
            &m,
            &Action::PayBondInvoice
        ));
    }

    #[test]
    fn bond_invoice_popup_allowed_when_status_pending() {
        assert!(invoice_popup_allowed_for_order_status(
            &Action::PayBondInvoice,
            Some(Status::Pending),
        ));
    }

    /// A bond row that advanced past the bond window must still be gated out.
    #[test]
    fn bond_invoice_popup_rejected_after_trade_active() {
        assert!(!invoice_popup_allowed_for_order_status(
            &Action::PayBondInvoice,
            Some(Status::Active),
        ));
    }
}
