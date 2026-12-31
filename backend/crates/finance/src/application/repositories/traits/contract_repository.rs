use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::contract::Contract;
use crate::enterprise::entities::contract_advance::{ContractAdvance, ContractAdvanceMove};
use crate::enterprise::entities::partner_contract::Stamp;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::contract_number::ContractNumber;
use crate::enterprise::value_objects::payment_modality::PaymentModality;
use crate::enterprise::value_objects::value_left::ValueLeft;

/// An advance on a contract, with the day and the account of its entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractAdvanceLine {
    pub advance: ContractAdvance,
    pub paid_on: NaiveDate,
    pub account_id: Uuid,
    pub moves: Vec<AdvanceMoveLine>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdvanceMoveLine {
    pub entry: ContractAdvanceMove,
    /// The bill a deduction was taken off.
    pub title_id: Option<Uuid>,
    /// The day of that bill's load.
    pub load_on: Option<NaiveDate>,
    /// The bill is a fixation's, and `load_on` its day.
    pub fixation: bool,
    /// The account the returned money moved in.
    pub account_id: Option<Uuid>,
}

/// Whose money an entry of the account is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdvanceEntry {
    Registered,
    Linked,
    Returned,
}

impl ContractAdvanceLine {
    /// The note and why anything was undone.
    pub fn hide_texts(&mut self) {
        self.advance.notes = None;
        let moves = self.moves.iter_mut().map(|used| &mut used.entry.reversed);
        for reversal in std::iter::once(&mut self.advance.reversed)
            .chain(moves)
            .flatten()
        {
            reversal.reason.clear();
        }
    }

    /// What was deducted and what was returned, without what was undone.
    pub fn moved(&self) -> (i64, i64) {
        self.moves
            .iter()
            .map(|line| &line.entry)
            .filter(|entry| entry.is_live())
            .fold((0, 0), |(deducted, returned), entry| {
                if entry.is_return() {
                    (deducted, returned + entry.amount)
                } else {
                    (deducted + entry.amount, returned)
                }
            })
    }

