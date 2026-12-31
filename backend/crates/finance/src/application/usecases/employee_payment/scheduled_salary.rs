//! The two halves of ADR 0015 on the `finance` side: launching a month of an employee's
//! scheduled salary when `staff` asks for it, and withdrawing it when `staff` takes it back.
//! Both run as `System` in the event's company, are idempotent on `(company_id, launch_id)`,
//! and answer with an event committed together with the inbox entry.

use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::events::{
    ActionPerformed, EventEnvelope, InboxEntry, ScheduledSalaryAmountChangeRefused,
    ScheduledSalaryAmountChanged, ScheduledSalaryCancelRefused, ScheduledSalaryCanceled,
    ScheduledSalaryRegistered, ScheduledSalaryRejected,
};
use shared_kernel::value_objects::{PartnerType, capped_money};
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::advance_carry::{count_again, saved};
use super::employee_payment_json;
use super::salary_advances::{Recompute, deducted_from, lines_json, recompute, undeducted};
use super::salary_month::{ROUNDS, contention, month_changed};
use crate::application::repositories::traits::unit_of_work::{
    Changes, RepeatingLinesGuard, SalaryMonthGuard, Stored,
};
use crate::application::usecases::commercial::{GeneratedTitle, generated};
use crate::application::usecases::period_lock::closed_months;
use crate::application::usecases::{Ports, Repositories, require_system, rule};
use crate::enterprise::entities::employee_payment::{
    EmployeePayment, EmployeePaymentDraft, EmployeePaymentOrigin,
};
use crate::enterprise::entities::repeating_salary_lines::RepeatingSalaryLines;
use crate::enterprise::entities::title::{InstallmentDraft, Title};
use crate::enterprise::value_objects::employee_payment_kind::EmployeePaymentKind;
use crate::enterprise::value_objects::period_touch::PeriodTouch;
use crate::enterprise::value_objects::salary_line::DEDUCTIONS_EXCEED;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

/// The code of a business refusal, from the set ADR 0015 gives `staff`: `partner_not_employee`,
/// `not_found` (the partner or the category, in the event's company), `category_kind_mismatch`,
/// `invalid` (any field), and `paid_by_hand` (ADR 0015 C1-S1b), `period_closed` (ADR 0045),
/// `another_salary_paid` or `other_record_salary`, all decided in `attempt`. Anything else (the
/// database, a port that failed) is transient and
/// returned so the outbox redelivers.
const PERIOD_CLOSED: &str = "period_closed";

async fn month_closed(
    repositories: &Repositories,
    payment: &EmployeePayment,
) -> Result<bool, UseCaseError> {
    let month = PeriodTouch::month(payment.company_id(), payment.reference_month()).month;
    let closed = closed_months(repositories, payment.company_id(), &[month]).await?;
    Ok(!closed.is_empty())
}

fn refusal_code(error: &UseCaseError) -> Option<String> {
    match error {
        UseCaseError::NotFound(_) => Some("not_found".to_string()),
        UseCaseError::Domain(DomainError::Rule { code, .. }) => Some((*code).to_string()),
        UseCaseError::Domain(DomainError::Invalid { .. }) => Some("invalid".to_string()),
        _ => None,
    }
}

