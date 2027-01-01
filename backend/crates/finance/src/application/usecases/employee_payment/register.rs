use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde_json::{Value, json};
use shared_kernel::events::{ActionPerformed, EventEnvelope, ScheduledSalaryReplacedByManual};
use shared_kernel::idempotency::{Attempt, Outcome, RequestKey, once};
use shared_kernel::value_objects::PartnerType;
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::advance_carry::{ADVANCE_CARRY_ACTIVE, count_again, saved};
use super::salary_advances::{Recompute, deducted_from, open_title, recompute};
use super::salary_month::{ROUNDS, contention, month_changed};
use super::{employee_payment_json, label_ids};
use crate::application::repositories::traits::unit_of_work::{Changes, SalaryMonthGuard, Stored};
use crate::application::usecases::card::used::with_card;
use crate::application::usecases::commercial::{
    GeneratedTitle, PaidFromInput, generated, settle_paid,
};
use crate::application::usecases::not_charged::token::PreviewKey;
use crate::application::usecases::period_lock;
use crate::application::usecases::settlement::card_race;
use crate::application::usecases::{
    Labels, Ports, Repositories, attempt_of, brl, conflict, invalid, load_labels, record_removed,
    rule,
};
use crate::enterprise::entities::employee_payment::{
    EmployeePayment, EmployeePaymentDraft, EmployeePaymentOrigin,
};
use crate::enterprise::entities::title::{InstallmentDraft, Title};
use crate::enterprise::value_objects::calendar::{format_month, parse_month};
use crate::enterprise::value_objects::employee_payment_kind::EmployeePaymentKind;
use crate::enterprise::value_objects::employee_payment_status::EmployeePaymentStatus;
use crate::enterprise::value_objects::paid_days::PaidDays;
use crate::enterprise::value_objects::period_touch::PeriodTouch;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

pub struct RegisterEmployeePaymentRequest {
    pub employee_id: Uuid,
    pub kind: Option<String>,
    pub reference_month: Option<String>,
    pub amount: i64,
    pub days: Option<Decimal>,
    pub category_id: Uuid,
    pub notes: Option<String>,
    pub due_on: Option<NaiveDate>,
    pub paid_from: Option<PaidFromInput>,
    pub retry: Option<RequestKey>,
}

pub struct RegisterEmployeePaymentResponse {
    pub data: EmployeePayment,
    pub labels: Labels,
    pub salary_duplicate: Option<SalaryDuplicate>,
    /// The payment an earlier request with the same key saved; this one saved nothing.
    pub replayed: bool,
}

/// What a manual Salário did to the automatic launches of its month (ADR 0015 C1-S1b, AC-35).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SalaryDuplicateOutcome {
    /// At least one launch with no settlement at all was canceled.
    Canceled,
    /// Every launch of the month has a settlement: nothing changed.
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SalaryDuplicate {
    pub reference_month: NaiveDate,
    pub outcome: SalaryDuplicateOutcome,
    pub canceled_payment_ids: Vec<Uuid>,
}

/// ADR 0015 Delta A.6: the canceled payments' ids only for a caller who may read employee
/// payments; the outcome and the month for whoever registers.
fn visible_to(actor: &Actor, duplicate: SalaryDuplicate) -> SalaryDuplicate {
    if actor.has("employee_payment:read") {
        duplicate
    } else {
        SalaryDuplicate {
            canceled_payment_ids: Vec::new(),
            ..duplicate
        }
    }
}

/// The amounts only for a caller who may read employee payments. The others are asked whatever the
/// amount, so that no attempt tells them the salary.
fn smaller_salary(actor: &Actor, automatic: i64, manual: i64) -> UseCaseError {
    let message = if actor.has("employee_payment:read") {
        format!(
            "O automático de {} será cancelado e {} deixam de aparecer em Contas a pagar.",
            brl(automatic),
            brl(automatic - manual)
        )
    } else {
        "O salário lançado automaticamente deste mês será cancelado. Se ele for maior, a diferença \
         deixa de aparecer em Contas a pagar."
            .to_string()
    };
    rule("salary_smaller_than_automatic", &message)
}

