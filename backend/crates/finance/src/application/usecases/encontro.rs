//! "Encontro de contas" (ADR 0048 D2): a payable and a receivable of one partner of one company
//! settle each other, with no account and no transaction.
use chrono::{DateTime, NaiveDate, Utc};
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{Attempt, Outcome, RequestKey, once};
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, PageRequest, RepositoryError, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::title_repository::{
    TitleAuthor, TitleFilter, TitleStatusFilter,
};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::document::sees_payroll;
use crate::application::usecases::not_charged::{issued_on, offset_summary, title_summary};
use crate::application::usecases::paid_by_other::is_payroll;
use crate::application::usecases::period_lock::{self, check_month};
use crate::application::usecases::reversal::{BILL_UNDONE, owes_nothing_more};
use crate::application::usecases::settlement::settlement_json;
use crate::application::usecases::{
    Ports, Repositories, attempt_of, invalid, record_removed, refuse_hidden_pay, rule,
};
use crate::enterprise::entities::offset::{EncontroDraft, Offset};
use crate::enterprise::entities::settlement::Settlement;
use crate::enterprise::entities::title::{Installment, Title};
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::offset_reason::check_encontro_reason;
use crate::enterprise::value_objects::period_touch::PeriodTouch;
use crate::enterprise::value_objects::system_category::SystemCategory;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

pub const PERMISSION: &str = "settlement:create";
pub const TITLE_KINDS: &str = "Escolha uma conta a pagar e uma conta a receber.";
pub const PAID_FOR_SHAREHOLDER: &str = "Uma conta marcada como paga em nome do sócio ainda não pode entrar em um encontro de contas, porque a conta do sócio não registraria o abatimento.";
pub const EXCLUDED: &str = "Esta conta não pode entrar em um encontro de contas.";
pub const PARTNER_MISMATCH: &str = "As duas contas precisam ser do mesmo parceiro.";
pub const PARTNER_PURGED: &str = "Os dados deste parceiro foram excluídos a pedido do titular; não é possível fazer um encontro de contas com ele.";
pub const SHAREHOLDER_OWNER_ONLY: &str =
    "Encontro de contas com sócio é feito só pelo dono da companhia.";
pub const BEFORE_ISSUE: &str = "A data do acordo não pode ser antes da emissão das contas.";
pub const AFTER_TODAY: &str = "A data do acordo não pode ser depois de hoje.";
pub const OWN_PAYABLE: &str = "Você criou esta conta a pagar depois da dívida do parceiro. Este encontro de contas precisa ser feito por um dono da companhia.";
pub const UNKNOWN_AUTHOR: &str = "Não se sabe quem lançou esta conta a pagar (ela é anterior a este controle). Este encontro de contas precisa ser feito por um dono da companhia.";
pub const INTEGRATION_PAYABLE: &str = "Esta conta a pagar foi lançada por uma integração depois da dívida do parceiro. Este encontro de contas precisa ser feito por um dono da companhia.";

pub const PAID_BY_OTHER: &str = "Outra pessoa pagou esta conta e tem o valor a receber da companhia. Este encontro de contas precisa ser feito por um dono da companhia.";
pub const BEFORE_PAID_BY_OTHER: &str =
    "A data do acordo não pode ser antes do dia em que a outra pessoa pagou a conta.";

/// The earliest day the installment can be offset: its title's issue, or the day someone else
/// paid it for the company.
fn earliest_on(title: &Title, number: i16) -> NaiveDate {
    let issued = issued_on(title);
    title
        .reimbursement_of(number)
        .map_or(issued, |owed| issued.max(owed.paid_on))
}

/// ADR 0048 D4.2: who isn't an owner doesn't offset a payable he, an integration or nobody known
/// created at or after the partner's debt. A bill someone else paid is the owner's too: the title's
/// author and date say nothing about who recorded that payment.
fn owner_reason(
    actor: &Actor,
    user_id: Uuid,
    (payable, installment_number): (&Title, i16),
    receivable: &Title,
    author: Option<TitleAuthor>,
) -> Option<OwnerReason> {
    if actor.is_owner() {
        return None;
    }
    if payable.reimbursement_of(installment_number).is_some() {
        return Some(OwnerReason::PaidByOther);
    }
    if payable.created_at() < receivable.created_at() {
        return None;
    }
    match author {
        None => Some(OwnerReason::Unknown),
        Some(TitleAuthor::Integration) => Some(OwnerReason::Integration),
        Some(TitleAuthor::User(id) | TitleAuthor::Assistant(id)) if id == user_id => {
            Some(OwnerReason::Own)
        }
        Some(_) => None,
    }
}