#[derive(Clone)]
pub struct RegisterScheduledSalaryRequest {
    pub launch_id: Uuid,
    pub partner_id: Uuid,
    pub reference_month: NaiveDate,
    pub amount: i64,
    pub due_on: NaiveDate,
    pub category_id: Uuid,
    pub inbox: InboxEntry,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegisterScheduledSalaryOutcome {
    Registered {
        employee_payment_id: Uuid,
        title_id: Uuid,
    },
    Rejected {
        code: String,
    },
    /// The inbox already had this event.
    Duplicate,
}

pub struct RegisterScheduledSalaryUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl RegisterScheduledSalaryUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterScheduledSalaryRequest,
    ) -> Result<RegisterScheduledSalaryOutcome, UseCaseError> {
        require_system(actor)?;
        for _ in 0..ROUNDS {
            match self.attempt(actor, &request).await {
                Err(error) if month_changed(&error) => {}
                Err(UseCaseError::PeriodClosed { .. }) => {}
                outcome => return outcome,
            }
        }
        Err(contention())
    }

    /// One decision and its commit. A month that changed before the unit of work locked it
    /// (a manual Salário committed meanwhile) returns the salary-month conflict.
    async fn attempt(
        &self,
        actor: &Actor,
        request: &RegisterScheduledSalaryRequest,
    ) -> Result<RegisterScheduledSalaryOutcome, UseCaseError> {
        let company_id = actor.company_id();
        let launch_id = request.launch_id;

        let existing = self
            .repositories
            .employee_payments
            .find_scheduled_salary_payments(company_id, &[launch_id])
            .await?
            .into_iter()
            .next();
        let mut changes = Changes::received(request.inbox);
        let prepared = match existing {
            Some(payment) => self.existing(company_id, payment).await?,
            None => {
                self.plan(
                    company_id,
                    EmployeePaymentDraft {
                        company_id,
                        employee_id: request.partner_id,
                        kind: EmployeePaymentKind::Salary,
                        reference_month: request.reference_month,
                        amount: request.amount,
                        days: None,
                        due_on: request.due_on,
                        category_id: request.category_id,
                        notes: None,
                        origin: EmployeePaymentOrigin::ScheduledSalary(launch_id),
                    },
                    &mut changes,
                )
                .await?
            }
        };
        let outcome = match prepared {
            Prepared::Rejected { code } => {
                changes.actions.push(
                    ActionPerformed::new(
                        actor,
                        "finance.employee_payment.scheduled_salary_reject",
                        "scheduled_salary_launch",
                        launch_id,
                    )
                    .after(json!({ "launch_id": launch_id, "code": code })),
                );
                changes.events.push(EventEnvelope::new(
                    actor,
                    &ScheduledSalaryRejected {
                        company_id,
                        launch_id,
                        code: code.clone(),
                    },
                ));
                RegisterScheduledSalaryOutcome::Rejected { code }
            }
            Prepared::Answer {
                employee_payment_id,
                title_id,
            } => {
                changes.actions.push(
                    ActionPerformed::new(
                        actor,
                        "finance.employee_payment.scheduled_salary_answer",
                        "employee_payment",
                        employee_payment_id,
                    )
                    .after(json!({ "launch_id": launch_id, "title_id": title_id })),
                );
                answered(
                    &mut changes,
                    actor,
                    launch_id,
                    employee_payment_id,
                    title_id,
                );
                RegisterScheduledSalaryOutcome::Registered {
                    employee_payment_id,
                    title_id,
                }
            }
            Prepared::New {
                payment,
                title,
                deducted,
            } => {
                let (employee_payment_id, title_id) = (payment.id(), title.id());
                changes.actions.push(
                    ActionPerformed::new(
                        actor,
                        "finance.employee_payment.register",
                        "employee_payment",
                        employee_payment_id,
                    )
                    .after({
                        let mut after = employee_payment_json(&payment);
                        after["title_id"] = json!(title_id);
                        after["paid"] = json!(false);
                        after["origin"] = json!(payment.origin().kind().as_str());
                        after["origin_id"] = json!(launch_id);
                        if payment.gross_amount().is_some() {
                            after["gross_amount"] = json!(payment.gross());
                            after["lines"] = lines_json(payment.lines());
                        }
                        after
                    })
                    .personal_fields(if payment.gross_amount().is_some() {
                        vec!["/amount", "/gross_amount", "/lines"]
                    } else {
                        vec!["/amount"]
                    })
                    .read_permission("employee_payment:read")
                    .subject_ids([payment.employee_id()]),
                );
                answered(
                    &mut changes,
                    actor,
                    launch_id,
                    employee_payment_id,
                    title_id,
                );
                self.put(actor, *payment, *title, deducted, &mut changes)
                    .await?;
                RegisterScheduledSalaryOutcome::Registered {
                    employee_payment_id,
                    title_id,
                }
            }
        };
        if !self.repositories.unit_of_work.commit(changes).await? {
            return Ok(RegisterScheduledSalaryOutcome::Duplicate);
        }
        Ok(outcome)
    }

    /// What this salary would leave to pay if it were launched now, saving nothing; `None` when the
    /// launch would be refused.
    pub async fn left_to_pay(
        &self,
        actor: &Actor,
        draft: EmployeePaymentDraft<'_>,
    ) -> Result<Option<i64>, UseCaseError> {
        match self.would_leave(actor, draft).await {
            Err(error) if refusal_code(&error).is_some() => Ok(None),
            answer => answer,
        }
    }

    async fn would_leave(
        &self,
        actor: &Actor,
        draft: EmployeePaymentDraft<'_>,
    ) -> Result<Option<i64>, UseCaseError> {
        let mut changes = Changes::default();
        let planned = self.plan(actor.company_id(), draft, &mut changes).await?;
        let Prepared::New {
            payment,
            title,
            deducted,
        } = planned
        else {
            return Ok(None);
        };
        self.put(actor, (*payment).clone(), *title, deducted, &mut changes)
            .await?;
        Ok(Some(saved(&changes, *payment).amount()))
    }

    /// The payment, its payable and the advances taken off it.
    async fn put(
        &self,
        actor: &Actor,
        payment: EmployeePayment,
        title: Title,
        deducted: Vec<EmployeePayment>,
        changes: &mut Changes,
    ) -> Result<(), UseCaseError> {
        let employee_id = payment.employee_id();
        changes.employee_payments.push(Stored::New(payment));
        changes
            .employee_payments
            .extend(deducted.into_iter().map(Stored::Changed));
        changes.titles.push(Stored::New(title));
        count_again(&self.repositories, actor, employee_id, changes).await
    }

    /// Decides a month never launched: the refusal, or the payment with its lines and the advances
    /// it takes. `changes` gets what the commit checks again.
    async fn plan(
        &self,
        company_id: Uuid,
        draft: EmployeePaymentDraft<'_>,
        changes: &mut Changes,
    ) -> Result<Prepared, UseCaseError> {
        let (mut payment, mut title) = match self.prepare(company_id, draft).await {
            Ok(prepared) => prepared,
            Err(error) => {
                return match refusal_code(&error) {
                    Some(code) => Ok(Prepared::Rejected { code }),
                    None => Err(error),
                };
            }
        };
        let registered = self
            .repositories
            .employee_payments
            .registered_salary_month(company_id, payment.employee_id(), payment.reference_month())
            .await?;
        let guard = SalaryMonthGuard::new(
            company_id,
            payment.employee_id(),
            payment.reference_month(),
            &registered,
        );
        let refusal = if guard.manual_registered {
            Some("paid_by_hand")
        } else if month_closed(&self.repositories, &payment).await? {
            Some(PERIOD_CLOSED)
        } else if guard.scheduled.is_empty() {
            None
        } else if self.another_paid(company_id, &guard).await? {
            Some("another_salary_paid")
        } else {
            Some("other_record_salary")
        };
        changes.salary_month = Some(guard);
        if let Some(code) = refusal {
            return Ok(Prepared::Rejected {
                code: code.to_string(),
            });
        }
        changes
            .periods
            .push(PeriodTouch::month(company_id, payment.reference_month()));
        let mut deducted = undeducted(&registered);
        let gross = payment.amount();
        let repeating = self
            .repositories
            .employee_payments
            .repeating_salary_lines(company_id, payment.employee_id())
            .await?;
        changes.repeating_lines = Some(RepeatingLinesGuard {
            company_id,
            employee_id: payment.employee_id(),
            version: repeating.as_ref().map(RepeatingSalaryLines::version),
            change: None,
        });
        let lines = match &repeating {
            Some(set) => set.lines_of(payment.reference_month(), gross)?,
            None => Vec::new(),
        };
        let applied = payment
            .set_lines(lines, gross, &[])
            .and_then(|()| payment.change_scheduled_salary_amount(gross, &mut deducted))
            .and_then(|()| title.change_scheduled_salary_amount(payment.amount()));
        match applied {
            Ok(()) => Ok(Prepared::New {
                payment: Box::new(payment),
                title: Box::new(title),
                deducted,
            }),
            Err(DomainError::Rule { code, .. }) if code == DEDUCTIONS_EXCEED => {
                Ok(Prepared::Rejected {
                    code: code.to_string(),
                })
            }
            Err(error) => Err(error.into()),
        }
    }

    /// Whether another automatic salary of the month has a payment. Paid or not, it refuses the
    /// launch (two records of the person would be paid the same month twice); the code says which.
    async fn another_paid(
        &self,
        company_id: Uuid,
        month: &SalaryMonthGuard,
    ) -> Result<bool, UseCaseError> {
        let origins: Vec<TitleOrigin> = month
            .scheduled
            .iter()
            .map(|(id, _)| TitleOrigin::EmployeePayment(*id))
            .collect();
        let titles = self
            .repositories
            .titles
            .by_origins(company_id, &origins)
            .await?;
        Ok(titles.iter().any(Title::has_settlements))
    }

    /// A redelivered request: the payment exists, so its ids are answered again.
    async fn existing(
        &self,
        company_id: Uuid,
        payment: EmployeePayment,
    ) -> Result<Prepared, UseCaseError> {
        // Whatever the payment's status: a clerk may have canceled it (its payable is then
        // removed), and the month keeps its key, so the answer is the same.
        let title = self
            .repositories
            .titles
            .find_employee_payment_title_any(company_id, payment.id())
            .await?
            .ok_or(UseCaseError::NotFound("title"))?;
        Ok(Prepared::Answer {
            employee_payment_id: payment.id(),
            title_id: title.id(),
        })
    }

    async fn prepare(
        &self,
        company_id: Uuid,
        draft: EmployeePaymentDraft<'_>,
    ) -> Result<(EmployeePayment, Title), UseCaseError> {
        capped_money("amount", draft.amount)?;
        let payment = EmployeePayment::new(draft)?;

        // Both lookups are scoped to the event's company: another company's partner or
        // category is "not found" here.
        let types = self
            .ports
            .partners
            .types(company_id, &[payment.employee_id()])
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
            .find(company_id, payment.category_id())
            .await?
            .filter(|category| !category.is_removed())
            .ok_or(UseCaseError::NotFound("category"))?;
        TitleKind::Payable.check_category(category.kind())?;

        let title = generated(GeneratedTitle {
            company_id,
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
        Ok((payment, title))
    }
}

enum Prepared {
    New {
        payment: Box<EmployeePayment>,
        title: Box<Title>,
        deducted: Vec<EmployeePayment>,
    },
    Answer {
        employee_payment_id: Uuid,
        title_id: Uuid,
    },
    Rejected {
        code: String,
    },
}

fn answered(
    changes: &mut Changes,
    actor: &Actor,
    launch_id: Uuid,
    employee_payment_id: Uuid,
    title_id: Uuid,
) {
    changes.events.push(EventEnvelope::new(
        actor,
        &ScheduledSalaryRegistered {
            company_id: actor.company_id(),
            launch_id,
            employee_payment_id,
            title_id,
        },
    ));
}

pub struct CancelScheduledSalaryRequest {
    pub launch_id: Uuid,
    pub inbox: InboxEntry,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CancelScheduledSalaryOutcome {
    Canceled,
    Refused {
        code: String,
    },
    /// The inbox already had this event.
    Duplicate,
}

pub struct CancelScheduledSalaryUseCase {
    repositories: Repositories,
}

impl CancelScheduledSalaryUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: CancelScheduledSalaryRequest,
    ) -> Result<CancelScheduledSalaryOutcome, UseCaseError> {
        require_system(actor)?;
        let company_id = actor.company_id();
        let launch_id = request.launch_id;
        let mut changes = Changes::received(request.inbox);

        let stored = self
            .repositories
            .employee_payments
            .find_scheduled_salary_payments(company_id, &[launch_id])
            .await?
            .into_iter()
            .next();
        let mut payment = match stored.clone() {
            // Nothing was launched, or it is already gone: there is nothing left to cancel.
            None => return self.canceled(actor, changes, launch_id, None).await,
            Some(payment) if payment.is_canceled() => {
                return self
                    .canceled(actor, changes, launch_id, Some(payment.id()))
                    .await;
            }
            Some(payment) => payment,
        };
        let stored = stored.unwrap_or_else(|| payment.clone());

        let mut titles = self
            .repositories
            .titles
            .by_origins(company_id, &[TitleOrigin::EmployeePayment(payment.id())])
            .await?;
        // A paid payable is never canceled by the system, nor a salary of a closed month.
        let refusal = if titles.iter().any(Title::has_settlements) {
            Some("title_has_settlements")
        } else if month_closed(&self.repositories, &payment).await? {
            Some(PERIOD_CLOSED)
        } else {
            None
        };
        if let Some(code) = refusal {
            changes.actions.push(
                ActionPerformed::new(
                    actor,
                    "finance.employee_payment.scheduled_salary_cancel_refuse",
                    "employee_payment",
                    payment.id(),
                )
                .after(json!({ "launch_id": launch_id, "code": code })),
            );
            changes.events.push(EventEnvelope::new(
                actor,
                &ScheduledSalaryCancelRefused {
                    company_id,
                    launch_id,
                    code: code.to_string(),
                },
            ));
            return self
                .commit(
                    changes,
                    CancelScheduledSalaryOutcome::Refused {
                        code: code.to_string(),
                    },
                )
                .await;
        }
        for title in &mut titles {
            title.remove();
        }
        changes
            .periods
            .push(PeriodTouch::month(company_id, payment.reference_month()));
        payment.cancel()?;
        changes.actions.push(
            ActionPerformed::new(
                actor,
                "finance.employee_payment.cancel",
                "employee_payment",
                payment.id(),
            )
            .before(employee_payment_json(&stored))
            .after(employee_payment_json(&payment))
            .personal_fields(["/notes", "/amount"])
            .read_permission("employee_payment:read")
            .subject_ids([payment.employee_id()]),
        );
        changes.events.push(EventEnvelope::new(
            actor,
            &ScheduledSalaryCanceled {
                company_id,
                launch_id,
            },
        ));
        changes
            .titles
            .extend(titles.into_iter().map(Stored::Changed));
        let employee_id = payment.employee_id();
        changes.employee_payments.push(Stored::Changed(payment));
        count_again(&self.repositories, actor, employee_id, &mut changes).await?;
        self.commit(changes, CancelScheduledSalaryOutcome::Canceled)
            .await
    }

    async fn canceled(
        &self,
        actor: &Actor,
        mut changes: Changes,
        launch_id: Uuid,
        payment_id: Option<Uuid>,
    ) -> Result<CancelScheduledSalaryOutcome, UseCaseError> {
        changes.actions.push(
            ActionPerformed::new(
                actor,
                "finance.employee_payment.scheduled_salary_cancel_answer",
                if payment_id.is_some() {
                    "employee_payment"
                } else {
                    "scheduled_salary_launch"
                },
                payment_id.unwrap_or(launch_id),
            )
            .after(json!({ "launch_id": launch_id })),
        );
        changes.events.push(EventEnvelope::new(
            actor,
            &ScheduledSalaryCanceled {
                company_id: actor.company_id(),
                launch_id,
            },
        ));
        self.commit(changes, CancelScheduledSalaryOutcome::Canceled)
            .await
    }

    async fn commit(
        &self,
        changes: Changes,
        outcome: CancelScheduledSalaryOutcome,
    ) -> Result<CancelScheduledSalaryOutcome, UseCaseError> {
        if self.repositories.unit_of_work.commit(changes).await? {
            Ok(outcome)
        } else {
            Ok(CancelScheduledSalaryOutcome::Duplicate)
        }
    }
}

