//! ADR 0015 Delta A.4 addendum on the line that carries #78: an inter-company payment (ADR 0025)
//! that settles a scheduled-salary payable publishes `ScheduledSalarySettled` through the unit
//! of work like any other settlement (cross-feature test 1), and every kind the live
//! `settlements_kind_check` allows counts towards "fully settled" (test 3).
use std::collections::{BTreeSet, HashSet};
use std::sync::Arc;

use shared_kernel::events::{
    ActionPerformed, Event, EventEnvelope, InboxEntry, ScheduledSalarySettled,
};
use shared_kernel::{Actor, Caller};
use sqlx::PgPool;
use uuid::Uuid;

use super::repositories as pg_repositories;
use super::testing::migrate;
use crate::application::ports::fakes::owner_directory::FakeOwnerDirectory;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::employee_payment::salary_settled::{
    SettledPayable, settled_payables,
};
use crate::application::usecases::employee_payment::scheduled_salary::{
    RegisterScheduledSalaryOutcome, RegisterScheduledSalaryRequest, RegisterScheduledSalaryUseCase,
};
use crate::application::usecases::fixtures::{Kit, date};
use crate::application::usecases::intercompany::register::{
    RegisterIntercompanyPaymentRequest, RegisterIntercompanyPaymentUseCase,
};
use crate::application::usecases::intercompany::remove::{
    RemoveIntercompanyPaymentRequest, RemoveIntercompanyPaymentUseCase,
};
use crate::application::usecases::sharing::Sharing;
use crate::application::usecases::sharing::register_link::{
    RegisterSharingLinkRequest, RegisterSharingLinkUseCase,
};
use crate::application::usecases::sharing::register_offer::{
    RegisterAccountOfferRequest, RegisterAccountOfferUseCase,
};
use crate::enterprise::entities::account::Account;
use crate::enterprise::entities::category::Category;
use crate::enterprise::entities::settlement::{
    IntercompanySettlementDraft, Settlement, SettlementDraft,
};
use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
use crate::enterprise::value_objects::account_kind::AccountKind;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

const SALARY: i64 = 250_000;

/// B (`kit.company_id`) owes José's salary; A (`farm`) offers B its card. One owner owns both.
struct Pg {
    pool: PgPool,
    kit: Kit,
    sharing: Sharing,
    salaries: Category,
    farm: Uuid,
    owner: Uuid,
    card: Uuid,
}

struct Launched {
    launch_id: Uuid,
    employee_payment_id: Uuid,
    title_id: Uuid,
}

impl Pg {
    async fn new(pool: &PgPool) -> Self {
        migrate(pool).await;
        let kit = Kit::new();
        let repositories = pg_repositories(pool);
        let defaults = Category::defaults(kit.company_id).unwrap();
        let action = ActionPerformed::new(
            &Caller::system(None),
            "finance.test",
            "company",
            kit.company_id,
        );
        repositories
            .categories
            .ensure_defaults(kit.company_id, &defaults, &action)
            .await
            .unwrap();
        let salaries = defaults
            .into_iter()
            .find(|category| category.name() == "Salários")
            .unwrap();

        let (farm, owner) = (Uuid::now_v7(), Uuid::now_v7());
        let owners = Arc::new(FakeOwnerDirectory::default());
        owners.company(kit.company_id, "Cerealista Pioneiro");
        owners.company(farm, "Fazenda São Carlos");
        owners.own(kit.company_id, owner);
        owners.own(farm, owner);
        let sharing = Sharing {
            repositories,
            owners,
            credit_offered: false,
        };

        let card = Account::new(
            farm,
            "Cartão SCVC",
            AccountKind::Card,
            None,
            0,
            date("2026-01-01"),
        )
        .unwrap();
        let mut changes = Changes::audited(ActionPerformed::new(
            &Caller::system(None),
            "finance.test",
            "account",
            card.id(),
        ));
        changes.accounts.push(Stored::New(card.clone()));
        assert!(
            sharing
                .repositories
                .unit_of_work
                .commit(changes)
                .await
                .unwrap()
        );

        let pg = Self {
            pool: pool.clone(),
            kit,
            sharing,
            salaries,
            farm,
            owner,
            card: card.id(),
        };
        let link = RegisterSharingLinkUseCase::new(pg.sharing.clone())
            .handle(
                &pg.owner_in(pg.kit.company_id),
                RegisterSharingLinkRequest { company_id: farm },
            )
            .await
            .unwrap();
        RegisterAccountOfferUseCase::new(pg.sharing.clone())
            .handle(
                &pg.owner_in(farm),
                RegisterAccountOfferRequest {
                    link_id: link.id,
                    account_id: pg.card,
                },
            )
            .await
            .unwrap();
        pg
    }

    fn owner_in(&self, company_id: Uuid) -> Actor {
        Actor::user(None, self.owner, company_id, true, BTreeSet::new())
    }

