use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::account_offer::AccountOffer;
use crate::enterprise::entities::intercompany_payment::{
    AccountSide, IntercompanyPayment, PaymentSide,
};
use crate::enterprise::entities::intercompany_refund::IntercompanyRefund;
use crate::enterprise::entities::intercompany_settlement::{IntercompanySettlement, PairKind};
use crate::enterprise::entities::sharing_link::SharingLink;
use crate::enterprise::value_objects::period::DatePeriod;

/// The balance of a payment between two companies with a different open amount in each.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DifferingBalance {
    pub title_id: Uuid,
    pub open_amount: i64,
    pub other_company_id: Uuid,
    pub other_company_name: String,
    pub other_open_amount: i64,
}

/// The live payment in two companies a settlement is one side of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BothSidesLabel {
    pub pair_id: Uuid,
    pub other_company_name: String,
}

/// The conflict name a commit answers when an offer's link is no longer live, or the active company
/// is not one of its sides, or the account is not the active company's live account (the offer's
/// INSERT ... SELECT wrote no row, or the account FK refused it).
pub const OFFER_TARGET_GONE: &str = "finance.account_offers.target";

/// The account an intercompany payment names, resolved only through an offer to the paying
/// company (ADR 0025 Decision 3, step 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OfferState {
    /// No offer of that account to the company ever existed (or its link was purged): 404.
    Never,
    /// Every offer of it to the company was withdrawn, or its link removed: 422.
    Gone,
    Live(LiveOffer),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LiveOffer {
    pub offer_id: Uuid,
    pub link_id: Uuid,
    /// Read from the offer row, never from the client.
    pub account_company_id: Uuid,
}

/// B's own rows of a payment, with its settlement's breakdown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExpenseView {
    pub settlement_id: Uuid,
    pub title_id: Uuid,
    pub installment_number: i16,
    pub payable_title_id: Uuid,
    pub amount: i64,
    pub interest: i64,
    pub discount: i64,
}