pub struct ChangeScheduledSalaryAmountRequest {
    pub launch_id: Uuid,
    pub change_id: Uuid,
    pub amount: i64,
    pub inbox: InboxEntry,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChangeScheduledSalaryAmountOutcome {
    /// The payment and its payable have `amount` now (or already had it).
    Changed,
    /// `title_has_settlements`, `payment_canceled`, `period_closed` or `not_found`: nothing
    /// changed.
    Refused { code: String },
    /// The inbox already had the event.
    Duplicate,
}

/// ADR 0015 C1-S3: a raise from a start reference month reaches a launched month. Only the
/// payment of the launch (`origin = scheduled_salary`) is ever matched, so a manual payment never
/// changes; a payable with any settlement keeps its amount. The amount asked is the gross: the
/// advances already deducted come off it again (FOL F1). Payment and payable are saved with their
/// versions: a settlement committed meanwhile turns into a conflict, the outbox redelivers, and the
/// redelivery sees the settlement.
pub struct ChangeScheduledSalaryAmountUseCase {
    repositories: Repositories,
}

impl ChangeScheduledSalaryAmountUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ChangeScheduledSalaryAmountRequest,
    ) -> Result<ChangeScheduledSalaryAmountOutcome, UseCaseError> {
        require_system(actor)?;
        capped_money("amount", request.amount)?;
        let company_id = actor.company_id();
        let mut changes = Changes::received(request.inbox);
        let Some(stored) = self
            .repositories
            .employee_payments
            .find_scheduled_salary_payments(company_id, &[request.launch_id])
            .await?
            .into_iter()
            .find(|payment| matches!(payment.origin(), EmployeePaymentOrigin::ScheduledSalary(_)))
        else {
            // Only the launch's own payment is ever changed, whatever other origin carries the
            // same id (QA Security I-1, as `SalaryMonthGuard` does).
            return self
                .refused(actor, changes, &request, None, "not_found", &[])
                .await;
        };
        let title = self
            .repositories
            .titles
            .find_employee_payment_title_any(company_id, stored.id())
            .await?;
        let title = match title {
            Some(title) if !stored.is_canceled() && !title.is_removed() => title,
            _ => {
                return self
                    .refused(
                        actor,
                        changes,
                        &request,
                        Some(stored.id()),
                        "payment_canceled",
                        &[],
                    )
                    .await;
            }
        };
        if title.has_settlements() {
            return self
                .refused(
                    actor,
                    changes,
                    &request,
                    Some(stored.id()),
                    "title_has_settlements",
                    &[],
                )
                .await;
        }

        if request.amount > 0 && stored.with_lines(request.amount).is_err() {
            return self
                .refused(
                    actor,
                    changes,
                    &request,
                    Some(stored.id()),
                    DEDUCTIONS_EXCEED,
                    &[],
                )
                .await;
        }

        if stored.gross() == request.amount && title.amount() == stored.amount() {
            changes.actions.push(
                ActionPerformed::new(
                    actor,
                    "finance.employee_payment.scheduled_salary_amount_answer",
                    "employee_payment",
                    stored.id(),
                )
                .after(json!({ "launch_id": request.launch_id, "change_id": request.change_id })),
            );
        } else {
            if month_closed(&self.repositories, &stored).await? {
                return self
                    .refused(
                        actor,
                        changes,
                        &request,
                        Some(stored.id()),
                        PERIOD_CLOSED,
                        &[stored.reference_month()],
                    )
                    .await;
            }
            let refusal = changes.clone();
            changes
                .periods
                .push(PeriodTouch::month(company_id, stored.reference_month()));
            let month = self
                .repositories
                .employee_payments
                .registered_salary_month(company_id, stored.employee_id(), stored.reference_month())
                .await?;
            recompute(
                actor,
                Recompute {
                    salary: &stored,
                    title,
                    gross: request.amount,
                    advances: deducted_from(&month, stored.id()),
                    added: None,
                    lines: None,
                    cause: json!({
                        "launch_id": request.launch_id,
                        "change_id": request.change_id,
                    }),
                },
                &mut changes,
            )?;
            let counted = count_again(
                &self.repositories,
                actor,
                stored.employee_id(),
                &mut changes,
            )
            .await;
            let code = match counted {
                Ok(()) => None,
                Err(UseCaseError::Domain(DomainError::Rule { code, .. }))
                    if code == DEDUCTIONS_EXCEED =>
                {
                    Some(code)
                }
                Err(error) => return Err(error),
            };
            let touched: Vec<NaiveDate> = changes.periods.iter().map(|touch| touch.month).collect();
            let closed = closed_months(&self.repositories, company_id, &touched).await?;
            let code = code.or((!closed.is_empty()).then_some(PERIOD_CLOSED));
            if let Some(code) = code {
                return self
                    .refused(actor, refusal, &request, Some(stored.id()), code, &closed)
                    .await;
            }
        }
        changes.events.push(EventEnvelope::new(
            actor,
            &ScheduledSalaryAmountChanged {
                company_id,
                launch_id: request.launch_id,
                change_id: request.change_id,
                amount: request.amount,
            },
        ));
        self.commit(changes, ChangeScheduledSalaryAmountOutcome::Changed)
            .await
    }

    async fn refused(
        &self,
        actor: &Actor,
        mut changes: Changes,
        request: &ChangeScheduledSalaryAmountRequest,
        payment_id: Option<Uuid>,
        code: &str,
        closed: &[NaiveDate],
    ) -> Result<ChangeScheduledSalaryAmountOutcome, UseCaseError> {
        let mut after = json!({
            "launch_id": request.launch_id,
            "change_id": request.change_id,
            "code": code,
        });
        if code == PERIOD_CLOSED {
            after["closed_months"] = closed
                .iter()
                .map(|month| month.format("%Y-%m").to_string())
                .collect();
        }
        changes.actions.push(
            ActionPerformed::new(
                actor,
                "finance.employee_payment.salary_amount_change_refuse",
                if payment_id.is_some() {
                    "employee_payment"
                } else {
                    "scheduled_salary_launch"
                },
                payment_id.unwrap_or(request.launch_id),
            )
            .after(after),
        );
        changes.events.push(EventEnvelope::new(
            actor,
            &ScheduledSalaryAmountChangeRefused {
                company_id: actor.company_id(),
                launch_id: request.launch_id,
                change_id: request.change_id,
                code: code.to_string(),
            },
        ));
        self.commit(
            changes,
            ChangeScheduledSalaryAmountOutcome::Refused {
                code: code.to_string(),
            },
        )
        .await
    }

    async fn commit(
        &self,
        changes: Changes,
        outcome: ChangeScheduledSalaryAmountOutcome,
    ) -> Result<ChangeScheduledSalaryAmountOutcome, UseCaseError> {
        if self.repositories.unit_of_work.commit(changes).await? {
            Ok(outcome)
        } else {
            Ok(ChangeScheduledSalaryAmountOutcome::Duplicate)
        }
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::events::{
        EmployeeSalaryLaunchRequested, EmployeeSalaryLaunchWithdrawn, Event,
    };

    use super::*;
    use crate::application::repositories::traits::employee_payment_repository::EmployeePaymentFilter;
    use crate::application::usecases::fixtures::{Kit, date, inbox, system};
    use crate::application::usecases::settlement::register::{
        RegisterSettlementRequest, RegisterSettlementUseCase,
    };
    use crate::enterprise::entities::category::Category;
    use crate::enterprise::value_objects::employee_payment_origin_kind::EmployeePaymentOriginKind;
    use crate::enterprise::value_objects::employee_payment_status::EmployeePaymentStatus;
    use crate::enterprise::value_objects::installment_status::InstallmentStatus;

    const SUBSCRIBER: &str = "finance.EmployeeSalaryLaunchRequested";

    fn request(kit: &Kit, partner_id: Uuid, launch_id: Uuid) -> RegisterScheduledSalaryRequest {
        RegisterScheduledSalaryRequest {
            launch_id,
            partner_id,
            reference_month: date("2026-11-01"),
            amount: 250_000,
            due_on: date("2026-11-07"),
            category_id: kit.category("Salários").id(),
            inbox: inbox(SUBSCRIBER),
        }
    }

    async fn register(
        kit: &Kit,
        request: RegisterScheduledSalaryRequest,
    ) -> Result<RegisterScheduledSalaryOutcome, UseCaseError> {
        RegisterScheduledSalaryUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.system(), request)
            .await
    }

    async fn withdraw(
        kit: &Kit,
        launch_id: Uuid,
    ) -> Result<CancelScheduledSalaryOutcome, UseCaseError> {
        CancelScheduledSalaryUseCase::new(kit.repositories.clone())
            .handle(
                &kit.system(),
                CancelScheduledSalaryRequest {
                    launch_id,
                    inbox: inbox("finance.EmployeeSalaryLaunchWithdrawn"),
                },
            )
            .await
    }

    fn answers(kit: &Kit) -> Vec<(String, serde_json::Value)> {
        kit.store
            .state()
            .events
            .iter()
            .map(|event| (event.event_type.clone(), event.payload.clone()))
            .collect()
    }

    fn rejected_with(kit: &Kit) -> String {
        let answers = answers(kit);
        assert_eq!(answers.len(), 1, "{answers:?}");
        assert_eq!(answers[0].0, ScheduledSalaryRejected::TYPE);
        assert!(kit.store.state().employee_payments.is_empty());
        assert!(kit.store.titles().is_empty());
        answers[0].1["code"].as_str().unwrap().to_string()
    }

    #[tokio::test]
    async fn launches_the_payment_and_its_payable_and_answers_with_their_ids() {
        let kit = Kit::new();
        let jose = kit.employee("José");
        let launch_id = Uuid::now_v7();

        let outcome = register(&kit, request(&kit, jose, launch_id))
            .await
            .unwrap();

        let state = kit.store.state();
        let payment = &state.employee_payments[0];
        assert_eq!(payment.kind(), EmployeePaymentKind::Salary);
        assert_eq!(
            payment.origin(),
            EmployeePaymentOrigin::ScheduledSalary(launch_id)
        );
        assert_eq!(payment.status(), EmployeePaymentStatus::Registered);
        assert_eq!(payment.reference_month(), date("2026-11-01"));
        assert_eq!(payment.due_on(), date("2026-11-07"));
        assert_eq!(payment.employee_id(), jose);
        let title = &state.titles[0];
        assert_eq!(title.origin(), TitleOrigin::EmployeePayment(payment.id()));
        assert_eq!(title.kind(), TitleKind::Payable);
        assert_eq!(title.partner_id(), Some(jose));
        assert_eq!(title.description(), "Salário 11/2026");
        assert_eq!(title.status(), InstallmentStatus::Open);
        assert_eq!(title.amount(), 250_000);
        assert_eq!(state.settlements.len(), 0);
        assert_eq!(
            outcome,
            RegisterScheduledSalaryOutcome::Registered {
                employee_payment_id: payment.id(),
                title_id: title.id(),
            }
        );
        assert_eq!(state.events.len(), 1);
        assert_eq!(state.events[0].event_type, ScheduledSalaryRegistered::TYPE);
        assert_eq!(
            state.events[0].payload,
            json!({
                "company_id": kit.company_id,
                "launch_id": launch_id,
                "employee_payment_id": payment.id(),
                "title_id": title.id(),
            })
        );
        assert_eq!(state.actions[0].actor, shared_kernel::CallerKind::System);
        assert_eq!(state.actions[0].action, "finance.employee_payment.register");
        assert_eq!(state.actions[0].personal_fields, ["/amount"]);
        assert_eq!(
            state.actions[0].read_permission.as_deref(),
            Some("employee_payment:read")
        );
    }

    #[tokio::test]
    async fn a_redelivered_request_answers_the_same_ids_without_a_second_payment() {
        let kit = Kit::new();
        let jose = kit.employee("José");
        let launch_id = Uuid::now_v7();
        let first = register(&kit, request(&kit, jose, launch_id))
            .await
            .unwrap();

        // another event for the same launch (the job's re-request): new inbox entry
        let again = register(&kit, request(&kit, jose, launch_id))
            .await
            .unwrap();

        assert_eq!(again, first);
        assert_eq!(kit.store.state().employee_payments.len(), 1);
        assert_eq!(kit.store.titles().len(), 1);
        assert_eq!(answers(&kit).len(), 2);
        assert_eq!(answers(&kit)[0].1, answers(&kit)[1].1);
    }

    #[tokio::test]
    async fn the_same_event_twice_changes_and_answers_nothing_more() {
        let kit = Kit::new();
        let jose = kit.employee("José");
        let first = request(&kit, jose, Uuid::now_v7());
        register(&kit, first.clone()).await.unwrap();

        let again = register(&kit, first).await.unwrap();

        assert_eq!(again, RegisterScheduledSalaryOutcome::Duplicate);
        assert_eq!(kit.store.state().employee_payments.len(), 1);
        assert_eq!(answers(&kit).len(), 1);
    }

    #[tokio::test]
    async fn a_partner_that_is_not_an_employee_is_rejected() {
        let kit = Kit::new();
        let supplier = Uuid::now_v7();
        kit.partners.set(kit.company_id, supplier, "Agro Sul");

        register(&kit, request(&kit, supplier, Uuid::now_v7()))
            .await
            .unwrap();

        assert_eq!(rejected_with(&kit), "partner_not_employee");
    }

    #[tokio::test]
    async fn a_missing_or_other_companys_partner_is_rejected() {
        let kit = Kit::new();
        let other_company = Uuid::now_v7();
        let stranger = Uuid::now_v7();
        kit.partners.set(other_company, stranger, "Maria");
        kit.partners.set_types(
            other_company,
            stranger,
            &[shared_kernel::value_objects::PartnerType::Employee],
        );

        for partner in [stranger, Uuid::now_v7()] {
            let kit_partner = partner;
            register(&kit, request(&kit, kit_partner, Uuid::now_v7()))
                .await
                .unwrap();
            let code = kit.store.state().events.pop().unwrap().payload["code"]
                .as_str()
                .unwrap()
                .to_string();
            assert_eq!(code, "not_found");
        }
        assert!(kit.store.state().employee_payments.is_empty());
        assert!(kit.store.titles().is_empty());
    }

    #[tokio::test]
    async fn an_income_other_companys_or_missing_category_is_rejected() {
        let kit = Kit::new();
        let jose = kit.employee("José");
        let foreign: Category = Category::defaults(Uuid::now_v7())
            .unwrap()
            .into_iter()
            .find(|category| category.name() == "Salários")
            .unwrap();
        kit.store
            .seed(|state| state.categories.push(foreign.clone()));

        for (category_id, expected) in [
            (kit.income().id(), "category_kind_mismatch"),
            (foreign.id(), "not_found"),
            (Uuid::now_v7(), "not_found"),
        ] {
            let request = RegisterScheduledSalaryRequest {
                category_id,
                ..request(&kit, jose, Uuid::now_v7())
            };
            register(&kit, request).await.unwrap();
            let code = kit.store.state().events.pop().unwrap().payload["code"]
                .as_str()
                .unwrap()
                .to_string();
            assert_eq!(code, expected);
        }
        assert!(kit.store.state().employee_payments.is_empty());
        assert!(kit.store.titles().is_empty());
    }

    #[tokio::test]
    async fn a_non_positive_amount_is_rejected_with_a_stable_code() {
        let kit = Kit::new();
        let jose = kit.employee("José");

        register(
            &kit,
            RegisterScheduledSalaryRequest {
                amount: 0,
                ..request(&kit, jose, Uuid::now_v7())
            },
        )
        .await
        .unwrap();

        assert_eq!(rejected_with(&kit), "invalid");
    }

    #[tokio::test]
    async fn a_launch_canceled_by_the_clerk_answers_registered_with_the_same_ids_and_is_not_launched_again()
     {
        let kit = Kit::new();
        let jose = kit.employee("José");
        let launch_id = Uuid::now_v7();
        register(&kit, request(&kit, jose, launch_id))
            .await
            .unwrap();
        let payment = kit.store.state().employee_payments[0].clone();
        crate::application::usecases::employee_payment::cancel::CancelEmployeePaymentUseCase::new(
            kit.repositories.clone(),
        )
        .handle(
            &kit.member(&["employee_payment:delete"]),
            crate::application::usecases::employee_payment::cancel::CancelEmployeePaymentRequest {
                id: payment.id(),
            },
        )
        .await
        .unwrap();

        let outcome = register(&kit, request(&kit, jose, launch_id))
            .await
            .unwrap();

        let state = kit.store.state();
        assert_eq!(
            outcome,
            RegisterScheduledSalaryOutcome::Registered {
                employee_payment_id: payment.id(),
                title_id: state.titles[0].id(),
            }
        );
        assert_eq!(state.employee_payments.len(), 1);
        assert_eq!(
            state.events.last().unwrap().event_type,
            ScheduledSalaryRegistered::TYPE
        );
    }

    /// Events are unordered: a withdrawal handled before its request leaves nothing to cancel,
    /// and the request that follows launches the payable. `staff` only withdraws rows finance
    /// already answered, so the order cannot happen in the flow; this pins the behavior so a
    /// tombstone is a deliberate decision (see the S2 report, delta 1).
    #[tokio::test]
    async fn a_withdrawal_before_its_request_does_not_stop_the_later_request() {
        let kit = Kit::new();
        let jose = kit.employee("José");
        let launch_id = Uuid::now_v7();

        withdraw(&kit, launch_id).await.unwrap();
        let outcome = register(&kit, request(&kit, jose, launch_id))
            .await
            .unwrap();

        assert!(matches!(
            outcome,
            RegisterScheduledSalaryOutcome::Registered { .. }
        ));
        assert_eq!(kit.store.live_titles().len(), 1);
    }

    /// `staff` withdraws a purged partner's launches; finance must still answer every one,
    /// because the withdrawal never consults the partner directory.
    #[tokio::test]
    async fn the_withdrawal_is_answered_after_the_partner_is_gone() {
        let kit = Kit::new();
        let jose = kit.employee("José");
        let launch_id = Uuid::now_v7();
        register(&kit, request(&kit, jose, launch_id))
            .await
            .unwrap();
        // the partner no longer is an employee of the company (purged)
        kit.partners.set_types(kit.company_id, jose, &[]);

        assert_eq!(
            withdraw(&kit, launch_id).await.unwrap(),
            CancelScheduledSalaryOutcome::Canceled
        );
        assert_eq!(
            withdraw(&kit, launch_id).await.unwrap(),
            CancelScheduledSalaryOutcome::Canceled
        );
        assert_eq!(
            answers(&kit)
                .iter()
                .filter(|(kind, _)| kind == ScheduledSalaryCanceled::TYPE)
                .count(),
            2
        );
    }

    #[tokio::test]
    async fn a_closed_month_answers_the_launch_and_its_withdrawal_until_it_is_reopened() {
        let kit = Kit::new();
        let jose = kit.employee("José");
        let launch_id = Uuid::now_v7();
        kit.store.close_month(kit.company_id, date("2026-11-01"));

        let refused = register(&kit, request(&kit, jose, launch_id))
            .await
            .unwrap();

        assert_eq!(
            refused,
            RegisterScheduledSalaryOutcome::Rejected {
                code: "period_closed".to_string()
            }
        );
        assert_eq!(rejected_with(&kit), "period_closed");

        kit.store.seed(|state| state.month_closes.clear());
        register(&kit, request(&kit, jose, launch_id))
            .await
            .unwrap();
        kit.store.close_month(kit.company_id, date("2026-11-01"));
        assert_eq!(
            withdraw(&kit, launch_id).await.unwrap(),
            CancelScheduledSalaryOutcome::Refused {
                code: "period_closed".to_string()
            }
        );
        assert_eq!(kit.store.live_titles().len(), 1);
    }

    #[tokio::test]
    async fn only_the_system_launches() {
        let kit = Kit::new();
        let jose = kit.employee("José");

        let result =
            RegisterScheduledSalaryUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&kit.owner(), request(&kit, jose, Uuid::now_v7()))
                .await;

        assert!(matches!(result, Err(UseCaseError::Forbidden("system"))));
        assert!(kit.store.state().employee_payments.is_empty());
        assert!(system(kit.company_id).caller().kind() == &shared_kernel::CallerKind::System);
    }

    #[tokio::test]
    async fn the_withdrawal_cancels_an_unpaid_launch_and_removes_its_payable() {
        let kit = Kit::new();
        let jose = kit.employee("José");
        let launch_id = Uuid::now_v7();
        register(&kit, request(&kit, jose, launch_id))
            .await
            .unwrap();

        let outcome = withdraw(&kit, launch_id).await.unwrap();

        assert_eq!(outcome, CancelScheduledSalaryOutcome::Canceled);
        let state = kit.store.state();
        assert_eq!(
            state.employee_payments[0].status(),
            EmployeePaymentStatus::Canceled
        );
        drop(state);
        assert!(kit.store.live_titles().is_empty());
        let last = answers(&kit).pop().unwrap();
        assert_eq!(last.0, ScheduledSalaryCanceled::TYPE);
        assert_eq!(
            last.1,
            json!({ "company_id": kit.company_id, "launch_id": launch_id })
        );
    }

    #[tokio::test]
    async fn the_withdrawal_never_cancels_a_paid_payable() {
        let kit = Kit::new();
        let jose = kit.employee("José");
        let launch_id = Uuid::now_v7();
        register(&kit, request(&kit, jose, launch_id))
            .await
            .unwrap();
        let account = kit.account("Caixa", 0);
        let title = kit.store.titles()[0].clone();
        RegisterSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                RegisterSettlementRequest {
                    card_id: None,
                    installments: None,
                    retry: None,
                    title_id: title.id(),
                    version: None,
                    installment_number: 1,
                    account_id: account.id(),
                    settled_on: date("2026-11-07"),
                    amount: title.amount(),
                    interest: 0,
                    discount: 0,
                },
            )
            .await
            .unwrap();

        let outcome = withdraw(&kit, launch_id).await.unwrap();

        assert_eq!(
            outcome,
            CancelScheduledSalaryOutcome::Refused {
                code: "title_has_settlements".to_string()
            }
        );
        let state = kit.store.state();
        assert_eq!(
            state.employee_payments[0].status(),
            EmployeePaymentStatus::Registered
        );
        assert_eq!(
            state
                .titles
                .iter()
                .filter(|title| !title.is_removed())
                .count(),
            1
        );
        let last = state.events.last().unwrap();
        assert_eq!(last.event_type, ScheduledSalaryCancelRefused::TYPE);
        assert_eq!(last.payload["code"], "title_has_settlements");
    }

    #[tokio::test]
    async fn withdrawing_twice_or_something_never_launched_answers_canceled() {
        let kit = Kit::new();
        let jose = kit.employee("José");
        let launch_id = Uuid::now_v7();
        register(&kit, request(&kit, jose, launch_id))
            .await
            .unwrap();
        withdraw(&kit, launch_id).await.unwrap();

        for id in [launch_id, Uuid::now_v7()] {
            assert_eq!(
                withdraw(&kit, id).await.unwrap(),
                CancelScheduledSalaryOutcome::Canceled
            );
        }
        let answers = answers(&kit);
        assert_eq!(answers.len(), 4);
        assert!(
            answers[1..]
                .iter()
                .all(|(kind, _)| kind == ScheduledSalaryCanceled::TYPE)
        );
    }

    #[tokio::test]
    async fn a_withdrawal_of_another_companys_launch_touches_nothing() {
        let kit = Kit::new();
        let other = Kit::new();
        let jose = other.employee("José");
        let launch_id = Uuid::now_v7();
        register(&other, request(&other, jose, launch_id))
            .await
            .unwrap();
        kit.store.seed(|state| {
            state
                .employee_payments
                .extend(other.store.state().employee_payments.clone());
            state.titles.extend(other.store.state().titles.clone());
        });

        withdraw(&kit, launch_id).await.unwrap();

        let state = kit.store.state();
        assert_eq!(
            state.employee_payments[0].status(),
            EmployeePaymentStatus::Registered
        );
        assert!(!state.titles[0].is_removed());
    }

    #[tokio::test]
    async fn the_list_filters_by_origin_and_each_item_carries_it() {
        let kit = Kit::new();
        let jose = kit.employee("José");
        register(&kit, request(&kit, jose, Uuid::now_v7()))
            .await
            .unwrap();
        super::super::tests::recorded(&kit, jose, "salary", "2026-09", 100_000).await;

        let page = shared_kernel::PageRequest::new(None, None).unwrap();
        let by = |origin| {
            let filter = EmployeePaymentFilter {
                origin,
                ..EmployeePaymentFilter::default()
            };
            let kit = &kit;
            let page = &page;
            async move {
                kit.repositories
                    .employee_payments
                    .list(kit.company_id, &filter, page)
                    .await
                    .unwrap()
                    .items
            }
        };

        assert_eq!(by(None).await.len(), 2);
        let automatic = by(Some(EmployeePaymentOriginKind::ScheduledSalary)).await;
        assert_eq!(automatic.len(), 1);
        assert_eq!(automatic[0].amount(), 250_000);
        let manual = by(Some(EmployeePaymentOriginKind::Manual)).await;
        assert_eq!(manual.len(), 1);
        assert_eq!(manual[0].origin(), EmployeePaymentOrigin::Manual);
    }

    #[test]
    fn the_event_types_the_subscribers_listen_to_are_the_requests() {
        assert_eq!(
            EmployeeSalaryLaunchRequested::TYPE,
            "EmployeeSalaryLaunchRequested"
        );
        assert_eq!(
            EmployeeSalaryLaunchWithdrawn::TYPE,
            "EmployeeSalaryLaunchWithdrawn"
        );
    }
}
