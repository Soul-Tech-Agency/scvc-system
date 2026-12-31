use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::advance_carry::{count_again, saved};
use super::employee_payment_json;
use super::salary_advances::{Recompute, deducted_from, open_title, recompute};
use super::salary_month::{ROUNDS, contention, month_changed};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::period_lock::{due_months, refuse_closed};
use crate::application::usecases::{Labels, Repositories, refuse_hidden_pay};
use crate::enterprise::entities::employee_payment::EmployeePayment;
use crate::enterprise::entities::title::title_has_settlements;
use crate::enterprise::value_objects::employee_payment_kind::EmployeePaymentKind;
use crate::enterprise::value_objects::period_touch::PeriodTouch;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

pub struct CancelEmployeePaymentRequest {
    pub id: Uuid,
}

pub struct CancelEmployeePaymentResponse {
    pub data: EmployeePayment,
    pub labels: Labels,
}

pub struct CancelEmployeePaymentUseCase {
    repositories: Repositories,
}

impl CancelEmployeePaymentUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: CancelEmployeePaymentRequest,
    ) -> Result<CancelEmployeePaymentResponse, UseCaseError> {
        actor.require("employee_payment:delete")?;
        refuse_hidden_pay(&self.repositories, actor, request.id, "employee_payment").await?;

        for _ in 0..ROUNDS {
            match self.attempt(actor, request.id).await {
                Err(error) if month_changed(&error) => {}
                outcome => return outcome,
            }
        }
        Err(contention())
    }

    async fn attempt(
        &self,
        actor: &Actor,
        id: Uuid,
    ) -> Result<CancelEmployeePaymentResponse, UseCaseError> {
        let stored = self
            .repositories
            .employee_payments
            .find(actor.company_id(), id)
            .await?
            .ok_or(UseCaseError::NotFound("employee_payment"))?;
        let mut payment = stored.clone();
        payment.cancel()?;
        let titles = self
            .repositories
            .titles
            .by_origins(
                actor.company_id(),
                &[TitleOrigin::EmployeePayment(payment.id())],
            )
            .await?;
        let mut months = vec![PeriodTouch::month(
            payment.company_id(),
            payment.reference_month(),
        )];
        months.extend(titles.iter().flat_map(due_months));
        refuse_closed(&self.repositories, &months).await?;
        let mut changes = Changes::audited(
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
        changes.periods = months;
        for mut title in titles {
            if title.has_settlements() {
                return Err(title_has_settlements().into());
            }
            title.remove();
            changes.titles.push(Stored::Changed(title));
        }
        self.give_back(actor, &mut payment, &mut changes).await?;
        changes
            .employee_payments
            .push(Stored::Changed(payment.clone()));
        if matches!(
            payment.kind(),
            EmployeePaymentKind::Salary | EmployeePaymentKind::Advance
        ) {
            count_again(
                &self.repositories,
                actor,
                payment.employee_id(),
                &mut changes,
            )
            .await?;
        }
        let payment = saved(&changes, payment);
        self.repositories.unit_of_work.commit(changes).await?;

        Ok(CancelEmployeePaymentResponse {
            data: payment,
            labels: Labels::default(),
        })
    }

    /// FOL F1: a canceled advance goes back to the salary it came off, unless the salary has a
    /// settlement, which never changes. One that goes on to other months is left to `count_again`.
    async fn give_back(
        &self,
        actor: &Actor,
        advance: &mut EmployeePayment,
        changes: &mut Changes,
    ) -> Result<(), UseCaseError> {
        let Some(deduction) = advance.deduction().filter(|_| !advance.goes_on()) else {
            return Ok(());
        };
        let month = self
            .repositories
            .employee_payments
            .registered_salary_month(
                actor.company_id(),
                advance.employee_id(),
                advance.reference_month(),
            )
            .await?;
        let Some(salary) = month
            .iter()
            .find(|payment| payment.id() == deduction.salary_id)
        else {
            return Ok(());
        };
        let Some(title) = open_title(&self.repositories, salary).await? else {
            return Ok(());
        };
        changes.periods.extend(due_months(&title));
        advance.undo_deduction();
        let mut others = deducted_from(&month, salary.id());
        others.retain(|other| other.id() != advance.id());
        recompute(
            actor,
            Recompute {
                salary,
                title,
                gross: salary.gross(),
                advances: others,
                added: None,
                lines: None,
                cause: json!({ "canceled_advance_id": advance.id() }),
            },
            changes,
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::employee_payment::tests::recorded;
    use crate::application::usecases::fixtures::{Kit, WITHOUT_PAY, date};
    use crate::application::usecases::settlement::register::{
        RegisterSettlementRequest, RegisterSettlementUseCase,
    };
    use crate::enterprise::value_objects::employee_payment_status::EmployeePaymentStatus;

    fn usecase(kit: &Kit) -> CancelEmployeePaymentUseCase {
        CancelEmployeePaymentUseCase::new(kit.repositories.clone())
    }

    #[tokio::test]
    async fn an_unpaid_payment_is_canceled_and_its_payable_is_gone() {
        let kit = Kit::new();
        let jose = kit.employee("José");
        let payment = recorded(&kit, jose, "salary", "2026-09", 250_000).await;

        let canceled = usecase(&kit)
            .handle(
                &kit.member(&["employee_payment:delete"]),
                CancelEmployeePaymentRequest { id: payment.id() },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(canceled.status(), EmployeePaymentStatus::Canceled);
        assert!(kit.store.live_titles().is_empty());
        assert_eq!(
            kit.store.state().employee_payments[0].status(),
            EmployeePaymentStatus::Canceled
        );
        let action = kit
            .store
            .actions()
            .into_iter()
            .find(|action| action.action == "finance.employee_payment.cancel")
            .unwrap();
        assert_eq!(action.subject_ids, [jose]);
        assert_eq!(action.personal_fields, ["/notes", "/amount"]);
        assert_eq!(
            action.read_permission.as_deref(),
            Some("employee_payment:read")
        );
    }

    #[tokio::test]
    async fn who_may_not_see_the_pay_does_not_find_the_payment() {
        let kit = Kit::new();
        let jose = kit.employee("José");
        let payment = recorded(&kit, jose, "salary", "2026-09", 250_000).await;

        assert!(matches!(
            usecase(&kit)
                .handle(
                    &kit.member(&["employee_payment:delete", "title:read", WITHOUT_PAY]),
                    CancelEmployeePaymentRequest { id: payment.id() },
                )
                .await,
            Err(UseCaseError::NotFound("employee_payment"))
        ));
        assert_eq!(kit.store.live_titles().len(), 1);
    }

    #[tokio::test]
    async fn a_paid_payment_is_not_canceled_before_its_settlement_is_reverted() {
        let kit = Kit::new();
        let jose = kit.employee("José");
        let payment = recorded(&kit, jose, "salary", "2026-09", 250_000).await;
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
                    amount: 250_000,
                    interest: 0,
                    discount: 0,
                    settled_on: date("2026-10-05"),
                },
            )
            .await
            .unwrap();

        assert!(matches!(
            usecase(&kit)
                .handle(
                    &kit.owner(),
                    CancelEmployeePaymentRequest { id: payment.id() }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "title_has_settlements",
                ..
            }))
        ));
        assert_eq!(kit.store.live_titles().len(), 1);
    }

    #[tokio::test]
    async fn a_canceled_payment_is_not_canceled_again() {
        let kit = Kit::new();
        let jose = kit.employee("José");
        let payment = recorded(&kit, jose, "bonus", "2026-09", 10_000).await;
        let request = || CancelEmployeePaymentRequest { id: payment.id() };
        usecase(&kit).handle(&kit.owner(), request()).await.unwrap();

        assert!(matches!(
            usecase(&kit).handle(&kit.owner(), request()).await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "status",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn requires_employee_payment_delete() {
        let kit = Kit::new();
        let jose = kit.employee("José");
        let payment = recorded(&kit, jose, "salary", "2026-09", 250_000).await;

        assert!(matches!(
            usecase(&kit)
                .handle(
                    &kit.member(&["employee_payment:read", "title:delete"]),
                    CancelEmployeePaymentRequest { id: payment.id() }
                )
                .await,
            Err(UseCaseError::Forbidden("employee_payment:delete"))
        ));
        assert!(matches!(
            usecase(&kit)
                .handle(
                    &kit.owner(),
                    CancelEmployeePaymentRequest { id: Uuid::now_v7() }
                )
                .await,
            Err(UseCaseError::NotFound("employee_payment"))
        ));
    }
}