    /// Zero once it is reversed.
    pub fn balance(&self) -> i64 {
        if !self.advance.is_live() {
            return 0;
        }
        let (deducted, returned) = self.moved();
        self.advance.amount - deducted - returned
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoadWatch {
    pub contract_id: Uuid,
    /// Grams loaded above the quantity; 0 or less when there are none.
    pub over: i64,
    /// Grams of the loads dated outside the delivery period.
    pub outside: i64,
    pub last_load: Option<NaiveDate>,
    pub over_seen: i64,
    pub outside_seen: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Removal {
    pub contract_id: Uuid,
    pub kind: ContractKind,
    pub number: Option<String>,
    pub partner_id: Uuid,
    pub note: RemovalNote,
    pub removed_at: DateTime<Utc>,
}

/// Who removed a contract and why. Neither is known of one from before each was recorded.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RemovalNote {
    pub by: Option<Uuid>,
    pub reason: Option<String>,
}

impl RemovalNote {
    /// The reason is asked from everyone, and only a key gives it without being a person.
    pub fn by_integration(&self) -> bool {
        self.by.is_none() && self.reason.is_some()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ContractFilter {
    pub kind: Option<ContractKind>,
    pub partner_id: Option<Uuid>,
    pub product_id: Option<Uuid>,
    pub harvest_id: Option<Uuid>,
    pub payment_modality: Option<PaymentModality>,
    pub open: Option<bool>,
    pub number: Option<String>,
    pub broker_id: Option<Uuid>,
    pub signed: Option<bool>,
    pub complete: Option<bool>,
    /// Whether something advanced on it is left.
    pub advance_balance: Option<bool>,
    /// Only the removed ones, which no other read of the list brings.
    pub removed: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ContractTotals {
    /// Grams. In a contract by value, reversed loads count neither here nor in any other figure.
    pub delivered: i64,
    /// Cents: the gross value of the priced loads, each rounded once.
    pub delivered_value: i64,
    pub priced_quantity: i64,
    pub average_price: Option<i64>,
    pub fixed: i64,
    pub fixation_average_price: Option<i64>,
    pub unpriced_delivered: i64,
    pub covered: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AggregateFigure {
    pub quantity: i64,
    pub unpriced_quantity: i64,
    pub value: Option<i64>,
}

impl AggregateFigure {
    pub const ZERO: Self = Self {
        quantity: 0,
        unpriced_quantity: 0,
        value: Some(0),
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContractGroupTotals {
    pub harvest_id: Uuid,
    pub product_id: Uuid,
    pub kind: ContractKind,
    pub open: bool,
    pub contracted: AggregateFigure,
    pub to_move: AggregateFigure,
    /// The contracts by value, which add nothing to the figures above.
    pub by_value: ValueLeft,
}

#[async_trait]
pub trait ContractRepository: Send + Sync {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Contract>, RepositoryError>;

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Contract>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &ContractFilter,
        page: &PageRequest,
    ) -> Result<Page<Contract>, RepositoryError>;

    async fn totals(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, ContractTotals>, RepositoryError>;

    async fn aggregate(
        &self,
        company_id: Uuid,
        filter: &ContractFilter,
    ) -> Result<Vec<ContractGroupTotals>, RepositoryError>;

    /// Who tolerated the difference of each contract, when, and how much was missing then (grams,
    /// or cents by value); the others are absent.
    async fn tolerances(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, (Stamp, i64)>, RepositoryError>;

    /// The percentage each contract tolerates missing, in hundredths; the others are absent.
    async fn tolerance_percents(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, i32>, RepositoryError>;

    /// Every open contract of the company, with what the notices need.
    async fn load_watch(&self, company_id: Uuid) -> Result<Vec<LoadWatch>, RepositoryError>;

    /// Contracts removed since `since` whose notice nobody marked as seen.
    async fn unseen_removals(
        &self,
        company_id: Uuid,
        since: DateTime<Utc>,
    ) -> Result<Vec<Removal>, RepositoryError>;

    /// Who removed each of these contracts and why; the ones not removed are absent.
    async fn removal_notes(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, RemovalNote>, RepositoryError>;

    async fn in_use(&self, company_id: Uuid, id: Uuid) -> Result<bool, RepositoryError>;

    /// Everyone these contracts have or had: the partner, the other buyers and the brokers, the ones
    /// who left too. A record with a text typed there names them all, so that whoever is forgotten
    /// takes it with him.
    async fn people(&self, company_id: Uuid, ids: &[Uuid]) -> Result<Vec<Uuid>, RepositoryError>;

    /// The advances of these contracts, reversed ones included, oldest money first.
    async fn advances(
        &self,
        company_id: Uuid,
        contract_ids: &[Uuid],
    ) -> Result<Vec<ContractAdvanceLine>, RepositoryError>;

    async fn advance(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ContractAdvanceLine>, RepositoryError>;

    /// The advance this offset took a part of, the deduction undone or not.
    async fn advance_of_offset(
        &self,
        company_id: Uuid,
        offset_id: Uuid,
    ) -> Result<Option<ContractAdvanceLine>, RepositoryError>;

    /// The advance this return took a part of, the return undone or not.
    async fn advance_of_return(
        &self,
        company_id: Uuid,
        return_id: Uuid,
    ) -> Result<Option<ContractAdvanceLine>, RepositoryError>;

    /// Whether this entry is of a live advance or of a live return of one.
    async fn advance_of_transaction(
        &self,
        company_id: Uuid,
        transaction_id: Uuid,
    ) -> Result<Option<AdvanceEntry>, RepositoryError>;

    /// The open, not removed sale contracts by quantity of the product and harvest of which the
    /// buyer is a buyer (principal or additional), by `delivery_from`, `created_at`, `id`, at most `limit`.
    async fn sale_candidates(
        &self,
        company_id: Uuid,
        buyer_id: Uuid,
        product_id: Uuid,
        harvest_id: Uuid,
        limit: i64,
    ) -> Result<Vec<Contract>, RepositoryError>;

    async fn sale_buyers(&self, company_id: Uuid, id: Uuid) -> Result<Vec<Uuid>, RepositoryError>;

    async fn highest_sequence(
        &self,
        company_id: Uuid,
        kind: ContractKind,
        year: i32,
    ) -> Result<Option<i64>, RepositoryError>;

    async fn number_taken(
        &self,
        company_id: Uuid,
        kind: ContractKind,
        number: &ContractNumber,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError>;
}