/// The caller: a person who is an owner or holds `settlement:create`.
pub fn authorize(actor: &Actor) -> Result<Uuid, UseCaseError> {
    let user_id = actor.caller().require_user()?;
    actor.require(PERMISSION)?;
    Ok(user_id)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EncontroSideInput {
    pub title_id: Uuid,
    pub installment_number: i16,
    pub version: i64,
}

pub struct RegisterEncontroRequest {
    pub payable: EncontroSideInput,
    pub receivable: EncontroSideInput,
    pub amount: i64,
    pub settled_on: NaiveDate,
    pub reason: String,
    pub retry: Option<RequestKey>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncontroSide {
    pub title_id: Uuid,
    pub kind: TitleKind,
    /// `None` for who lacks `title:read`.
    pub description: Option<String>,
    pub installment_number: i16,
    pub settlement_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegisterEncontroResponse {
    pub offset: Offset,
    pub partner_id: Uuid,
    pub partner_name: Option<String>,
    pub payable: EncontroSide,
    pub receivable: EncontroSide,
    pub created_by_name: Option<String>,
    /// An earlier request with the same key saved it; this one saved nothing.
    pub replayed: bool,
}

pub struct RegisterEncontroUseCase {
    repositories: Repositories,
    ports: Ports,
}

fn title_changed() -> UseCaseError {
    UseCaseError::Repository(RepositoryError::Conflict("finance.titles".to_string()))
}

/// Whether only an owner offsets with a sócio is still to be confirmed by the user; this is the
/// one place that holds the stricter reading.
fn check_shareholder(actor: &Actor, is_shareholder: bool) -> Result<(), UseCaseError> {
    if is_shareholder && !actor.is_owner() {
        return Err(owner_because(SHAREHOLDER_OWNER_ONLY));
    }
    Ok(())
}

fn owner_because(message: &str) -> UseCaseError {
    UseCaseError::ForbiddenBecause {
        permission: "owner",
        message: message.to_string(),
    }
}

impl RegisterEncontroUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterEncontroRequest,
    ) -> Result<RegisterEncontroResponse, UseCaseError> {
        let user_id = authorize(actor)?;
        let attempt = attempt_of(actor, request.retry.as_ref())?;
        let outcome = once(
            attempt.as_ref(),
            |attempt| self.repositories.write_idempotency.find(attempt),
            self.save(actor, user_id, &request, attempt.as_ref()),
        )
        .await?;
        let (offset_id, replayed) = match outcome {
            Outcome::Saved(id) => (id, false),
            Outcome::Replayed(id) => (id, true),
        };
        self.respond(actor, &request, offset_id, replayed).await
    }

    async fn title(&self, actor: &Actor, side: EncontroSideInput) -> Result<Title, UseCaseError> {
        refuse_hidden_pay(&self.repositories, actor, side.title_id, "title").await?;
        let title = self
            .repositories
            .titles
            .find(actor.company_id(), side.title_id)
            .await?
            .ok_or(UseCaseError::NotFound("title"))?;
        let reads_payroll = actor.has("title:read") && sees_payroll(actor);
        if !reads_payroll && is_payroll(&self.repositories, actor, &title).await? {
            return Err(UseCaseError::NotFound("title"));
        }
        if !title
            .installments()
            .iter()
            .any(|installment| installment.number() == side.installment_number)
        {
            return Err(UseCaseError::NotFound("installment"));
        }
        Ok(title)
    }

    async fn check_allowed(&self, actor: &Actor, title: &Title) -> Result<(), UseCaseError> {
        if title.origin().is_intercompany() {
            return Err(rule("offset_title_intercompany", PARTNER_MISMATCH));
        }
        if owes_nothing_more(&self.repositories, title).await? {
            return Err(rule("encontro_title_excluded", BILL_UNDONE));
        }
        if self
            .repositories
            .shareholders
            .live_mark_of_title(actor.company_id(), title.id())
            .await?
            .is_some()
        {
            return Err(rule("encontro_shareholder_mark", PAID_FOR_SHAREHOLDER));
        }
        let withheld_tax = self
            .repositories
            .categories
            .find(actor.company_id(), title.category_id())
            .await?
            .is_some_and(|category| category.system_key() == Some(SystemCategory::WithheldTax));
        if withheld_tax
            || matches!(title.origin(), TitleOrigin::MonthlyWithholding(_))
            || is_payroll(&self.repositories, actor, title).await?
        {
            return Err(rule("encontro_title_excluded", EXCLUDED));
        }
        Ok(())
    }

    /// Every refusal of D2.2 that depends on one installment alone; answers who it is with.
    async fn refusal(
        &self,
        actor: &Actor,
        title: &Title,
        installment_number: i16,
    ) -> Result<Uuid, UseCaseError> {
        self.check_allowed(actor, title).await?;
        let company_id = actor.company_id();
        let partner_id = title
            .creditor_of(installment_number)
            .ok_or_else(|| rule("encontro_partner_mismatch", PARTNER_MISMATCH))?;
        if !self.ports.partners.exists(company_id, partner_id).await? {
            return Err(rule("encontro_partner_purged", PARTNER_PURGED));
        }
        let settings = self.repositories.settings.get(company_id).await?;
        check_shareholder(actor, settings.shareholder_ids().contains(&partner_id))?;
        Ok(partner_id)
    }

    async fn save(
        &self,
        actor: &Actor,
        user_id: Uuid,
        request: &RegisterEncontroRequest,
        attempt: Option<&Attempt>,
    ) -> Result<Uuid, UseCaseError> {
        let company_id = actor.company_id();
        if request.amount <= 0 {
            return Err(invalid("amount", "Informe um valor maior que zero."));
        }
        capped_money("amount", request.amount)?;
        if request.settled_on > today() {
            return Err(invalid("settled_on", AFTER_TODAY));
        }
        let reason = check_encontro_reason(&request.reason)?;

        let mut payable = self.title(actor, request.payable).await?;
        let mut receivable = self.title(actor, request.receivable).await?;
        if request.settled_on < issued_on(&payable).max(issued_on(&receivable)) {
            return Err(invalid("settled_on", BEFORE_ISSUE));
        }
        if request.settled_on < earliest_on(&payable, request.payable.installment_number) {
            return Err(invalid("settled_on", BEFORE_PAID_BY_OTHER));
        }
        if payable.kind() != TitleKind::Payable || receivable.kind() != TitleKind::Receivable {
            return Err(rule("encontro_title_kinds", TITLE_KINDS));
        }
        self.check_allowed(actor, &payable).await?;
        self.check_allowed(actor, &receivable).await?;
        let creditor = payable.creditor_of(request.payable.installment_number);
        let partner_id = match (creditor, receivable.partner_id()) {
            (Some(one), Some(other)) if one == other => one,
            _ => return Err(rule("encontro_partner_mismatch", PARTNER_MISMATCH)),
        };
        if !self.ports.partners.exists(company_id, partner_id).await? {
            return Err(rule("encontro_partner_purged", PARTNER_PURGED));
        }
        let settings = self.repositories.settings.get(company_id).await?;
        check_shareholder(actor, settings.shareholder_ids().contains(&partner_id))?;
        let author = self
            .repositories
            .titles
            .author(company_id, payable.id())
            .await?;
        let payable_side = (&payable, request.payable.installment_number);
        match owner_reason(actor, user_id, payable_side, &receivable, author) {
            Some(OwnerReason::PaidByOther) => return Err(owner_because(PAID_BY_OTHER)),
            Some(OwnerReason::Own) => return Err(owner_because(OWN_PAYABLE)),
            Some(OwnerReason::Unknown) => return Err(owner_because(UNKNOWN_AUTHOR)),
            Some(OwnerReason::Integration) => return Err(owner_because(INTEGRATION_PAYABLE)),
            None => {}
        }
        check_month(&self.repositories, company_id, request.settled_on).await?;
        if payable.version() != request.payable.version
            || receivable.version() != request.receivable.version
        {
            return Err(title_changed());
        }

        let planned = Offset::encontro(
            EncontroDraft {
                company_id,
                amount: request.amount,
                settled_on: request.settled_on,
                reason,
                created_by: user_id,
            },
            (&mut payable, request.payable.installment_number),
            (&mut receivable, request.receivable.installment_number),
        )?;
        let offset_id = planned.offset.id();
        let action = ActionPerformed::new(actor, "finance.offset.create", "offset", offset_id)
            .after(json!({
                "offset": offset_summary(&planned.offset),
                "reason": planned.offset.reason(),
                "payable": title_summary(&payable),
                "receivable": title_summary(&receivable),
                "settlements": planned
                    .settlements
                    .iter()
                    .map(settlement_json)
                    .collect::<Vec<_>>(),
            }))
            .personal_fields(["/reason", "/payable/description", "/receivable/description"])
            .read_permission("title:read")
            .subject_ids(
                payable
                    .partner_id()
                    .filter(|store| *store != partner_id)
                    .into_iter()
                    .chain([partner_id]),
            );
        let mut changes = Changes::audited(action);
        changes
            .periods
            .push(PeriodTouch::month(company_id, request.settled_on));
        changes.idempotency = attempt.map(|attempt| (attempt.clone(), offset_id));
        changes.titles.push(Stored::Changed(payable));
        changes.titles.push(Stored::Changed(receivable));
        changes.offsets.push(Stored::New(planned.offset));
        changes
            .settlements
            .extend(planned.settlements.into_iter().map(Stored::New));
        period_lock::commit(&self.repositories, changes).await?;
        Ok(offset_id)
    }

    async fn side(
        &self,
        actor: &Actor,
        offset_id: Uuid,
        input: EncontroSideInput,
    ) -> Result<(EncontroSide, Option<Uuid>), UseCaseError> {
        let company_id = actor.company_id();
        let title = self.title(actor, input).await?;
        let settlement_id = self
            .repositories
            .settlements
            .of_title(company_id, title.id())
            .await?
            .iter()
            .find(|settlement| settlement.offset_id() == Some(offset_id))
            .map(|settlement| settlement.id())
            .ok_or_else(record_removed)?;
        Ok((
            EncontroSide {
                title_id: title.id(),
                kind: title.kind(),
                description: actor
                    .has("title:read")
                    .then(|| title.description().to_string()),
                installment_number: input.installment_number,
                settlement_id,
            },
            title.partner_id(),
        ))
    }

    async fn respond(
        &self,
        actor: &Actor,
        request: &RegisterEncontroRequest,
        offset_id: Uuid,
        replayed: bool,
    ) -> Result<RegisterEncontroResponse, UseCaseError> {
        let company_id = actor.company_id();
        let offset = self
            .repositories
            .settlements
            .offset(company_id, offset_id)
            .await?
            .ok_or_else(record_removed)?;
        let (payable, _) = self.side(actor, offset_id, request.payable).await?;
        let (receivable, partner_id) = self.side(actor, offset_id, request.receivable).await?;
        let partner_id = partner_id.ok_or_else(record_removed)?;
        let reads_titles = actor.has("title:read");
        let partner_name = if reads_titles && actor.has("partner:read") {
            self.ports
                .partners
                .names(company_id, &[partner_id])
                .await?
                .remove(&partner_id)
        } else {
            None
        };
        let created_by_name = match offset.created_by().filter(|_| reads_titles) {
            Some(user_id) => self
                .ports
                .members
                .names(company_id, &[user_id])
                .await?
                .remove(&user_id),
            None => None,
        };
        Ok(RegisterEncontroResponse {
            offset,
            partner_id,
            partner_name,
            payable,
            receivable,
            created_by_name,
            replayed,
        })
    }
}

/// Why only an owner may record the pair (D4.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnerReason {
    Own,
    Unknown,
    Integration,
    PaidByOther,
}

