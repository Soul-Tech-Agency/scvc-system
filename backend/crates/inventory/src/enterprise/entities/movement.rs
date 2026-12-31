use std::collections::BTreeSet;

use chrono::{DateTime, Datelike, Days, NaiveDate, SubsecRound, Utc};
use chrono_tz::America::Sao_Paulo;
use shared_kernel::DomainError;
use shared_kernel::value_objects::{MovementKind, TransferPurpose, capped_money};
use uuid::Uuid;

use crate::enterprise::entities::grain_debt_action::sacks_value;
use crate::enterprise::value_objects::movement::line_cost::LineCost;
use crate::enterprise::value_objects::movement::origin::{MovementOrigin, OriginKind};
use crate::enterprise::value_objects::text::REASON;

/// The company, the product, the owner and the harvest of a balance.
pub type BalanceKey = (Uuid, Uuid, Option<Uuid>, Option<Uuid>);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MovementLine {
    company_id: Uuid,
    product_id: Uuid,
    owner_id: Option<Uuid>,
    harvest_id: Option<Uuid>,
    quantity: i64,
    cost: LineCost,
}

impl MovementLine {
    pub fn new(
        company_id: Uuid,
        product_id: Uuid,
        owner_id: Option<Uuid>,
        harvest_id: Option<Uuid>,
        quantity: i64,
        cost: LineCost,
    ) -> Self {
        Self {
            company_id,
            product_id,
            owner_id,
            harvest_id,
            quantity,
            cost,
        }
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn product_id(&self) -> Uuid {
        self.product_id
    }

    pub fn owner_id(&self) -> Option<Uuid> {
        self.owner_id
    }

    pub fn harvest_id(&self) -> Option<Uuid> {
        self.harvest_id
    }

    pub fn quantity(&self) -> i64 {
        self.quantity
    }

    pub fn cost(&self) -> LineCost {
        self.cost
    }

    pub fn balance_key(&self) -> BalanceKey {
        (
            self.company_id,
            self.product_id,
            self.owner_id,
            self.harvest_id,
        )
    }

    fn flipped(&self) -> Result<Self, DomainError> {
        let cost = self.cost.known().ok_or_else(|| {
            invalid(
                "cost",
                "O custo do movimento estornado ainda não foi calculado.",
            )
        })?;
        let out_of_range = || invalid("quantity", "A quantidade está fora do limite.");
        Ok(Self {
            quantity: self.quantity.checked_neg().ok_or_else(out_of_range)?,
            cost: LineCost::Known(cost.checked_neg().ok_or_else(out_of_range)?),
            ..self.clone()
        })
    }
}

/// ADR 0032 D3.3: why a movement cannot be reversed (`error.reason`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotReversible {
    AlreadyReversed,
    IsReversal,
    Other,
}

impl NotReversible {
    pub fn reason(self) -> &'static str {
        match self {
            NotReversible::AlreadyReversed => "already_reversed",
            NotReversible::IsReversal => "is_reversal",
            NotReversible::Other => "not_reversible",
        }
    }

    pub fn message(self) -> &'static str {
        match self {
            NotReversible::AlreadyReversed => "Este movimento já foi estornado.",
            NotReversible::IsReversal => "Um estorno não pode ser estornado.",
            NotReversible::Other => "Este movimento não pode ser estornado.",
        }
    }
}

pub struct MovementDraft {
    pub company_id: Uuid,
    pub kind: MovementKind,
    pub origin: MovementOrigin,
    pub transfer_purpose: Option<TransferPurpose>,
    pub reason: Option<String>,
    pub counterparty_id: Option<Uuid>,
    pub used_in_harvest_id: Option<Uuid>,
    pub occurred_at: DateTime<Utc>,
    pub lines: Vec<MovementLine>,
}

pub struct MovementRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub kind: MovementKind,
    pub origin: MovementOrigin,
    pub transfer_purpose: Option<TransferPurpose>,
    pub reason: Option<String>,
    pub counterparty_id: Option<Uuid>,
    pub used_in_harvest_id: Option<Uuid>,
    pub occurred_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
    pub lines: Vec<MovementLine>,
    pub reversed_by_id: Option<Uuid>,
    pub input_receipt_id: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Movement {
    id: Uuid,
    company_id: Uuid,
    kind: MovementKind,
    origin: MovementOrigin,
    transfer_purpose: Option<TransferPurpose>,
    reason: Option<String>,
    counterparty_id: Option<Uuid>,
    used_in_harvest_id: Option<Uuid>,
    occurred_at: DateTime<Utc>,
    created_at: DateTime<Utc>,
    lines: Vec<MovementLine>,
    reversed_by_id: Option<Uuid>,
    /// The receipt that brought an entry of an input purchase, and whose entry a reversal undoes.
    input_receipt_id: Option<Uuid>,
    negative_balance_confirmed: bool,
    /// A reversal of a manual exit, loss or adjustment (ADR 0032 D4: its
    /// partner lines may go below zero on confirmation). Known only while the
    /// reversal is registered; never stored, so `false` on a restored movement.
    reverses_manual: bool,
    reversed_origin: Option<OriginKind>,
    /// Who is reversing a grain-debt movement; the repository records it on the
    /// action. Never stored on the movement, so `None` on a restored one.
    reversed_by_user: Option<Uuid>,
    /// Why a "Não cobrar" is being undone; the repository records it on the action, never on the
    /// movement, so `None` on a restored one.
    waiver_reversal_reason: Option<String>,
    /// AC-14a: typed by someone who is not the owner, so it may not add to a partner's balance
    /// below zero. Never stored, so `false` on a restored movement.
    keeps_partner_debt: bool,
    /// ADR 0055 D3: a covered portion of a ticket's exit, which may not leave
    /// its balance below zero. Never stored, so `false` on a restored movement.
    within_balance: bool,
    /// EST-12: where undoing a ticket's entry takes the grain out of, and the balance below zero a
    /// person accepted there. Known only while the reversal is registered; never stored, so `None`
    /// on a restored movement.
    undone_from: Option<(BalanceKey, Option<i64>)>,
    /// The price a person typed for a sale by transfer, in cents per saca. It
    /// travels in `MovementRegistered` and in the audit, and `finance` keeps it
    /// on the sale. Never stored here, so `None` on a restored movement.
    price_per_sack: Option<i64>,
    /// Grain given from one partner to another without money, apart from an ordinary correction.
    without_charge: bool,
}

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

impl Movement {
    pub fn new(draft: MovementDraft) -> Result<Self, DomainError> {
        let movement = Self {
            id: Uuid::now_v7(),
            company_id: draft.company_id,
            kind: draft.kind,
            origin: draft.origin,
            transfer_purpose: draft.transfer_purpose,
            reason: REASON.optional(draft.reason.as_deref())?,
            counterparty_id: draft.counterparty_id,
            used_in_harvest_id: draft.used_in_harvest_id,
            occurred_at: draft.occurred_at.trunc_subsecs(6),
            created_at: shared_kernel::now(),
            lines: draft.lines,
            reversed_by_id: None,
            input_receipt_id: None,
            negative_balance_confirmed: false,
            reverses_manual: false,
            reversed_origin: None,
            reversed_by_user: None,
            waiver_reversal_reason: None,
            keeps_partner_debt: false,
            within_balance: false,
            undone_from: None,
            price_per_sack: None,
            without_charge: false,
        };
        movement.check()?;
        if movement.occurred_at > movement.created_at {
            return Err(invalid("occurred_at", "A data não pode ser no futuro."));
        }
        Ok(movement)
    }

