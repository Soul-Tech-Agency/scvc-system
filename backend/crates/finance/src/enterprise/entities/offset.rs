use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::entities::settlement::Settlement;
use crate::enterprise::entities::title::{Title, title_has_reimbursement};
use crate::enterprise::value_objects::money::{GRAMS_PER_SACK, cents, round_div};
use crate::enterprise::value_objects::not_charged_reason::NotChargedReason;
use crate::enterprise::value_objects::offset_purpose::OffsetPurpose;
use crate::enterprise::value_objects::reversal_cause::ReversalCause;
use crate::enterprise::value_objects::reversal_reason::ReversalReason;
use crate::enterprise::value_objects::title_kind::TitleKind;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offset {
    id: Uuid,
    company_id: Uuid,
    purpose: OffsetPurpose,
    contract_id: Option<Uuid>,
    sale_id: Option<Uuid>,
    amount: i64,
    settled_on: NaiveDate,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    reason: Option<String>,
    created_by: Option<Uuid>,
    reversed_by: Option<Uuid>,
    reversal_reason: Option<String>,
    intercompany_settlement_id: Option<Uuid>,
    reason_code: Option<ReversalReason>,
    purchase_id: Option<Uuid>,
}

pub struct OffsetRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub purpose: OffsetPurpose,
    pub contract_id: Option<Uuid>,
    pub sale_id: Option<Uuid>,
    pub amount: i64,
    pub settled_on: NaiveDate,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub reason: Option<String>,
    pub created_by: Option<Uuid>,
    pub reversed_by: Option<Uuid>,
    pub reversal_reason: Option<String>,
    pub intercompany_settlement_id: Option<Uuid>,
    pub reason_code: Option<ReversalReason>,
    /// The purchase whose tax left a month's withheld-tax payable.
    pub purchase_id: Option<Uuid>,
}

pub struct OffsetDraft {
    pub company_id: Uuid,
    pub contract_id: Uuid,
    pub sale_id: Uuid,
    pub settled_on: NaiveDate,
}

pub struct EncontroDraft {
    pub company_id: Uuid,
    pub amount: i64,
    pub settled_on: NaiveDate,
    pub reason: String,
    pub created_by: Uuid,
}

pub struct NotChargedDraft {
    pub company_id: Uuid,
    pub amount: i64,
    pub settled_on: NaiveDate,
    pub reason: NotChargedReason,
    pub created_by: Uuid,
}

pub struct PaidByOtherDraft {
    pub installment_number: i16,
    pub paid_on: NaiveDate,
    pub created_by: Uuid,
}

const PAID_BY_OTHER: &str = "Pago com cartão de outra pessoa.";
const PAID_BY_OTHER_UNDONE: &str = "Pagamento com cartão de outra pessoa desfeito.";
const REFUNDED: &str = "Reembolso entre companhias.";
const REFUND_UNDONE: &str = "Reembolso entre companhias estornado.";
const CREDIT_USED: &str = "Crédito do cliente usado nesta conta.";
const ADVANCE_DEDUCTED: &str = "Abatido do adiantamento do contrato.";

pub struct ReversalDraft {
    pub settled_on: NaiveDate,
    pub reason: ReversalReason,
    pub month_closed: bool,
    pub created_by: Option<Uuid>,
    pub sale_id: Option<Uuid>,
    pub amount: Option<i64>,
    pub due_on: Option<NaiveDate>,
}

pub fn reversal_is_final() -> DomainError {
    DomainError::Rule {
        code: "reversal_is_final",
        message: "Este estorno é definitivo e não pode ser desfeito.".to_string(),
    }
}

pub fn not_charged_purpose(kind: TitleKind) -> OffsetPurpose {
    match kind {
        TitleKind::Receivable => OffsetPurpose::NotCharged,
        TitleKind::Payable => OffsetPurpose::CreditorForgave,
    }
}

pub fn exceeds_open() -> DomainError {
    DomainError::Rule {
        code: "settlement_exceeds_installment",
        message: "O valor passa do que está em aberto.".to_string(),
    }
}

pub const FORGOTTEN_REASON: &str = "Removido a pedido do titular";

pub struct PlannedOffset {
    pub offset: Offset,
    pub settlements: Vec<Settlement>,
}

pub fn barter_quantity(value: i64, price_per_sack: i64) -> Result<i64, DomainError> {
    if price_per_sack <= 0 {
        return Ok(0);
    }
    let hundredths = round_div(i128::from(value) * 100, i128::from(price_per_sack));
    cents(hundredths * GRAMS_PER_SACK / 100)
}

