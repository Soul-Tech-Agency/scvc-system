use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::entities::offset::{Offset, PlannedOffset, ReversalDraft, exceeds_open};
use crate::enterprise::entities::settlement::Settlement;
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::installment_status::InstallmentStatus;
use crate::enterprise::value_objects::money::cents;
use crate::enterprise::value_objects::text::DESCRIPTION;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::{TitleOrigin, TitleOriginKind};

/// ADR 0053 D9: someone paid this installment with their own card and the company will pay them
/// back. What is open on it is owed to them, not to the title's partner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reimbursement {
    pub id: Uuid,
    pub partner_id: Uuid,
    pub paid_on: NaiveDate,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Installment {
    number: i16,
    due_on: NaiveDate,
    amount: i64,
    settled: i64,
    reimbursement: Option<Reimbursement>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InstallmentDraft {
    pub due_on: NaiveDate,
    pub amount: i64,
}

fn status_of(amount: i64, settled: i64) -> InstallmentStatus {
    if settled == 0 {
        InstallmentStatus::Open
    } else if settled >= amount {
        InstallmentStatus::Settled
    } else {
        InstallmentStatus::Partial
    }
}

impl Installment {
    pub fn restore(
        number: i16,
        due_on: NaiveDate,
        amount: i64,
        settled: i64,
        reimbursement: Option<Reimbursement>,
    ) -> Result<Self, DomainError> {
        if amount <= 0 || settled < 0 || settled > amount {
            return Err(DomainError::Invalid {
                field: "installments",
                message: "Parcela inválida.".to_string(),
            });
        }
        Ok(Self {
            number,
            due_on,
            amount,
            settled,
            reimbursement,
        })
    }

    pub fn reimbursement(&self) -> Option<&Reimbursement> {
        self.reimbursement.as_ref()
    }

    pub fn number(&self) -> i16 {
        self.number
    }

    pub fn due_on(&self) -> NaiveDate {
        self.due_on
    }

    pub fn amount(&self) -> i64 {
        self.amount
    }

    pub fn settled(&self) -> i64 {
        self.settled
    }

    pub fn open(&self) -> i64 {
        self.amount - self.settled
    }

    pub fn is_overdue(&self, today: NaiveDate) -> bool {
        self.open() > 0 && self.due_on < today
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Title {
    id: Uuid,
    company_id: Uuid,
    kind: TitleKind,
    partner_id: Option<Uuid>,
    description: String,
    category_id: Uuid,
    origin: TitleOrigin,
    planting_id: Option<Uuid>,
    machine_id: Option<Uuid>,
    purchase_request_id: Option<Uuid>,
    fiscal_invoice_id: Option<Uuid>,
    installments: Vec<Installment>,
    version: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    origin_seq: i16,
    reversed_by_offset_id: Option<Uuid>,
    settled_when_loaded: bool,
}

pub struct TitleDraft<'a> {
    pub company_id: Uuid,
    pub kind: TitleKind,
    pub partner_id: Option<Uuid>,
    pub description: &'a str,
    pub category_id: Uuid,
    pub origin: TitleOrigin,
    pub installments: Vec<InstallmentDraft>,
}

pub struct TitleRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub kind: TitleKind,
    pub partner_id: Option<Uuid>,
    pub description: String,
    pub category_id: Uuid,
    pub origin: TitleOrigin,
    pub planting_id: Option<Uuid>,
    pub machine_id: Option<Uuid>,
    pub purchase_request_id: Option<Uuid>,
    pub fiscal_invoice_id: Option<Uuid>,
    pub installments: Vec<Installment>,
    pub version: i64,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub origin_seq: i16,
    pub reversed_by_offset_id: Option<Uuid>,
}

fn title_removed() -> DomainError {
    DomainError::Rule {
        code: "title_removed",
        message: "Esta conta foi removida.".to_string(),
    }
}

fn installment_not_found() -> DomainError {
    DomainError::Invalid {
        field: "installment_number",
        message: "Parcela não encontrada nesta conta.".to_string(),
    }
}

fn invalid_installments(message: &str) -> DomainError {
    DomainError::Invalid {
        field: "installments",
        message: message.to_string(),
    }
}

fn number(mut drafts: Vec<InstallmentDraft>) -> Result<Vec<Installment>, DomainError> {
    if drafts.is_empty() {
        return Err(invalid_installments("Informe ao menos uma parcela."));
    }
    if drafts.len() > usize::from(i16::MAX.unsigned_abs()) {
        return Err(invalid_installments("Parcelas demais."));
    }
    if drafts.iter().any(|draft| draft.amount <= 0) {
        return Err(invalid_installments(
            "Cada parcela deve ter valor maior que zero.",
        ));
    }
    cents(drafts.iter().map(|draft| i128::from(draft.amount)).sum())?;
    drafts.sort_by_key(|draft| draft.due_on);
    Ok(drafts
        .into_iter()
        .zip(1_i16..)
        .map(|(draft, number)| Installment {
            number,
            due_on: draft.due_on,
            amount: draft.amount,
            settled: 0,
            reimbursement: None,
        })
        .collect())
}

/// #140 A2.6 `TitleStatus::derive`, W-8 (a): a title closed only by "Não cobrar" (its live
/// `not_charged`, `creditor_forgave` and `intercompany_not_charged` add up to everything settled)
/// is `not_charged`; any other title keeps its installments' status. `reversed` is the live
/// reversed share, never settled money (ADR 0042 D2.R 1).
pub fn title_status(title: &Title, live_not_charged: i64, reversed: i64) -> &'static str {
    if title.is_reversed() {
        "reversed"
    } else if let Some(status) = only_reversed(title.settled(), title.open_amount(), reversed) {
        status
    } else if live_not_charged > 0
        && live_not_charged + reversed == title.settled()
        && title.open_amount() == 0
    {
        "not_charged"
    } else {
        title.status().as_str()
    }
}

/// The installment's status by the same rule: `reversed` is its own reversed share.
pub fn installment_status(installment: &Installment, reversed: i64) -> &'static str {
    figures_status(installment.amount(), installment.settled(), reversed)
}

/// The same rule over the figures alone.
pub fn figures_status(amount: i64, settled: i64, reversed: i64) -> &'static str {
    only_reversed(settled, amount - settled, reversed)
        .unwrap_or_else(|| status_of(amount, settled).as_str())
}

fn only_reversed(settled: i64, open: i64, reversed: i64) -> Option<&'static str> {
    (reversed > 0 && reversed == settled).then_some(if open == 0 {
        "reversed"
    } else {
        InstallmentStatus::Open.as_str()
    })
}

pub fn title_reversed() -> DomainError {
    DomainError::Rule {
        code: "title_reversed",
        message: "Esta conta foi estornada e não pode ser reaberta.".to_string(),
    }
}

pub fn title_has_settlements() -> DomainError {
    DomainError::Rule {
        code: "title_has_settlements",
        message: "A conta já tem baixas. Estorne as baixas antes.".to_string(),
    }
}

/// Same code as [`title_has_settlements`]: every path that refuses a title with payments also
/// refuses one whose installment is owed to who paid it.
pub fn title_has_reimbursement() -> DomainError {
    DomainError::Rule {
        code: "title_has_settlements",
        message: "Outra pessoa pagou esta conta e será reembolsada. Desfaça o reembolso antes."
            .to_string(),
    }
}

pub fn partner_required() -> DomainError {
    DomainError::Invalid {
        field: "partner_id",
        message: "Informe o parceiro.".to_string(),
    }
}

pub fn payee_optional(kind: TitleKind, origin: TitleOrigin) -> bool {
    kind == TitleKind::Payable && origin.kind() == TitleOriginKind::Manual
}

/// A manual payable may have no payee; an inter-company title (ADR 0025) names the other company
/// instead of a partner, and never gets one.
fn partner_optional(kind: TitleKind, origin: TitleOrigin) -> bool {
    payee_optional(kind, origin) || origin.is_intercompany()
}

pub fn title_category_fixed() -> DomainError {
    DomainError::Rule {
        code: "title_category_fixed",
        message: "A categoria do acerto entre companhias não muda.".to_string(),
    }
}

pub fn fiscal_invoice_not_allowed() -> DomainError {
    DomainError::Invalid {
        field: "fiscal_invoice_id",
        message: "Só uma conta lançada à mão pode ser criada a partir de uma nota.".to_string(),
    }
}

pub fn planting_not_allowed() -> DomainError {
    DomainError::Invalid {
        field: "planting_id",
        message: "Só contas a pagar e saídas lançadas à mão podem ser de um talhão.".to_string(),
    }
}

fn machine_not_allowed() -> DomainError {
    DomainError::Invalid {
        field: "machine_id",
        message: "Só uma conta a pagar lançada à mão pode ter uma máquina.".to_string(),
    }
}

pub fn purchase_request_not_allowed() -> DomainError {
    DomainError::Invalid {
        field: "purchase_request_id",
        message: "Só uma conta a pagar lançada à mão pode ser a despesa de um pedido de compra."
            .to_string(),
    }
}

impl Title {
    pub fn new(draft: TitleDraft<'_>) -> Result<Self, DomainError> {
        if draft.partner_id.is_none() && !partner_optional(draft.kind, draft.origin) {
            return Err(partner_required());
        }
        Ok(Self {
            id: Uuid::now_v7(),
            company_id: draft.company_id,
            kind: draft.kind,
            partner_id: draft.partner_id,
            description: DESCRIPTION.required(draft.description)?,
            category_id: draft.category_id,
            origin: draft.origin,
            planting_id: None,
            machine_id: None,
            purchase_request_id: None,
            fiscal_invoice_id: None,
            installments: number(draft.installments)?,
            version: 0,
            created_at: Utc::now(),
            deleted_at: None,
            origin_seq: 1,
            reversed_by_offset_id: None,
            settled_when_loaded: false,
        })
    }