    /// A member of B, as ADR 0025 binds the inter-company permissions.
    fn member(&self, permissions: &[&str]) -> Actor {
        Actor::user(
            None,
            Uuid::now_v7(),
            self.kit.company_id,
            false,
            permissions.iter().map(|p| p.to_string()).collect(),
        )
    }

    async fn launch(&self) -> Launched {
        let launch_id = Uuid::now_v7();
        let outcome = RegisterScheduledSalaryUseCase::new(
            self.sharing.repositories.clone(),
            self.kit.ports.clone(),
        )
        .handle(
            &self.kit.system(),
            RegisterScheduledSalaryRequest {
                launch_id,
                partner_id: self.kit.employee("José"),
                reference_month: date("2026-11-01"),
                amount: SALARY,
                due_on: date("2026-11-07"),
                category_id: self.salaries.id(),
                inbox: InboxEntry {
                    event_id: Uuid::now_v7(),
                    subscriber: "finance.EmployeeSalaryLaunchRequested",
                },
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

    /// B pays its payable with A's offered card.
    async fn pay(&self, payer: &Actor, title_id: Uuid, amount: i64, settled_on: &str) -> Uuid {
        RegisterIntercompanyPaymentUseCase::new(self.sharing.clone())
            .handle(
                payer,
                RegisterIntercompanyPaymentRequest {
                    installments: None,
                    retry: None,
                    title_id,
                    installment_number: 1,
                    account_id: self.card,
                    amount,
                    interest: 0,
                    discount: 0,
                    settled_on: date(settled_on),
                    version: None,
                },
            )
            .await
            .unwrap()
            .data
            .id
    }

    /// The estorno from B's side (`DELETE /intercompany-payments/{id}`).
    async fn reverse(&self, payment_id: Uuid) {
        RemoveIntercompanyPaymentUseCase::new(self.sharing.clone())
            .handle(
                &self.member(&["settlement:delete", "shared_account:use"]),
                RemoveIntercompanyPaymentRequest {
                    id: payment_id,
                    reason: "Lançada em duplicidade.".to_string(),
                },
            )
            .await
            .unwrap();
    }

    async fn settled_events(&self) -> Vec<EventEnvelope> {
        let rows: Vec<serde_json::Value> = sqlx::query_scalar(
            "SELECT payload FROM outbox.events WHERE event_type = $1 ORDER BY id",
        )
        .bind(ScheduledSalarySettled::TYPE)
        .fetch_all(&self.pool)
        .await
        .unwrap();
        rows.into_iter()
            .map(|payload| serde_json::from_value(payload).unwrap())
            .collect()
    }

    async fn settled(&self) -> Vec<ScheduledSalarySettled> {
        self.settled_events()
            .await
            .iter()
            .map(|envelope| envelope.decode().unwrap())
            .collect()
    }

    async fn installment_settled(&self, title_id: Uuid) -> i64 {
        sqlx::query_scalar("SELECT settled FROM finance.installments WHERE title_id = $1")
            .bind(title_id)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }
}

fn payer_permissions() -> [&'static str; 2] {
    ["settlement:create", "shared_account:use"]
}

#[sqlx::test(migrations = false)]
async fn an_intercompany_payment_that_settles_the_salary_in_full_enqueues_one_event_in_b(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let launched = pg.launch().await;
    let payer = pg.member(&payer_permissions());

    pg.pay(&payer, launched.title_id, SALARY, "2026-11-07")
        .await;

    assert_eq!(pg.installment_settled(launched.title_id).await, SALARY);
    assert_eq!(
        pg.settled().await,
        vec![ScheduledSalarySettled {
            company_id: pg.kit.company_id,
            launch_id: launched.launch_id,
            employee_payment_id: launched.employee_payment_id,
            title_id: launched.title_id,
            settled_on: date("2026-11-07"),
        }]
    );
    let events = pg.settled_events().await;
    assert_eq!(events.len(), 1);
    assert_eq!(&events[0].actor, payer.caller().kind());
    assert_ne!(pg.farm, pg.kit.company_id);
}

#[sqlx::test(migrations = false)]
async fn a_partial_intercompany_payment_enqueues_nothing_until_another_completes_it(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let launched = pg.launch().await;
    let payer = pg.member(&payer_permissions());

    pg.pay(&payer, launched.title_id, 100_000, "2026-11-05")
        .await;
    assert_eq!(pg.installment_settled(launched.title_id).await, 100_000);
    assert!(pg.settled().await.is_empty());

    pg.pay(&payer, launched.title_id, SALARY - 100_000, "2026-11-07")
        .await;
    let settled = pg.settled().await;
    assert_eq!(settled.len(), 1);
    assert_eq!(settled[0].launch_id, launched.launch_id);
    assert_eq!(settled[0].settled_on, date("2026-11-07"));
}

#[sqlx::test(migrations = false)]
async fn a_reversal_enqueues_nothing_and_a_second_payment_after_it_enqueues_again(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let launched = pg.launch().await;
    let payer = pg.member(&payer_permissions());
    let first = pg
        .pay(&payer, launched.title_id, SALARY, "2026-11-07")
        .await;
    assert_eq!(pg.settled().await.len(), 1);

    pg.reverse(first).await;
    assert_eq!(pg.installment_settled(launched.title_id).await, 0);
    assert_eq!(pg.settled().await.len(), 1);

    pg.pay(&payer, launched.title_id, SALARY, "2026-11-10")
        .await;
    let settled = pg.settled().await;
    assert_eq!(settled.len(), 2);
    assert_eq!(settled[1].launch_id, launched.launch_id);
    assert_eq!(settled[1].employee_payment_id, launched.employee_payment_id);
    assert_eq!(settled[1].settled_on, date("2026-11-10"));
    let ids: HashSet<Uuid> = pg
        .settled_events()
        .await
        .iter()
        .map(|event| event.id)
        .collect();
    assert_eq!(ids.len(), 2);
}

/// The kinds `finance.settlements` accepts, read from the live constraint.
async fn live_settlement_kinds(pool: &PgPool) -> BTreeSet<String> {
    let definition: String = sqlx::query_scalar(
        "SELECT pg_get_constraintdef(oid) FROM pg_constraint
         WHERE conrelid = 'finance.settlements'::regclass AND conname = 'settlements_kind_check'",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    let kinds: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT m[1] FROM regexp_matches($1, 'kind = ''([a-z_]+)''', 'g') AS m",
    )
    .bind(&definition)
    .fetch_all(pool)
    .await
    .unwrap();
    assert!(!kinds.is_empty(), "no kind found in {definition}");
    kinds.into_iter().collect()
}

/// A settlement of `kind` paying `amount` of the title's first installment. A kind added to
/// `settlements_kind_check` lands in the panic until whoever adds it decides here whether it
/// publishes `ScheduledSalarySettled` (ADR 0015 Delta A.4 addendum: every kind does).
fn settlement_of_kind(kind: &str, title: &Title, amount: i64) -> Settlement {
    let settled_on = date("2026-11-07");
    let settlement = match kind {
        "payment" => Settlement::new(SettlementDraft {
            company_id: title.company_id(),
            title_id: title.id(),
            installment_number: 1,
            account_id: Uuid::now_v7(),
            amount,
            interest: 0,
            discount: 0,
            settled_on,
        }),
        "offset" => Settlement::offset(
            title.company_id(),
            Uuid::now_v7(),
            title.id(),
            1,
            amount,
            settled_on,
        ),
        "intercompany" => Settlement::intercompany(IntercompanySettlementDraft {
            company_id: title.company_id(),
            payment_id: Uuid::now_v7(),
            title_id: title.id(),
            installment_number: 1,
            amount,
            interest: 0,
            discount: 0,
            settled_on,
        }),
        other => panic!(
            "settlement kind '{other}' is not classified for ScheduledSalarySettled: decide \
             whether it publishes (ADR 0015 Delta A.4 addendum) and add it here"
        ),
    }
    .unwrap();
    assert_eq!(settlement.kind().as_str(), kind);
    settlement
}

#[sqlx::test(migrations = false)]
async fn every_live_settlement_kind_counts_towards_fully_settled(pool: PgPool) {
    migrate(&pool).await;
    let kinds = live_settlement_kinds(&pool).await;
    assert!(
        ["payment", "offset", "intercompany"]
            .iter()
            .all(|kind| kinds.contains(*kind)),
        "{kinds:?}"
    );

    for kind in &kinds {
        let payment_id = Uuid::now_v7();
        let mut title = Title::new(TitleDraft {
            company_id: Uuid::now_v7(),
            kind: TitleKind::Payable,
            partner_id: Some(Uuid::now_v7()),
            description: "Salário de novembro",
            category_id: Uuid::now_v7(),
            origin: TitleOrigin::EmployeePayment(payment_id),
            installments: vec![InstallmentDraft {
                due_on: date("2026-11-07"),
                amount: SALARY,
            }],
        })
        .unwrap()
        .reloaded();
        let partial = settlement_of_kind(kind, &title, SALARY - 1);
        let mut partially = title.clone();
        partially.settle(1, SALARY - 1).unwrap();
        let rest = settlement_of_kind(kind, &title, SALARY);
        title.settle(1, SALARY).unwrap();

        assert!(
            settled_payables(&Changes {
                settlements: vec![Stored::New(partial)],
                titles: vec![Stored::Changed(partially)],
                ..Changes::default()
            })
            .is_empty(),
            "a partial '{kind}' settlement selected the payable"
        );
        assert_eq!(
            settled_payables(&Changes {
                settlements: vec![Stored::New(rest)],
                titles: vec![Stored::Changed(title.clone())],
                ..Changes::default()
            }),
            vec![SettledPayable {
                company_id: title.company_id(),
                title_id: title.id(),
                employee_payment_id: payment_id,
                settled_on: Some(date("2026-11-07")),
            }],
            "a full '{kind}' settlement did not select the payable"
        );
    }
}