fn settle_in_order(
    titles: &mut [&mut Title],
    mut rest: i64,
    mut settle: impl FnMut(&Title, i16, i64) -> Result<Settlement, DomainError>,
) -> Result<Vec<Settlement>, DomainError> {
    let mut slots: Vec<(NaiveDate, Uuid, i16, i64, usize)> = titles
        .iter()
        .enumerate()
        .flat_map(|(index, title)| {
            title
                .installments()
                .iter()
                .filter(|installment| installment.open() > 0)
                .map(move |installment| {
                    (
                        installment.due_on(),
                        title.id(),
                        installment.number(),
                        installment.open(),
                        index,
                    )
                })
        })
        .collect();
    slots.sort();
    let mut settlements = Vec::new();
    for (_, _, number, open, index) in slots {
        if rest == 0 {
            break;
        }
        let part = open.min(rest);
        titles[index].settle(number, part)?;
        settlements.push(settle(&*titles[index], number, part)?);
        rest -= part;
    }
    Ok(settlements)
}

/// What a released load takes. Nothing stored ties an installment to its load, so the load's own is
/// the one due on its date that is at least as big as what is taken, an untouched one first. What
/// that leaves to take, and everything when no installment matches (the term or the date was
/// changed), comes from the earliest due first. Known limit: when a changed term or a moved date
/// leaves another load's installment, at least as big, on this load's date, that one is taken and
/// what stays may fall due sooner. None goes: the reversal settles it.
fn take_released(
    title: &mut Title,
    due_on: NaiveDate,
    mut rest: i64,
    mut settle: impl FnMut(&Title, i16, i64) -> Result<Settlement, DomainError>,
) -> Result<Vec<Settlement>, DomainError> {
    let taken = rest;
    let mut slots: Vec<((bool, NaiveDate, bool), i16, i64)> = title
        .installments()
        .iter()
        .filter(|installment| installment.open() > 0)
        .map(|installment| {
            let other = installment.due_on() != due_on || installment.amount() < taken;
            let order = (other, installment.due_on(), installment.settled() > 0);
            (order, installment.number(), installment.open())
        })
        .collect();
    slots.sort_by_key(|(order, ..)| *order);
    let mut settlements = Vec::new();
    for (_, number, open) in slots {
        if rest == 0 {
            break;
        }
        let part = open.min(rest);
        title.settle(number, part)?;
        settlements.push(settle(&*title, number, part)?);
        rest -= part;
    }
    Ok(settlements)
}

/// Why a purchase's amount leaves its month's guide.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuideLeft {
    PurchaseUndone,
    TaxChanged,
    MonthMoved,
}

impl GuideLeft {
    fn text(self) -> &'static str {
        match self {
            Self::PurchaseUndone => "compra desfeita",
            Self::TaxChanged => "imposto da compra alterado",
            Self::MonthMoved => "compra mudou de competência",
        }
    }
}

impl Offset {
    pub fn plan(
        draft: OffsetDraft,
        left: i64,
        receivable: &mut Title,
        payables: &mut [Title],
    ) -> Result<Option<PlannedOffset>, DomainError> {
        if receivable.origin().is_intercompany() {
            return Ok(None);
        }
        let mut payables: Vec<&mut Title> = payables
            .iter_mut()
            .filter(|title| !title.origin().is_intercompany() && !title.is_reimbursed())
            .collect();
        let payables_open: i128 = payables
            .iter()
            .map(|title| i128::from(title.open_amount()))
            .sum();
        let amount = i128::from(receivable.open_amount().min(left)).min(payables_open);
        if amount <= 0 {
            return Ok(None);
        }
        let amount = cents(amount)?;
        let offset = Offset {
            id: Uuid::now_v7(),
            company_id: draft.company_id,
            purpose: OffsetPurpose::Barter,
            contract_id: Some(draft.contract_id),
            sale_id: Some(draft.sale_id),
            amount,
            settled_on: draft.settled_on,
            created_at: Utc::now(),
            deleted_at: None,
            reason: None,
            created_by: None,
            reversed_by: None,
            reversal_reason: None,
            intercompany_settlement_id: None,
            reason_code: None,
            purchase_id: None,
        };
        let side = |title: &Title, number: i16, part: i64| {
            Settlement::offset(
                offset.company_id,
                offset.id,
                title.id(),
                number,
                part,
                offset.settled_on,
            )
        };
        let mut settlements = settle_in_order(&mut [receivable], amount, side)?;
        settlements.extend(settle_in_order(&mut payables, amount, side)?);
        Ok(Some(PlannedOffset {
            offset,
            settlements,
        }))
    }

