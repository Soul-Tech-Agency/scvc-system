//! ADR 0015 C1-S2: which payables of a commit tell `staff` that a scheduled salary month was
//! fully settled. Derived once from the commit's changes, not in each settlement writer; the
//! unit of work resolves the launch and enqueues `ScheduledSalarySettled` in the same
//! transaction.

use chrono::NaiveDate;
use shared_kernel::Caller;
use shared_kernel::events::{EventEnvelope, ScheduledSalarySettled};
use uuid::Uuid;

use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::enterprise::value_objects::title_origin::TitleOrigin;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettledPayable {
    pub company_id: Uuid,
    pub title_id: Uuid,
    pub employee_payment_id: Uuid,
    /// The latest date among the settlements of this commit on the title; `None` when the
    /// commit completed it without writing a settlement.
    pub settled_on: Option<NaiveDate>,
}

/// Every changed payable of an employee payment that this commit leaves fully settled when it
/// was not when loaded. Whether the payment is a registered scheduled salary is the unit of
/// work's lookup.
pub fn settled_payables(changes: &Changes) -> Vec<SettledPayable> {
    changes
        .titles
        .iter()
        .filter_map(|change| match change {
            Stored::Changed(title) if title.became_settled() => match title.origin() {
                TitleOrigin::EmployeePayment(payment_id) => Some(SettledPayable {
                    company_id: title.company_id(),
                    title_id: title.id(),
                    employee_payment_id: payment_id,
                    settled_on: changes
                        .settlements
                        .iter()
                        .map(Stored::entity)
                        .filter(|settlement| {
                            settlement.title_id() == title.id() && settlement.deleted_at().is_none()
                        })
                        .map(|settlement| settlement.settled_on())
                        .max(),
                }),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// The event for a settled payable whose payment is the scheduled salary launch `launch_id`,
/// attributed to the commit's caller (its first audited action, else its first event).
pub fn settled_event(
    changes: &Changes,
    payable: &SettledPayable,
    launch_id: Uuid,
    settled_on: NaiveDate,
) -> EventEnvelope {
    let caller = changes
        .actions
        .first()
        .map(|action| Caller::new(action.request_id, action.actor))
        .or_else(|| {
            changes
                .events
                .first()
                .map(|event| Caller::new(event.request_id, event.actor))
        })
        .unwrap_or_else(|| Caller::system(None));
    EventEnvelope::new(
        &caller,
        &ScheduledSalarySettled {
            company_id: payable.company_id,
            launch_id,
            employee_payment_id: payable.employee_payment_id,
            title_id: payable.title_id,
            settled_on,
        },
    )
}

#[cfg(test)]
mod tests {
    use shared_kernel::CallerKind;
    use shared_kernel::events::ActionPerformed;

    use super::*;
    use crate::enterprise::entities::settlement::{Settlement, SettlementDraft};
    use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
    use crate::enterprise::value_objects::title_kind::TitleKind;

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn payable(origin: TitleOrigin, amount: i64) -> Title {
        Title::new(TitleDraft {
            company_id: Uuid::now_v7(),
            kind: TitleKind::Payable,
            partner_id: Some(Uuid::now_v7()),
            description: "Salário de novembro",
            category_id: Uuid::now_v7(),
            origin,
            installments: vec![InstallmentDraft {
                due_on: date("2026-11-07"),
                amount,
            }],
        })
        .unwrap()
        .reloaded()
    }

    fn settlement(title: &Title, amount: i64, settled_on: &str) -> Settlement {
        Settlement::new(SettlementDraft {
            company_id: title.company_id(),
            title_id: title.id(),
            installment_number: 1,
            account_id: Uuid::now_v7(),
            amount,
            interest: 0,
            discount: 0,
            settled_on: date(settled_on),
        })
        .unwrap()
    }

    #[test]
    fn a_commit_that_completes_an_employee_payable_selects_it_with_the_settlement_date() {
        let payment_id = Uuid::now_v7();
        let mut title = payable(TitleOrigin::EmployeePayment(payment_id), 300);
        title.settle(1, 300).unwrap();
        let changes = Changes {
            settlements: vec![Stored::New(settlement(&title, 300, "2026-11-07"))],
            titles: vec![Stored::Changed(title.clone())],
            ..Changes::default()
        };

        assert_eq!(
            settled_payables(&changes),
            vec![SettledPayable {
                company_id: title.company_id(),
                title_id: title.id(),
                employee_payment_id: payment_id,
                settled_on: Some(date("2026-11-07")),
            }]
        );
    }

    #[test]
    fn the_latest_settlement_of_the_commit_on_the_title_dates_it() {
        let mut title = payable(TitleOrigin::EmployeePayment(Uuid::now_v7()), 300);
        let other = payable(TitleOrigin::EmployeePayment(Uuid::now_v7()), 300);
        title.settle(1, 300).unwrap();
        let mut removed = settlement(&title, 50, "2026-11-20");
        removed.remove("Lançada em duplicidade.");
        let changes = Changes {
            settlements: vec![
                Stored::New(settlement(&title, 100, "2026-11-05")),
                Stored::New(settlement(&title, 200, "2026-11-09")),
                Stored::Changed(removed),
                Stored::New(settlement(&other, 300, "2026-11-30")),
            ],
            titles: vec![Stored::Changed(title)],
            ..Changes::default()
        };

        assert_eq!(
            settled_payables(&changes)[0].settled_on,
            Some(date("2026-11-09"))
        );
    }

    #[test]
    fn a_partial_a_reversal_an_already_settled_or_another_origin_selects_nothing() {
        let mut partial = payable(TitleOrigin::EmployeePayment(Uuid::now_v7()), 300);
        partial.settle(1, 299).unwrap();

        let mut settled = payable(TitleOrigin::EmployeePayment(Uuid::now_v7()), 300);
        settled.settle(1, 300).unwrap();
        let mut untouched = settled.clone().reloaded();
        untouched.describe("Salário de dezembro").unwrap();
        let mut reversed = settled.clone().reloaded();
        reversed.unsettle(1, 300).unwrap();

        let mut purchase = payable(TitleOrigin::Purchase(Uuid::now_v7()), 300);
        purchase.settle(1, 300).unwrap();
        let mut manual = payable(TitleOrigin::Manual, 300);
        manual.settle(1, 300).unwrap();

        let changes = Changes {
            titles: vec![
                Stored::Changed(partial),
                Stored::Changed(untouched),
                Stored::Changed(reversed),
                Stored::Changed(purchase),
                Stored::Changed(manual),
            ],
            ..Changes::default()
        };

        assert!(settled_payables(&changes).is_empty());
    }

    #[test]
    fn a_new_title_is_never_selected() {
        let mut title = payable(TitleOrigin::EmployeePayment(Uuid::now_v7()), 300);
        title.settle(1, 300).unwrap();
        let changes = Changes {
            titles: vec![Stored::New(title)],
            ..Changes::default()
        };

        assert!(settled_payables(&changes).is_empty());
    }

    #[test]
    fn the_event_carries_the_ids_and_the_caller_of_the_commit() {
        let mut title = payable(TitleOrigin::EmployeePayment(Uuid::now_v7()), 300);
        title.settle(1, 300).unwrap();
        let request_id = Uuid::now_v7();
        let user_id = Uuid::now_v7();
        let changes = Changes {
            titles: vec![Stored::Changed(title)],
            actions: vec![ActionPerformed::new(
                &Caller::new(Some(request_id), CallerKind::User(user_id)),
                "finance.settlement.create",
                "settlement",
                Uuid::now_v7(),
            )],
            ..Changes::default()
        };
        let payable = settled_payables(&changes)[0];
        let launch_id = Uuid::now_v7();

        let envelope = settled_event(&changes, &payable, launch_id, date("2026-11-07"));

        assert_eq!(envelope.request_id, Some(request_id));
        assert_eq!(envelope.actor, CallerKind::User(user_id));
        assert_eq!(
            envelope.decode::<ScheduledSalarySettled>().unwrap(),
            ScheduledSalarySettled {
                company_id: payable.company_id,
                launch_id,
                employee_payment_id: payable.employee_payment_id,
                title_id: payable.title_id,
                settled_on: date("2026-11-07"),
            }
        );
    }

    #[test]
    fn an_unaudited_commit_attributes_the_event_to_the_system() {
        let changes = Changes::default();
        let payable = SettledPayable {
            company_id: Uuid::now_v7(),
            title_id: Uuid::now_v7(),
            employee_payment_id: Uuid::now_v7(),
            settled_on: None,
        };

        let envelope = settled_event(&changes, &payable, Uuid::now_v7(), date("2026-11-07"));

        assert_eq!(envelope.actor, CallerKind::System);
        assert_eq!(envelope.request_id, None);
    }
}

#[cfg(test)]
mod flow_tests {
    use shared_kernel::events::{Event, ScheduledSalarySettled};
    use uuid::Uuid;

    use crate::application::usecases::employee_payment::register::{
        RegisterEmployeePaymentRequest, RegisterEmployeePaymentUseCase,
    };
    use crate::application::usecases::employee_payment::scheduled_salary::{
        RegisterScheduledSalaryOutcome, RegisterScheduledSalaryRequest,
        RegisterScheduledSalaryUseCase,
    };
    use crate::application::usecases::fixtures::{Kit, date, decode, inbox};
    use crate::application::usecases::settlement::register::{
        RegisterSettlementRequest, RegisterSettlementUseCase,
    };
    use crate::application::usecases::settlement::remove::{
        RemoveSettlementRequest, RemoveSettlementUseCase,
    };
    use crate::enterprise::entities::settlement::Settlement;

    struct Launched {
        launch_id: Uuid,
        employee_payment_id: Uuid,
        title_id: Uuid,
    }

    async fn launch(kit: &Kit, amount: i64) -> Launched {
        let launch_id = Uuid::now_v7();
        let outcome =
            RegisterScheduledSalaryUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.system(),
                    RegisterScheduledSalaryRequest {
                        launch_id,
                        partner_id: kit.employee("José"),
                        reference_month: date("2026-11-01"),
                        amount,
                        due_on: date("2026-11-07"),
                        category_id: kit.category("Salários").id(),
                        inbox: inbox("finance.EmployeeSalaryLaunchRequested"),
                    },
                )
                .await
                .unwrap();
        let RegisterScheduledSalaryOutcome::Registered {
            employee_payment_id,
            title_id,
        } = outcome
        else {
            panic!("{outcome:?}");
        };
        Launched {
            launch_id,
            employee_payment_id,
            title_id,
        }
    }

    async fn settle(kit: &Kit, title_id: Uuid, amount: i64, settled_on: &str) -> Settlement {
        let account = kit.account("Caixa", 0);
        RegisterSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                RegisterSettlementRequest {
                    card_id: None,
                    installments: None,
                    retry: None,
                    title_id,
                    version: None,
                    installment_number: 1,
                    account_id: account.id(),
                    amount,
                    interest: 0,
                    discount: 0,
                    settled_on: date(settled_on),
                },
            )
            .await
            .unwrap()
            .data
    }

    async fn reverse(kit: &Kit, settlement: &Settlement) {
        RemoveSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                RemoveSettlementRequest {
                    id: settlement.id(),
                    reason: "Lançada em duplicidade.".to_string(),
                },
            )
            .await
            .unwrap();
    }

    fn settled_events(kit: &Kit) -> Vec<ScheduledSalarySettled> {
        kit.store
            .events()
            .iter()
            .filter(|event| event.event_type == ScheduledSalarySettled::TYPE)
            .map(decode::<ScheduledSalarySettled>)
            .collect()
    }

    #[tokio::test]
    async fn the_settlement_that_completes_a_scheduled_payable_publishes_once() {
        let kit = Kit::new();
        let launched = launch(&kit, 250_000).await;

        settle(&kit, launched.title_id, 100_000, "2026-11-05").await;
        assert!(settled_events(&kit).is_empty());

        settle(&kit, launched.title_id, 150_000, "2026-11-07").await;
        assert_eq!(
            settled_events(&kit),
            vec![ScheduledSalarySettled {
                company_id: kit.company_id,
                launch_id: launched.launch_id,
                employee_payment_id: launched.employee_payment_id,
                title_id: launched.title_id,
                settled_on: date("2026-11-07"),
            }]
        );
        let commit_events = kit.store.events();
        let settled = commit_events
            .iter()
            .find(|event| event.event_type == ScheduledSalarySettled::TYPE)
            .unwrap();
        let settlement_action = kit
            .store
            .actions()
            .into_iter()
            .rfind(|action| action.action == "finance.settlement.register")
            .unwrap();
        assert_eq!(settled.actor, settlement_action.actor);
        assert_eq!(settled.request_id, settlement_action.request_id);
    }

    #[tokio::test]
    async fn a_reversal_publishes_nothing_and_a_settlement_after_it_publishes_again() {
        let kit = Kit::new();
        let launched = launch(&kit, 250_000).await;
        let first = settle(&kit, launched.title_id, 250_000, "2026-11-07").await;
        assert_eq!(settled_events(&kit).len(), 1);

        reverse(&kit, &first).await;
        assert_eq!(settled_events(&kit).len(), 1);

        settle(&kit, launched.title_id, 250_000, "2026-11-10").await;
        let events = settled_events(&kit);
        assert_eq!(events.len(), 2);
        assert_eq!(events[1].launch_id, launched.launch_id);
        assert_eq!(events[1].settled_on, date("2026-11-10"));
    }

    #[tokio::test]
    async fn a_manual_payment_never_publishes() {
        let kit = Kit::new();
        let payment =
            RegisterEmployeePaymentUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    RegisterEmployeePaymentRequest {
                        retry: None,
                        employee_id: kit.employee("José"),
                        kind: Some("salary".to_string()),
                        reference_month: Some("2026-11".to_string()),
                        amount: 250_000,
                        days: None,
                        category_id: kit.category("Salários").id(),
                        notes: None,
                        due_on: Some(date("2026-11-07")),
                        paid_from: None,
                    },
                )
                .await
                .unwrap()
                .data;
        let title = kit
            .store
            .titles()
            .into_iter()
            .find(|title| title.origin().id() == Some(payment.id()))
            .unwrap();

        settle(&kit, title.id(), 250_000, "2026-11-07").await;

        assert!(settled_events(&kit).is_empty());
    }
}