/// The amounts only for a caller who may read employee payments, as in `smaller_salary`.
fn month_already_paid(actor: &Actor, month: NaiveDate, paid: i64, open: i64) -> UseCaseError {
    let state = if !actor.has("employee_payment:read") {
        "já tem pagamento".to_string()
    } else if open == 0 {
        format!("já foi pago: {}", brl(paid))
    } else {
        format!("já tem {} pagos e {} em aberto", brl(paid), brl(open))
    };
    rule(
        "salary_month_already_paid",
        &format!(
            "O salário de {} {state}. Este pagamento seria mais um salário do mesmo mês.",
            format_month(month)
        ),
    )
}

pub struct RegisterEmployeePaymentUseCase {
    repositories: Repositories,
    ports: Ports,
    confirm_smaller_salary: bool,
    carry_advances: bool,
    month_seen: Option<String>,
    key: Option<PreviewKey>,
}

impl RegisterEmployeePaymentUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
            confirm_smaller_salary: false,
            carry_advances: ADVANCE_CARRY_ACTIVE,
            month_seen: None,
            key: None,
        }
    }

    /// As the release that turns [`ADVANCE_CARRY_ACTIVE`] on.
    #[cfg(test)]
    pub fn carrying_advances(mut self) -> Self {
        self.carry_advances = true;
        self
    }

    /// FOL-P13: a Salário smaller than the automatic one it cancels is saved only when the person
    /// was told how much leaves the payables and confirmed it. So is one more Salário of a month
    /// whose automatic one has any payment (#183, AC-18).
    pub fn confirming_smaller_salary(mut self, confirmed: bool) -> Self {
        self.confirm_smaller_salary = confirmed;
        self
    }

    /// `month_seen` is the one `MonthSalaryUseCase` answered: a Salário is refused when its month is
    /// no longer that. Without it nothing is compared.
    pub fn seeing_month(mut self, month_seen: Option<String>, key: Option<PreviewKey>) -> Self {
        self.month_seen = month_seen;
        self.key = key;
        self
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterEmployeePaymentRequest,
    ) -> Result<RegisterEmployeePaymentResponse, UseCaseError> {
        actor.require("employee_payment:create")?;
        let attempt = attempt_of(actor, request.retry.as_ref())?;

        let outcome = once(
            attempt.as_ref(),
            |attempt| self.repositories.write_idempotency.find(attempt),
            self.save(actor, &request, attempt.as_ref()),
        )
        .await?;
        match outcome {
            Outcome::Saved(response) => Ok(response),
            Outcome::Replayed(id) => {
                let payment = self
                    .repositories
                    .employee_payments
                    .find(actor.company_id(), id)
                    .await?
                    .filter(|payment| payment.status() == EmployeePaymentStatus::Registered)
                    .ok_or_else(record_removed)?;
                let duplicate = self.standing_duplicate(actor, &payment).await?;
                self.respond(actor, payment, duplicate, true).await
            }
        }
    }

    /// The warning a replay repeats: an automatic launch still stands beside this Salário.
    async fn standing_duplicate(
        &self,
        actor: &Actor,
        payment: &EmployeePayment,
    ) -> Result<Option<SalaryDuplicate>, UseCaseError> {
        if payment.kind() != EmployeePaymentKind::Salary || !actor.has("employee_payment:read") {
            return Ok(None);
        }
        let stands = self
            .repositories
            .employee_payments
            .registered_salary_month(
                actor.company_id(),
                payment.employee_id(),
                payment.reference_month(),
            )
            .await?
            .iter()
            .any(|stored| matches!(stored.origin(), EmployeePaymentOrigin::ScheduledSalary(_)));
        Ok(stands.then(|| SalaryDuplicate {
            reference_month: payment.reference_month(),
            outcome: SalaryDuplicateOutcome::Warning,
            canceled_payment_ids: Vec::new(),
        }))
    }

    async fn save(
        &self,
        actor: &Actor,
        request: &RegisterEmployeePaymentRequest,
        attempt: Option<&Attempt>,
    ) -> Result<RegisterEmployeePaymentResponse, UseCaseError> {
        capped_money("amount", request.amount)?;

        let kind: EmployeePaymentKind = request
            .kind
            .as_deref()
            .filter(|kind| !kind.is_empty())
            .ok_or_else(|| invalid("kind", "Informe o tipo do pagamento."))?
            .parse()?;
        let reference_month = request
            .reference_month
            .as_deref()
            .filter(|month| !month.is_empty())
            .ok_or_else(|| invalid("reference_month", "Informe o mês de referência."))
            .and_then(|month| Ok(parse_month("reference_month", month)?))?;
        let due_on = match (request.due_on, request.paid_from) {
            (Some(due_on), None) => due_on,
            (None, Some(paid_from)) => paid_from.settled_on,
            _ => {
                return Err(invalid(
                    "due_on",
                    "Informe o vencimento ou a conta de onde já foi pago, um dos dois.",
                ));
            }
        };
        let mut payment = EmployeePayment::new(EmployeePaymentDraft {
            company_id: actor.company_id(),
            employee_id: request.employee_id,
            kind,
            reference_month,
            amount: request.amount,
            days: request.days.map(PaidDays::from_days).transpose()?,
            due_on,
            category_id: request.category_id,
            notes: request.notes.as_deref(),
            origin: EmployeePaymentOrigin::Manual,
        })?;

        let types = self
            .ports
            .partners
            .types(actor.company_id(), &[payment.employee_id()])
            .await?;
        let types = types
            .get(&payment.employee_id())
            .ok_or(UseCaseError::NotFound("partner"))?;
        if !types.contains(&PartnerType::Employee) {
            return Err(rule(
                "partner_not_employee",
                "Esta pessoa não está cadastrada como funcionário.",
            ));
        }
        let category = self
            .repositories
            .categories
            .find(actor.company_id(), payment.category_id())
            .await?
            .ok_or(UseCaseError::NotFound("category"))?;
        TitleKind::Payable.check_category(category.kind())?;

        let mut title = generated(GeneratedTitle {
            company_id: actor.company_id(),
            kind: TitleKind::Payable,
            partner_id: payment.employee_id(),
            description: &payment.describe(),
            category_id: category.id(),
            origin: TitleOrigin::EmployeePayment(payment.id()),
            installments: vec![InstallmentDraft {
                due_on: payment.due_on(),
                amount: payment.amount(),
            }],
        })?;
        let mut changes = Changes::default();
        let mut paid_card = Value::Null;
        if let Some(paid_from) = request.paid_from {
            paid_card =
                settle_paid(&self.repositories, &mut title, paid_from, &mut changes).await?;
        }
        changes.periods.push(PeriodTouch::month(
            payment.company_id(),
            payment.reference_month(),
        ));
        changes.periods.extend(period_lock::due_months(&title));
        let mut after = employee_payment_json(&payment);
        after["title_id"] = json!(title.id());
        after["paid"] = json!(request.paid_from.is_some());
        with_card(&mut after, paid_card);
        changes.actions.push(
            ActionPerformed::new(
                actor,
                "finance.employee_payment.register",
                "employee_payment",
                payment.id(),
            )
            .after(after)
            .personal_fields(["/notes", "/amount"])
            .read_permission("employee_payment:read")
            .subject_ids([payment.employee_id()]),
        );
        changes.idempotency = attempt.map(|attempt| (attempt.clone(), payment.id()));
        changes.titles.push(Stored::New(title));
        let mut salary_duplicate = None;
        match payment.kind() {
            EmployeePaymentKind::Salary => {
                changes.employee_payments.push(Stored::New(payment.clone()));
                salary_duplicate = self
                    .commit_replacing(actor, &payment, changes)
                    .await
                    .map_err(card_race)?
                    .map(|duplicate| visible_to(actor, duplicate));
            }
            EmployeePaymentKind::Advance => {
                payment = self
                    .commit_deducting(actor, payment, changes)
                    .await
                    .map_err(card_race)?;
            }
            _ => {
                changes.employee_payments.push(Stored::New(payment.clone()));
                period_lock::commit(&self.repositories, changes)
                    .await
                    .map_err(card_race)?;
            }
        }

        self.respond(actor, payment, salary_duplicate, false).await
    }

    async fn respond(
        &self,
        actor: &Actor,
        payment: EmployeePayment,
        salary_duplicate: Option<SalaryDuplicate>,
        replayed: bool,
    ) -> Result<RegisterEmployeePaymentResponse, UseCaseError> {
        let mut ids = label_ids(std::iter::once(&payment));
        if replayed && !actor.has("employee_payment:read") {
            ids.titles.clear();
        }
        let labels = load_labels(&self.repositories, &self.ports, actor.company_id(), ids).await?;
        Ok(RegisterEmployeePaymentResponse {
            data: payment,
            labels,
            salary_duplicate,
            replayed,
        })
    }

    /// Commits a manual Salário under its month's guard, deciding again (at most `ROUNDS` times)
    /// when the month changed before the unit of work locked it.
    async fn commit_replacing(
        &self,
        actor: &Actor,
        manual: &EmployeePayment,
        base: Changes,
    ) -> Result<Option<SalaryDuplicate>, UseCaseError> {
        for _ in 0..ROUNDS {
            let mut changes = base.clone();
            let duplicate = self.replace(actor, manual, &mut changes).await?;
            count_again(
                &self.repositories,
                actor,
                manual.employee_id(),
                &mut changes,
            )
            .await?;
            match period_lock::commit(&self.repositories, changes).await {
                Ok(_) => return Ok(duplicate),
                Err(error) => {
                    if !month_changed(&error) {
                        return Err(error);
                    }
                }
            }
        }
        Err(contention())
    }

    /// Commits an advance under its month's guard, as `commit_replacing`, off the month's
    /// automatic salary when there is one with no settlement.
    async fn commit_deducting(
        &self,
        actor: &Actor,
        advance: EmployeePayment,
        base: Changes,
    ) -> Result<EmployeePayment, UseCaseError> {
        let advance = if self.carry_advances {
            advance.going_on()
        } else {
            advance
        };
        for _ in 0..ROUNDS {
            let mut changes = base.clone();
            let advance = self.deduct(actor, advance.clone(), &mut changes).await?;
            changes.employee_payments.push(Stored::New(advance.clone()));
            count_again(
                &self.repositories,
                actor,
                advance.employee_id(),
                &mut changes,
            )
            .await?;
            let advance = saved(&changes, advance);
            match period_lock::commit(&self.repositories, changes).await {
                Ok(_) => return Ok(advance),
                Err(error) if month_changed(&error) => {}
                Err(error) => return Err(error),
            }
        }
        Err(contention())
    }

    /// FOL F1: the advance comes off the salary in its own commit. Before the launch, or with the
    /// salary already paid in any part, it is only recorded. One that goes on to other months is
    /// left to `count_again`.
    async fn deduct(
        &self,
        actor: &Actor,
        advance: EmployeePayment,
        changes: &mut Changes,
    ) -> Result<EmployeePayment, UseCaseError> {
        let company_id = actor.company_id();
        let month = self
            .repositories
            .employee_payments
            .registered_salary_month(company_id, advance.employee_id(), advance.reference_month())
            .await?;
        changes.salary_month = Some(SalaryMonthGuard::new(
            company_id,
            advance.employee_id(),
            advance.reference_month(),
            &month,
        ));
        if advance.goes_on() {
            return Ok(advance);
        }
        for salary in month.iter().filter(|payment| payment.is_scheduled_salary()) {
            let Some(title) = open_title(&self.repositories, salary).await? else {
                continue;
            };
            changes.periods.extend(period_lock::due_months(&title));
            let cause = json!({ "advance_ids": [advance.id()] });
            let recorded = recompute(
                actor,
                Recompute {
                    salary,
                    title,
                    gross: salary.gross(),
                    advances: deducted_from(&month, salary.id()),
                    added: Some(advance.clone()),
                    lines: None,
                    cause,
                },
                changes,
            )?;
            return Ok(recorded.unwrap_or(advance));
        }
        Ok(advance)
    }

    /// AC-35: every registered automatic launch of the month with no settlement at all is
    /// canceled in the manual payment's own commit, with the clerk as actor; one with any
    /// settlement stays, and the manual one is saved beside it only when confirmed.
    async fn replace(
        &self,
        actor: &Actor,
        manual: &EmployeePayment,
        changes: &mut Changes,
    ) -> Result<Option<SalaryDuplicate>, UseCaseError> {
        let company_id = actor.company_id();
        let registered = self
            .repositories
            .employee_payments
            .registered_salary_month(company_id, manual.employee_id(), manual.reference_month())
            .await?;
        let guard = SalaryMonthGuard::new(
            company_id,
            manual.employee_id(),
            manual.reference_month(),
            &registered,
        );
        let changed = self.month_seen.as_ref().is_some_and(|seen| {
            !self
                .key
                .as_ref()
                .is_some_and(|key| key.is_month(seen, &guard))
        });
        changes.salary_month = Some(guard);
        if changed {
            period_lock::check(&self.repositories, changes).await?;
            return Err(conflict(
                "salary_month_changed",
                "Os vales ou o salário deste mês mudaram depois que você abriu esta tela. Confira o \
                 mês de novo antes de salvar.",
            ));
        }
        let mut found = false;
        let mut canceled = Vec::new();
        let mut canceled_amount = 0;
        let (mut paid, mut open) = (0, 0);
        for stored in registered {
            let EmployeePaymentOrigin::ScheduledSalary(launch_id) = stored.origin() else {
                continue;
            };
            found = true;
            let titles = self
                .repositories
                .titles
                .by_origins(company_id, &[TitleOrigin::EmployeePayment(stored.id())])
                .await?;
            if titles.iter().any(Title::has_settlements) {
                paid += titles.iter().map(Title::settled).sum::<i64>();
                open += titles.iter().map(Title::open_amount).sum::<i64>();
                continue;
            }
            let mut payment = stored.clone();
            payment.cancel()?;
            let mut after = employee_payment_json(&payment);
            after["reason"] = json!("replaced_by_manual");
            after["manual_payment_id"] = json!(manual.id());
            changes.actions.push(
                ActionPerformed::new(
                    actor,
                    "finance.employee_payment.cancel",
                    "employee_payment",
                    payment.id(),
                )
                .before(employee_payment_json(&stored))
                .after(after)
                .personal_fields(["/notes", "/amount"])
                .read_permission("employee_payment:read")
                .subject_ids([payment.employee_id()]),
            );
            for mut title in titles {
                changes.periods.extend(period_lock::due_months(&title));
                title.remove();
                changes.titles.push(Stored::Changed(title));
            }
            changes.events.push(EventEnvelope::new(
                actor,
                &ScheduledSalaryReplacedByManual {
                    company_id,
                    launch_id,
                    employee_payment_id: payment.id(),
                    manual_payment_id: manual.id(),
                },
            ));
            canceled.push(payment.id());
            canceled_amount += payment.amount();
            changes.employee_payments.push(Stored::Changed(payment));
        }
        let smaller = canceled_amount > manual.amount()
            || (!canceled.is_empty() && !actor.has("employee_payment:read"));
        if (paid > 0 || smaller) && !self.confirm_smaller_salary {
            period_lock::check(&self.repositories, changes).await?;
            return Err(if paid > 0 {
                month_already_paid(actor, manual.reference_month(), paid, open)
            } else {
                smaller_salary(actor, canceled_amount, manual.amount())
            });
        }
        Ok(found.then(|| SalaryDuplicate {
            reference_month: manual.reference_month(),
            outcome: if canceled.is_empty() {
                SalaryDuplicateOutcome::Warning
            } else {
                SalaryDuplicateOutcome::Canceled
            },
            canceled_payment_ids: canceled,
        }))
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, assert_typed_text_is_personal, date};
    use crate::enterprise::value_objects::cash_direction::CashDirection;
    use crate::enterprise::value_objects::installment_status::InstallmentStatus;

    fn request(kit: &Kit, employee_id: Uuid) -> RegisterEmployeePaymentRequest {
        RegisterEmployeePaymentRequest {
            retry: None,
            employee_id,
            kind: Some("salary".to_string()),
            reference_month: Some("2026-09".to_string()),
            amount: 250_000,
            days: None,
            category_id: kit.category("Salários").id(),
            notes: Some("Pago no balcão".to_string()),
            due_on: Some(date("2026-10-05")),
            paid_from: None,
        }
    }

    async fn register(
        kit: &Kit,
        request: RegisterEmployeePaymentRequest,
    ) -> Result<EmployeePayment, UseCaseError> {
        RegisterEmployeePaymentUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), request)
            .await
            .map(|response| response.data)
    }

    fn invalid_on(result: Result<EmployeePayment, UseCaseError>) -> &'static str {
        match result {
            Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) => field,
            other => panic!("{:?}", other.map(|payment| payment.id())),
        }
    }

    #[tokio::test]
    async fn records_the_payment_and_its_payable_to_the_employee() {
        let kit = Kit::new();
        let jose = kit.employee("José");

        let payment = register(&kit, request(&kit, jose)).await.unwrap();

        let title = &kit.store.titles()[0];
        assert_eq!(title.origin(), TitleOrigin::EmployeePayment(payment.id()));
        assert_eq!(title.kind(), TitleKind::Payable);
        assert_eq!(title.partner_id(), Some(jose));
        assert_eq!(title.amount(), 250_000);
        assert_eq!(title.description(), "Salário 09/2026");
        assert_eq!(title.category_id(), kit.category("Salários").id());
        assert_eq!(title.installments()[0].due_on(), date("2026-10-05"));
        assert_eq!(title.status(), InstallmentStatus::Open);
        assert_eq!(kit.store.state().employee_payments.len(), 1);
    }

    #[tokio::test]
    async fn a_payment_already_made_is_settled_from_the_account() {
        let kit = Kit::new();
        let jose = kit.employee("José");
        let account = kit.bank_account("Banco do Brasil", 0);

        register(
            &kit,
            RegisterEmployeePaymentRequest {
                retry: None,
                due_on: None,
                paid_from: Some(PaidFromInput {
                    card_id: None,
                    installments: None,
                    account_id: account.id(),
                    settled_on: date("2026-10-05"),
                }),
                ..request(&kit, jose)
            },
        )
        .await
        .unwrap();

        let state = kit.store.state();
        assert_eq!(state.titles[0].status(), InstallmentStatus::Settled);
        assert_eq!(
            state.titles[0].installments()[0].due_on(),
            date("2026-10-05")
        );
        assert_eq!(state.settlements.len(), 1);
        assert_eq!(state.transactions.len(), 1);
        assert_eq!(state.transactions[0].direction(), CashDirection::Out);
        assert_eq!(state.transactions[0].amount(), 250_000);
        assert_eq!(state.transactions[0].account_id(), account.id());
    }

    #[tokio::test]
    async fn a_daily_wage_carries_its_days_in_the_payable() {
        let kit = Kit::new();
        let antonio = kit.employee("Antônio");
        let cash = kit.account("Caixa", 0);

        let payment = register(
            &kit,
            RegisterEmployeePaymentRequest {
                retry: None,
                kind: Some("daily_wage".to_string()),
                amount: 45_000,
                days: Some(Decimal::new(45, 1)),
                due_on: None,
                paid_from: Some(PaidFromInput {
                    card_id: None,
                    installments: None,
                    account_id: cash.id(),
                    settled_on: date("2026-09-12"),
                }),
                ..request(&kit, antonio)
            },
        )
        .await
        .unwrap();

        assert_eq!(payment.days().unwrap().days(), Decimal::new(45, 1));
        let title = &kit.store.titles()[0];
        assert_eq!(title.description(), "Diárias 09/2026 (4,5 dias)");
        assert_eq!(title.status(), InstallmentStatus::Settled);
    }

    #[tokio::test]
    async fn days_are_only_for_a_daily_wage_in_halves() {
        let kit = Kit::new();
        let antonio = kit.employee("Antônio");
        let daily = |days: Option<Decimal>| RegisterEmployeePaymentRequest {
            retry: None,
            kind: Some("daily_wage".to_string()),
            days,
            ..request(&kit, antonio)
        };

        assert_eq!(invalid_on(register(&kit, daily(None)).await), "days");
        assert_eq!(
            invalid_on(register(&kit, daily(Some(Decimal::new(43, 1)))).await),
            "days"
        );
        assert_eq!(
            invalid_on(
                register(
                    &kit,
                    RegisterEmployeePaymentRequest {
                        retry: None,
                        days: Some(Decimal::TWO),
                        ..request(&kit, antonio)
                    }
                )
                .await
            ),
            "days"
        );
        assert!(kit.store.titles().is_empty());
    }

    #[tokio::test]
    async fn the_amount_kind_month_and_one_way_to_pay_are_required() {
        let kit = Kit::new();
        let jose = kit.employee("José");
        let account = kit.account("Caixa", 0);

        for (expected, request) in [
            (
                "amount",
                RegisterEmployeePaymentRequest {
                    retry: None,
                    amount: 0,
                    ..request(&kit, jose)
                },
            ),
            (
                "kind",
                RegisterEmployeePaymentRequest {
                    retry: None,
                    kind: None,
                    ..request(&kit, jose)
                },
            ),
            (
                "kind",
                RegisterEmployeePaymentRequest {
                    retry: None,
                    kind: Some("payroll".to_string()),
                    ..request(&kit, jose)
                },
            ),
            (
                "reference_month",
                RegisterEmployeePaymentRequest {
                    retry: None,
                    reference_month: None,
                    ..request(&kit, jose)
                },
            ),
            (
                "reference_month",
                RegisterEmployeePaymentRequest {
                    retry: None,
                    reference_month: Some("09/2026".to_string()),
                    ..request(&kit, jose)
                },
            ),
            (
                "due_on",
                RegisterEmployeePaymentRequest {
                    retry: None,
                    due_on: None,
                    ..request(&kit, jose)
                },
            ),
            (
                "due_on",
                RegisterEmployeePaymentRequest {
                    retry: None,
                    paid_from: Some(PaidFromInput {
                        card_id: None,
                        installments: None,
                        account_id: account.id(),
                        settled_on: date("2026-10-05"),
                    }),
                    ..request(&kit, jose)
                },
            ),
        ] {
            assert_eq!(invalid_on(register(&kit, request).await), expected);
        }
        assert!(kit.store.titles().is_empty());
    }

    #[tokio::test]
    async fn an_income_category_is_refused() {
        let kit = Kit::new();
        let jose = kit.employee("José");

        assert!(matches!(
            register(
                &kit,
                RegisterEmployeePaymentRequest {
                    retry: None,
                    category_id: kit.income().id(),
                    ..request(&kit, jose)
                }
            )
            .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "category_kind_mismatch",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn only_a_partner_of_type_employee_of_the_company_is_paid() {
        let kit = Kit::new();

        assert!(matches!(
            register(&kit, request(&kit, kit.supplier)).await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "partner_not_employee",
                ..
            }))
        ));
        assert!(matches!(
            register(&kit, request(&kit, Uuid::now_v7())).await,
            Err(UseCaseError::NotFound("partner"))
        ));
        assert!(kit.store.titles().is_empty());
    }

    #[tokio::test]
    async fn requires_employee_payment_create() {
        let kit = Kit::new();
        let jose = kit.employee("José");

        assert!(matches!(
            RegisterEmployeePaymentUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.member(&["employee_payment:read", "title:create"]),
                    request(&kit, jose)
                )
                .await,
            Err(UseCaseError::Forbidden("employee_payment:create"))
        ));
    }

    #[tokio::test]
    async fn the_audit_marks_the_notes_and_names_the_employee() {
        let kit = Kit::new();
        let jose = kit.employee("José");

        register(&kit, request(&kit, jose)).await.unwrap();

        let action = kit
            .store
            .actions()
            .into_iter()
            .find(|action| action.action == "finance.employee_payment.register")
            .unwrap();
        assert_typed_text_is_personal(&action, &["Pago no balcão"]);
        assert_eq!(action.subject_ids, [jose]);
    }
}