    pub fn restore(record: MovementRecord) -> Result<Self, DomainError> {
        let movement = Self {
            id: record.id,
            company_id: record.company_id,
            kind: record.kind,
            origin: record.origin,
            transfer_purpose: record.transfer_purpose,
            reason: REASON.stored(record.reason.as_deref())?,
            counterparty_id: record.counterparty_id,
            used_in_harvest_id: record.used_in_harvest_id,
            occurred_at: record.occurred_at,
            created_at: record.created_at,
            lines: record.lines,
            reversed_by_id: record.reversed_by_id,
            input_receipt_id: record.input_receipt_id,
            negative_balance_confirmed: false,
            reverses_manual: false,
            reversed_origin: None,
            reversed_by_user: None,
            waiver_reversal_reason: None,
            keeps_partner_debt: false,
            within_balance: false,
            undone_from: None,
            price_per_sack: None,
            without_charge: false,
        };
        movement.check()?;
        if !movement.costs_are_known() {
            return Err(invalid(
                "cost",
                "Um movimento registrado tem o custo de cada linha.",
            ));
        }
        Ok(movement)
    }

    pub fn reversal(original: &Movement, occurred_at: DateTime<Utc>) -> Result<Self, DomainError> {
        if original.kind == MovementKind::Reversal {
            return Err(invalid("kind", "Um estorno não é estornado."));
        }
        let lines = original
            .lines
            .iter()
            .map(MovementLine::flipped)
            .collect::<Result<Vec<_>, _>>()?;

        Self::new(MovementDraft {
            company_id: original.company_id,
            kind: MovementKind::Reversal,
            origin: MovementOrigin::Reversal(original.id),
            transfer_purpose: None,
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at,
            lines,
        })
        .map(|reversal| Self {
            input_receipt_id: original.input_receipt_id,
            reverses_manual: original.is_manual_stock_change(),
            reversed_origin: Some(original.origin.kind()),
            ..reversal
        })
    }

    /// ADR 0032 D2: the optional reason of a reversal, under the movement
    /// reason rule (trimmed, blank is none, at most 200 characters, no control
    /// characters).
    pub fn with_reason(self, reason: Option<&str>) -> Result<Self, DomainError> {
        Ok(Self {
            reason: REASON.optional(reason)?,
            ..self
        })
    }

    pub fn with_input_receipt(mut self, input_receipt_id: Option<Uuid>) -> Self {
        self.input_receipt_id = input_receipt_id;
        self
    }

    pub fn input_receipt_id(&self) -> Option<Uuid> {
        self.input_receipt_id
    }

    pub fn reverses_manual(&self) -> bool {
        self.reverses_manual
    }

    pub fn reversed_origin(&self) -> Option<OriginKind> {
        self.reversed_origin
    }

    /// ADR 0032 D1: a manual exit, loss or adjustment, the movements this ADR
    /// makes reversible (sale and correction transfers are manual too, and
    /// keep their own rules).
    pub fn is_manual_stock_change(&self) -> bool {
        self.origin == MovementOrigin::Manual
            && matches!(
                self.kind,
                MovementKind::Exit | MovementKind::Loss | MovementKind::Adjustment
            )
    }

    pub fn settle(self, costs: &[i64]) -> Result<Self, DomainError> {
        if costs.len() != self.lines.len() {
            return Err(invalid("cost", "Informe o custo de cada linha."));
        }
        let lines = self
            .lines
            .iter()
            .zip(costs)
            .map(|(line, cost)| MovementLine {
                cost: LineCost::Known(*cost),
                ..line.clone()
            })
            .collect();
        let settled = Self { lines, ..self };
        settled.check()?;
        Ok(settled)
    }