    /// ADR 0048 D2.1: one settlement on each side, of the same amount; neither goes above what is
    /// open on its installment.
    pub fn encontro(
        draft: EncontroDraft,
        payable: (&mut Title, i16),
        receivable: (&mut Title, i16),
    ) -> Result<PlannedOffset, DomainError> {
        let offset = Offset {
            id: Uuid::now_v7(),
            company_id: draft.company_id,
            purpose: OffsetPurpose::Encontro,
            contract_id: None,
            sale_id: None,
            amount: draft.amount,
            settled_on: draft.settled_on,
            created_at: Utc::now(),
            deleted_at: None,
            reason: Some(draft.reason),
            created_by: Some(draft.created_by),
            reversed_by: None,
            reversal_reason: None,
            intercompany_settlement_id: None,
            reason_code: None,
            purchase_id: None,
        };
        let mut settlements = Vec::with_capacity(2);
        for (title, number) in [payable, receivable] {
            title.settle(number, offset.amount)?;
            settlements.push(Settlement::offset(
                offset.company_id,
                offset.id,
                title.id(),
                number,
                offset.amount,
                offset.settled_on,
            )?);
        }
        Ok(PlannedOffset {
            offset,
            settlements,
        })
    }

    pub fn restore(record: OffsetRecord) -> Result<Self, DomainError> {
        if record.amount <= 0 {
            return Err(DomainError::Invalid {
                field: "amount",
                message: "O valor deve ser maior que zero.".to_string(),
            });
        }
        let barter = record.purpose == OffsetPurpose::Barter;
        let sale_allowed = barter || record.purpose == OffsetPurpose::Reversal;
        if record.contract_id.is_some() != barter
            || (barter && record.sale_id.is_none())
            || (!sale_allowed && record.sale_id.is_some())
        {
            return Err(DomainError::Invalid {
                field: "purpose",
                message: "Só a compensação na troca tem contrato e venda.".to_string(),
            });
        }
        if record.reason_code.is_some() != (record.purpose == OffsetPurpose::Reversal) {
            return Err(DomainError::Invalid {
                field: "reason_code",
                message: "Só o estorno tem código de motivo.".to_string(),
            });
        }
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            purpose: record.purpose,
            contract_id: record.contract_id,
            sale_id: record.sale_id,
            amount: record.amount,
            settled_on: record.settled_on,
            created_at: record.created_at,
            deleted_at: record.deleted_at,
            reason: record.reason,
            created_by: record.created_by,
            reversed_by: record.reversed_by,
            reversal_reason: record.reversal_reason,
            intercompany_settlement_id: record.intercompany_settlement_id,
            reason_code: record.reason_code,
            purchase_id: record.purchase_id,
        })
    }

    pub(crate) fn reversal(
        draft: ReversalDraft,
        title: &mut Title,
        amount: i64,
    ) -> Result<PlannedOffset, DomainError> {
        let offset = Offset {
            id: Uuid::now_v7(),
            company_id: title.company_id(),
            purpose: OffsetPurpose::Reversal,
            contract_id: None,
            sale_id: draft.sale_id,
            amount,
            settled_on: draft.settled_on,
            created_at: Utc::now(),
            deleted_at: None,
            reason: Some(
                draft
                    .reason
                    .reason(draft.month_closed.then_some(draft.settled_on)),
            ),
            created_by: draft.created_by,
            reversed_by: None,
            reversal_reason: None,
            intercompany_settlement_id: None,
            reason_code: Some(draft.reason),
            purchase_id: None,
        };
        let side = |title: &Title, number: i16, part: i64| {
            Settlement::offset(
                offset.company_id,
                offset.id,
                title.id(),
                number,
                part,
                offset.settled_on,
            )
        };
        let settlements = match draft.due_on {
            Some(due_on) => take_released(title, due_on, amount, side)?,
            None => settle_in_order(&mut [title], amount, side)?,
        };
        Ok(PlannedOffset {
            offset,
            settlements,
        })
    }

    /// The reversal of what a purchase leaves of a month's guide, for `why`. [`Title::leave_guide`] takes it
    /// from the parcelas.
    pub fn off_guide(
        company_id: Uuid,
        purchase_id: Uuid,
        amount: i64,
        why: GuideLeft,
        cause: ReversalCause,
    ) -> Self {
        let code = ReversalReason::WithholdingLeftMonth;
        Self {
            id: Uuid::now_v7(),
            company_id,
            purpose: OffsetPurpose::Reversal,
            contract_id: None,
            sale_id: None,
            amount,
            settled_on: cause.settled_on,
            created_at: Utc::now(),
            deleted_at: None,
            reason: Some(code.because(why.text(), cause.month_closed.then_some(cause.settled_on))),
            created_by: cause.created_by,
            reversed_by: None,
            reversal_reason: None,
            intercompany_settlement_id: None,
            reason_code: Some(code),
            purchase_id: Some(purchase_id),
        }
    }

    pub fn reason_code(&self) -> Option<ReversalReason> {
        self.reason_code
    }

    pub fn is_reversal(&self) -> bool {
        self.purpose == OffsetPurpose::Reversal
    }

    pub fn purchase_id(&self) -> Option<Uuid> {
        self.purchase_id
    }

    pub fn not_charge(
        draft: NotChargedDraft,
        title: &mut Title,
    ) -> Result<PlannedOffset, DomainError> {
        let purpose = not_charged_purpose(title.kind());
        Self::close_without_money(draft, purpose, None, title)
    }

    /// One company's half of a "Não cobrar" between two companies (#140 A3): the other half and
    /// the pair row are written in the same commit.
    pub fn not_charge_between(
        draft: NotChargedDraft,
        intercompany_settlement_id: Uuid,
        title: &mut Title,
    ) -> Result<PlannedOffset, DomainError> {
        Self::close_without_money(
            draft,
            OffsetPurpose::IntercompanyNotCharged,
            Some(intercompany_settlement_id),
            title,
        )
    }

    fn close_without_money(
        draft: NotChargedDraft,
        purpose: OffsetPurpose,
        intercompany_settlement_id: Option<Uuid>,
        title: &mut Title,
    ) -> Result<PlannedOffset, DomainError> {
        if draft.amount <= 0 {
            return Err(DomainError::Invalid {
                field: "amount",
                message: "Informe um valor maior que zero.".to_string(),
            });
        }
        if draft.amount > title.open_amount() {
            return Err(exceeds_open());
        }
        if title.is_reimbursed() {
            return Err(title_has_reimbursement());
        }
        let offset = Offset {
            id: Uuid::now_v7(),
            company_id: draft.company_id,
            purpose,
            intercompany_settlement_id,
            contract_id: None,
            sale_id: None,
            amount: draft.amount,
            settled_on: draft.settled_on,
            created_at: Utc::now(),
            deleted_at: None,
            reason: Some(draft.reason.into_string()),
            created_by: Some(draft.created_by),
            reversed_by: None,
            reversal_reason: None,
            reason_code: None,
            purchase_id: None,
        };
        let settlements = settle_in_order(&mut [title], offset.amount, |title, number, part| {
            Settlement::offset(
                offset.company_id,
                offset.id,
                title.id(),
                number,
                part,
                offset.settled_on,
            )
        })?;
        Ok(PlannedOffset {
            offset,
            settlements,
        })
    }

    /// ADR 0053 D9: closes all that is open on one installment, with no account and no transaction.
    pub fn pay_by_other(
        draft: PaidByOtherDraft,
        title: &mut Title,
    ) -> Result<PlannedOffset, DomainError> {
        let installment = title.owed_installment(draft.installment_number)?;
        let amount = installment.open();
        title.settle(draft.installment_number, amount)?;
        let offset = Offset {
            id: Uuid::now_v7(),
            company_id: title.company_id(),
            purpose: OffsetPurpose::PaidByOther,
            contract_id: None,
            sale_id: None,
            amount,
            settled_on: draft.paid_on,
            created_at: Utc::now(),
            deleted_at: None,
            reason: Some(PAID_BY_OTHER.to_string()),
            created_by: Some(draft.created_by),
            reversed_by: None,
            reversal_reason: None,
            intercompany_settlement_id: None,
            reason_code: None,
            purchase_id: None,
        };
        let settlement = Settlement::offset(
            offset.company_id,
            offset.id,
            title.id(),
            draft.installment_number,
            amount,
            offset.settled_on,
        )?;
        Ok(PlannedOffset {
            offset,
            settlements: vec![settlement],
        })
    }

    /// ADR 0053 D10: takes a refund off the debt between two companies, in one of them, with no
    /// account and no transaction.
    pub fn refund(
        title: &mut Title,
        amount: i64,
        refunded_on: NaiveDate,
        created_by: Uuid,
    ) -> Result<PlannedOffset, DomainError> {
        if amount > title.open_amount() {
            return Err(exceeds_open());
        }
        let offset = Offset {
            id: Uuid::now_v7(),
            company_id: title.company_id(),
            purpose: OffsetPurpose::IntercompanyRefund,
            contract_id: None,
            sale_id: None,
            amount,
            settled_on: refunded_on,
            created_at: Utc::now(),
            deleted_at: None,
            reason: Some(REFUNDED.to_string()),
            created_by: Some(created_by),
            reversed_by: None,
            reversal_reason: None,
            intercompany_settlement_id: None,
            reason_code: None,
            purchase_id: None,
        };
        let settlements = settle_in_order(&mut [title], amount, |title, number, part| {
            Settlement::offset(
                offset.company_id,
                offset.id,
                title.id(),
                number,
                part,
                offset.settled_on,
            )
        })?;
        Ok(PlannedOffset {
            offset,
            settlements,
        })
    }

    /// FIN-S3: takes a customer's credit off what his bill still owes, earliest due first, with no
    /// account and no transaction: the money came in with the payment the credit was kept from.
    pub fn use_credit(
        title: &mut Title,
        amount: i64,
        used_on: NaiveDate,
        created_by: Uuid,
    ) -> Result<PlannedOffset, DomainError> {
        let mut planned = Self::refund(title, amount, used_on, created_by)?;
        planned.offset.purpose = OffsetPurpose::CreditUse;
        planned.offset.reason = Some(CREDIT_USED.to_string());
        Ok(planned)
    }

    /// Takes a part of a contract's advance off what the bill still owes, earliest due first, with
    /// no account and no transaction: the money moved when the advance was made.
    pub fn deduct_advance(
        title: &mut Title,
        amount: i64,
        deducted_on: NaiveDate,
        created_by: Uuid,
    ) -> Result<PlannedOffset, DomainError> {
        let mut planned = Self::refund(title, amount, deducted_on, created_by)?;
        planned.offset.purpose = OffsetPurpose::ContractAdvance;
        planned.offset.reason = Some(ADVANCE_DEDUCTED.to_string());
        Ok(planned)
    }

    pub fn undo_credit_use(&mut self, by: Uuid, reason: &str) {
        if self.deleted_at.is_none() {
            self.deleted_at = Some(Utc::now());
            self.reversed_by = Some(by);
            self.reversal_reason = Some(reason.to_string());
        }
    }

    pub fn undo_refund(&mut self, by: Uuid) {
        if self.deleted_at.is_none() {
            self.deleted_at = Some(Utc::now());
            self.reversed_by = Some(by);
            self.reversal_reason = Some(REFUND_UNDONE.to_string());
        }
    }

    pub fn undo_paid_by_other(&mut self, by: Uuid) {
        if self.deleted_at.is_none() {
            self.deleted_at = Some(Utc::now());
            self.reversed_by = Some(by);
            self.reversal_reason = Some(PAID_BY_OTHER_UNDONE.to_string());
        }
    }

    pub fn is_not_charged(&self) -> bool {
        matches!(
            self.purpose,
            OffsetPurpose::NotCharged | OffsetPurpose::CreditorForgave
        )
    }

    pub fn reverse(&mut self, by: Uuid, reason: NotChargedReason, at: DateTime<Utc>) {
        if self.deleted_at.is_none() {
            self.deleted_at = Some(at);
            self.reversed_by = Some(by);
            self.reversal_reason = Some(reason.into_string());
        }
    }

    pub fn reason(&self) -> Option<&str> {
        self.reason.as_deref()
    }

    pub fn created_by(&self) -> Option<Uuid> {
        self.created_by
    }

    pub fn reversed_by(&self) -> Option<Uuid> {
        self.reversed_by
    }

    pub fn reversal_reason(&self) -> Option<&str> {
        self.reversal_reason.as_deref()
    }

    pub fn intercompany_settlement_id(&self) -> Option<Uuid> {
        self.intercompany_settlement_id
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn purpose(&self) -> OffsetPurpose {
        self.purpose
    }

    pub fn contract_id(&self) -> Option<Uuid> {
        self.contract_id
    }

    pub fn sale_id(&self) -> Option<Uuid> {
        self.sale_id
    }

    pub fn amount(&self) -> i64 {
        self.amount
    }

    pub fn settled_on(&self) -> NaiveDate {
        self.settled_on
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn deleted_at(&self) -> Option<DateTime<Utc>> {
        self.deleted_at
    }

    #[cfg(test)]
    pub fn is_removed(&self) -> bool {
        self.deleted_at.is_some()
    }

    pub fn remove(&mut self) {
        if self.deleted_at.is_none() {
            self.deleted_at = Some(Utc::now());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::entities::title::{InstallmentDraft, TitleDraft};
    use crate::enterprise::value_objects::title_origin::TitleOrigin;

    fn title(kind: TitleKind, installments: &[(&str, i64)]) -> Title {
        Title::new(TitleDraft {
            company_id: Uuid::nil(),
            kind,
            partner_id: Some(Uuid::nil()),
            description: "Conta",
            category_id: Uuid::nil(),
            origin: TitleOrigin::Manual,
            installments: installments
                .iter()
                .map(|(due_on, amount)| InstallmentDraft {
                    due_on: due_on.parse().unwrap(),
                    amount: *amount,
                })
                .collect(),
        })
        .unwrap()
    }

    fn draft() -> OffsetDraft {
        OffsetDraft {
            company_id: Uuid::nil(),
            contract_id: Uuid::now_v7(),
            sale_id: Uuid::now_v7(),
            settled_on: "2026-03-20".parse().unwrap(),
        }
    }

    #[test]
    fn a_barter_of_120_thousand_at_120_a_sack_is_1000_sacks() {
        assert_eq!(barter_quantity(12_000_000, 12_000).unwrap(), 60_000_000);
        assert_eq!(barter_quantity(4_800_000, 12_000).unwrap(), 24_000_000);
        assert_eq!(barter_quantity(100_000, 30_000).unwrap(), 199_800);
    }

    #[test]
    fn the_first_delivery_settles_its_whole_receivable_against_the_inputs() {
        let mut receivable = title(TitleKind::Receivable, &[("2026-03-20", 7_200_000)]);
        let mut payables = [title(TitleKind::Payable, &[("2026-04-30", 12_000_000)])];

        let planned = Offset::plan(draft(), 12_000_000, &mut receivable, &mut payables)
            .unwrap()
            .unwrap();

        assert_eq!(planned.offset.amount(), 7_200_000);
        assert_eq!(receivable.open_amount(), 0);
        assert_eq!(payables[0].open_amount(), 4_800_000);
        assert_eq!(planned.settlements.len(), 2);
        assert!(
            planned
                .settlements
                .iter()
                .all(
                    |settlement| settlement.offset_id() == Some(planned.offset.id())
                        && settlement.account_id().is_none()
                        && settlement.settled_on() == planned.offset.settled_on()
                )
        );
    }

    #[test]
    fn the_next_delivery_offsets_only_what_is_left_and_keeps_the_rest_open() {
        let mut receivable = title(TitleKind::Receivable, &[("2026-04-19", 8_400_000)]);
        let mut payables = [title(TitleKind::Payable, &[("2026-04-30", 12_000_000)])];
        payables[0].settle(1, 7_200_000).unwrap();

        let planned = Offset::plan(draft(), 4_800_000, &mut receivable, &mut payables)
            .unwrap()
            .unwrap();

        assert_eq!(planned.offset.amount(), 4_800_000);
        assert_eq!(receivable.open_amount(), 3_600_000);
        assert_eq!(payables[0].open_amount(), 0);
    }

    #[test]
    fn the_payables_are_taken_oldest_due_date_first() {
        let mut receivable = title(TitleKind::Receivable, &[("2026-03-20", 500)]);
        let mut payables = [
            title(TitleKind::Payable, &[("2026-06-01", 300)]),
            title(
                TitleKind::Payable,
                &[("2026-05-01", 100), ("2026-07-01", 400)],
            ),
        ];

        let planned = Offset::plan(draft(), 10_000, &mut receivable, &mut payables)
            .unwrap()
            .unwrap();

        assert_eq!(planned.offset.amount(), 500);
        assert_eq!(payables[1].installments()[0].open(), 0);
        assert_eq!(payables[0].open_amount(), 0);
        assert_eq!(payables[1].installments()[1].open(), 300);
        let paid: Vec<i64> = planned.settlements[1..]
            .iter()
            .map(Settlement::amount)
            .collect();
        assert_eq!(paid, [100, 300, 100]);
    }

    fn record(
        purpose: OffsetPurpose,
        contract_id: Option<Uuid>,
        sale_id: Option<Uuid>,
    ) -> OffsetRecord {
        OffsetRecord {
            id: Uuid::now_v7(),
            company_id: Uuid::nil(),
            purpose,
            contract_id,
            sale_id,
            amount: 100,
            settled_on: "2026-03-20".parse().unwrap(),
            created_at: Utc::now(),
            deleted_at: None,
            reason: None,
            created_by: None,
            reversed_by: None,
            reversal_reason: None,
            intercompany_settlement_id: None,
            reason_code: (purpose == OffsetPurpose::Reversal)
                .then_some(ReversalReason::SaleCanceled),
            purchase_id: None,
        }
    }

    #[test]
    fn a_planned_offset_is_a_barter_with_its_contract_and_sale() {
        let mut receivable = title(TitleKind::Receivable, &[("2026-03-20", 500)]);
        let mut payables = [title(TitleKind::Payable, &[("2026-06-01", 300)])];
        let draft = draft();
        let (contract_id, sale_id) = (draft.contract_id, draft.sale_id);

        let planned = Offset::plan(draft, 500, &mut receivable, &mut payables)
            .unwrap()
            .unwrap();

        assert_eq!(planned.offset.purpose(), OffsetPurpose::Barter);
        assert_eq!(planned.offset.contract_id(), Some(contract_id));
        assert_eq!(planned.offset.sale_id(), Some(sale_id));
    }

    #[test]
    fn a_stored_barter_restores_with_its_contract_and_sale() {
        let (contract_id, sale_id) = (Uuid::now_v7(), Uuid::now_v7());

        let offset = Offset::restore(record(
            OffsetPurpose::Barter,
            Some(contract_id),
            Some(sale_id),
        ))
        .unwrap();

        assert_eq!(offset.purpose(), OffsetPurpose::Barter);
        assert_eq!(offset.contract_id(), Some(contract_id));
        assert_eq!(offset.sale_id(), Some(sale_id));
    }

    #[test]
    fn a_stored_offset_of_another_purpose_restores_without_contract_or_sale() {
        for purpose in [
            OffsetPurpose::Encontro,
            OffsetPurpose::NotCharged,
            OffsetPurpose::CreditorForgave,
            OffsetPurpose::IntercompanyNotCharged,
            OffsetPurpose::ContractAdvance,
            OffsetPurpose::Reversal,
        ] {
            let offset = Offset::restore(record(purpose, None, None)).unwrap();

            assert_eq!(offset.purpose(), purpose);
            assert_eq!(offset.contract_id(), None);
            assert_eq!(offset.sale_id(), None);
        }
    }

    #[test]
    fn a_stored_reversal_restores_with_its_sale_and_without_a_contract() {
        let sale_id = Uuid::now_v7();

        let offset = Offset::restore(record(OffsetPurpose::Reversal, None, Some(sale_id))).unwrap();

        assert_eq!(offset.purpose(), OffsetPurpose::Reversal);
        assert_eq!(offset.sale_id(), Some(sale_id));
        assert!(
            Offset::restore(record(
                OffsetPurpose::Reversal,
                Some(Uuid::now_v7()),
                Some(sale_id)
            ))
            .is_err()
        );
    }

    #[test]
    fn rejects_a_barter_without_its_contract_or_sale() {
        for (contract_id, sale_id) in [
            (None, Some(Uuid::now_v7())),
            (Some(Uuid::now_v7()), None),
            (None, None),
        ] {
            assert!(matches!(
                Offset::restore(record(OffsetPurpose::Barter, contract_id, sale_id)),
                Err(DomainError::Invalid {
                    field: "purpose",
                    ..
                })
            ));
        }
    }

    #[test]
    fn rejects_another_purpose_with_a_contract_or_sale() {
        for (contract_id, sale_id) in [
            (Some(Uuid::now_v7()), None),
            (None, Some(Uuid::now_v7())),
            (Some(Uuid::now_v7()), Some(Uuid::now_v7())),
        ] {
            assert!(matches!(
                Offset::restore(record(OffsetPurpose::NotCharged, contract_id, sale_id)),
                Err(DomainError::Invalid {
                    field: "purpose",
                    ..
                })
            ));
        }
    }

    #[test]
    fn nothing_is_offset_when_the_barter_or_the_inputs_are_paid() {
        let mut receivable = title(TitleKind::Receivable, &[("2026-03-20", 500)]);
        let mut payables = [title(TitleKind::Payable, &[("2026-06-01", 300)])];

        assert!(
            Offset::plan(draft(), 0, &mut receivable, &mut payables)
                .unwrap()
                .is_none()
        );
        payables[0].settle(1, 300).unwrap();
        assert!(
            Offset::plan(draft(), 500, &mut receivable, &mut payables)
                .unwrap()
                .is_none()
        );
        assert_eq!(receivable.open_amount(), 500);
    }

    fn not_charged_draft(amount: i64) -> NotChargedDraft {
        NotChargedDraft {
            company_id: Uuid::nil(),
            amount,
            settled_on: "2026-12-14".parse().unwrap(),
            reason: NotChargedReason::parse("Combinado com o dono.").unwrap(),
            created_by: Uuid::nil(),
        }
    }

    #[test]
    fn not_charging_closes_the_open_installments_oldest_due_date_first() {
        let mut receivable = title(
            TitleKind::Receivable,
            &[
                ("2026-12-30", 300),
                ("2026-11-30", 200),
                ("2027-01-30", 500),
            ],
        );

        let planned = Offset::not_charge(not_charged_draft(400), &mut receivable).unwrap();

        let closed: Vec<(i16, i64)> = planned
            .settlements
            .iter()
            .map(|settlement| (settlement.installment_number(), settlement.amount()))
            .collect();
        assert_eq!(closed, [(1, 200), (2, 200)]);
        assert_eq!(receivable.open_amount(), 600);
        assert_eq!(planned.offset.purpose(), OffsetPurpose::NotCharged);
        assert_eq!(planned.offset.reason(), Some("Combinado com o dono."));
        assert_eq!(planned.offset.contract_id(), None);
        assert!(planned.settlements.iter().all(|settlement| {
            settlement.account_id().is_none()
                && settlement.interest() == 0
                && settlement.discount() == 0
                && settlement.offset_id() == Some(planned.offset.id())
        }));
    }

    #[test]
    fn a_payable_is_forgiven_by_the_creditor() {
        let mut payable = title(TitleKind::Payable, &[("2026-12-30", 300)]);

        let planned = Offset::not_charge(not_charged_draft(300), &mut payable).unwrap();

        assert_eq!(planned.offset.purpose(), OffsetPurpose::CreditorForgave);
        assert_eq!(payable.open_amount(), 0);
    }

    #[test]
    fn rejects_an_amount_above_the_open_amount() {
        let mut receivable = title(TitleKind::Receivable, &[("2026-12-30", 300)]);
        receivable.settle(1, 100).unwrap();

        assert!(matches!(
            Offset::not_charge(not_charged_draft(201), &mut receivable),
            Err(DomainError::Rule {
                code: "settlement_exceeds_installment",
                ..
            })
        ));
        assert_eq!(receivable.open_amount(), 200);
    }

    #[test]
    fn rejects_an_amount_not_above_zero() {
        let mut receivable = title(TitleKind::Receivable, &[("2026-12-30", 300)]);

        assert!(matches!(
            Offset::not_charge(not_charged_draft(0), &mut receivable),
            Err(DomainError::Invalid {
                field: "amount",
                ..
            })
        ));
    }

    #[test]
    fn each_cause_of_a_decrease_has_its_own_reason() {
        let purchase_id = Uuid::now_v7();
        let left = |why, month_closed| {
            Offset::off_guide(
                Uuid::now_v7(),
                purchase_id,
                16_300,
                why,
                ReversalCause {
                    reason: ReversalReason::WithholdingLeftMonth,
                    settled_on: "2027-01-01".parse().unwrap(),
                    month_closed,
                    created_by: None,
                    offset_id: None,
                },
            )
        };
        for (cause, closed, reason) in [
            (
                GuideLeft::PurchaseUndone,
                false,
                "Retenção saiu do mês: compra desfeita",
            ),
            (
                GuideLeft::PurchaseUndone,
                true,
                "Retenção saiu do mês: compra desfeita (mês fechado: lançado em 01/01/2027)",
            ),
            (
                GuideLeft::TaxChanged,
                false,
                "Retenção saiu do mês: imposto da compra alterado",
            ),
            (
                GuideLeft::MonthMoved,
                false,
                "Retenção saiu do mês: compra mudou de competência",
            ),
        ] {
            let offset = left(cause, closed);
            assert_eq!(offset.reason(), Some(reason));
            assert_eq!(
                offset.reason_code(),
                Some(ReversalReason::WithholdingLeftMonth)
            );
            assert_eq!(offset.purchase_id(), Some(purchase_id));
        }
    }

    #[test]
    fn a_reversal_keeps_the_row_with_who_and_why() {
        let mut receivable = title(TitleKind::Receivable, &[("2026-12-30", 300)]);
        let mut offset = Offset::not_charge(not_charged_draft(300), &mut receivable)
            .unwrap()
            .offset;
        let by = Uuid::now_v7();

        offset.reverse(
            by,
            NotChargedReason::parse_reversal("Lançado por engano.").unwrap(),
            Utc::now(),
        );

        assert!(offset.is_removed());
        assert_eq!(offset.reversed_by(), Some(by));
        assert_eq!(offset.reversal_reason(), Some("Lançado por engano."));
        assert_eq!(offset.reason(), Some("Combinado com o dono."));
    }
}