impl OwnerReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Own => "own",
            Self::Unknown => "unknown",
            Self::Integration => "integration",
            Self::PaidByOther => "paid_by_other",
        }
    }
}

/// An open installment of the other kind that can be offset with the title (ADR 0048 D10.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncontroCandidate {
    pub title_id: Uuid,
    pub kind: TitleKind,
    pub description: String,
    pub installment_number: i16,
    pub due_on: NaiveDate,
    pub open_amount: i64,
    pub version: i64,
    /// The earliest date the agreement with this candidate may have.
    pub earliest_on: NaiveDate,
    pub owner_reason: Option<OwnerReason>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncontroCandidatePage {
    pub candidates: Vec<EncontroCandidate>,
    /// Accounts, not installments.
    pub total: i64,
}

pub struct EncontroCandidatesUseCase {
    register: RegisterEncontroUseCase,
}

impl EncontroCandidatesUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            register: RegisterEncontroUseCase::new(repositories, ports),
        }
    }

    /// Paged by account, in the list's order; the number of queries doesn't grow with the page.
    /// The installment says who the account is with; without one, the first still open.
    pub async fn handle(
        &self,
        actor: &Actor,
        title_id: Uuid,
        installment_number: Option<i16>,
        page: PageRequest,
    ) -> Result<EncontroCandidatePage, UseCaseError> {
        let user_id = authorize(actor)?;
        actor.require("title:read")?;
        let company_id = actor.company_id();
        let repositories = &self.register.repositories;
        refuse_hidden_pay(repositories, actor, title_id, "title").await?;
        let title = repositories
            .titles
            .find(company_id, title_id)
            .await?
            .filter(|title| !title.is_removed())
            .ok_or(UseCaseError::NotFound("title"))?;
        if !sees_payroll(actor) && is_payroll(repositories, actor, &title).await? {
            return Err(UseCaseError::NotFound("title"));
        }
        let mine = match installment_number {
            Some(number) => title
                .installments()
                .iter()
                .find(|installment| installment.number() == number)
                .ok_or(UseCaseError::NotFound("installment"))?
                .number(),
            None => title
                .installments()
                .iter()
                .find(|installment| installment.open() > 0)
                .or(title.installments().first())
                .map_or(1, Installment::number),
        };
        let partner_id = self.register.refusal(actor, &title, mine).await?;
        let filter = TitleFilter {
            kind: Some(match title.kind() {
                TitleKind::Payable => TitleKind::Receivable,
                TitleKind::Receivable => TitleKind::Payable,
            }),
            partner_id: Some(partner_id),
            status: Some(TitleStatusFilter::Open),
            offsettable: true,
            ..TitleFilter::default()
        };
        let found = repositories
            .titles
            .list(company_id, &filter, today(), &page)
            .await?;
        let payable_ids: Vec<Uuid> = found
            .items
            .iter()
            .chain(std::iter::once(&title))
            .filter(|each| each.kind() == TitleKind::Payable)
            .map(Title::id)
            .collect();
        let authors = repositories
            .titles
            .authors(company_id, &payable_ids)
            .await?;
        let mut candidates = Vec::new();
        for other in &found.items {
            let owner_reason = |theirs: i16| {
                let (payable, receivable) = match title.kind() {
                    TitleKind::Payable => ((&title, mine), other),
                    TitleKind::Receivable => ((other, theirs), &title),
                };
                let author = authors.get(&payable.0.id()).copied();
                owner_reason(actor, user_id, payable, receivable, author)
            };
            candidates.extend(
                other
                    .installments()
                    .iter()
                    .filter(|installment| {
                        installment.open() > 0
                            && other.creditor_of(installment.number()) == Some(partner_id)
                    })
                    .map(|installment| EncontroCandidate {
                        title_id: other.id(),
                        kind: other.kind(),
                        description: other.description().to_string(),
                        installment_number: installment.number(),
                        due_on: installment.due_on(),
                        open_amount: installment.open(),
                        version: other.version(),
                        earliest_on: earliest_on(&title, mine)
                            .max(earliest_on(other, installment.number())),
                        owner_reason: owner_reason(installment.number()),
                    }),
            );
        }
        Ok(EncontroCandidatePage {
            candidates,
            total: found.total,
        })
    }
}