    pub fn mark_reversed_by(&mut self, reversal_id: Uuid) {
        self.reversed_by_id = Some(reversal_id);
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn kind(&self) -> MovementKind {
        self.kind
    }

    pub fn origin(&self) -> MovementOrigin {
        self.origin
    }

    pub fn transfer_purpose(&self) -> Option<TransferPurpose> {
        self.transfer_purpose
    }

    pub fn giving_without_charge(self) -> Result<Self, DomainError> {
        let between_partners = self.transfer_purpose == Some(TransferPurpose::Correction)
            && self.lines.iter().all(|line| line.owner_id.is_some())
            && self.lines[0].owner_id != self.lines[1].owner_id
            && self.lines[0].harvest_id == self.lines[1].harvest_id;
        if !between_partners {
            return Err(invalid(
                "without_charge",
                "Uma transferência sem cobrança vai de um parceiro para outro, na mesma safra.",
            ));
        }
        Ok(Self {
            without_charge: true,
            ..self
        })
    }

    pub fn is_without_charge(&self) -> bool {
        self.without_charge
    }

    pub fn selling_at(self, price_per_sack: i64) -> Result<Self, DomainError> {
        if self.transfer_purpose != Some(TransferPurpose::Sale) {
            return Err(invalid(
                "price_per_sack",
                "Só uma venda por transferência tem preço.",
            ));
        }
        if price_per_sack <= 0 {
            return Err(invalid("price_per_sack", "Informe o preço por saca."));
        }
        capped_money("price_per_sack", price_per_sack)?;
        let quantity = self.first_line().quantity().saturating_abs();
        let value = sacks_value(quantity, price_per_sack).ok_or_else(|| {
            invalid(
                "price_per_sack",
                "O valor da venda passa do limite que o sistema comporta.",
            )
        })?;
        capped_money("price_per_sack", value)?;
        if value < 1 {
            return Err(invalid(
                "price_per_sack",
                "O valor da venda fica abaixo de R$ 0,01.",
            ));
        }
        Ok(Self {
            price_per_sack: Some(price_per_sack),
            ..self
        })
    }

    pub fn price_per_sack(&self) -> Option<i64> {
        self.price_per_sack
    }

    pub fn reversing_as(mut self, user_id: Option<Uuid>) -> Self {
        self.reversed_by_user = user_id;
        self
    }

    pub fn reversed_by_user(&self) -> Option<Uuid> {
        self.reversed_by_user
    }

    pub fn with_waiver_reversal_reason(mut self, reason: String) -> Self {
        self.waiver_reversal_reason = Some(reason);
        self
    }

    pub fn waiver_reversal_reason(&self) -> Option<&str> {
        self.waiver_reversal_reason.as_deref()
    }

    pub fn keeping_partner_debt(mut self, keep: bool) -> Self {
        self.keeps_partner_debt = keep;
        self
    }

    pub fn keeps_partner_debt(&self) -> bool {
        self.keeps_partner_debt
    }

    pub fn confirming_negative_balance(mut self, confirmed: bool) -> Self {
        self.negative_balance_confirmed = confirmed;
        self
    }

    pub fn keeping_within_balance(mut self, within: bool) -> Self {
        self.within_balance = within;
        self
    }

    pub fn within_balance(&self) -> bool {
        self.within_balance
    }

    pub fn undoing_from(mut self, balance: BalanceKey, accepted: Option<i64>) -> Self {
        self.undone_from = Some((balance, accepted));
        self
    }

    pub fn undone_from(&self) -> Option<(BalanceKey, Option<i64>)> {
        self.undone_from
    }

    /// ADR 0055 D2: the exits of one posting of a ticket share `created_at`,
    /// which tells them from the ticket's other postings.
    pub fn posted_together(mut movements: Vec<Self>) -> Vec<Self> {
        if let Some(created_at) = movements.first().map(Self::created_at) {
            for movement in &mut movements {
                movement.created_at = created_at;
            }
        }
        movements
    }

    pub fn negative_balance_confirmed(&self) -> bool {
        self.negative_balance_confirmed
    }

    pub fn reason(&self) -> Option<&str> {
        self.reason.as_deref()
    }

    pub fn counterparty_id(&self) -> Option<Uuid> {
        self.counterparty_id
    }

    pub fn used_in_harvest_id(&self) -> Option<Uuid> {
        self.used_in_harvest_id
    }

    pub fn occurred_at(&self) -> DateTime<Utc> {
        self.occurred_at
    }

    /// The first day of its month in Brasília, which the financeiro closes.
    pub fn month(&self) -> NaiveDate {
        let on = self.occurred_at.with_timezone(&Sao_Paulo).date_naive();
        on - Days::new(u64::from(on.day0()))
    }

    /// The company and month whose close refuses it, one per company of its lines.
    pub fn periods(&self) -> BTreeSet<(Uuid, NaiveDate)> {
        self.lines
            .iter()
            .map(|line| (line.company_id, self.month()))
            .collect()
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn lines(&self) -> &[MovementLine] {
        &self.lines
    }

    pub fn reversed_by_id(&self) -> Option<Uuid> {
        self.reversed_by_id
    }

    pub fn first_line(&self) -> &MovementLine {
        &self.lines[0]
    }

    #[cfg(test)]
    pub fn is_between_companies(&self) -> bool {
        self.lines
            .iter()
            .any(|line| line.company_id != self.company_id)
    }

    pub fn costs_are_known(&self) -> bool {
        self.lines.iter().all(|line| line.cost.known().is_some())
    }

    pub fn needs_active_references(&self) -> bool {
        self.kind != MovementKind::Reversal
            && !matches!(self.origin, MovementOrigin::InputPurchase(_))
    }

    #[cfg(test)]
    pub fn is_reversible(&self) -> bool {
        self.reversibility().is_ok()
    }

    /// ADR 0032 D1/D3.3: a purchase or sale transfer, an input-purchase entry,
    /// or a manual exit, loss or adjustment, not reversed yet.
    pub fn reversibility(&self) -> Result<(), NotReversible> {
        if self.kind == MovementKind::Reversal {
            return Err(NotReversible::IsReversal);
        }
        if self.reversed_by_id.is_some() {
            return Err(NotReversible::AlreadyReversed);
        }
        let reversible = match self.kind {
            MovementKind::Transfer => match self.transfer_purpose {
                Some(TransferPurpose::Purchase | TransferPurpose::Sale) => true,
                Some(TransferPurpose::Correction) => {
                    matches!(self.origin, MovementOrigin::GrainDebtAction(_))
                }
                _ => false,
            },
            MovementKind::Entry => matches!(self.origin, MovementOrigin::InputPurchase(_)),
            MovementKind::Exit | MovementKind::Loss | MovementKind::Adjustment => {
                self.is_manual_stock_change()
            }
            MovementKind::Reversal => false,
        };
        if reversible {
            Ok(())
        } else {
            Err(NotReversible::Other)
        }
    }

    /// ADR 0032 D3.4: the harvests a manual reversal must find open, the
    /// harvest of use first, then each line's, without repeats.
    pub fn touched_harvests(&self) -> Vec<Uuid> {
        let mut harvests: Vec<Uuid> = Vec::new();
        for harvest in self
            .used_in_harvest_id
            .into_iter()
            .chain(self.lines.iter().filter_map(MovementLine::harvest_id))
        {
            if !harvests.contains(&harvest) {
                harvests.push(harvest);
            }
        }
        harvests
    }

    pub fn partner_ids(&self) -> Vec<Uuid> {
        let mut ids: Vec<Uuid> = self
            .lines
            .iter()
            .filter_map(MovementLine::owner_id)
            .chain(self.counterparty_id)
            .collect();
        ids.sort();
        ids.dedup();
        ids
    }

    fn check(&self) -> Result<(), DomainError> {
        self.check_lines()?;
        self.check_origin()?;
        self.check_transfer()?;
        if matches!(self.kind, MovementKind::Adjustment | MovementKind::Loss)
            && self.reason.is_none()
        {
            return Err(invalid("reason", "Informe o motivo."));
        }
        if self.counterparty_id.is_some() && self.kind != MovementKind::Exit {
            return Err(invalid("counterparty_id", "Só uma saída tem comprador."));
        }
        if self.used_in_harvest_id.is_some()
            && !matches!(self.kind, MovementKind::Exit | MovementKind::Loss)
        {
            return Err(invalid(
                "used_in_harvest_id",
                "Só uma saída ou uma perda diz em que safra o item foi usado.",
            ));
        }
        Ok(())
    }

    fn check_lines(&self) -> Result<(), DomainError> {
        let count = self.lines.len();
        let expected = match self.kind {
            MovementKind::Transfer => count == 2,
            MovementKind::Reversal => count == 1 || count == 2,
            _ => count == 1,
        };
        if !expected {
            return Err(invalid(
                "lines",
                if self.kind == MovementKind::Transfer {
                    "Uma transferência tem duas linhas: a origem e o destino."
                } else {
                    "Este movimento tem uma linha."
                },
            ));
        }
        if self.lines[0].company_id != self.company_id {
            return Err(invalid(
                "lines",
                "A origem do movimento é a companhia dele.",
            ));
        }
        if self.kind != MovementKind::Transfer
            && self
                .lines
                .iter()
                .any(|line| line.company_id != self.company_id)
        {
            return Err(invalid(
                "lines",
                "Só uma transferência alcança outra companhia.",
            ));
        }

        for (index, line) in self.lines.iter().enumerate() {
            if line.quantity == 0 {
                return Err(invalid("quantity", "A quantidade deve ser maior que zero."));
            }
            match line.cost {
                LineCost::Known(cost) if cost != 0 && (cost > 0) != (line.quantity > 0) => {
                    return Err(invalid("cost", "O custo acompanha o sinal da quantidade."));
                }
                LineCost::Average if line.quantity > 0 => {
                    return Err(invalid(
                        "cost",
                        "Só uma saída de estoque usa o custo médio.",
                    ));
                }
                LineCost::FromOrigin if self.kind != MovementKind::Transfer || index != 1 => {
                    return Err(invalid(
                        "cost",
                        "Só o destino de uma transferência leva o custo da origem.",
                    ));
                }
                _ => {}
            }
        }

        let first = self.lines[0].quantity;
        let signs_match = match self.kind {
            MovementKind::Entry => first > 0,
            MovementKind::Exit | MovementKind::Loss => first < 0,
            MovementKind::Adjustment => true,
            MovementKind::Transfer => first < 0 && self.lines[1].quantity == -first,
            MovementKind::Reversal => count == 1 || self.lines[1].quantity == -first,
        };
        if !signs_match {
            return Err(invalid(
                "quantity",
                "A quantidade não combina com o tipo do movimento.",
            ));
        }
        if self.kind == MovementKind::Reversal && !self.costs_are_known() {
            return Err(invalid(
                "cost",
                "Um estorno leva os custos do movimento estornado.",
            ));
        }
        Ok(())
    }

    fn check_origin(&self) -> Result<(), DomainError> {
        let matches = match self.origin {
            MovementOrigin::Manual => {
                self.kind != MovementKind::Reversal
                    && self.transfer_purpose != Some(TransferPurpose::Purchase)
            }
            MovementOrigin::Ticket(_) => {
                matches!(self.kind, MovementKind::Entry | MovementKind::Exit)
            }
            MovementOrigin::Purchase(_) => {
                self.kind == MovementKind::Transfer
                    && self.transfer_purpose == Some(TransferPurpose::Purchase)
            }
            MovementOrigin::InputPurchase(_) => self.kind == MovementKind::Entry,
            MovementOrigin::HarvestClosing(_) => {
                self.kind == MovementKind::Adjustment
                    && self.lines.iter().all(|line| line.quantity > 0)
            }
            MovementOrigin::FieldApplication(_) => self.kind == MovementKind::Exit,
            MovementOrigin::Reversal(_) => self.kind == MovementKind::Reversal,
            MovementOrigin::GrainDebtAction(_) => {
                self.kind == MovementKind::Transfer
                    && matches!(
                        self.transfer_purpose,
                        Some(
                            TransferPurpose::Sale
                                | TransferPurpose::DebtWaived
                                | TransferPurpose::Correction
                        )
                    )
            }
            MovementOrigin::TicketResidue(_) => {
                self.kind == MovementKind::Entry
                    && self.lines.iter().all(|line| line.owner_id.is_none())
            }
        };
        if matches {
            Ok(())
        } else if self.kind == MovementKind::Reversal {
            Err(invalid(
                "kind",
                "Um estorno só é registrado pelo estorno de um movimento.",
            ))
        } else if self.transfer_purpose == Some(TransferPurpose::Purchase) {
            Err(invalid(
                "transfer_purpose",
                "Uma compra só vem do financeiro.",
            ))
        } else {
            Err(invalid(
                "origin",
                "A origem não combina com o tipo do movimento.",
            ))
        }
    }

    fn check_transfer(&self) -> Result<(), DomainError> {
        if self.kind != MovementKind::Transfer {
            if self.transfer_purpose.is_some() {
                return Err(invalid(
                    "transfer_purpose",
                    "Só uma transferência tem objetivo.",
                ));
            }
            return Ok(());
        }

        let (from, to) = (&self.lines[0], &self.lines[1]);
        if from.company_id != to.company_id {
            if self.transfer_purpose.is_some() {
                return Err(invalid(
                    "transfer_purpose",
                    "Uma transferência entre companhias não tem objetivo.",
                ));
            }
            return Ok(());
        }

        if from.product_id != to.product_id {
            return Err(invalid(
                "lines",
                "Uma transferência na companhia não muda o produto.",
            ));
        }
        let same_harvest = from.harvest_id == to.harvest_id;
        let (matches, message) = match self.transfer_purpose {
            None => (false, "Informe o objetivo da transferência."),
            Some(TransferPurpose::Purchase) => (
                from.owner_id.is_some() && to.owner_id.is_none() && same_harvest,
                "Uma compra leva o grão de um parceiro para o estoque da companhia, na mesma safra.",
            ),
            Some(TransferPurpose::Sale) => (
                from.owner_id.is_none() && to.owner_id.is_some() && same_harvest,
                "Uma venda leva o grão do estoque da companhia para um parceiro, na mesma safra.",
            ),
            Some(TransferPurpose::Correction) => (
                from.owner_id != to.owner_id || !same_harvest,
                "Uma correção muda o dono, a safra ou os dois.",
            ),
            Some(TransferPurpose::DebtWaived) => (
                matches!(self.origin, MovementOrigin::GrainDebtAction(_))
                    && from.owner_id.is_none()
                    && to.owner_id.is_some()
                    && same_harvest,
                "Use a tela Dívidas de grão para esta operação.",
            ),
        };
        if matches {
            Ok(())
        } else {
            Err(invalid("transfer_purpose", message))
        }
    }
}

#[cfg(test)]
mod tests {
    use chrono::Duration;

    use super::*;

    fn line(
        company_id: Uuid,
        product_id: Uuid,
        owner_id: Option<Uuid>,
        quantity: i64,
        cost: LineCost,
    ) -> MovementLine {
        MovementLine::new(company_id, product_id, owner_id, None, quantity, cost)
    }

    fn draft(kind: MovementKind, lines: Vec<MovementLine>) -> MovementDraft {
        MovementDraft {
            company_id: lines[0].company_id(),
            kind,
            origin: MovementOrigin::Manual,
            transfer_purpose: None,
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: Utc::now(),
            lines,
        }
    }

    fn field_of(result: Result<Movement, DomainError>) -> &'static str {
        match result {
            Err(DomainError::Invalid { field, .. }) => field,
            other => panic!("expected invalid, got {other:?}"),
        }
    }

    fn entry(company_id: Uuid, product_id: Uuid, quantity: i64, cost: i64) -> Movement {
        Movement::new(draft(
            MovementKind::Entry,
            vec![line(
                company_id,
                product_id,
                None,
                quantity,
                LineCost::Known(cost),
            )],
        ))
        .unwrap()
    }

    fn transfer(
        purpose: Option<TransferPurpose>,
        from: Option<Uuid>,
        to: Option<Uuid>,
    ) -> MovementDraft {
        let company_id = Uuid::now_v7();
        let product_id = Uuid::now_v7();
        MovementDraft {
            transfer_purpose: purpose,
            ..draft(
                MovementKind::Transfer,
                vec![
                    line(company_id, product_id, from, -10, LineCost::Known(0)),
                    line(company_id, product_id, to, 10, LineCost::Known(0)),
                ],
            )
        }
    }

    #[test]
    fn an_entry_adds_and_an_exit_takes_out() {
        let company_id = Uuid::now_v7();
        let product_id = Uuid::now_v7();

        assert!(
            Movement::new(draft(
                MovementKind::Entry,
                vec![line(company_id, product_id, None, 10, LineCost::Known(5))]
            ))
            .is_ok()
        );
        assert_eq!(
            field_of(Movement::new(draft(
                MovementKind::Entry,
                vec![line(company_id, product_id, None, -10, LineCost::Known(-5))]
            ))),
            "quantity"
        );
        assert!(
            Movement::new(draft(
                MovementKind::Exit,
                vec![line(company_id, product_id, None, -10, LineCost::Average)]
            ))
            .is_ok()
        );
        assert_eq!(
            field_of(Movement::new(draft(
                MovementKind::Exit,
                vec![line(company_id, product_id, None, 10, LineCost::Known(0))]
            ))),
            "quantity"
        );
    }

    #[test]
    fn a_line_never_moves_zero() {
        assert_eq!(
            field_of(Movement::new(draft(
                MovementKind::Entry,
                vec![line(
                    Uuid::now_v7(),
                    Uuid::now_v7(),
                    None,
                    0,
                    LineCost::Known(0)
                )]
            ))),
            "quantity"
        );
    }

    #[test]
    fn a_cost_has_the_sign_of_its_quantity() {
        assert_eq!(
            field_of(Movement::new(draft(
                MovementKind::Entry,
                vec![line(
                    Uuid::now_v7(),
                    Uuid::now_v7(),
                    None,
                    10,
                    LineCost::Known(-1)
                )]
            ))),
            "cost"
        );
    }

    #[test]
    fn only_a_line_that_takes_out_uses_the_average_cost() {
        assert_eq!(
            field_of(Movement::new(draft(
                MovementKind::Entry,
                vec![line(
                    Uuid::now_v7(),
                    Uuid::now_v7(),
                    None,
                    10,
                    LineCost::Average
                )]
            ))),
            "cost"
        );
    }

    #[test]
    fn a_movement_other_than_a_transfer_has_one_line() {
        let company_id = Uuid::now_v7();
        let product_id = Uuid::now_v7();

        assert_eq!(
            field_of(Movement::new(draft(
                MovementKind::Entry,
                vec![
                    line(company_id, product_id, None, 10, LineCost::Known(0)),
                    line(company_id, product_id, None, 10, LineCost::Known(0)),
                ]
            ))),
            "lines"
        );
    }

    #[test]
    fn a_transfer_has_two_opposite_lines() {
        assert!(
            Movement::new(transfer(
                Some(TransferPurpose::Correction),
                Some(Uuid::now_v7()),
                None
            ))
            .is_ok()
        );

        let company_id = Uuid::now_v7();
        let product_id = Uuid::now_v7();
        let mut uneven = draft(
            MovementKind::Transfer,
            vec![
                line(
                    company_id,
                    product_id,
                    Some(Uuid::now_v7()),
                    -10,
                    LineCost::Known(0),
                ),
                line(company_id, product_id, None, 9, LineCost::Known(0)),
            ],
        );
        uneven.transfer_purpose = Some(TransferPurpose::Correction);
        assert_eq!(field_of(Movement::new(uneven)), "quantity");
    }

    #[test]
    fn a_transfer_inside_the_company_needs_a_purpose() {
        assert_eq!(
            field_of(Movement::new(transfer(None, Some(Uuid::now_v7()), None))),
            "transfer_purpose"
        );
    }

    #[test]
    fn a_sale_goes_from_the_company_to_a_partner_in_the_same_harvest() {
        let partner = Some(Uuid::now_v7());

        assert!(Movement::new(transfer(Some(TransferPurpose::Sale), None, partner)).is_ok());
        assert_eq!(
            field_of(Movement::new(transfer(
                Some(TransferPurpose::Sale),
                partner,
                None
            ))),
            "transfer_purpose"
        );
    }

    #[test]
    fn a_purchase_goes_from_a_partner_to_the_company_and_only_comes_from_finance() {
        let partner = Some(Uuid::now_v7());
        let mut purchase = transfer(Some(TransferPurpose::Purchase), partner, None);
        purchase.origin = MovementOrigin::Purchase(Uuid::now_v7());

        assert!(Movement::new(purchase).is_ok());
        assert_eq!(
            field_of(Movement::new(transfer(
                Some(TransferPurpose::Purchase),
                partner,
                None
            ))),
            "transfer_purpose"
        );
        let mut backwards = transfer(Some(TransferPurpose::Purchase), None, partner);
        backwards.origin = MovementOrigin::Purchase(Uuid::now_v7());
        assert_eq!(field_of(Movement::new(backwards)), "transfer_purpose");
    }

    #[test]
    fn a_correction_changes_the_owner_the_harvest_or_both() {
        let owner = Some(Uuid::now_v7());

        assert_eq!(
            field_of(Movement::new(transfer(
                Some(TransferPurpose::Correction),
                owner,
                owner
            ))),
            "transfer_purpose"
        );

        let mut other_harvest = transfer(Some(TransferPurpose::Correction), owner, owner);
        other_harvest.lines[1] = MovementLine::new(
            other_harvest.lines[1].company_id(),
            other_harvest.lines[1].product_id(),
            owner,
            Some(Uuid::now_v7()),
            10,
            LineCost::Known(0),
        );
        assert!(Movement::new(other_harvest).is_ok());
    }

    #[test]
    fn a_debt_waived_transfer_is_refused_outside_the_grain_debts_screen() {
        assert_eq!(
            field_of(Movement::new(transfer(
                Some(TransferPurpose::DebtWaived),
                None,
                Some(Uuid::now_v7())
            ))),
            "transfer_purpose"
        );
    }

    #[test]
    fn a_grain_debt_action_is_a_sale_a_debt_waived_or_a_correction_transfer() {
        let origin = MovementOrigin::GrainDebtAction(Uuid::now_v7());
        let partner = Some(Uuid::now_v7());

        for purpose in [TransferPurpose::Sale, TransferPurpose::DebtWaived] {
            let movement = Movement::new(MovementDraft {
                origin,
                ..transfer(Some(purpose), None, partner)
            })
            .unwrap();
            assert_eq!(movement.origin(), origin);
        }
        assert!(
            Movement::new(MovementDraft {
                origin,
                ..transfer(
                    Some(TransferPurpose::Correction),
                    partner,
                    Some(Uuid::now_v7())
                )
            })
            .is_ok()
        );
        assert_eq!(
            field_of(Movement::new(MovementDraft {
                origin,
                ..transfer(Some(TransferPurpose::Purchase), partner, None)
            })),
            "transfer_purpose"
        );
        assert_eq!(
            field_of(Movement::new(MovementDraft {
                origin,
                ..draft(
                    MovementKind::Entry,
                    vec![line(
                        Uuid::now_v7(),
                        Uuid::now_v7(),
                        None,
                        10,
                        LineCost::Known(0)
                    )]
                )
            })),
            "origin"
        );
    }

    #[test]
    fn a_debt_waived_transfer_goes_from_the_company_stock_to_a_partner() {
        let origin = MovementOrigin::GrainDebtAction(Uuid::now_v7());

        assert_eq!(
            field_of(Movement::new(MovementDraft {
                origin,
                ..transfer(
                    Some(TransferPurpose::DebtWaived),
                    Some(Uuid::now_v7()),
                    None
                )
            })),
            "transfer_purpose"
        );
    }

    #[test]
    fn a_ticket_residue_is_an_entry_into_the_company_stock() {
        let origin = MovementOrigin::TicketResidue(Uuid::now_v7());
        let (company_id, product_id) = (Uuid::now_v7(), Uuid::now_v7());

        assert!(
            Movement::new(MovementDraft {
                origin,
                ..draft(
                    MovementKind::Entry,
                    vec![line(company_id, product_id, None, 10, LineCost::Known(0))]
                )
            })
            .is_ok()
        );
        assert_eq!(
            field_of(Movement::new(MovementDraft {
                origin,
                ..draft(
                    MovementKind::Entry,
                    vec![line(
                        company_id,
                        product_id,
                        Some(Uuid::now_v7()),
                        10,
                        LineCost::Known(0)
                    )]
                )
            })),
            "origin"
        );
        assert_eq!(
            field_of(Movement::new(MovementDraft {
                origin,
                ..draft(
                    MovementKind::Exit,
                    vec![line(company_id, product_id, None, -10, LineCost::Known(0))]
                )
            })),
            "origin"
        );
    }

    #[test]
    fn a_transfer_inside_the_company_keeps_the_product() {
        let mut draft = transfer(
            Some(TransferPurpose::Correction),
            Some(Uuid::now_v7()),
            None,
        );
        let to = &draft.lines[1];
        draft.lines[1] = MovementLine::new(
            to.company_id(),
            Uuid::now_v7(),
            None,
            None,
            10,
            LineCost::Known(0),
        );

        assert_eq!(field_of(Movement::new(draft)), "lines");
    }

    #[test]
    fn a_transfer_between_companies_has_no_purpose() {
        let product_id = Uuid::now_v7();
        let between = draft(
            MovementKind::Transfer,
            vec![
                line(Uuid::now_v7(), product_id, None, -10, LineCost::Average),
                line(
                    Uuid::now_v7(),
                    Uuid::now_v7(),
                    None,
                    10,
                    LineCost::FromOrigin,
                ),
            ],
        );
        let movement = Movement::new(between).unwrap();
        assert!(movement.is_between_companies());

        let mut with_purpose = transfer(None, None, None);
        with_purpose.lines[1] = MovementLine::new(
            Uuid::now_v7(),
            product_id,
            None,
            None,
            10,
            LineCost::Known(0),
        );
        with_purpose.transfer_purpose = Some(TransferPurpose::Sale);
        assert_eq!(field_of(Movement::new(with_purpose)), "transfer_purpose");
    }

    #[test]
    fn only_a_transfer_reaches_another_company() {
        let mut exit = draft(
            MovementKind::Exit,
            vec![line(
                Uuid::now_v7(),
                Uuid::now_v7(),
                None,
                -10,
                LineCost::Average,
            )],
        );
        exit.company_id = Uuid::now_v7();

        assert_eq!(field_of(Movement::new(exit)), "lines");
    }

    #[test]
    fn adjustments_and_losses_need_a_reason() {
        let company_id = Uuid::now_v7();
        let product_id = Uuid::now_v7();
        let loss = || {
            draft(
                MovementKind::Loss,
                vec![line(company_id, product_id, None, -10, LineCost::Average)],
            )
        };

        assert_eq!(field_of(Movement::new(loss())), "reason");
        assert_eq!(
            field_of(Movement::new(MovementDraft {
                reason: Some("  ".to_string()),
                ..loss()
            })),
            "reason"
        );
        let movement = Movement::new(MovementDraft {
            reason: Some(" Chuva ".to_string()),
            ..loss()
        })
        .unwrap();
        assert_eq!(movement.reason(), Some("Chuva"));
    }

    #[test]
    fn only_an_exit_has_a_buyer() {
        let company_id = Uuid::now_v7();
        let product_id = Uuid::now_v7();
        let entry = MovementDraft {
            counterparty_id: Some(Uuid::now_v7()),
            ..draft(
                MovementKind::Entry,
                vec![line(company_id, product_id, None, 10, LineCost::Known(0))],
            )
        };

        assert_eq!(field_of(Movement::new(entry)), "counterparty_id");
    }

    #[test]
    fn only_an_exit_or_a_loss_is_used_in_a_harvest() {
        let company_id = Uuid::now_v7();
        let product_id = Uuid::now_v7();
        let entry = MovementDraft {
            used_in_harvest_id: Some(Uuid::now_v7()),
            ..draft(
                MovementKind::Entry,
                vec![line(company_id, product_id, None, 10, LineCost::Known(0))],
            )
        };
        let exit = MovementDraft {
            used_in_harvest_id: Some(Uuid::now_v7()),
            ..draft(
                MovementKind::Exit,
                vec![line(company_id, product_id, None, -10, LineCost::Average)],
            )
        };

        assert_eq!(field_of(Movement::new(entry)), "used_in_harvest_id");
        assert!(Movement::new(exit).is_ok());
    }

    #[test]
    fn a_movement_cannot_happen_in_the_future() {
        let future = MovementDraft {
            occurred_at: Utc::now() + Duration::minutes(5),
            ..draft(
                MovementKind::Entry,
                vec![line(
                    Uuid::now_v7(),
                    Uuid::now_v7(),
                    None,
                    10,
                    LineCost::Known(0),
                )],
            )
        };

        assert_eq!(field_of(Movement::new(future)), "occurred_at");
    }

    fn entry_at(occurred_at: DateTime<Utc>) -> MovementDraft {
        MovementDraft {
            occurred_at,
            ..draft(
                MovementKind::Entry,
                vec![line(
                    Uuid::now_v7(),
                    Uuid::now_v7(),
                    None,
                    10,
                    LineCost::Known(0),
                )],
            )
        }
    }

    #[test]
    fn a_movement_in_the_microsecond_of_its_creation_is_not_in_the_future() {
        for _ in 0..1_000 {
            let in_this_microsecond = shared_kernel::now() + Duration::nanoseconds(999);

            assert!(Movement::new(entry_at(in_this_microsecond)).is_ok());
        }
    }

    #[test]
    fn a_movement_dated_tomorrow_is_in_the_future() {
        let tomorrow = shared_kernel::now() + Duration::days(1);

        assert_eq!(field_of(Movement::new(entry_at(tomorrow))), "occurred_at");
    }

    #[test]
    fn a_movement_a_second_ahead_is_in_the_future() {
        let ahead = Utc::now() + Duration::seconds(1);

        assert_eq!(field_of(Movement::new(entry_at(ahead))), "occurred_at");
    }

    #[test]
    fn a_reversal_made_now_is_not_in_the_future() {
        let original =
            Movement::new(entry_at(shared_kernel::now() - Duration::minutes(1))).unwrap();

        for _ in 0..1_000 {
            assert!(Movement::reversal(&original, Utc::now()).is_ok());
        }
    }

    #[test]
    fn a_movement_made_now_with_the_system_clock_is_not_in_the_future() {
        for _ in 0..1_000 {
            assert!(Movement::new(entry_at(Utc::now())).is_ok());
        }
    }

    #[test]
    fn the_occurred_at_is_kept_to_the_microsecond_like_the_created_at() {
        let past = shared_kernel::now() - Duration::minutes(1);

        let movement = Movement::new(entry_at(past + Duration::nanoseconds(999))).unwrap();

        assert_eq!(movement.occurred_at(), past);
    }

    #[test]
    fn a_manual_movement_is_never_a_reversal() {
        assert_eq!(
            field_of(Movement::new(draft(
                MovementKind::Reversal,
                vec![line(
                    Uuid::now_v7(),
                    Uuid::now_v7(),
                    None,
                    -10,
                    LineCost::Known(0)
                )]
            ))),
            "kind"
        );
    }

    #[test]
    fn a_ticket_moves_only_entries_and_exits() {
        let adjustment = MovementDraft {
            origin: MovementOrigin::Ticket(Uuid::now_v7()),
            reason: Some("Contagem".to_string()),
            ..draft(
                MovementKind::Adjustment,
                vec![line(
                    Uuid::now_v7(),
                    Uuid::now_v7(),
                    None,
                    10,
                    LineCost::Known(0),
                )],
            )
        };

        assert_eq!(field_of(Movement::new(adjustment)), "origin");
    }

    #[test]
    fn the_reversal_flips_the_lines_and_their_costs() {
        let original = entry(Uuid::now_v7(), Uuid::now_v7(), 1_000, 6_000);

        let reversal = Movement::reversal(&original, Utc::now()).unwrap();

        assert_eq!(reversal.kind(), MovementKind::Reversal);
        assert_eq!(reversal.origin(), MovementOrigin::Reversal(original.id()));
        assert_eq!(reversal.lines()[0].quantity(), -1_000);
        assert_eq!(reversal.lines()[0].cost(), LineCost::Known(-6_000));
        assert_eq!(reversal.company_id(), original.company_id());
    }

    #[test]
    fn a_reversal_needs_the_costs_of_the_movement_it_reverses() {
        let company_id = Uuid::now_v7();
        let exit = Movement::new(draft(
            MovementKind::Exit,
            vec![line(
                company_id,
                Uuid::now_v7(),
                None,
                -10,
                LineCost::Average,
            )],
        ))
        .unwrap();

        assert!(Movement::reversal(&exit, Utc::now()).is_err());
        let settled = exit.settle(&[-30]).unwrap();
        assert_eq!(
            Movement::reversal(&settled, Utc::now()).unwrap().lines()[0].cost(),
            LineCost::Known(30)
        );
    }

    #[test]
    fn a_reversal_is_never_reversed() {
        let original = entry(Uuid::now_v7(), Uuid::now_v7(), 10, 0);
        let reversal = Movement::reversal(&original, Utc::now()).unwrap();

        assert!(Movement::reversal(&reversal, Utc::now()).is_err());
    }

    #[test]
    fn settle_fills_the_costs_with_their_signs() {
        let exit = Movement::new(draft(
            MovementKind::Exit,
            vec![line(
                Uuid::now_v7(),
                Uuid::now_v7(),
                None,
                -10,
                LineCost::Average,
            )],
        ))
        .unwrap();

        assert!(!exit.costs_are_known());
        assert!(exit.clone().settle(&[5]).is_err());
        assert!(exit.clone().settle(&[]).is_err());
        assert_eq!(
            exit.settle(&[-5]).unwrap().lines()[0].cost(),
            LineCost::Known(-5)
        );
    }

    #[test]
    fn only_purchase_and_sale_transfers_and_input_purchase_entries_are_reversible() {
        let partner = Some(Uuid::now_v7());
        let sale = Movement::new(transfer(Some(TransferPurpose::Sale), None, partner)).unwrap();
        let correction =
            Movement::new(transfer(Some(TransferPurpose::Correction), partner, None)).unwrap();
        let company_id = Uuid::now_v7();
        let input = Movement::new(MovementDraft {
            origin: MovementOrigin::InputPurchase(Uuid::now_v7()),
            ..draft(
                MovementKind::Entry,
                vec![line(
                    company_id,
                    Uuid::now_v7(),
                    None,
                    10,
                    LineCost::Known(5),
                )],
            )
        })
        .unwrap();
        let manual = entry(company_id, Uuid::now_v7(), 10, 5);

        assert!(sale.is_reversible());
        assert!(input.is_reversible());
        assert!(!correction.is_reversible());
        assert!(!manual.is_reversible());

        let mut reversed = sale.clone();
        reversed.mark_reversed_by(Uuid::now_v7());
        assert!(!reversed.is_reversible());
    }

    #[test]
    fn the_partners_are_the_owners_and_the_buyer() {
        let owner = Uuid::now_v7();
        let buyer = Uuid::now_v7();
        let exit = Movement::new(MovementDraft {
            counterparty_id: Some(buyer),
            ..draft(
                MovementKind::Exit,
                vec![line(
                    Uuid::now_v7(),
                    Uuid::now_v7(),
                    Some(owner),
                    -10,
                    LineCost::Known(0),
                )],
            )
        })
        .unwrap();

        let mut expected = vec![owner, buyer];
        expected.sort();
        assert_eq!(exit.partner_ids(), expected);
    }

    #[test]
    fn restore_needs_every_cost() {
        let exit = Movement::new(draft(
            MovementKind::Exit,
            vec![line(
                Uuid::now_v7(),
                Uuid::now_v7(),
                None,
                -10,
                LineCost::Average,
            )],
        ))
        .unwrap();

        let record = |lines: Vec<MovementLine>| MovementRecord {
            id: exit.id(),
            company_id: exit.company_id(),
            kind: exit.kind(),
            origin: exit.origin(),
            transfer_purpose: None,
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: exit.occurred_at(),
            created_at: exit.created_at(),
            lines,
            reversed_by_id: None,
            input_receipt_id: None,
        };

        assert!(Movement::restore(record(exit.lines().to_vec())).is_err());
        let settled = exit.clone().settle(&[-3]).unwrap();
        assert_eq!(
            Movement::restore(record(settled.lines().to_vec())).unwrap(),
            settled
        );
    }

    #[test]
    fn a_reversal_refuses_a_line_that_cannot_be_flipped_without_overflow() {
        let company_id = Uuid::now_v7();
        let product_id = Uuid::now_v7();

        for (quantity, cost) in [(i64::MIN, 0), (-1, i64::MIN)] {
            let exit = Movement::new(draft(
                MovementKind::Exit,
                vec![line(
                    company_id,
                    product_id,
                    None,
                    quantity,
                    LineCost::Known(cost),
                )],
            ))
            .unwrap();

            assert_eq!(field_of(Movement::reversal(&exit, Utc::now())), "quantity");
        }
        let largest = entry(company_id, product_id, i64::MAX, i64::MAX);
        let reversal = Movement::reversal(&largest, Utc::now()).unwrap();
        assert_eq!(reversal.lines()[0].quantity(), -i64::MAX);
        assert_eq!(reversal.lines()[0].cost(), LineCost::Known(-i64::MAX));
    }

    #[test]
    fn only_an_input_purchase_entry_and_a_reversal_ignore_a_removed_reference() {
        let company_id = Uuid::now_v7();
        let product_id = Uuid::now_v7();
        let manual = entry(company_id, product_id, 10, 5);
        let with_origin = |origin| {
            Movement::new(MovementDraft {
                origin,
                ..draft(
                    MovementKind::Entry,
                    vec![line(company_id, product_id, None, 10, LineCost::Known(5))],
                )
            })
            .unwrap()
        };
        let ticket = with_origin(MovementOrigin::Ticket(Uuid::now_v7()));
        let input = with_origin(MovementOrigin::InputPurchase(Uuid::now_v7()));
        let reversal = Movement::reversal(&manual, Utc::now()).unwrap();
        let purchase = Movement::new(MovementDraft {
            origin: MovementOrigin::Purchase(Uuid::now_v7()),
            ..transfer(Some(TransferPurpose::Purchase), Some(Uuid::now_v7()), None)
        })
        .unwrap();

        assert!(manual.needs_active_references());
        assert!(ticket.needs_active_references());
        assert!(purchase.needs_active_references());
        assert!(!input.needs_active_references());
        assert!(!reversal.needs_active_references());
    }

    #[test]
    fn a_harvest_closing_is_only_an_adjustment_that_increases_the_stock() {
        let company_id = Uuid::now_v7();
        let product_id = Uuid::now_v7();
        let closing = |kind, quantity| {
            Movement::new(MovementDraft {
                origin: MovementOrigin::HarvestClosing(Uuid::now_v7()),
                reason: Some("Sobra técnica do fechamento da safra Soja 2025/2026".to_string()),
                ..draft(
                    kind,
                    vec![line(
                        company_id,
                        product_id,
                        None,
                        quantity,
                        LineCost::Known(0),
                    )],
                )
            })
        };

        let increase = closing(MovementKind::Adjustment, 10).unwrap();

        assert!(!increase.is_reversible());
        assert_eq!(field_of(closing(MovementKind::Adjustment, -10)), "origin");
        assert_eq!(field_of(closing(MovementKind::Entry, 10)), "origin");
    }

    fn manual(kind: MovementKind, quantity: i64, used_in: Option<Uuid>) -> Movement {
        let company_id = Uuid::now_v7();
        Movement::new(MovementDraft {
            reason: matches!(kind, MovementKind::Adjustment | MovementKind::Loss)
                .then(|| "Contagem".to_string()),
            used_in_harvest_id: used_in,
            ..draft(
                kind,
                vec![MovementLine::new(
                    company_id,
                    Uuid::now_v7(),
                    None,
                    Some(Uuid::now_v7()),
                    quantity,
                    LineCost::Known(quantity * 3),
                )],
            )
        })
        .unwrap()
    }

    #[test]
    fn a_manual_exit_loss_or_adjustment_is_reversible_once() {
        for (kind, quantity) in [
            (MovementKind::Exit, -10),
            (MovementKind::Loss, -10),
            (MovementKind::Adjustment, -10),
            (MovementKind::Adjustment, 10),
        ] {
            let mut movement = manual(kind, quantity, None);
            assert_eq!(movement.reversibility(), Ok(()), "{kind:?}");
            movement.mark_reversed_by(Uuid::now_v7());
            assert_eq!(
                movement.reversibility(),
                Err(NotReversible::AlreadyReversed)
            );
        }
    }

    #[test]
    fn a_reversal_a_manual_entry_a_correction_and_other_origins_say_why_they_are_not_reversible() {
        let exit = manual(MovementKind::Exit, -10, None);
        let reversal = Movement::reversal(&exit, Utc::now()).unwrap();
        let company_id = Uuid::now_v7();
        let ticket = Movement::new(MovementDraft {
            origin: MovementOrigin::Ticket(Uuid::now_v7()),
            ..draft(
                MovementKind::Exit,
                vec![line(
                    company_id,
                    Uuid::now_v7(),
                    None,
                    -10,
                    LineCost::Known(0),
                )],
            )
        })
        .unwrap();
        let applied = Movement::new(MovementDraft {
            origin: MovementOrigin::FieldApplication(Uuid::now_v7()),
            ..draft(
                MovementKind::Exit,
                vec![line(
                    company_id,
                    Uuid::now_v7(),
                    None,
                    -10,
                    LineCost::Known(-5),
                )],
            )
        })
        .unwrap();
        let correction = Movement::new(transfer(
            Some(TransferPurpose::Correction),
            Some(Uuid::now_v7()),
            None,
        ))
        .unwrap();
        let residue = Movement::new(MovementDraft {
            origin: MovementOrigin::TicketResidue(Uuid::now_v7()),
            ..draft(
                MovementKind::Entry,
                vec![line(
                    company_id,
                    Uuid::now_v7(),
                    None,
                    10,
                    LineCost::Known(0),
                )],
            )
        })
        .unwrap();

        assert_eq!(reversal.reversibility(), Err(NotReversible::IsReversal));
        for movement in [
            entry(company_id, Uuid::now_v7(), 10, 5),
            correction,
            ticket,
            applied,
            residue,
        ] {
            assert_eq!(
                movement.reversibility(),
                Err(NotReversible::Other),
                "{movement:?}"
            );
        }
        assert_eq!(NotReversible::AlreadyReversed.reason(), "already_reversed");
        assert_eq!(
            NotReversible::IsReversal.message(),
            "Um estorno não pode ser estornado."
        );
    }

    #[test]
    fn the_reversal_keeps_each_line_harvest_and_never_copies_the_harvest_of_use() {
        let used_in = Uuid::now_v7();
        let exit = manual(MovementKind::Exit, -10, Some(used_in));

        let reversal = Movement::reversal(&exit, Utc::now()).unwrap();

        assert_eq!(reversal.used_in_harvest_id(), None);
        assert_eq!(
            reversal.lines()[0].harvest_id(),
            exit.lines()[0].harvest_id()
        );
        assert!(reversal.lines()[0].harvest_id().is_some());
        assert_eq!(reversal.lines()[0].quantity(), 10);
        assert_eq!(reversal.lines()[0].cost(), LineCost::Known(30));
        assert!(reversal.reverses_manual());
    }

    #[test]
    fn the_reversal_of_what_a_receipt_brought_keeps_the_receipt() {
        let receipt = Uuid::now_v7();
        let typed = entry(Uuid::now_v7(), Uuid::now_v7(), 1_000, 100);
        let brought = typed.clone().with_input_receipt(Some(receipt));

        let undone = |entry| Movement::reversal(entry, Utc::now()).unwrap();

        assert_eq!(undone(&brought).input_receipt_id(), Some(receipt));
        assert_eq!(undone(&typed).input_receipt_id(), None);
    }

    #[test]
    fn the_reversal_stores_its_reason_trimmed_and_refuses_one_too_long_or_with_a_line_break() {
        let exit = manual(MovementKind::Exit, -10, None);
        let reversal = || Movement::reversal(&exit, Utc::now()).unwrap();

        assert_eq!(
            reversal()
                .with_reason(Some("  Saída lançada por engano  "))
                .unwrap()
                .reason(),
            Some("Saída lançada por engano")
        );
        assert_eq!(reversal().with_reason(Some("   ")).unwrap().reason(), None);
        assert_eq!(reversal().with_reason(None).unwrap().reason(), None);
        assert_eq!(
            field_of(reversal().with_reason(Some(&"a".repeat(201)))),
            "reason"
        );
        assert_eq!(
            field_of(reversal().with_reason(Some("linha\noutra"))),
            "reason"
        );
    }

    #[test]
    fn a_reversal_of_a_sale_does_not_count_as_a_manual_reversal() {
        let sale = Movement::new(transfer(
            Some(TransferPurpose::Sale),
            None,
            Some(Uuid::now_v7()),
        ))
        .unwrap();

        assert!(
            !Movement::reversal(&sale, Utc::now())
                .unwrap()
                .reverses_manual()
        );
    }

    #[test]
    fn the_touched_harvests_are_the_harvest_of_use_then_each_line_harvest_once() {
        let used_in = Uuid::now_v7();
        let exit = manual(MovementKind::Exit, -10, Some(used_in));
        let line_harvest = exit.lines()[0].harvest_id().unwrap();

        assert_eq!(exit.touched_harvests(), vec![used_in, line_harvest]);
    }

    #[test]
    fn restores_a_long_reason_it_would_not_write() {
        let saved = entry(Uuid::now_v7(), Uuid::now_v7(), 1_000, 100);
        let long = "é".repeat(10_000);

        let restored = Movement::restore(MovementRecord {
            id: saved.id,
            company_id: saved.company_id,
            kind: saved.kind,
            origin: saved.origin,
            transfer_purpose: saved.transfer_purpose,
            reason: Some(long.clone()),
            counterparty_id: saved.counterparty_id,
            used_in_harvest_id: saved.used_in_harvest_id,
            occurred_at: saved.occurred_at,
            created_at: saved.created_at,
            lines: saved.lines.clone(),
            reversed_by_id: saved.reversed_by_id,
            input_receipt_id: saved.input_receipt_id,
        })
        .unwrap();

        assert_eq!(restored.reason.as_deref(), Some(long.as_str()));
        assert!(REASON.optional(Some(&long)).is_err());
    }
}