/// A payment in one company's view (ADR 0025 Decision 4, DBA 2.3): the other side's ids are never
/// selected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaymentView {
    pub id: Uuid,
    pub side: PaymentSide,
    pub other_company_name: String,
    pub account_name: String,
    pub description: String,
    pub net: i64,
    pub settled_on: NaiveDate,
    pub other_company_purged: bool,
    pub reversed: bool,
    pub expense: Option<ExpenseView>,
    pub account: Option<AccountSide>,
    pub created_at: DateTime<Utc>,
    /// Paid with a credit card: only such a payment takes a refund. False once the card's company
    /// was purged.
    pub credit_card: bool,
    /// The live refunds, filled by the use cases that show the payment by itself.
    pub refunds: Vec<IntercompanyRefund>,
    /// Of a person's pay, for who may not see it: set by the same use cases, which leave both sides
    /// out.
    pub payroll_hidden: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct PaymentFilter {
    pub side: Option<PaymentSide>,
    pub period: DatePeriod,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedOffer {
    pub offer: AccountOffer,
    pub account_name: String,
    /// The account of a credit card, whose payment may fall in more than one bill.
    pub credit_card: bool,
}

/// Reads of sharing links and account offers (ADR 0025 Decision 1). Every read is scoped by the
/// active company: links by a side, offers by the account's company or the target company.
#[async_trait]
pub trait SharingRepository: Send + Sync {
    /// The live link with that id of which the company is a side.
    async fn find_link(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<SharingLink>, RepositoryError>;

    async fn live_link_between(&self, one: Uuid, other: Uuid) -> Result<bool, RepositoryError>;

    /// The company's live links, `created_at` DESC, `id` DESC.
    async fn links(&self, company_id: Uuid) -> Result<Vec<SharingLink>, RepositoryError>;

    /// The live offers on those links where the company is the account's or the target company,
    /// with the account's name, ordered by the account's name. An offer of a removed account is
    /// left out: a removed account is no longer offered (ADR 0025 Decision 3, step 3).
    async fn offers_on(
        &self,
        company_id: Uuid,
        link_ids: &[Uuid],
    ) -> Result<Vec<NamedOffer>, RepositoryError>;

    /// The live offers to the company on live links, with the account's name; an offer of a
    /// removed account is left out.
    async fn offers_to(&self, company_id: Uuid) -> Result<Vec<NamedOffer>, RepositoryError>;

    /// The live offer of the company's own account on the link, the account removed or not, so its
    /// owner can still withdraw it.
    async fn live_offer(
        &self,
        account_company_id: Uuid,
        link_id: Uuid,
        account_id: Uuid,
    ) -> Result<Option<AccountOffer>, RepositoryError>;

    /// The live offers on the link (to withdraw them with it). No company filter: call it only
    /// with a link already found by `find_link` for the active company.
    async fn live_offers_of_link(
        &self,
        link_id: Uuid,
    ) -> Result<Vec<AccountOffer>, RepositoryError>;

    /// The live offers of the company's own account on every link, the account removed or not, in
    /// link order.
    async fn live_offers_of_account(
        &self,
        account_company_id: Uuid,
        account_id: Uuid,
    ) -> Result<Vec<AccountOffer>, RepositoryError>;

    /// The offer of that account to the company, live first (ADR 0025 Decision 3, step 3).
    async fn offer_state(
        &self,
        offered_to_company_id: Uuid,
        account_id: Uuid,
    ) -> Result<OfferState, RepositoryError>;

    /// The whole payment row where the company is a side, reversed or not; for writes only, never
    /// answered as is.
    async fn intercompany_payment(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<IntercompanyPayment>, RepositoryError>;

    /// The payment in the company's view, reversed or not.
    async fn intercompany_view(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<PaymentView>, RepositoryError>;

    /// The payments where the company is a side, `settled_on` DESC, `created_at` DESC, `id` DESC.
    async fn intercompany_views(
        &self,
        company_id: Uuid,
        filter: &PaymentFilter,
        page: &PageRequest,
    ) -> Result<Page<PaymentView>, RepositoryError>;

    /// Those payments where the company is a side, in its view (labels of AC-11).
    async fn intercompany_views_of(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<PaymentView>, RepositoryError>;

    /// Of these bills, movements and payments of the company, the ones of a payroll payment with
    /// another company's account, or of its refund: the rule of `find_payroll_record_ids`.
    async fn intercompany_payroll(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashSet<Uuid>, RepositoryError>;

    /// The whole refund row where the company is a side, reversed or not.
    async fn intercompany_refund(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<IntercompanyRefund>, RepositoryError>;

    /// The whole row of a pair of this kind where the company is a side, reversed or not (#140 A3,
    /// SOC-22).
    async fn intercompany_settlement(
        &self,
        company_id: Uuid,
        id: Uuid,
        kind: PairKind,
    ) -> Result<Option<IntercompanySettlement>, RepositoryError>;

    /// By settlement: those of the company that belong to a live pair of kind `payment` whose
    /// other company still has its side.
    async fn paid_on_both_sides(
        &self,
        company_id: Uuid,
        settlement_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, BothSidesLabel>, RepositoryError>;

    /// The balances with other companies of live payments where what is open here isn't what is
    /// open there, `settled_on` of the payment DESC, then id; for writes and for who may read both
    /// companies, never answered as is.
    async fn differing_balances(
        &self,
        company_id: Uuid,
    ) -> Result<Vec<DifferingBalance>, RepositoryError>;

    /// The live refunds of those payments where the company is a side, by date, `created_at` and
    /// id.
    async fn intercompany_refunds_of(
        &self,
        company_id: Uuid,
        payment_ids: &[Uuid],
    ) -> Result<Vec<IntercompanyRefund>, RepositoryError>;

    /// The payment of each of those refunds where the company is a side, and the other company's
    /// name.
    async fn intercompany_refund_payments(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, (Uuid, String)>, RepositoryError>;
}