    pub fn restore(record: TitleRecord) -> Result<Self, DomainError> {
        if record.installments.is_empty() {
            return Err(invalid_installments("Informe ao menos uma parcela."));
        }
        if record.partner_id.is_none() && !partner_optional(record.kind, record.origin) {
            return Err(partner_required());
        }
        let amount: i64 = record.installments.iter().map(Installment::amount).sum();
        let settled: i64 = record.installments.iter().map(Installment::settled).sum();
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            kind: record.kind,
            partner_id: record.partner_id,
            description: DESCRIPTION.stored_required(&record.description)?,
            category_id: record.category_id,
            origin: record.origin,
            planting_id: record.planting_id,
            machine_id: record.machine_id,
            purchase_request_id: record.purchase_request_id,
            fiscal_invoice_id: record.fiscal_invoice_id,
            installments: record.installments,
            version: record.version,
            created_at: record.created_at,
            deleted_at: record.deleted_at,
            origin_seq: record.origin_seq,
            reversed_by_offset_id: record.reversed_by_offset_id,
            settled_when_loaded: status_of(amount, settled) == InstallmentStatus::Settled,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn kind(&self) -> TitleKind {
        self.kind
    }

    pub fn partner_id(&self) -> Option<Uuid> {
        self.partner_id
    }

    pub fn description(&self) -> &str {
        &self.description
    }

    pub fn category_id(&self) -> Uuid {
        self.category_id
    }

    pub fn origin(&self) -> TitleOrigin {
        self.origin
    }

    pub fn planting_id(&self) -> Option<Uuid> {
        self.planting_id
    }

    pub fn plant(&mut self, planting_id: Option<Uuid>) -> Result<(), DomainError> {
        if planting_id.is_some() && (self.kind != TitleKind::Payable || self.is_generated()) {
            return Err(planting_not_allowed());
        }
        self.planting_id = planting_id;
        Ok(())
    }

    pub fn machine_id(&self) -> Option<Uuid> {
        self.machine_id
    }

    /// Only names the machine a bill is of: it changes no cost.
    pub fn name_machine(&mut self, machine_id: Option<Uuid>) -> Result<(), DomainError> {
        if machine_id.is_some() && (self.kind != TitleKind::Payable || self.is_generated()) {
            return Err(machine_not_allowed());
        }
        self.machine_id = machine_id;
        Ok(())
    }

    pub fn purchase_request_id(&self) -> Option<Uuid> {
        self.purchase_request_id
    }

    pub fn name_purchase_request(
        &mut self,
        purchase_request_id: Option<Uuid>,
    ) -> Result<(), DomainError> {
        if purchase_request_id.is_some() && (self.kind != TitleKind::Payable || self.is_generated())
        {
            return Err(purchase_request_not_allowed());
        }
        self.purchase_request_id = purchase_request_id;
        Ok(())
    }

    /// The received note whose duplicatas made this manual title (ADR 0018 Decision 9).
    pub fn fiscal_invoice_id(&self) -> Option<Uuid> {
        self.fiscal_invoice_id
    }

    /// Names the note the title was made from; only a manual title, and only once.
    pub fn name_fiscal_invoice(&mut self, invoice_id: Uuid) -> Result<(), DomainError> {
        if self.is_generated() || self.fiscal_invoice_id.is_some_and(|id| id != invoice_id) {
            return Err(fiscal_invoice_not_allowed());
        }
        self.fiscal_invoice_id = Some(invoice_id);
        Ok(())
    }

    pub fn installments(&self) -> &[Installment] {
        &self.installments
    }

    pub fn version(&self) -> i64 {
        self.version
    }

    #[cfg(test)]
    pub fn next_version(mut self) -> Self {
        self.version += 1;
        self.reloaded()
    }

    #[cfg(test)]
    pub fn reloaded(mut self) -> Self {
        self.settled_when_loaded = self.status() == InstallmentStatus::Settled;
        self
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn deleted_at(&self) -> Option<DateTime<Utc>> {
        self.deleted_at
    }

    pub fn is_removed(&self) -> bool {
        self.deleted_at.is_some()
    }

    pub fn origin_seq(&self) -> i16 {
        self.origin_seq
    }

    pub fn reversed_by_offset_id(&self) -> Option<Uuid> {
        self.reversed_by_offset_id
    }

    pub fn is_reversed(&self) -> bool {
        self.reversed_by_offset_id.is_some()
    }

    pub fn number_after(&mut self, last: i16) -> Result<(), DomainError> {
        self.origin_seq = last.checked_add(1).ok_or_else(|| DomainError::Invalid {
            field: "origin_seq",
            message: "Reemissões demais para esta operação.".to_string(),
        })?;
        Ok(())
    }

    pub fn amount(&self) -> i64 {
        self.installments.iter().map(Installment::amount).sum()
    }

    pub fn settled(&self) -> i64 {
        self.installments.iter().map(Installment::settled).sum()
    }

    pub fn open_amount(&self) -> i64 {
        self.amount() - self.settled()
    }

    pub fn status(&self) -> InstallmentStatus {
        status_of(self.amount(), self.settled())
    }

    /// Fully settled now and not when it was loaded (ADR 0015 C1-S2).
    pub fn became_settled(&self) -> bool {
        !self.settled_when_loaded
            && !self.is_removed()
            && self.status() == InstallmentStatus::Settled
    }

    pub fn without_settlements(mut self) -> Self {
        for installment in &mut self.installments {
            installment.settled = 0;
        }
        self
    }

    /// Something was settled, or an installment is owed to who paid it.
    pub fn has_settlements(&self) -> bool {
        self.settled() > 0 || self.is_reimbursed()
    }

    pub fn is_reimbursed(&self) -> bool {
        self.installments
            .iter()
            .any(|installment| installment.reimbursement.is_some())
    }

    /// What the title can't go below: its settled part, or all of it when it is owed to who paid.
    pub fn held(&self) -> i64 {
        if self.is_reimbursed() {
            self.amount()
        } else {
            self.settled()
        }
    }

    /// Why a title that [`has_settlements`](Self::has_settlements) can't change.
    pub fn settled_refusal(&self) -> DomainError {
        if self.settled() > 0 {
            title_has_settlements()
        } else {
            title_has_reimbursement()
        }
    }

    /// An installment someone else can say they paid: of a payable of this company, with
    /// something open, and not already owed to another person.
    pub fn owed_installment(&self, number: i16) -> Result<&Installment, DomainError> {
        if self.is_removed() {
            return Err(title_removed());
        }
        if self.kind != TitleKind::Payable || self.origin.is_intercompany() {
            return Err(DomainError::Rule {
                code: "paid_by_other_title",
                message:
                    "Só uma conta a pagar da companhia pode ser paga com o cartão de outra pessoa."
                        .to_string(),
            });
        }
        let installment = self
            .installments
            .iter()
            .find(|installment| installment.number == number)
            .ok_or_else(installment_not_found)?;
        if installment.reimbursement.is_some() {
            return Err(title_has_reimbursement());
        }
        if installment.open() <= 0 {
            return Err(DomainError::Rule {
                code: "installment_settled",
                message: "Esta parcela não tem nada em aberto.".to_string(),
            });
        }
        Ok(installment)
    }

    pub fn reimburse(
        &mut self,
        number: i16,
        partner_id: Uuid,
        paid_on: NaiveDate,
    ) -> Result<Reimbursement, DomainError> {
        self.owed_installment(number)?;
        if matches!(
            self.origin,
            TitleOrigin::MonthlyWithholding(_) | TitleOrigin::EmployeePayment(_)
        ) {
            return Err(DomainError::Rule {
                code: "reimbursement_origin_excluded",
                message:
                    "Folha de pagamento e guia de impostos não podem ser marcadas para reembolso."
                        .to_string(),
            });
        }
        let reimbursement = Reimbursement {
            id: Uuid::now_v7(),
            partner_id,
            paid_on,
            created_at: Utc::now(),
        };
        self.installment_mut(number)?.reimbursement = Some(reimbursement);
        Ok(reimbursement)
    }

    pub fn undo_reimbursement(&mut self, number: i16) -> Result<Reimbursement, DomainError> {
        self.installment_mut(number)?
            .reimbursement
            .take()
            .ok_or_else(installment_not_found)
    }

    pub fn reimbursement_of(&self, number: i16) -> Option<&Reimbursement> {
        self.installments
            .iter()
            .find(|installment| installment.number == number)
            .and_then(Installment::reimbursement)
    }

    /// Who the installment is between the company and: whoever paid it for the company, or the
    /// title's partner.
    pub fn creditor_of(&self, number: i16) -> Option<Uuid> {
        self.reimbursement_of(number)
            .map(|owed| owed.partner_id)
            .or(self.partner_id)
    }

    /// Who is owed the installment by a mark made after a settlement of `settled_at`: reversing
    /// that settlement would make the company owe them more than they paid.
    pub fn owed_after(&self, number: i16, settled_at: DateTime<Utc>) -> Option<Uuid> {
        self.reimbursement_of(number)
            .filter(|owed| settled_at <= owed.created_at)
            .map(|owed| owed.partner_id)
    }

    pub fn is_overdue(&self, today: NaiveDate) -> bool {
        self.installments
            .iter()
            .any(|installment| installment.is_overdue(today))
    }

    #[cfg(test)]
    pub fn overdue_amount(&self, today: NaiveDate) -> i64 {
        self.installments
            .iter()
            .filter(|installment| installment.is_overdue(today))
            .map(Installment::open)
            .sum()
    }

    pub fn next_due_on(&self) -> Option<NaiveDate> {
        self.installments
            .iter()
            .filter(|installment| installment.open() > 0)
            .map(Installment::due_on)
            .min()
    }

    pub fn is_generated(&self) -> bool {
        self.origin.is_generated()
    }

    pub fn describe(&mut self, description: &str) -> Result<(), DomainError> {
        self.description = DESCRIPTION.required(description)?;
        Ok(())
    }

    pub fn reassign(&mut self, partner_id: Uuid) -> Result<(), DomainError> {
        if Some(partner_id) != self.partner_id && self.has_settlements() {
            return Err(self.settled_refusal());
        }
        self.partner_id = Some(partner_id);
        Ok(())
    }

    pub fn set_payee(&mut self, partner_id: Option<Uuid>) -> Result<(), DomainError> {
        if partner_id == self.partner_id {
            return Ok(());
        }
        if !payee_optional(self.kind, self.origin) {
            return Err(DomainError::Invalid {
                field: "partner_id",
                message: "O parceiro desta conta não pode ser alterado.".to_string(),
            });
        }
        if self.partner_id.is_some() && self.settled() > 0 {
            return Err(DomainError::Invalid {
                field: "partner_id",
                message:
                    "Esta conta já tem baixas: o favorecido não pode ser alterado ou removido."
                        .to_string(),
            });
        }
        self.partner_id = partner_id;
        Ok(())
    }

    /// ADR 0025 Delta 1 L-4: an inter-company title keeps its system category.
    pub fn check_category_change(&self) -> Result<(), DomainError> {
        if self.origin.is_intercompany() {
            return Err(title_category_fixed());
        }
        Ok(())
    }

    pub fn categorize(&mut self, category_id: Uuid) {
        self.category_id = category_id;
    }

    pub fn replace_installments(
        &mut self,
        drafts: Vec<InstallmentDraft>,
    ) -> Result<(), DomainError> {
        if self.settled() > 0 {
            return Err(title_has_settlements());
        }
        let mut installments = number(drafts)?;
        let total: i64 = installments.iter().map(Installment::amount).sum();
        if self.is_generated() && total != self.amount() {
            return Err(DomainError::Rule {
                code: "title_total_fixed",
                message: "O total de uma conta gerada por uma operação não pode mudar.".to_string(),
            });
        }
        if self.is_reimbursed() {
            let same_amounts = installments
                .iter()
                .map(Installment::amount)
                .eq(self.installments.iter().map(Installment::amount));
            if !same_amounts {
                return Err(title_has_reimbursement());
            }
            for (new, old) in installments.iter_mut().zip(&self.installments) {
                new.reimbursement = old.reimbursement;
            }
        }
        self.installments = installments;
        Ok(())
    }

    /// Whether what was settled fixes its dates: anything but what reversals (`reversed`) took from a
    /// month's guide that still owes, which is no payment.
    pub fn counts_settled(&self, reversed: i64) -> bool {
        let reduced = self.origin.kind() == TitleOriginKind::MonthlyWithholding
            && self.settled() == reversed
            && self.open_amount() > 0;
        self.settled() > 0 && !reduced
    }

    /// [`replace_installments`](Self::replace_installments), but a month's guide that only
    /// reversals reduced changes its dates, never its amounts.
    pub fn redate(
        &mut self,
        reversed: i64,
        drafts: Vec<InstallmentDraft>,
    ) -> Result<(), DomainError> {
        if self.settled() == 0 || self.counts_settled(reversed) {
            return self.replace_installments(drafts);
        }
        let dated = number(drafts)?;
        if !dated
            .iter()
            .map(Installment::amount)
            .eq(self.installments.iter().map(Installment::amount))
        {
            return Err(title_has_settlements());
        }
        for (installment, new) in self.installments.iter_mut().zip(dated) {
            installment.due_on = new.due_on;
        }
        Ok(())
    }

    pub fn revalue(&mut self, drafts: Vec<InstallmentDraft>) -> Result<(), DomainError> {
        if self.has_settlements() {
            return Err(self.settled_refusal());
        }
        self.installments = number(drafts)?;
        Ok(())
    }

    fn installment_mut(&mut self, number: i16) -> Result<&mut Installment, DomainError> {
        self.installments
            .iter_mut()
            .find(|installment| installment.number == number)
            .ok_or_else(installment_not_found)
    }

    /// The only change past `title_total_fixed` (employee-pay AC-7, ADR 0015 C1-S3): the single
    /// installment of an employee payment's payable with no settlement at all takes the new
    /// amount of its scheduled salary.
    pub fn change_scheduled_salary_amount(&mut self, amount: i64) -> Result<(), DomainError> {
        if !matches!(self.origin, TitleOrigin::EmployeePayment(_))
            || self.installments.len() != 1
            || self.is_removed()
        {
            return Err(DomainError::Rule {
                code: "title_total_fixed",
                message: "O total de uma conta gerada por uma operação não pode mudar.".to_string(),
            });
        }
        if self.has_settlements() {
            return Err(self.settled_refusal());
        }
        let due_on = self.installments[0].due_on;
        self.installments = number(vec![InstallmentDraft { due_on, amount }])?;
        Ok(())
    }

    pub fn settle(&mut self, number: i16, amount: i64) -> Result<(), DomainError> {
        if self.is_removed() {
            return Err(title_removed());
        }
        let installment = self.installment_mut(number)?;
        if amount > installment.open() {
            return Err(DomainError::Rule {
                code: "settlement_exceeds_installment",
                message: "O valor passa do que falta pagar desta parcela.".to_string(),
            });
        }
        installment.settled += amount;
        Ok(())
    }

    pub fn unsettle(&mut self, number: i16, amount: i64) -> Result<(), DomainError> {
        if self.is_reversed() {
            return Err(title_reversed());
        }
        let installment = self.installment_mut(number)?;
        installment.settled = (installment.settled - amount).max(0);
        Ok(())
    }

    pub fn grow(&mut self, value: i64) -> Result<(), DomainError> {
        if self.is_reimbursed() {
            return Err(title_has_reimbursement());
        }
        let Some(installment) = self.installments.last_mut() else {
            return Err(invalid_installments("Informe ao menos uma parcela."));
        };
        installment.amount = cents(i128::from(installment.amount) + i128::from(value))?;
        Ok(())
    }

    /// Adds `value` to the unsettled installment due on `due_on`, or appends one. The others keep
    /// their numbers, dates and amounts. A new one is numbered after `named` too, the highest one a
    /// reversed payment names, so no other takes its place in the history.
    pub fn grow_due(
        &mut self,
        due_on: NaiveDate,
        value: i64,
        named: i16,
    ) -> Result<(), DomainError> {
        if self.is_reimbursed() {
            return Err(title_has_reimbursement());
        }
        cents(i128::from(self.amount()) + i128::from(value))?;
        let same = self
            .installments
            .iter_mut()
            .find(|installment| installment.due_on == due_on && installment.settled == 0);
        if let Some(installment) = same {
            installment.amount += value;
            return Ok(());
        }
        let number = self
            .installments
            .iter()
            .map(Installment::number)
            .max()
            .unwrap_or(0)
            .max(named)
            .checked_add(1)
            .ok_or_else(|| invalid_installments("Parcelas demais."))?;
        self.installments.push(Installment {
            number,
            due_on,
            amount: value,
            settled: 0,
            reimbursement: None,
        });
        Ok(())
    }

    pub fn can_shrink(&self, value: i64) -> bool {
        if self.is_reimbursed() {
            return false;
        }
        let Some(installment) = self.installments.last() else {
            return false;
        };
        installment.amount - value >= installment.settled.max(1)
    }

    pub fn shrink(&mut self, value: i64) -> Result<(), DomainError> {
        if !self.can_shrink(value) {
            return Err(if self.is_reimbursed() {
                title_has_reimbursement()
            } else {
                title_has_settlements()
            });
        }
        if let Some(installment) = self.installments.last_mut() {
            installment.amount -= value;
        }
        Ok(())
    }

    fn empties(&self, delta: i64) -> bool {
        delta < 0 && self.amount() + delta == 0 && !self.has_settlements()
    }

    pub fn can_adjust(&self, delta: i64) -> bool {
        if self.is_reimbursed() {
            return delta == 0;
        }
        delta >= 0 || self.empties(delta) || self.can_shrink(-delta)
    }

    pub fn adjust(&mut self, delta: i64) -> Result<(), DomainError> {
        if delta > 0 {
            return self.grow(delta);
        }
        if self.empties(delta) {
            self.remove();
            return Ok(());
        }
        if delta < 0 {
            return self.shrink(-delta);
        }
        Ok(())
    }

    /// Takes from a month's guide with nothing paid what `offset` reverses, from the last open
    /// parcela to the first, whose amounts stay. It becomes "Estornada" when nothing is left and
    /// nothing was paid: all that was settled is what earlier reversals took (`reversed`). It then
    /// names this one, the last; each keeps its own reason.
    pub fn leave_guide(
        &mut self,
        offset: &Offset,
        reversed: i64,
    ) -> Result<Vec<Settlement>, DomainError> {
        if self.origin.kind() != TitleOriginKind::MonthlyWithholding || self.is_reversed() {
            return Err(title_reversed());
        }
        if self.is_reimbursed() {
            return Err(title_has_reimbursement());
        }
        if offset.amount() > self.open_amount() {
            return Err(exceeds_open());
        }
        let emptied = self.settled() == reversed && offset.amount() == self.open_amount();
        let mut open: Vec<Installment> = self.installments.clone();
        open.sort_by_key(|installment| (installment.due_on, installment.number));
        let mut left = offset.amount();
        let mut taken = Vec::new();
        for installment in open.into_iter().rev() {
            let part = installment.open().min(left);
            if part == 0 {
                continue;
            }
            self.settle(installment.number, part)?;
            taken.push(Settlement::offset(
                self.company_id,
                offset.id(),
                self.id,
                installment.number,
                part,
                offset.settled_on(),
            )?);
            left -= part;
        }
        if emptied {
            self.reversed_by_offset_id = Some(offset.id());
        }
        Ok(taken)
    }

    pub fn check_removable(&self) -> Result<(), DomainError> {
        if self.is_generated() {
            return Err(DomainError::Rule {
                code: "title_generated",
                message: "Esta conta foi gerada por uma operação e não pode ser removida por aqui. Desfaça a operação.".to_string(),
            });
        }
        if self.has_settlements() {
            return Err(self.settled_refusal());
        }
        Ok(())
    }

    /// ADR 0028 Delta 2 §4, option (a) (user, F-7): takes `value` off the open parts of every
    /// installment, last to first; an installment left at 0 is removed only when nothing was
    /// ever settled on it (`referenced` holds the numbers any settlement row names, reversed
    /// ones included) and it is not the only one left. Returns what it could not take off (the
    /// new overpaid amount), or an error when an installment that would reach 0 can't go.
    pub fn force_shrink(&mut self, value: i64, referenced: &[i16]) -> Result<i64, DomainError> {
        let mut left = value.max(0);
        let mut installments = self.installments.clone();
        let mut index = installments.len();
        while index > 0 && left > 0 {
            index -= 1;
            let installment = &mut installments[index];
            let take = installment.open().min(left);
            if take == 0 {
                continue;
            }
            left -= take;
            if installment.amount - take > 0 {
                installment.amount -= take;
                continue;
            }
            if referenced.contains(&installment.number) || installments.len() == 1 {
                return Err(DomainError::Rule {
                    code: "held_installments",
                    message: "As parcelas da conta não permitem mover sem ajuste.".to_string(),
                });
            }
            installments.remove(index);
        }
        self.installments = installments;
        Ok(left)
    }

    pub fn remove(&mut self) {
        if self.deleted_at.is_none() {
            self.deleted_at = Some(Utc::now());
        }
    }

    pub fn reverse(&mut self, draft: ReversalDraft) -> Result<PlannedOffset, DomainError> {
        if self.is_reversed() {
            return Err(title_reversed());
        }
        if self.is_removed() {
            return Err(DomainError::Rule {
                code: "title_removed",
                message: "Esta conta foi removida.".to_string(),
            });
        }
        if draft.settled_on > today() {
            return Err(DomainError::Invalid {
                field: "settled_on",
                message: "A data do estorno não pode ser futura.".to_string(),
            });
        }
        let full = match (self.kind, self.origin.kind()) {
            (
                TitleKind::Receivable,
                TitleOriginKind::Sale
                | TitleOriginKind::SaleAllocation
                | TitleOriginKind::Withdrawal
                | TitleOriginKind::ServiceStatement
                | TitleOriginKind::ContractShortfall,
            )
            | (
                TitleKind::Payable,
                TitleOriginKind::Purchase
                | TitleOriginKind::InputPurchase
                | TitleOriginKind::Freight
                | TitleOriginKind::ContractShortfall,
            ) => true,
            (TitleKind::Receivable, TitleOriginKind::Fixation) => false,
            _ => {
                return Err(DomainError::Invalid {
                    field: "origin",
                    message: "Esta conta não pode ser estornada.".to_string(),
                });
            }
        };
        let amount = match (full, draft.amount) {
            (true, None) => {
                if self.has_settlements() {
                    return Err(title_has_settlements());
                }
                self.open_amount()
            }
            (false, Some(amount)) if amount > 0 && amount <= self.open_amount() => amount,
            (false, Some(_)) => {
                return Err(DomainError::Invalid {
                    field: "amount",
                    message: "O valor do estorno passa do que está em aberto.".to_string(),
                });
            }
            _ => {
                return Err(DomainError::Invalid {
                    field: "amount",
                    message: "Esta conta não aceita este estorno.".to_string(),
                });
            }
        };
        let planned = Offset::reversal(draft, self, amount)?;
        if full {
            self.reversed_by_offset_id = Some(planned.offset.id());
        }
        Ok(planned)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::value_objects::offset_purpose::OffsetPurpose;
    use crate::enterprise::value_objects::reversal_reason::ReversalReason;

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn installment(due_on: &str, amount: i64) -> InstallmentDraft {
        InstallmentDraft {
            due_on: date(due_on),
            amount,
        }
    }

    fn title(origin: TitleOrigin, installments: Vec<InstallmentDraft>) -> Title {
        Title::new(TitleDraft {
            company_id: Uuid::now_v7(),
            kind: TitleKind::Payable,
            partner_id: Some(Uuid::now_v7()),
            description: "Energia de março",
            category_id: Uuid::now_v7(),
            origin,
            installments,
        })
        .unwrap()
    }

    #[test]
    fn only_a_manual_title_is_made_from_a_fiscal_note_and_keeps_it() {
        let note = Uuid::now_v7();
        let mut manual = title(TitleOrigin::Manual, vec![installment("2026-04-10", 200)]);
        manual.name_fiscal_invoice(note).unwrap();
        manual.name_fiscal_invoice(note).unwrap();
        assert_eq!(manual.fiscal_invoice_id(), Some(note));
        assert!(matches!(
            manual.name_fiscal_invoice(Uuid::now_v7()),
            Err(DomainError::Invalid {
                field: "fiscal_invoice_id",
                ..
            })
        ));
        assert_eq!(manual.fiscal_invoice_id(), Some(note));

        let mut generated = title(
            TitleOrigin::Purchase(Uuid::now_v7()),
            vec![installment("2026-04-10", 200)],
        );
        assert!(matches!(
            generated.name_fiscal_invoice(note),
            Err(DomainError::Invalid {
                field: "fiscal_invoice_id",
                ..
            })
        ));
        assert_eq!(generated.fiscal_invoice_id(), None);
    }

    #[test]
    fn a_title_became_settled_only_when_a_change_completes_it() {
        let mut title = title(
            TitleOrigin::EmployeePayment(Uuid::now_v7()),
            vec![
                installment("2026-11-07", 300),
                installment("2026-12-07", 200),
            ],
        );
        assert!(!title.became_settled());
        title.settle(1, 300).unwrap();
        assert!(!title.became_settled());
        title.settle(2, 199).unwrap();
        assert!(!title.became_settled());
        title.settle(2, 1).unwrap();
        assert!(title.became_settled());
    }

    #[test]
    fn a_title_settled_when_loaded_did_not_become_settled_until_reversed_and_settled_again() {
        let mut title = title(
            TitleOrigin::EmployeePayment(Uuid::now_v7()),
            vec![installment("2026-11-07", 300)],
        );
        title.settle(1, 300).unwrap();
        let mut loaded = title.reloaded();
        assert!(!loaded.became_settled());
        loaded.describe("Salário de novembro").unwrap();
        assert!(!loaded.became_settled());

        loaded.unsettle(1, 300).unwrap();
        assert!(!loaded.became_settled());
        let mut reloaded = loaded.reloaded();
        reloaded.settle(1, 300).unwrap();
        assert!(reloaded.became_settled());
    }

    #[test]
    fn a_restored_title_knows_whether_it_was_settled() {
        let record = |settled: i64| TitleRecord {
            id: Uuid::now_v7(),
            company_id: Uuid::now_v7(),
            kind: TitleKind::Payable,
            partner_id: Some(Uuid::now_v7()),
            description: "Salário de novembro".to_string(),
            category_id: Uuid::now_v7(),
            origin: TitleOrigin::EmployeePayment(Uuid::now_v7()),
            planting_id: None,
            machine_id: None,
            purchase_request_id: None,
            fiscal_invoice_id: None,
            installments: vec![
                Installment::restore(1, date("2026-11-07"), 300, settled, None).unwrap(),
            ],
            version: 3,
            created_at: Utc::now(),
            deleted_at: None,
            origin_seq: 1,
            reversed_by_offset_id: None,
        };

        let settled = Title::restore(record(300)).unwrap();
        assert!(!settled.became_settled());

        let mut partial = Title::restore(record(100)).unwrap();
        assert!(!partial.became_settled());
        partial.settle(1, 200).unwrap();
        assert!(partial.became_settled());
    }

    #[test]
    fn only_an_unsettled_employee_payment_payable_changes_its_scheduled_salary_amount() {
        let mut payable = title(
            TitleOrigin::EmployeePayment(Uuid::now_v7()),
            vec![installment("2026-11-07", 250_000)],
        );
        payable.change_scheduled_salary_amount(380_000).unwrap();
        assert_eq!(payable.amount(), 380_000);
        assert_eq!(payable.installments()[0].due_on(), date("2026-11-07"));
        assert_eq!(payable.installments()[0].number(), 1);
        assert!(matches!(
            payable.change_scheduled_salary_amount(0),
            Err(DomainError::Invalid { .. })
        ));

        payable.settle(1, 1).unwrap();
        assert!(matches!(
            payable.change_scheduled_salary_amount(400_000),
            Err(DomainError::Rule {
                code: "title_has_settlements",
                ..
            })
        ));
        assert_eq!(payable.amount(), 380_000);

        for origin in [TitleOrigin::Manual, TitleOrigin::Purchase(Uuid::now_v7())] {
            let mut other = title(origin, vec![installment("2026-11-07", 250_000)]);
            assert!(matches!(
                other.change_scheduled_salary_amount(380_000),
                Err(DomainError::Rule {
                    code: "title_total_fixed",
                    ..
                })
            ));
        }
        let mut removed = title(
            TitleOrigin::EmployeePayment(Uuid::now_v7()),
            vec![installment("2026-11-07", 250_000)],
        );
        removed.remove();
        assert!(removed.change_scheduled_salary_amount(380_000).is_err());
    }

    #[test]
    fn an_employee_payment_payable_keeps_its_total_fixed_on_every_other_path() {
        let mut payable = title(
            TitleOrigin::EmployeePayment(Uuid::now_v7()),
            vec![installment("2026-11-07", 250_000)],
        );
        assert!(matches!(
            payable.replace_installments(vec![installment("2026-11-07", 380_000)]),
            Err(DomainError::Rule {
                code: "title_total_fixed",
                ..
            })
        ));
        assert_eq!(payable.amount(), 250_000);
    }

    #[test]
    fn installments_are_numbered_in_due_date_order() {
        let title = title(
            TitleOrigin::Manual,
            vec![
                installment("2026-05-10", 300),
                installment("2026-04-10", 200),
            ],
        );

        let numbered: Vec<(i16, NaiveDate, i64)> = title
            .installments()
            .iter()
            .map(|installment| {
                (
                    installment.number(),
                    installment.due_on(),
                    installment.amount(),
                )
            })
            .collect();
        assert_eq!(
            numbered,
            [(1, date("2026-04-10"), 200), (2, date("2026-05-10"), 300)]
        );
        assert_eq!(title.amount(), 500);
        assert_eq!(title.status(), InstallmentStatus::Open);
    }

    #[test]
    fn a_title_needs_installments_with_positive_amounts() {
        for installments in [vec![], vec![installment("2026-04-10", 0)]] {
            assert!(matches!(
                Title::new(TitleDraft {
                    company_id: Uuid::now_v7(),
                    kind: TitleKind::Payable,
                    partner_id: Some(Uuid::now_v7()),
                    description: "Luz",
                    category_id: Uuid::now_v7(),
                    origin: TitleOrigin::Manual,
                    installments,
                }),
                Err(DomainError::Invalid {
                    field: "installments",
                    ..
                })
            ));
        }
    }

    #[test]
    fn settling_moves_the_status_and_never_passes_what_is_owed() {
        let mut title = title(TitleOrigin::Manual, vec![installment("2026-04-10", 1_000)]);

        title.settle(1, 400).unwrap();
        assert_eq!(title.status(), InstallmentStatus::Partial);
        assert!(matches!(
            title.settle(1, 601),
            Err(DomainError::Rule {
                code: "settlement_exceeds_installment",
                ..
            })
        ));
        title.settle(1, 600).unwrap();
        assert_eq!(title.status(), InstallmentStatus::Settled);
        assert_eq!(title.next_due_on(), None);
        title.unsettle(1, 600).unwrap();
        assert_eq!(title.open_amount(), 600);
        assert!(matches!(
            title.settle(2, 1),
            Err(DomainError::Invalid {
                field: "installment_number",
                ..
            })
        ));
    }

    #[test]
    fn an_open_installment_past_its_due_date_is_overdue() {
        let mut title = title(
            TitleOrigin::Manual,
            vec![
                installment("2026-04-10", 1_000),
                installment("2026-05-10", 500),
            ],
        );

        assert!(title.is_overdue(date("2026-04-11")));
        assert!(!title.is_overdue(date("2026-04-10")));
        assert_eq!(title.overdue_amount(date("2026-05-11")), 1_500);
        title.settle(1, 1_000).unwrap();
        assert!(!title.is_overdue(date("2026-04-11")));
        assert_eq!(title.next_due_on(), Some(date("2026-05-10")));
    }

    #[test]
    fn installments_change_only_without_settlements_and_keep_a_generated_total() {
        let mut manual = title(TitleOrigin::Manual, vec![installment("2026-04-10", 1_000)]);
        manual
            .replace_installments(vec![installment("2026-04-10", 700)])
            .unwrap();
        assert_eq!(manual.amount(), 700);

        let mut generated = title(
            TitleOrigin::Purchase(Uuid::now_v7()),
            vec![installment("2026-04-10", 1_000)],
        );
        assert!(matches!(
            generated.replace_installments(vec![installment("2026-04-10", 900)]),
            Err(DomainError::Rule {
                code: "title_total_fixed",
                ..
            })
        ));
        generated
            .replace_installments(vec![
                installment("2026-04-10", 500),
                installment("2026-05-10", 500),
            ])
            .unwrap();
        generated.settle(1, 1).unwrap();
        assert!(matches!(
            generated.replace_installments(vec![installment("2026-04-10", 1_000)]),
            Err(DomainError::Rule {
                code: "title_has_settlements",
                ..
            })
        ));
    }

    #[test]
    fn the_partner_changes_only_without_settlements() {
        let mut title = title(
            TitleOrigin::Freight(Uuid::now_v7()),
            vec![installment("2026-04-10", 1_000)],
        );
        let carrier = Uuid::now_v7();

        title.reassign(carrier).unwrap();
        assert_eq!(title.partner_id(), Some(carrier));
        title.settle(1, 1).unwrap();
        assert!(title.reassign(Uuid::now_v7()).is_err());
    }

    #[test]
    fn an_operation_revalues_its_title_only_without_settlements() {
        let mut title = title(
            TitleOrigin::Withdrawal(Uuid::now_v7()),
            vec![installment("2026-04-10", 1_000)],
        );

        title.revalue(vec![installment("2026-04-10", 700)]).unwrap();
        assert_eq!(title.amount(), 700);
        title.settle(1, 1).unwrap();
        assert!(matches!(
            title.revalue(vec![installment("2026-04-10", 900)]),
            Err(DomainError::Rule {
                code: "title_has_settlements",
                ..
            })
        ));
    }

    #[test]
    fn only_a_manual_title_without_settlements_is_removable() {
        let generated = title(
            TitleOrigin::Sale(Uuid::now_v7()),
            vec![installment("2026-04-10", 1)],
        );
        assert!(matches!(
            generated.check_removable(),
            Err(DomainError::Rule {
                code: "title_generated",
                ..
            })
        ));
        let mut settled = title(TitleOrigin::Manual, vec![installment("2026-04-10", 1)]);
        settled.settle(1, 1).unwrap();
        assert!(matches!(
            settled.check_removable(),
            Err(DomainError::Rule {
                code: "title_has_settlements",
                ..
            })
        ));
    }

    #[test]
    fn a_month_payable_grows_shrinks_and_is_removed_at_zero_only_without_settlements() {
        let mut payable = title(
            TitleOrigin::MonthlyWithholding(Uuid::now_v7()),
            vec![installment("2026-04-20", 48_900)],
        );

        payable.adjust(45_000).unwrap();
        assert_eq!(payable.amount(), 93_900);
        assert!(payable.can_adjust(-45_000));
        payable.adjust(-45_000).unwrap();
        assert_eq!(payable.amount(), 48_900);
        payable.adjust(-48_900).unwrap();
        assert!(payable.is_removed());

        let mut paid = title(
            TitleOrigin::MonthlyWithholding(Uuid::now_v7()),
            vec![installment("2026-04-20", 93_900)],
        );
        paid.settle(1, 93_900).unwrap();
        assert!(!paid.can_adjust(-45_000));
        assert!(!paid.can_adjust(-93_900));
        assert!(paid.adjust(-45_000).is_err());
        assert!(paid.can_adjust(1));
        paid.adjust(1).unwrap();
        assert_eq!(paid.open_amount(), 1);
    }

    #[test]
    fn a_month_payable_shrinks_down_to_exactly_what_was_settled_and_not_one_cent_below() {
        let mut payable = title(
            TitleOrigin::MonthlyWithholding(Uuid::now_v7()),
            vec![installment("2026-04-20", 93_900)],
        );
        payable.settle(1, 48_900).unwrap();

        assert!(!payable.can_adjust(-45_001));
        assert!(payable.adjust(-45_001).is_err());
        assert_eq!(payable.amount(), 93_900);
        assert!(payable.can_adjust(-45_000));
        payable.adjust(-45_000).unwrap();
        assert_eq!(payable.amount(), 48_900);
        assert_eq!(payable.open_amount(), 0);
    }

    #[test]
    fn a_guide_only_reversals_reduced_changes_its_date_and_not_its_amounts() {
        let mut guide = title(
            TitleOrigin::MonthlyWithholding(Uuid::now_v7()),
            vec![installment("2026-12-18", 48_900)],
        );
        guide.settle(1, 16_300).unwrap();
        let on = |due_on: &str| vec![installment(due_on, 48_900)];

        guide.redate(16_300, on("2026-12-21")).unwrap();
        assert_eq!(guide.installments()[0].due_on(), date("2026-12-21"));
        assert_eq!(guide.open_amount(), 32_600);
        let split = vec![
            installment("2026-12-21", 16_300),
            installment("2026-12-28", 32_600),
        ];
        assert!(guide.redate(16_300, split).is_err());
        assert!(guide.redate(16_299, on("2026-12-22")).is_err());
        guide.settle(1, 32_600).unwrap();
        assert!(guide.redate(48_900, on("2026-12-22")).is_err());

        let mut fixation = title(
            TitleOrigin::Fixation(Uuid::now_v7()),
            vec![installment("2026-12-18", 48_900)],
        );
        fixation.settle(1, 16_300).unwrap();
        assert!(fixation.redate(16_300, on("2026-12-21")).is_err());
    }

    #[test]
    fn what_leaves_a_guide_comes_off_its_last_open_parcela_first_and_the_amounts_stay() {
        use crate::enterprise::entities::offset::GuideLeft;
        use crate::enterprise::value_objects::reversal_cause::ReversalCause;
        use crate::enterprise::value_objects::reversal_reason::ReversalReason;

        let guide = |origin| {
            title(
                origin,
                vec![
                    installment("2026-12-10", 30_000),
                    installment("2026-12-18", 18_900),
                ],
            )
        };
        let month = || guide(TitleOrigin::MonthlyWithholding(Uuid::now_v7()));
        let leaving = |amount| {
            Offset::off_guide(
                Uuid::now_v7(),
                Uuid::now_v7(),
                amount,
                GuideLeft::PurchaseUndone,
                ReversalCause {
                    reason: ReversalReason::PurchaseUndone,
                    settled_on: date("2026-12-01"),
                    month_closed: false,
                    created_by: None,
                    offset_id: None,
                },
            )
        };

        let mut reduced = month();
        let taken = reduced.leave_guide(&leaving(32_600), 0).unwrap();
        assert_eq!(
            taken
                .iter()
                .map(|part| (part.installment_number(), part.amount()))
                .collect::<Vec<_>>(),
            [(2, 18_900), (1, 13_700)]
        );
        assert_eq!((reduced.amount(), reduced.open_amount()), (48_900, 16_300));
        assert!(!reduced.is_reversed());
        assert!(reduced.leave_guide(&leaving(16_301), 32_600).is_err());
        let last = leaving(16_300);
        reduced.leave_guide(&last, 32_600).unwrap();
        assert_eq!(reduced.open_amount(), 0);
        assert_eq!(reduced.reversed_by_offset_id(), Some(last.id()));
        assert!(!reduced.is_removed());

        let mut paid = month();
        paid.settle(1, 16_300).unwrap();
        paid.leave_guide(&leaving(32_600), 0).unwrap();
        assert_eq!(paid.open_amount(), 0);
        assert!(!paid.is_reversed());

        let whole = leaving(48_900);
        let mut emptied = month();
        emptied.leave_guide(&whole, 0).unwrap();
        assert_eq!(emptied.reversed_by_offset_id(), Some(whole.id()));
        assert!(emptied.leave_guide(&leaving(1), 48_900).is_err());

        let mut purchase = guide(TitleOrigin::Purchase(Uuid::now_v7()));
        assert!(purchase.leave_guide(&leaving(1), 0).is_err());
        assert_eq!(purchase.settled(), 0);
    }

    #[test]
    fn a_split_month_payable_refuses_a_shrink_its_last_installment_cannot_take() {
        let split = || {
            title(
                TitleOrigin::MonthlyWithholding(Uuid::now_v7()),
                vec![
                    installment("2026-04-20", 48_900),
                    installment("2026-05-20", 48_900),
                ],
            )
        };

        let mut payable = split();
        assert!(!payable.can_adjust(-48_900));
        assert!(payable.adjust(-48_900).is_err());
        assert_eq!(payable.amount(), 97_800);
        assert!(!payable.is_removed());
        assert!(payable.can_adjust(-48_899));
        payable.adjust(-48_899).unwrap();
        assert_eq!(payable.amount(), 48_901);
        assert_eq!(payable.installments()[0].amount(), 48_900);
        assert_eq!(payable.installments()[1].amount(), 1);

        let mut settled_last = split();
        settled_last.settle(2, 10_000).unwrap();
        assert!(!settled_last.can_adjust(-38_901));
        assert!(settled_last.can_adjust(-38_900));
        settled_last.adjust(-38_900).unwrap();
        assert_eq!(settled_last.installments()[1].amount(), 10_000);
    }

    #[test]
    fn a_split_month_payable_is_removed_when_it_reaches_zero_only_without_settlements() {
        let split = || {
            title(
                TitleOrigin::MonthlyWithholding(Uuid::now_v7()),
                vec![
                    installment("2026-04-20", 48_900),
                    installment("2026-05-20", 48_900),
                ],
            )
        };

        let mut untouched = split();
        assert!(untouched.can_adjust(-97_800));
        untouched.adjust(-97_800).unwrap();
        assert!(untouched.is_removed());

        let mut paid = split();
        paid.settle(1, 1).unwrap();
        assert!(!paid.can_adjust(-97_800));
        assert!(paid.adjust(-97_800).is_err());
        assert!(!paid.is_removed());
    }

    #[test]
    fn a_fixation_receivable_grows_and_shrinks_but_never_below_what_was_settled() {
        let mut receivable = title(
            TitleOrigin::Fixation(Uuid::now_v7()),
            vec![installment("2026-04-10", 1_000)],
        );

        receivable.grow(500).unwrap();
        assert_eq!(receivable.amount(), 1_500);
        receivable.settle(1, 1_200).unwrap();
        assert!(!receivable.can_shrink(400));
        assert!(receivable.shrink(400).is_err());
        receivable.shrink(300).unwrap();
        assert_eq!(receivable.amount(), 1_200);
        assert!(!receivable.can_shrink(1_200));
    }

    #[test]
    fn a_later_load_never_changes_a_paid_installment_or_a_date_set_by_hand() {
        let mut receivable = title(
            TitleOrigin::Fixation(Uuid::now_v7()),
            vec![
                installment("2026-04-14", 1_000),
                installment("2026-05-02", 700),
            ],
        );
        receivable.settle(1, 400).unwrap();

        receivable.grow_due(date("2026-04-14"), 500, 0).unwrap();
        receivable.grow_due(date("2026-04-14"), 200, 0).unwrap();

        let found: Vec<_> = receivable
            .installments()
            .iter()
            .map(|each| (each.number(), each.due_on(), each.amount(), each.settled()))
            .collect();
        assert_eq!(
            found,
            [
                (1, date("2026-04-14"), 1_000, 400),
                (2, date("2026-05-02"), 700, 0),
                (3, date("2026-04-14"), 700, 0),
            ]
        );
    }

    #[test]
    fn only_a_manual_payable_names_a_purchase_request() {
        let request = Some(Uuid::now_v7());
        let mut manual = title(TitleOrigin::Manual, vec![installment("2026-04-10", 700)]);
        manual.name_purchase_request(request).unwrap();
        assert_eq!(manual.purchase_request_id(), request);

        let mut salary = title(
            TitleOrigin::EmployeePayment(Uuid::now_v7()),
            vec![installment("2026-04-10", 700)],
        );
        let mut supplies = title(
            TitleOrigin::InputPurchase(Uuid::now_v7()),
            vec![installment("2026-04-10", 700)],
        );
        for generated in [&mut salary, &mut supplies] {
            assert!(matches!(
                generated.name_purchase_request(request),
                Err(DomainError::Invalid {
                    field: "purchase_request_id",
                    ..
                })
            ));
            assert_eq!(generated.purchase_request_id(), None);
        }
    }

    #[test]
    fn only_a_manual_payable_takes_a_planting_and_any_title_clears_it() {
        let planting = Some(Uuid::now_v7());
        let mut manual = title(TitleOrigin::Manual, vec![installment("2026-04-10", 100)]);
        manual.plant(planting).unwrap();
        assert_eq!(manual.planting_id(), planting);
        manual.plant(None).unwrap();
        assert_eq!(manual.planting_id(), None);

        let mut generated = title(
            TitleOrigin::Purchase(Uuid::now_v7()),
            vec![installment("2026-04-10", 100)],
        );
        let mut receivable = Title::new(TitleDraft {
            company_id: Uuid::now_v7(),
            kind: TitleKind::Receivable,
            partner_id: Some(Uuid::now_v7()),
            description: "Venda",
            category_id: Uuid::now_v7(),
            origin: TitleOrigin::Manual,
            installments: vec![installment("2026-04-10", 100)],
        })
        .unwrap();
        for title in [&mut generated, &mut receivable] {
            assert!(matches!(
                title.plant(planting),
                Err(DomainError::Invalid {
                    field: "planting_id",
                    ..
                })
            ));
            assert_eq!(title.planting_id(), None);
            title.plant(None).unwrap();
        }
    }

    #[test]
    fn only_a_manual_payable_takes_a_machine_and_any_title_clears_it() {
        let machine = Some(Uuid::now_v7());
        let mut manual = title(TitleOrigin::Manual, vec![installment("2026-04-10", 100)]);
        manual.name_machine(machine).unwrap();
        assert_eq!(manual.machine_id(), machine);
        manual.name_machine(None).unwrap();
        assert_eq!(manual.machine_id(), None);

        let mut generated = title(
            TitleOrigin::InputPurchase(Uuid::now_v7()),
            vec![installment("2026-04-10", 100)],
        );
        let mut receivable = Title::new(TitleDraft {
            company_id: Uuid::now_v7(),
            kind: TitleKind::Receivable,
            partner_id: Some(Uuid::now_v7()),
            description: "Aluguel do trator",
            category_id: Uuid::now_v7(),
            origin: TitleOrigin::Manual,
            installments: vec![installment("2026-04-10", 100)],
        })
        .unwrap();
        for title in [&mut generated, &mut receivable] {
            assert!(matches!(
                title.name_machine(machine),
                Err(DomainError::Invalid { field: "machine_id", ref message })
                    if message == "Só uma conta a pagar lançada à mão pode ter uma máquina."
            ));
            assert_eq!(title.machine_id(), None);
            title.name_machine(None).unwrap();
        }
    }

    fn draft(
        kind: TitleKind,
        partner_id: Option<Uuid>,
        origin: TitleOrigin,
    ) -> Result<Title, DomainError> {
        Title::new(TitleDraft {
            company_id: Uuid::now_v7(),
            kind,
            partner_id,
            description: "Energia 10/2026",
            category_id: Uuid::now_v7(),
            origin,
            installments: vec![installment("2026-04-10", 85_000)],
        })
    }

    #[test]
    fn only_a_manual_payable_may_have_no_payee() {
        assert!(draft(TitleKind::Payable, None, TitleOrigin::Manual).is_ok());
        let refused = [
            (TitleKind::Receivable, TitleOrigin::Manual),
            (TitleKind::Payable, TitleOrigin::Purchase(Uuid::now_v7())),
            (
                TitleKind::Payable,
                TitleOrigin::EmployeePayment(Uuid::now_v7()),
            ),
            (
                TitleKind::Payable,
                TitleOrigin::MonthlyWithholding(Uuid::now_v7()),
            ),
            (TitleKind::Receivable, TitleOrigin::Sale(Uuid::now_v7())),
        ];
        for (kind, origin) in refused {
            assert!(matches!(
                draft(kind, None, origin),
                Err(DomainError::Invalid {
                    field: "partner_id",
                    ..
                })
            ));
        }
    }

    #[test]
    fn an_intercompany_title_has_no_partner_never_gets_one_and_keeps_its_category() {
        let payment = Uuid::now_v7();
        for (kind, origin) in [
            (
                TitleKind::Receivable,
                TitleOrigin::IntercompanyReceivable(payment),
            ),
            (
                TitleKind::Payable,
                TitleOrigin::IntercompanyPayable(payment),
            ),
        ] {
            let mut title = draft(kind, None, origin).unwrap();
            assert!(title.is_generated());
            assert_eq!(title.origin().intercompany_payment_id(), Some(payment));
            assert!(matches!(
                title.set_payee(Some(Uuid::now_v7())),
                Err(DomainError::Invalid {
                    field: "partner_id",
                    ..
                })
            ));
            assert!(matches!(
                title.check_category_change(),
                Err(DomainError::Rule {
                    code: "title_category_fixed",
                    ..
                })
            ));
            assert!(matches!(
                title.replace_installments(vec![installment("2026-05-10", 1)]),
                Err(DomainError::Rule {
                    code: "title_total_fixed",
                    ..
                })
            ));
            title
                .replace_installments(vec![installment("2026-05-10", 85_000)])
                .unwrap();
        }
        assert!(
            draft(TitleKind::Payable, None, TitleOrigin::Manual)
                .unwrap()
                .check_category_change()
                .is_ok()
        );
    }

    #[test]
    fn the_payee_of_a_manual_payable_is_set_and_cleared_until_it_has_settlements() {
        let partner = Uuid::now_v7();
        let mut title = draft(TitleKind::Payable, None, TitleOrigin::Manual).unwrap();

        title.set_payee(Some(partner)).unwrap();
        assert_eq!(title.partner_id(), Some(partner));
        title.set_payee(None).unwrap();
        assert_eq!(title.partner_id(), None);

        title.set_payee(Some(partner)).unwrap();
        title.settle(1, 1).unwrap();
        assert!(matches!(
            title.set_payee(None),
            Err(DomainError::Invalid {
                field: "partner_id",
                ..
            })
        ));
        assert!(matches!(
            title.set_payee(Some(Uuid::now_v7())),
            Err(DomainError::Invalid {
                field: "partner_id",
                ..
            })
        ));
        title.set_payee(Some(partner)).unwrap();
    }

    #[test]
    fn a_receivable_and_a_generated_title_keep_their_partner() {
        let partner = Uuid::now_v7();
        let mut receivable =
            draft(TitleKind::Receivable, Some(partner), TitleOrigin::Manual).unwrap();
        let mut generated = draft(
            TitleKind::Payable,
            Some(partner),
            TitleOrigin::Purchase(Uuid::now_v7()),
        )
        .unwrap();
        for title in [&mut receivable, &mut generated] {
            for wanted in [None, Some(Uuid::now_v7())] {
                assert!(matches!(
                    title.set_payee(wanted),
                    Err(DomainError::Invalid {
                        field: "partner_id",
                        ..
                    })
                ));
            }
            title.set_payee(Some(partner)).unwrap();
            assert_eq!(title.partner_id(), Some(partner));
        }
    }

    fn paid_payable(installments: &[(i64, i64)]) -> Title {
        let mut title = Title::new(TitleDraft {
            company_id: Uuid::now_v7(),
            kind: TitleKind::Payable,
            partner_id: Some(Uuid::now_v7()),
            description: "Funrural retido em 09/2026",
            category_id: Uuid::now_v7(),
            origin: TitleOrigin::MonthlyWithholding(Uuid::now_v7()),
            installments: installments
                .iter()
                .enumerate()
                .map(|(index, (amount, _))| InstallmentDraft {
                    due_on: date("2026-10-20") + chrono::Days::new(index as u64),
                    amount: *amount,
                })
                .collect(),
        })
        .unwrap();
        for (index, (_, settled)) in installments.iter().enumerate() {
            if *settled > 0 {
                title.settle(index as i16 + 1, *settled).unwrap();
            }
        }
        title
    }

    fn shape(title: &Title) -> Vec<(i16, i64, i64)> {
        title
            .installments()
            .iter()
            .map(|installment| {
                (
                    installment.number(),
                    installment.amount(),
                    installment.settled(),
                )
            })
            .collect()
    }

    #[test]
    fn force_shrink_removes_an_open_installment_and_keeps_what_was_paid() {
        let mut title = paid_payable(&[(100, 0), (100, 100)]);

        let overpaid = title.force_shrink(100, &[2]).unwrap();

        assert_eq!(overpaid, 0);
        assert_eq!(shape(&title), [(2, 100, 100)]);
        assert_eq!(title.amount(), title.settled());
    }

    #[test]
    fn force_shrink_refuses_an_installment_a_reversed_settlement_names() {
        let mut title = paid_payable(&[(100, 0), (100, 100)]);

        assert!(title.force_shrink(100, &[1, 2]).is_err());
        assert_eq!(title.amount(), 200);
    }

    #[test]
    fn force_shrink_takes_the_open_parts_of_every_installment_last_to_first() {
        let mut title = paid_payable(&[(100, 40), (100, 30), (100, 50)]);

        let overpaid = title.force_shrink(150, &[1, 2, 3]).unwrap();

        assert_eq!(overpaid, 0);
        assert_eq!(shape(&title), [(1, 70, 40), (2, 30, 30), (3, 50, 50)]);
    }

    #[test]
    fn force_shrink_of_a_fully_paid_title_only_grows_the_overpaid_amount() {
        let mut title = paid_payable(&[(100, 100)]);

        let overpaid = title.force_shrink(30, &[1]).unwrap();

        assert_eq!(overpaid, 30);
        assert_eq!(shape(&title), [(1, 100, 100)]);
    }

    #[test]
    fn force_shrink_never_removes_the_only_installment() {
        let mut title = paid_payable(&[(100, 0)]);

        assert!(title.force_shrink(100, &[]).is_err());
    }

    #[test]
    fn a_title_closed_only_by_not_charged_has_its_own_status() {
        let mut closed = title(TitleOrigin::Manual, vec![installment("2026-04-10", 1_000)]);
        closed.settle(1, 1_000).unwrap();

        assert_eq!(title_status(&closed, 1_000, 0), "not_charged");
        assert_eq!(title_status(&closed, 400, 0), "settled");
        assert_eq!(title_status(&closed, 0, 0), "settled");
    }

    #[test]
    fn a_title_partly_not_charged_and_open_keeps_its_status() {
        let mut partial = title(TitleOrigin::Manual, vec![installment("2026-04-10", 1_000)]);
        partial.settle(1, 400).unwrap();

        assert_eq!(title_status(&partial, 400, 0), partial.status().as_str());
        assert_ne!(title_status(&partial, 400, 0), "not_charged");
    }

    #[test]
    fn a_title_reversed_in_part_is_open_until_money_settles_it() {
        let mut fixation = title(
            TitleOrigin::Fixation(Uuid::now_v7()),
            vec![
                installment("2026-04-10", 600),
                installment("2026-05-10", 400),
            ],
        );
        fixation.settle(1, 600).unwrap();

        assert_eq!(title_status(&fixation, 0, 600), "open");
        assert_eq!(
            installment_status(&fixation.installments()[0], 600),
            "reversed"
        );
        assert_eq!(installment_status(&fixation.installments()[1], 0), "open");

        fixation.settle(2, 100).unwrap();
        assert_eq!(title_status(&fixation, 0, 600), "partial");

        fixation.settle(2, 300).unwrap();
        assert_eq!(title_status(&fixation, 0, 600), "settled");
        assert_eq!(title_status(&fixation, 400, 600), "not_charged");
        assert_eq!(title_status(&fixation, 0, 1_000), "reversed");
    }

    fn code<T: std::fmt::Debug>(result: Result<T, DomainError>) -> &'static str {
        match result.unwrap_err() {
            DomainError::Rule { code, .. } => code,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn an_installment_owed_to_a_person_keeps_its_amount_and_its_title() {
        let mut title = title(
            TitleOrigin::Purchase(Uuid::now_v7()),
            vec![
                installment("2026-01-10", 9_000),
                installment("2026-02-10", 9_000),
            ],
        );
        let person = Uuid::now_v7();
        title.reimburse(1, person, date("2026-01-10")).unwrap();

        assert_eq!(title.open_amount(), 18_000);
        assert_eq!(code(title.grow(1)), "title_has_settlements");
        assert_eq!(code(title.shrink(1)), "title_has_settlements");
        assert!(!title.can_adjust(-1) && !title.can_adjust(1) && title.can_adjust(0));
        assert_eq!(
            code(title.revalue(vec![installment("2026-01-10", 1)])),
            "title_has_settlements"
        );
        assert_eq!(
            code(title.replace_installments(vec![
                installment("2026-01-10", 10_000),
                installment("2026-02-10", 8_000),
            ])),
            "title_has_settlements"
        );
        title
            .replace_installments(vec![
                installment("2026-01-15", 9_000),
                installment("2026-02-15", 9_000),
            ])
            .unwrap();
        assert_eq!(
            title.installments()[0].reimbursement().unwrap().partner_id,
            person
        );
        assert_eq!(title.installments()[1].reimbursement(), None);

        title.undo_reimbursement(1).unwrap();
        title.grow(1).unwrap();
    }

    #[test]
    fn a_payroll_payment_and_a_tax_guide_are_never_owed_to_a_person() {
        for origin in [
            TitleOrigin::EmployeePayment(Uuid::now_v7()),
            TitleOrigin::MonthlyWithholding(Uuid::now_v7()),
        ] {
            let mut title = title(origin, vec![installment("2026-01-10", 9_000)]);
            assert_eq!(
                code(title.reimburse(1, Uuid::now_v7(), date("2026-01-10"))),
                "reimbursement_origin_excluded"
            );
        }
    }

    fn receivable(origin: TitleOrigin, amounts: &[i64]) -> Title {
        Title::new(TitleDraft {
            company_id: Uuid::now_v7(),
            kind: TitleKind::Receivable,
            partner_id: Some(Uuid::now_v7()),
            description: "Venda de soja",
            category_id: Uuid::now_v7(),
            origin,
            installments: amounts
                .iter()
                .enumerate()
                .map(|(index, amount)| InstallmentDraft {
                    due_on: today() + chrono::Duration::days(10 * (index as i64 + 1)),
                    amount: *amount,
                })
                .collect(),
        })
        .unwrap()
    }

    fn reversal(reason: ReversalReason, amount: Option<i64>) -> ReversalDraft {
        ReversalDraft {
            settled_on: today(),
            reason,
            month_closed: false,
            created_by: None,
            sale_id: None,
            amount,
            due_on: None,
        }
    }

    #[test]
    fn a_sale_receivable_is_reversed_in_full_and_retired() {
        let mut title = receivable(TitleOrigin::Sale(Uuid::now_v7()), &[600, 400]);

        let planned = title
            .reverse(reversal(ReversalReason::SaleCanceled, None))
            .unwrap();

        assert_eq!(planned.offset.purpose(), OffsetPurpose::Reversal);
        assert_eq!(planned.offset.amount(), 1_000);
        assert_eq!(planned.offset.reason(), Some("Venda cancelada"));
        assert_eq!(
            planned.offset.reason_code(),
            Some(ReversalReason::SaleCanceled)
        );
        assert_eq!(planned.offset.contract_id(), None);
        assert_eq!(planned.settlements.len(), 2);
        assert_eq!(title.reversed_by_offset_id(), Some(planned.offset.id()));
        assert_eq!(title.open_amount(), 0);
        assert_eq!(title_status(&title, 0, 0), "reversed");
    }

    #[test]
    fn a_sale_allocation_receivable_is_reversed_in_full() {
        let mut title = receivable(TitleOrigin::SaleAllocation(Uuid::now_v7()), &[700]);

        let planned = title
            .reverse(reversal(ReversalReason::AllocationEnded, None))
            .unwrap();

        assert!(title.is_reversed());
        assert_eq!(planned.offset.reason(), Some("Parte encerrada na divisão"));
    }

    #[test]
    fn a_fixation_receivable_is_reversed_in_part_and_stays_active() {
        let mut title = receivable(TitleOrigin::Fixation(Uuid::now_v7()), &[1_000]);

        let planned = title
            .reverse(reversal(ReversalReason::FixationReleased, Some(300)))
            .unwrap();

        assert_eq!(planned.offset.amount(), 300);
        assert!(!title.is_reversed());
        assert_eq!(title.open_amount(), 700);
        assert!(matches!(
            title.reverse(reversal(ReversalReason::FixationReleased, Some(701))),
            Err(DomainError::Invalid {
                field: "amount",
                ..
            })
        ));
        assert!(matches!(
            title.reverse(reversal(ReversalReason::FixationReleased, None)),
            Err(DomainError::Invalid {
                field: "amount",
                ..
            })
        ));
    }

    #[test]
    fn a_reversed_title_never_reopens() {
        let mut title = receivable(TitleOrigin::Sale(Uuid::now_v7()), &[500]);
        title
            .reverse(reversal(ReversalReason::SaleCanceled, None))
            .unwrap();

        for result in [
            title.unsettle(1, 500),
            title
                .reverse(reversal(ReversalReason::SaleCanceled, None))
                .map(|_| ()),
        ] {
            assert!(matches!(
                result,
                Err(DomainError::Rule {
                    code: "title_reversed",
                    ..
                })
            ));
        }
        assert_eq!(title.open_amount(), 0);
    }

    #[test]
    fn a_sale_receivable_with_a_settlement_is_never_fully_reversed() {
        let mut title = receivable(TitleOrigin::Sale(Uuid::now_v7()), &[500]);
        title.settle(1, 100).unwrap();

        let result = title.reverse(reversal(ReversalReason::SaleCanceled, None));

        assert!(matches!(
            result,
            Err(DomainError::Rule {
                code: "title_has_settlements",
                ..
            })
        ));
        assert!(!title.is_reversed());
    }

    #[test]
    fn the_bill_of_an_undone_purchase_or_withdrawal_is_reversed_in_full_and_retired() {
        for (mut bill, reason) in [
            (
                title(
                    TitleOrigin::Purchase(Uuid::now_v7()),
                    vec![installment("2026-04-10", 200)],
                ),
                ReversalReason::PurchaseUndone,
            ),
            (
                title(
                    TitleOrigin::InputPurchase(Uuid::now_v7()),
                    vec![installment("2026-04-10", 200)],
                ),
                ReversalReason::InputPurchaseUndone,
            ),
            (
                receivable(TitleOrigin::Withdrawal(Uuid::now_v7()), &[200]),
                ReversalReason::WithdrawalUndone,
            ),
            (
                title(
                    TitleOrigin::Freight(Uuid::now_v7()),
                    vec![installment("2026-04-10", 200)],
                ),
                ReversalReason::FreightUndone,
            ),
            (
                receivable(TitleOrigin::ServiceStatement(Uuid::now_v7()), &[200]),
                ReversalReason::StatementReversed,
            ),
            (
                receivable(TitleOrigin::ContractShortfall(Uuid::now_v7()), &[200]),
                ReversalReason::ContractReopened,
            ),
            (
                title(
                    TitleOrigin::ContractShortfall(Uuid::now_v7()),
                    vec![installment("2026-04-10", 200)],
                ),
                ReversalReason::ContractReopened,
            ),
        ] {
            let planned = bill.reverse(reversal(reason, None)).unwrap();

            assert_eq!(planned.offset.amount(), 200);
            assert!(bill.is_reversed());
            assert_eq!(bill.open_amount(), 0);
        }
    }

    #[test]
    fn rejects_reversing_any_other_title_or_a_partial_sale_reversal() {
        let mut manual = receivable(TitleOrigin::Manual, &[500]);
        let mut payable = title(
            TitleOrigin::Brokerage(Uuid::now_v7()),
            vec![installment("2026-04-10", 200)],
        );
        let mut sale = receivable(TitleOrigin::Sale(Uuid::now_v7()), &[500]);

        assert!(matches!(
            manual.reverse(reversal(ReversalReason::SaleCanceled, None)),
            Err(DomainError::Invalid {
                field: "origin",
                ..
            })
        ));
        assert!(matches!(
            payable.reverse(reversal(ReversalReason::SaleCanceled, None)),
            Err(DomainError::Invalid {
                field: "origin",
                ..
            })
        ));
        assert!(matches!(
            sale.reverse(reversal(ReversalReason::SaleCanceled, Some(100))),
            Err(DomainError::Invalid {
                field: "amount",
                ..
            })
        ));
        assert!(!sale.is_reversed());
    }

    #[test]
    fn rejects_a_reversal_dated_after_today() {
        let mut title = receivable(TitleOrigin::Sale(Uuid::now_v7()), &[500]);
        let mut draft = reversal(ReversalReason::SaleCanceled, None);
        draft.settled_on = today() + chrono::Duration::days(1);

        assert!(matches!(
            title.reverse(draft),
            Err(DomainError::Invalid {
                field: "settled_on",
                ..
            })
        ));
    }

    #[test]
    fn a_reversal_moved_past_a_closed_month_says_so_in_its_reason() {
        let mut title = receivable(TitleOrigin::Sale(Uuid::now_v7()), &[500]);
        let mut draft = reversal(ReversalReason::TicketReversed, None);
        draft.month_closed = true;
        let expected = format!(
            "Ticket estornado (mês fechado: lançado em {})",
            draft.settled_on.format("%d/%m/%Y")
        );

        let planned = title.reverse(draft).unwrap();

        assert_eq!(planned.offset.reason(), Some(expected.as_str()));
    }

    #[test]
    fn restores_a_long_description_it_would_not_write() {
        let saved = title(TitleOrigin::Manual, vec![installment("2026-04-10", 200)]);
        let long = "é".repeat(10_000);

        let restored = Title::restore(TitleRecord {
            id: saved.id,
            company_id: saved.company_id,
            kind: saved.kind,
            partner_id: saved.partner_id,
            description: long.clone(),
            category_id: saved.category_id,
            origin: saved.origin,
            planting_id: saved.planting_id,
            machine_id: saved.machine_id,
            purchase_request_id: saved.purchase_request_id,
            fiscal_invoice_id: saved.fiscal_invoice_id,
            installments: saved.installments.clone(),
            version: saved.version,
            created_at: saved.created_at,
            deleted_at: saved.deleted_at,
            origin_seq: saved.origin_seq,
            reversed_by_offset_id: saved.reversed_by_offset_id,
        })
        .unwrap();

        assert_eq!(restored.description(), long);
        assert!(DESCRIPTION.required(&"a".repeat(10_001)).is_err());
    }
}