/// Whether the caller may record an encontro from this title now; the register still checks.
pub async fn can_encontro(
    repositories: &Repositories,
    ports: &Ports,
    actor: &Actor,
    title: &Title,
) -> Result<bool, UseCaseError> {
    if authorize(actor).is_err() || !actor.has("title:read") || title.open_amount() <= 0 {
        return Ok(false);
    }
    let register = RegisterEncontroUseCase::new(repositories.clone(), ports.clone());
    let mut tried = Vec::new();
    for installment in title.installments().iter().filter(|each| each.open() > 0) {
        let creditor = title.creditor_of(installment.number());
        if tried.contains(&creditor) {
            continue;
        }
        tried.push(creditor);
        match register.refusal(actor, title, installment.number()).await {
            Ok(_) => return Ok(true),
            Err(error @ UseCaseError::Repository(_)) => return Err(error),
            Err(_) => {}
        }
    }
    Ok(false)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncontroCounterpart {
    pub title_id: Uuid,
    pub kind: TitleKind,
    /// `None` on a payroll title for who can't see it.
    pub description: Option<String>,
    pub installment_number: i16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncontroReversal {
    pub by_name: Option<String>,
    pub at: DateTime<Utc>,
    pub reason: Option<String>,
}

/// One encontro of a title, live or reversed (ADR 0048 D10.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TitleEncontro {
    pub offset_id: Uuid,
    pub installment_number: i16,
    pub amount: i64,
    pub settled_on: NaiveDate,
    pub reason: Option<String>,
    pub counterpart: Option<EncontroCounterpart>,
    pub reversed: Option<EncontroReversal>,
    /// The reversal's typed reason won't be kept.
    pub partner_purged: bool,
}

pub async fn title_encontros(
    repositories: &Repositories,
    ports: &Ports,
    actor: &Actor,
    title: &Title,
) -> Result<Vec<TitleEncontro>, UseCaseError> {
    let company_id = actor.company_id();
    let settlements = repositories
        .settlements
        .encontros_of_title(company_id, title.id())
        .await?;
    if settlements.is_empty() {
        return Ok(Vec::new());
    }
    let offset_ids: Vec<Uuid> = settlements
        .iter()
        .filter_map(Settlement::offset_id)
        .collect();
    let offsets = repositories
        .settlements
        .offsets(company_id, &offset_ids)
        .await?;
    let mut encontros = Vec::new();
    for mine in settlements
        .iter()
        .filter(|each| each.title_id() == title.id())
    {
        let Some(offset_id) = mine.offset_id() else {
            continue;
        };
        let offset = offsets
            .iter()
            .find(|offset| offset.id() == offset_id)
            .ok_or(UseCaseError::NotFound("offset"))?;
        let other = settlements
            .iter()
            .find(|each| each.offset_id() == Some(offset_id) && each.title_id() != title.id());
        let other_title = match other {
            Some(other) => {
                repositories
                    .titles
                    .find_any(company_id, other.title_id())
                    .await?
            }
            None => None,
        };
        // The receivable names who the encontro is with: the payable may be a bill he paid.
        let partner_id = other_title
            .as_ref()
            .filter(|found| found.kind() == TitleKind::Receivable)
            .unwrap_or(title)
            .partner_id();
        let partner_purged = match partner_id {
            Some(partner_id) => !ports.partners.exists(company_id, partner_id).await?,
            None => false,
        };
        let counterpart = match other {
            Some(other) => match other_title {
                Some(found) => {
                    let hidden =
                        !sees_payroll(actor) && is_payroll(repositories, actor, &found).await?;
                    Some(EncontroCounterpart {
                        title_id: found.id(),
                        kind: found.kind(),
                        description: (!hidden).then(|| found.description().to_string()),
                        installment_number: other.installment_number(),
                    })
                }
                None => None,
            },
            None => None,
        };
        let reversed = match (offset.deleted_at(), offset.reversed_by()) {
            (Some(at), by) => Some(EncontroReversal {
                by_name: match by {
                    Some(id) => ports
                        .members
                        .company_names(company_id, &[id])
                        .await?
                        .remove(&id),
                    None => None,
                },
                at,
                reason: offset.reversal_reason().map(str::to_string),
            }),
            (None, _) => None,
        };
        encontros.push(TitleEncontro {
            offset_id,
            installment_number: mine.installment_number(),
            amount: mine.amount(),
            settled_on: mine.settled_on(),
            reason: offset.reason().map(str::to_string),
            counterpart,
            reversed,
            partner_purged,
        });
    }
    Ok(encontros)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use chrono::Duration;
    use shared_kernel::{DomainError, PeriodScope};

    use shared_kernel::events::InboxEntry;

    use super::*;
    use crate::application::usecases::fixtures::{
        Kit, assert_typed_text_sits_on_personal_paths, owner,
    };
    use crate::application::usecases::forget_encontro_reasons::ForgetEncontroReasonsUseCase;
    use crate::application::usecases::not_charged::origin_guard::{ENCONTRO_LIVE, settled_refusal};
    use crate::application::usecases::not_charged::reverse::{
        ReverseOffsetRequest, ReverseOffsetUseCase,
    };
    use crate::application::usecases::paid_by_other::register::{
        RegisterPaidByOtherRequest, RegisterPaidByOtherUseCase,
    };
    use crate::application::usecases::paid_by_other::undo::{
        UndoPaidByOtherRequest, UndoPaidByOtherUseCase,
    };
    use crate::application::usecases::undo_check::{UndoTargets, check_undo};
    use crate::enterprise::entities::category::Category;
    use crate::enterprise::entities::offset::FORGOTTEN_REASON;
    use crate::enterprise::entities::settings::Settings;
    use crate::enterprise::entities::shareholder_bill_mark::ShareholderBillMark;
    use crate::enterprise::entities::title::{InstallmentDraft, TitleDraft};
    use crate::enterprise::value_objects::category_kind::CategoryKind;

    const REASON: &str = "Acordo com o parceiro";

    fn title(kit: &Kit, kind: TitleKind, partner_id: Uuid, amount: i64) -> Title {
        let category = match kind {
            TitleKind::Payable => kit.expense(),
            TitleKind::Receivable => kit.income(),
        };
        let title = Title::new(TitleDraft {
            company_id: kit.company_id,
            kind,
            partner_id: Some(partner_id),
            description: "Adiantamento de safra",
            category_id: category.id(),
            origin: TitleOrigin::Manual,
            installments: vec![InstallmentDraft {
                due_on: today() + Duration::days(30),
                amount,
            }],
        })
        .unwrap();
        kit.store_title(&title);
        title
    }

    fn pair(kit: &Kit) -> (Title, Title) {
        let receivable = title(kit, TitleKind::Receivable, kit.producer, 100_000);
        let payable = title(kit, TitleKind::Payable, kit.producer, 300_000);
        (payable, receivable)
    }

    fn side(title: &Title) -> EncontroSideInput {
        EncontroSideInput {
            title_id: title.id(),
            installment_number: 1,
            version: title.version(),
        }
    }

    fn request(payable: &Title, receivable: &Title, amount: i64) -> RegisterEncontroRequest {
        RegisterEncontroRequest {
            payable: side(payable),
            receivable: side(receivable),
            amount,
            settled_on: today(),
            reason: REASON.to_string(),
            retry: None,
        }
    }

    async fn register(
        kit: &Kit,
        actor: &Actor,
        request: RegisterEncontroRequest,
    ) -> Result<RegisterEncontroResponse, UseCaseError> {
        RegisterEncontroUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(actor, request)
            .await
    }

    async fn open(kit: &Kit, title: &Title) -> i64 {
        kit.repositories
            .titles
            .find(kit.company_id, title.id())
            .await
            .unwrap()
            .unwrap()
            .open_amount()
    }

    fn code<T>(result: Result<T, UseCaseError>) -> &'static str {
        match result {
            Err(UseCaseError::Domain(DomainError::Rule { code, .. })) => code,
            Err(other) => panic!("expected a rule, got {other:?}"),
            Ok(_) => panic!("expected a rule, got a success"),
        }
    }

    fn because<T>(result: Result<T, UseCaseError>) -> String {
        match result {
            Err(UseCaseError::ForbiddenBecause { message, .. }) => message,
            Err(other) => panic!("expected forbidden, got {other:?}"),
            Ok(_) => panic!("expected forbidden, got a success"),
        }
    }

    #[tokio::test]
    async fn both_sides_fall_by_the_amount_with_no_transaction() {
        let kit = Kit::new();
        let (payable, receivable) = pair(&kit);
        let transactions = kit.store.state().transactions.len();

        let saved = register(&kit, &kit.owner(), request(&payable, &receivable, 100_000))
            .await
            .unwrap();

        assert_eq!(saved.offset.amount(), 100_000);
        assert_eq!(open(&kit, &receivable).await, 0);
        assert_eq!(open(&kit, &payable).await, 200_000);
        assert_eq!(kit.store.state().transactions.len(), transactions);
        let actions = kit.store.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].subject_ids, vec![kit.producer]);
        assert_typed_text_sits_on_personal_paths(&actions[0], &[REASON]);
    }

    #[tokio::test]
    async fn never_above_either_open_amount() {
        let kit = Kit::new();
        let (payable, receivable) = pair(&kit);

        let result = register(&kit, &kit.owner(), request(&payable, &receivable, 100_001)).await;

        assert_eq!(code(result), "settlement_exceeds_installment");
        assert_eq!(open(&kit, &payable).await, 300_000);
        assert!(kit.store.actions().is_empty());
    }

    #[tokio::test]
    async fn only_one_partner_and_one_title_of_each_kind() {
        let kit = Kit::new();
        let (payable, receivable) = pair(&kit);
        let other = title(&kit, TitleKind::Receivable, kit.buyer, 100_000);

        let mismatch = register(&kit, &kit.owner(), request(&payable, &other, 1_000)).await;
        let kinds = register(&kit, &kit.owner(), request(&receivable, &payable, 1_000)).await;

        assert_eq!(code(mismatch), "encontro_partner_mismatch");
        assert_eq!(code(kinds), "encontro_title_kinds");
    }

    #[tokio::test]
    async fn a_title_of_another_company_is_not_found() {
        let kit = Kit::new();
        let (payable, receivable) = pair(&kit);
        let outsider = owner(Uuid::now_v7());

        let result = register(&kit, &outsider, request(&payable, &receivable, 1_000)).await;

        assert!(matches!(result, Err(UseCaseError::NotFound("title"))));
    }

    #[tokio::test]
    async fn refuses_without_the_permission_and_without_a_reason() {
        let kit = Kit::new();
        let (payable, receivable) = pair(&kit);
        let mut blank = request(&payable, &receivable, 1_000);
        blank.reason = "   ".to_string();

        let forbidden = register(
            &kit,
            &kit.member(&["title:read"]),
            request(&payable, &receivable, 1_000),
        )
        .await;
        let invalid = register(&kit, &kit.owner(), blank).await;

        assert!(matches!(
            forbidden,
            Err(UseCaseError::Forbidden("settlement:create"))
        ));
        assert!(matches!(
            invalid,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "reason",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn a_member_does_not_offset_a_newer_payable_of_unknown_or_own_author() {
        let kit = Kit::new();
        let (payable, receivable) = pair(&kit);
        let member = kit.member(&[PERMISSION]);
        let user_id = member.user_id().unwrap();

        let unknown = register(&kit, &member, request(&payable, &receivable, 1_000)).await;
        kit.store
            .state()
            .title_authors
            .insert(payable.id(), TitleAuthor::User(user_id));
        let own = register(&kit, &member, request(&payable, &receivable, 1_000)).await;
        kit.store
            .state()
            .title_authors
            .insert(payable.id(), TitleAuthor::User(Uuid::now_v7()));
        let another = register(&kit, &member, request(&payable, &receivable, 1_000)).await;

        assert_eq!(because(unknown), UNKNOWN_AUTHOR);
        assert_eq!(because(own), OWN_PAYABLE);
        assert!(another.is_ok());
    }

    #[tokio::test]
    async fn with_a_shareholder_only_the_owner_offsets() {
        let kit = Kit::new();
        let receivable = title(&kit, TitleKind::Receivable, kit.producer, 100_000);
        let payable = title(&kit, TitleKind::Payable, kit.producer, 100_000);
        kit.store
            .state()
            .title_authors
            .insert(payable.id(), TitleAuthor::User(Uuid::now_v7()));
        let mut settings = Settings::defaults(kit.company_id);
        settings.set_shareholders(vec![kit.producer]);
        kit.store.seed(|state| state.settings.push(settings));

        let member = register(
            &kit,
            &kit.member(&[PERMISSION]),
            request(&payable, &receivable, 1_000),
        )
        .await;
        let owner = register(&kit, &kit.owner(), request(&payable, &receivable, 1_000)).await;

        assert_eq!(because(member), SHAREHOLDER_OWNER_ONLY);
        assert!(owner.is_ok());
    }

    #[tokio::test]
    async fn a_closed_month_refuses_and_writes_nothing() {
        let kit = Kit::new();
        let (payable, receivable) = pair(&kit);
        kit.store.close_month(kit.company_id, today());

        let result = register(&kit, &kit.owner(), request(&payable, &receivable, 1_000)).await;

        assert!(matches!(
            result,
            Err(UseCaseError::PeriodClosed {
                scope: PeriodScope::Month,
                ..
            })
        ));
        assert_eq!(open(&kit, &payable).await, 300_000);
        assert!(kit.store.actions().is_empty());
    }

    async fn reverse(
        kit: &Kit,
        actor: &Actor,
        offset_id: Uuid,
        acting: &Title,
    ) -> Result<(), UseCaseError> {
        let version = kit
            .repositories
            .titles
            .find(kit.company_id, acting.id())
            .await?
            .ok_or(UseCaseError::NotFound("title"))?
            .version();
        ReverseOffsetUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .for_title(Some(acting.id()))
            .handle(
                actor,
                ReverseOffsetRequest {
                    id: offset_id,
                    reason: "Acordo desfeito pelo parceiro".to_string(),
                    version,
                },
            )
            .await
            .map(|_| ())
    }

    async fn registered(kit: &Kit) -> (Title, Title, Uuid) {
        let (payable, receivable) = pair(kit);
        let saved = register(kit, &kit.owner(), request(&payable, &receivable, 100_000))
            .await
            .unwrap();
        (payable, receivable, saved.offset.id())
    }

    #[tokio::test]
    async fn the_owner_reverses_once_and_both_accounts_open_again() {
        let kit = Kit::new();
        let (payable, receivable, offset_id) = registered(&kit).await;

        let member = reverse(
            &kit,
            &kit.member(&["settlement:delete"]),
            offset_id,
            &payable,
        )
        .await;
        reverse(&kit, &kit.owner(), offset_id, &payable)
            .await
            .unwrap();
        let again = reverse(&kit, &kit.owner(), offset_id, &payable).await;

        assert!(matches!(member, Err(UseCaseError::ForbiddenBecause { .. })));
        assert!(matches!(again, Err(UseCaseError::NotFound("offset"))));
        assert_eq!(open(&kit, &payable).await, 300_000);
        assert_eq!(open(&kit, &receivable).await, 100_000);
        let state = kit.store.state();
        assert!(state.offsets[0].deleted_at().is_some());
        assert_eq!(state.settlements.len(), 2);
        assert!(state.transactions.is_empty());
    }

    #[tokio::test]
    async fn a_closed_month_refuses_the_reversal() {
        let kit = Kit::new();
        let (payable, _, offset_id) = registered(&kit).await;
        kit.store.close_month(kit.company_id, today());

        let result = reverse(&kit, &kit.owner(), offset_id, &payable).await;

        assert!(matches!(result, Err(UseCaseError::PeriodClosed { .. })));
        assert_eq!(open(&kit, &payable).await, 200_000);
    }

    #[tokio::test]
    async fn the_origin_is_refused_with_the_way_out_until_the_reversal() {
        let kit = Kit::new();
        let (payable, _, offset_id) = registered(&kit).await;
        let refusal = async || {
            let title = kit
                .repositories
                .titles
                .find(kit.company_id, payable.id())
                .await
                .unwrap()
                .unwrap();
            settled_refusal(
                &kit.repositories,
                kit.company_id,
                &[title.id()],
                title.settled_refusal(),
            )
            .await
        };

        let live = refusal().await;
        reverse(&kit, &kit.owner(), offset_id, &payable)
            .await
            .unwrap();
        let reversed = refusal().await;

        assert!(matches!(
            live,
            UseCaseError::Domain(DomainError::Rule { code: "title_has_settlements", message })
                if message == ENCONTRO_LIVE
        ));
        assert!(matches!(
            reversed,
            UseCaseError::Domain(DomainError::Rule { message, .. }) if message != ENCONTRO_LIVE
        ));
    }

    #[tokio::test]
    async fn a_payable_paid_for_a_shareholder_stays_out() {
        let kit = Kit::new();
        let (payable, receivable) = pair(&kit);
        let mark =
            ShareholderBillMark::new(kit.company_id, payable.id(), kit.buyer, Uuid::now_v7());
        kit.store.seed(|state| state.shareholder_marks.push(mark));

        let result = register(&kit, &kit.owner(), request(&payable, &receivable, 1_000)).await;

        assert_eq!(code(result), "encontro_shareholder_mark");
    }

    #[tokio::test]
    async fn the_answer_names_nothing_the_caller_cannot_read_also_on_the_replay() {
        for (granted, description, partner) in [
            (vec![PERMISSION], false, false),
            (vec![PERMISSION, "title:read"], true, false),
            (vec![PERMISSION, "partner:read"], false, false),
            (vec![PERMISSION, "title:read", "partner:read"], true, true),
        ] {
            let kit = Kit::new();
            let (payable, receivable) = pair(&kit);
            kit.store
                .state()
                .title_authors
                .insert(payable.id(), TitleAuthor::User(Uuid::now_v7()));
            let actor = kit.member(&granted);
            let retry = RequestKey {
                key: Uuid::now_v7(),
                request_hash: "same".to_string(),
            };
            let keyed = || RegisterEncontroRequest {
                retry: Some(retry.clone()),
                ..request(&payable, &receivable, 1_000)
            };

            let first = register(&kit, &actor, keyed()).await.unwrap();
            let replay = register(&kit, &actor, keyed()).await.unwrap();

            assert!(replay.replayed);
            for answer in [first, replay] {
                assert_eq!(answer.payable.description.is_some(), description);
                assert_eq!(answer.receivable.description.is_some(), description);
                assert_eq!(answer.partner_name.is_some(), partner);
                assert!(description || answer.created_by_name.is_none());
            }
        }
    }

    #[tokio::test]
    async fn a_payroll_title_is_not_found_for_who_cannot_see_it() {
        let kit = Kit::new();
        let (_, receivable) = pair(&kit);
        let mut payroll =
            Category::new(kit.company_id, "Folha da sede", CategoryKind::Expense).unwrap();
        payroll.mark_payroll(true).unwrap();
        kit.store
            .seed(|state| state.categories.push(payroll.clone()));
        let salary = Title::new(TitleDraft {
            company_id: kit.company_id,
            kind: TitleKind::Payable,
            partner_id: Some(kit.producer),
            description: "Salário",
            category_id: payroll.id(),
            origin: TitleOrigin::Manual,
            installments: vec![InstallmentDraft {
                due_on: today(),
                amount: 1_000,
            }],
        })
        .unwrap();
        kit.store_title(&salary);

        let hidden = register(
            &kit,
            &kit.member(&[PERMISSION, "title:read"]),
            request(&salary, &receivable, 1_000),
        )
        .await;
        let seen = register(&kit, &kit.owner(), request(&salary, &receivable, 1_000)).await;

        assert!(matches!(hidden, Err(UseCaseError::NotFound("title"))));
        assert_eq!(code(seen), "encontro_title_excluded");
    }

    #[tokio::test]
    async fn a_purged_partner_keeps_the_encontro_without_the_typed_texts() {
        let kit = Kit::new();
        let (payable, _, offset_id) = registered(&kit).await;
        reverse(&kit, &kit.owner(), offset_id, &payable)
            .await
            .unwrap();
        let forget = ForgetEncontroReasonsUseCase::new(kit.repositories.clone());

        forget
            .handle(
                &kit.system(),
                kit.producer,
                InboxEntry {
                    event_id: Uuid::now_v7(),
                    subscriber: "finance.PartnerPurged",
                },
            )
            .await
            .unwrap();

        let state = kit.store.state();
        assert_eq!(state.offsets[0].reason(), Some(FORGOTTEN_REASON));
        assert_eq!(state.offsets[0].reversal_reason(), Some(FORGOTTEN_REASON));
        assert_eq!(state.offsets[0].amount(), 100_000);
    }

    async fn candidates(
        kit: &Kit,
        actor: &Actor,
        title: &Title,
    ) -> Result<Vec<EncontroCandidate>, UseCaseError> {
        EncontroCandidatesUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                actor,
                title.id(),
                None,
                PageRequest::new(None, None).unwrap(),
            )
            .await
            .map(|page| page.candidates)
    }

    #[tokio::test]
    async fn offers_only_the_open_accounts_of_the_other_kind_of_the_same_partner() {
        let kit = Kit::new();
        let (payable, receivable) = pair(&kit);
        title(&kit, TitleKind::Payable, kit.producer, 5_000);
        title(&kit, TitleKind::Receivable, kit.buyer, 5_000);

        let found = candidates(&kit, &kit.owner(), &payable).await.unwrap();
        let unpermitted = candidates(&kit, &kit.member(&["title:read"]), &payable).await;

        assert_eq!(
            found.iter().map(|each| each.title_id).collect::<Vec<_>>(),
            vec![receivable.id()]
        );
        assert_eq!(found[0].open_amount, 100_000);
        assert!(matches!(
            unpermitted,
            Err(UseCaseError::Forbidden(PERMISSION))
        ));
    }

    #[tokio::test]
    async fn the_title_lists_its_encontro_before_and_after_the_reversal() {
        let kit = Kit::new();
        let (payable, receivable, offset_id) = registered(&kit).await;
        let listed = async || {
            title_encontros(&kit.repositories, &kit.ports, &kit.owner(), &payable)
                .await
                .unwrap()
        };

        let live = listed().await;
        reverse(&kit, &kit.owner(), offset_id, &payable)
            .await
            .unwrap();
        let reversed = listed().await;

        assert_eq!(
            live[0].counterpart.as_ref().map(|other| other.title_id),
            Some(receivable.id())
        );
        assert!(live[0].reversed.is_none());
        assert_eq!(reversed.len(), 1);
        assert!(reversed[0].reversed.is_some());
    }

    async fn reread(kit: &Kit, title: &Title) -> Title {
        kit.repositories
            .titles
            .find(kit.company_id, title.id())
            .await
            .unwrap()
            .unwrap()
    }

    /// The producer paid the company's bill to the supplier and is to be paid back.
    async fn paid_by_the_producer(kit: &Kit, bill: &Title, number: i16, paid_on: NaiveDate) {
        RegisterPaidByOtherUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                RegisterPaidByOtherRequest {
                    title_id: bill.id(),
                    version: None,
                    installment_number: number,
                    paid_on,
                    reimburse: true,
                    label_id: None,
                    partner_id: Some(kit.producer),
                    retry: None,
                },
            )
            .await
            .unwrap();
    }

    async fn undo_the_mark(kit: &Kit, bill: &Title) -> Result<(), UseCaseError> {
        UndoPaidByOtherUseCase::new(kit.repositories.clone())
            .handle(
                &kit.owner(),
                UndoPaidByOtherRequest {
                    title_id: bill.id(),
                    installment_number: 1,
                },
            )
            .await
    }

    /// A bill of R$ 80,00 of the supplier that the producer paid, and the R$ 200,00 he owes.
    async fn bill_and_debt(kit: &Kit) -> (Title, Title) {
        let debt = title(kit, TitleKind::Receivable, kit.producer, 20_000);
        let bill = title(kit, TitleKind::Payable, kit.supplier, 8_000);
        paid_by_the_producer(kit, &bill, 1, today()).await;
        (reread(kit, &bill).await, debt)
    }

    #[tokio::test]
    async fn a_bill_he_paid_lowers_his_debt_only_when_someone_offsets_it() {
        let kit = Kit::new();
        let (bill, debt) = bill_and_debt(&kit).await;
        assert_eq!(open(&kit, &debt).await, 20_000);

        let saved = register(&kit, &kit.owner(), request(&bill, &debt, 8_000))
            .await
            .unwrap();

        assert_eq!(saved.partner_id, kit.producer);
        assert_eq!(open(&kit, &bill).await, 0);
        assert_eq!(open(&kit, &debt).await, 12_000);
        assert!(kit.store.state().transactions.is_empty());
    }

    #[tokio::test]
    async fn a_bill_he_paid_is_offset_with_nobody_elses_debt() {
        let kit = Kit::new();
        let (bill, _) = bill_and_debt(&kit).await;
        let of_the_store = title(&kit, TitleKind::Receivable, kit.supplier, 8_000);
        let of_another = title(&kit, TitleKind::Receivable, kit.buyer, 8_000);

        for debt in [&of_the_store, &of_another] {
            let refused = register(&kit, &kit.owner(), request(&bill, debt, 8_000)).await;

            assert_eq!(code(refused), "encontro_partner_mismatch");
        }
        assert_eq!(open(&kit, &bill).await, 8_000);
    }

    #[tokio::test]
    async fn undoing_the_encontro_brings_both_back_and_only_then_the_mark_is_undone() {
        let kit = Kit::new();
        let (bill, debt) = bill_and_debt(&kit).await;
        let saved = register(&kit, &kit.owner(), request(&bill, &debt, 8_000))
            .await
            .unwrap();

        assert_eq!(
            code(undo_the_mark(&kit, &bill).await),
            "reimbursement_has_payment"
        );
        reverse(&kit, &kit.owner(), saved.offset.id(), &bill)
            .await
            .unwrap();

        assert_eq!(open(&kit, &bill).await, 8_000);
        assert_eq!(open(&kit, &debt).await, 20_000);
        assert_eq!(reread(&kit, &bill).await.creditor_of(1), Some(kit.producer));
        undo_the_mark(&kit, &bill).await.unwrap();
        let bill = reread(&kit, &bill).await;
        assert_eq!(bill.creditor_of(1), Some(kit.supplier));
        let refused = register(&kit, &kit.owner(), request(&bill, &debt, 8_000)).await;
        assert_eq!(code(refused), "encontro_partner_mismatch");
    }

    #[tokio::test]
    async fn only_an_owner_offsets_a_bill_someone_else_paid() {
        let kit = Kit::new();
        let (bill, debt) = bill_and_debt(&kit).await;
        let member = kit.member(&[PERMISSION, "title:read"]);

        let refused = register(&kit, &member, request(&bill, &debt, 1_000)).await;
        let shown = candidates(&kit, &member, &bill).await.unwrap();

        assert_eq!(because(refused), PAID_BY_OTHER);
        assert_eq!(shown[0].owner_reason, Some(OwnerReason::PaidByOther));
        assert_eq!(open(&kit, &bill).await, 8_000);
    }

    #[tokio::test]
    async fn a_bill_he_paid_is_not_offset_before_the_day_he_paid_it() {
        let kit = Kit::new();
        let debt = title(&kit, TitleKind::Receivable, kit.producer, 20_000);
        let bill = title(&kit, TitleKind::Payable, kit.supplier, 8_000);
        let tomorrow = today() + Duration::days(1);
        kit.store.seed(|state| {
            state
                .titles
                .iter_mut()
                .find(|stored| stored.id() == bill.id())
                .unwrap()
                .reimburse(1, kit.producer, tomorrow)
                .unwrap();
        });

        let refused = register(&kit, &kit.owner(), request(&bill, &debt, 8_000)).await;
        let offered = candidates(&kit, &kit.owner(), &debt).await.unwrap();

        assert!(matches!(
            refused,
            Err(UseCaseError::Domain(DomainError::Invalid { field: "settled_on", message }))
                if message == BEFORE_PAID_BY_OTHER
        ));
        assert_eq!(offered[0].earliest_on, tomorrow);
    }

    #[tokio::test]
    async fn each_installment_is_offered_only_the_accounts_of_who_is_owed_it() {
        let kit = Kit::new();
        let debt = title(&kit, TitleKind::Receivable, kit.producer, 20_000);
        let of_the_store = title(&kit, TitleKind::Receivable, kit.supplier, 5_000);
        let bill = Title::new(TitleDraft {
            company_id: kit.company_id,
            kind: TitleKind::Payable,
            partner_id: Some(kit.supplier),
            description: "Peças da balança",
            category_id: kit.expense().id(),
            origin: TitleOrigin::Manual,
            installments: vec![
                InstallmentDraft {
                    due_on: today(),
                    amount: 3_000,
                },
                InstallmentDraft {
                    due_on: today() + Duration::days(30),
                    amount: 4_000,
                },
            ],
        })
        .unwrap();
        kit.store_title(&bill);
        paid_by_the_producer(&kit, &bill, 2, today()).await;
        let owner = kit.owner();
        let offered = async |title: &Title, number: Option<i16>| {
            EncontroCandidatesUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &owner,
                    title.id(),
                    number,
                    PageRequest::new(None, None).unwrap(),
                )
                .await
                .unwrap()
                .candidates
                .into_iter()
                .map(|each| (each.title_id, each.installment_number))
                .collect::<Vec<_>>()
        };

        assert_eq!(offered(&bill, Some(1)).await, [(of_the_store.id(), 1)]);
        assert_eq!(offered(&bill, Some(2)).await, [(debt.id(), 1)]);
        assert_eq!(offered(&bill, None).await, [(of_the_store.id(), 1)]);
        assert_eq!(offered(&debt, None).await, [(bill.id(), 2)]);
        assert_eq!(offered(&of_the_store, None).await, [(bill.id(), 1)]);
        assert!(
            can_encontro(&kit.repositories, &kit.ports, &owner, &bill)
                .await
                .unwrap()
        );
    }

    #[tokio::test]
    async fn a_closed_month_refuses_to_offset_a_bill_he_paid() {
        let kit = Kit::new();
        let (bill, debt) = bill_and_debt(&kit).await;
        kit.store.close_month(kit.company_id, today());

        let refused = register(&kit, &kit.owner(), request(&bill, &debt, 8_000)).await;

        assert!(matches!(refused, Err(UseCaseError::PeriodClosed { .. })));
        assert_eq!(open(&kit, &bill).await, 8_000);
    }

    #[tokio::test]
    async fn part_of_a_bill_he_paid_is_offset_and_the_rest_is_still_owed_to_him() {
        let kit = Kit::new();
        let (bill, debt) = bill_and_debt(&kit).await;

        register(&kit, &kit.owner(), request(&bill, &debt, 3_000))
            .await
            .unwrap();

        assert_eq!(open(&kit, &bill).await, 5_000);
        assert_eq!(open(&kit, &debt).await, 17_000);
        let (bill, debt) = (reread(&kit, &bill).await, reread(&kit, &debt).await);
        assert_eq!(bill.creditor_of(1), Some(kit.producer));
        let beyond = register(&kit, &kit.owner(), request(&bill, &debt, 5_001)).await;
        assert_eq!(code(beyond), "settlement_exceeds_installment");
        assert_eq!(open(&kit, &bill).await, 5_000);
    }

    #[tokio::test]
    async fn a_closed_month_refuses_to_undo_the_encontro_of_a_bill_he_paid() {
        let kit = Kit::new();
        let (bill, debt) = bill_and_debt(&kit).await;
        let saved = register(&kit, &kit.owner(), request(&bill, &debt, 8_000))
            .await
            .unwrap();
        kit.store.close_month(kit.company_id, today());

        let refused = reverse(&kit, &kit.owner(), saved.offset.id(), &bill).await;

        assert!(matches!(refused, Err(UseCaseError::PeriodClosed { .. })));
        assert_eq!(open(&kit, &bill).await, 0);
        assert_eq!(open(&kit, &debt).await, 12_000);
    }

    #[tokio::test]
    async fn an_api_key_never_offsets_a_bill_he_paid_nor_undoes_it() {
        let kit = Kit::new();
        let (bill, debt) = bill_and_debt(&kit).await;
        let key = Actor::integration(
            Some(Uuid::now_v7()),
            Uuid::now_v7(),
            kit.company_id,
            BTreeSet::from([
                "title:read".to_string(),
                "settlement:create".to_string(),
                "settlement:delete".to_string(),
            ]),
        );

        let offset = register(&kit, &key, request(&bill, &debt, 8_000)).await;
        let listed = candidates(&kit, &key, &bill).await;
        let saved = register(&kit, &kit.owner(), request(&bill, &debt, 8_000))
            .await
            .unwrap();
        let undone = reverse(&kit, &key, saved.offset.id(), &bill).await;

        assert!(offset.is_err());
        assert!(listed.is_err());
        assert!(undone.is_err());
        assert_eq!(open(&kit, &bill).await, 0);
    }

    #[tokio::test]
    async fn a_purchase_and_a_sale_under_a_live_encontro_are_not_undone() {
        let sale_kit = Kit::new();
        let purchase_kit = Kit::new();
        let sale = sale_kit.sale(sale_kit.producer, 100, "2026-03-10T15:00:00Z");
        let purchase_id = Uuid::now_v7();
        let of = |kit: &Kit, kind, origin| {
            let category = match kind {
                TitleKind::Payable => kit.expense(),
                TitleKind::Receivable => kit.income(),
            };
            let linked = Title::new(TitleDraft {
                company_id: kit.company_id,
                kind,
                partner_id: Some(kit.producer),
                description: "Conta da operação",
                category_id: category.id(),
                origin,
                installments: vec![InstallmentDraft {
                    due_on: today(),
                    amount: 100_000,
                }],
            })
            .unwrap();
            kit.store_title(&linked);
            linked
        };
        let sold = of(
            &sale_kit,
            TitleKind::Receivable,
            TitleOrigin::Sale(sale.id()),
        );
        let owed = title(&sale_kit, TitleKind::Payable, sale_kit.producer, 100_000);
        let due = title(
            &purchase_kit,
            TitleKind::Receivable,
            purchase_kit.producer,
            100_000,
        );
        let bought = of(
            &purchase_kit,
            TitleKind::Payable,
            TitleOrigin::Purchase(purchase_id),
        );

        for (kit, payable, receivable, targets) in [
            (
                &sale_kit,
                &owed,
                &sold,
                UndoTargets {
                    movement_ids: vec![sale.movement_id()],
                    ..UndoTargets::default()
                },
            ),
            (
                &purchase_kit,
                &bought,
                &due,
                UndoTargets {
                    purchase_ids: vec![purchase_id],
                    ..UndoTargets::default()
                },
            ),
        ] {
            register(kit, &kit.owner(), request(payable, receivable, 1_000))
                .await
                .unwrap();

            let refused = check_undo(
                &kit.repositories,
                &*kit.fiscal_notes,
                &kit.owner(),
                &targets,
            )
            .await;

            assert!(matches!(
                refused,
                Err(UseCaseError::Detailed(refusal))
                    if refusal.message.ends_with(ENCONTRO_LIVE)
            ));
        }
    }
}
