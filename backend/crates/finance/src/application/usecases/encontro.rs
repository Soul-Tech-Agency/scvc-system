//! "Encontro de contas" (ADR 0048 D2): a payable and a receivable of one partner of one company
//! settle each other, with no account and no transaction.
use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::idempotency::{Attempt, Outcome, RequestKey, once};
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::title_repository::TitleAuthor;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::document::sees_payroll;
use crate::application::usecases::not_charged::{issued_on, offset_summary, title_summary};
use crate::application::usecases::paid_by_other::is_payroll;
use crate::application::usecases::period_lock::{self, check_month};
use crate::application::usecases::settlement::settlement_json;
use crate::application::usecases::{
    Ports, Repositories, attempt_of, invalid, record_removed, require_system, rule,
};
use crate::enterprise::entities::offset::{EncontroDraft, Offset};
use crate::enterprise::entities::title::{Title, title_has_reimbursement};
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
        if title.is_reimbursed() {
            return Err(title_has_reimbursement().into());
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

    /// ADR 0048 D4.2: who isn't an owner doesn't offset a payable he, an integration or nobody
    /// known created at or after the partner's debt.
    async fn check_author(
        &self,
        actor: &Actor,
        user_id: Uuid,
        payable: &Title,
        receivable: &Title,
    ) -> Result<(), UseCaseError> {
        if actor.is_owner() || payable.created_at() < receivable.created_at() {
            return Ok(());
        }
        let author = self
            .repositories
            .titles
            .author(actor.company_id(), payable.id())
            .await?;
        match author {
            None => Err(owner_because(UNKNOWN_AUTHOR)),
            Some(TitleAuthor::Integration) => Err(owner_because(INTEGRATION_PAYABLE)),
            Some(TitleAuthor::User(id) | TitleAuthor::Assistant(id)) if id == user_id => {
                Err(owner_because(OWN_PAYABLE))
            }
            Some(_) => Ok(()),
        }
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
        if payable.kind() != TitleKind::Payable || receivable.kind() != TitleKind::Receivable {
            return Err(rule("encontro_title_kinds", TITLE_KINDS));
        }
        self.check_allowed(actor, &payable).await?;
        self.check_allowed(actor, &receivable).await?;
        let partner_id = match (payable.partner_id(), receivable.partner_id()) {
            (Some(one), Some(other)) if one == other => one,
            _ => return Err(rule("encontro_partner_mismatch", PARTNER_MISMATCH)),
        };
        if !self.ports.partners.exists(company_id, partner_id).await? {
            return Err(rule("encontro_partner_purged", PARTNER_PURGED));
        }
        let settings = self.repositories.settings.get(company_id).await?;
        check_shareholder(actor, settings.shareholder_ids().contains(&partner_id))?;
        self.check_author(actor, user_id, &payable, &receivable)
            .await?;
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
            .subject_ids(Some(partner_id));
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
        let (payable, partner_id) = self.side(actor, offset_id, request.payable).await?;
        let (receivable, _) = self.side(actor, offset_id, request.receivable).await?;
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

/// ADR 0048 D9.1: a partner who asks to be forgotten keeps his encontros, without the texts.
pub struct ForgetEncontroReasonsUseCase {
    repositories: Repositories,
}

impl ForgetEncontroReasonsUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        partner_id: Uuid,
        inbox: InboxEntry,
    ) -> Result<(), UseCaseError> {
        require_system(actor)?;
        let company_id = actor.company_id();
        let action = ActionPerformed::new(actor, "finance.partner_purged", "partner", partner_id)
            .subject_ids(Some(partner_id));
        let mut changes = Changes::audited(action);
        changes.inbox = Some(inbox);
        changes.forgotten_encontros = Some((company_id, partner_id));
        self.repositories.unit_of_work.commit(changes).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use chrono::Duration;
    use shared_kernel::{DomainError, PeriodScope};

    use super::*;
    use crate::application::usecases::fixtures::{
        Kit, assert_typed_text_sits_on_personal_paths, owner,
    };
    use crate::application::usecases::not_charged::origin_guard::{ENCONTRO_LIVE, settled_refusal};
    use crate::application::usecases::not_charged::reverse::{
        ReverseOffsetRequest, ReverseOffsetUseCase,
    };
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
}
