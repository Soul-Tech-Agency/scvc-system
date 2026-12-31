use std::sync::Arc;

use shared_kernel::events::{ActionPerformed, BalanceChange, MovementRegistered};
use shared_kernel::value_objects::MovementKind;
use shared_kernel::{Caller, RepositoryError, UseCaseError};
use sqlx::{AssertSqlSafe, PgPool};
use uuid::Uuid;

use super::company_data_repository::PgCompanyDataRepository;
use super::repositories as pg_repositories;
use super::testing::migrate;
use crate::application::ports::ticket_directory::ServiceTicketInfo;
use crate::application::repositories::traits::company_data_repository::CompanyDataRepository;
use crate::application::repositories::traits::service_contract_repository::{
    WAIVER_LEVELING_CHANGED, WaiverAmounts, WaiverGuard,
};
use crate::application::repositories::traits::unit_of_work::Changes;
use crate::application::usecases::Repositories;
use crate::application::usecases::company::purge::{
    PurgeCompanyFinanceRequest, PurgeCompanyFinanceUseCase,
};
use crate::application::usecases::fixtures::{Kit, inbox, moment, sacks};
use crate::application::usecases::movement::apply::{ApplyMovementRequest, ApplyMovementUseCase};
use crate::application::usecases::service_contract::fixtures::{request, ticket};
use crate::application::usecases::service_contract::link_register::{
    RegisterServiceTicketLinksRequest, RegisterServiceTicketLinksUseCase,
};
use crate::application::usecases::service_contract::link_remove::{
    RemoveServiceTicketLinkRequest, RemoveServiceTicketLinkUseCase,
};
use crate::application::usecases::service_contract::register::RegisterServiceContractUseCase;
use crate::application::usecases::shortfall_charge::approve::{
    ApproveShortfallChargeRequest, ApproveShortfallChargeUseCase,
};
use crate::application::usecases::shortfall_charge::dismiss::{
    DismissShortfallChargeRequest, DismissShortfallChargeUseCase,
};
use crate::enterprise::entities::service_contract::ServiceContract;
use crate::enterprise::entities::waiver_shortfall_charge::WaiverShortfallCharge;
use crate::enterprise::value_objects::waiver_shortfall::ShortfallChargeStatus;

const UP: &str =
    include_str!("../../../migrations/20261202100300_add_waiver_shortfall_charges.up.sql");
const DOWN: &str =
    include_str!("../../../migrations/20261202100300_add_waiver_shortfall_charges.down.sql");
const VALIDATE_UP: &str =
    include_str!("../../../migrations/20261202100400_validate_waiver_charge_constraints.up.sql");
const ON: &str = "2026-11-10T15:00:00Z";

struct Pg {
    pool: PgPool,
    kit: Kit,
    repositories: Repositories,
}

type ChargeRow = (i64, i64, String, Option<String>, Option<Uuid>, i64);

impl Pg {
    async fn new(pool: &PgPool) -> Self {
        migrate(pool).await;
        Self {
            pool: pool.clone(),
            kit: Kit::new(),
            repositories: pg_repositories(pool),
        }
    }

    async fn contract(&self) -> ServiceContract {
        RegisterServiceContractUseCase::new(self.repositories.clone(), self.kit.ports.clone())
            .handle(&self.kit.owner(), request(&self.kit))
            .await
            .unwrap()
            .data
            .contract
    }

    fn ticket(&self, sacks_count: i64) -> ServiceTicketInfo {
        let mut ticket = ticket(&self.kit);
        ticket.final_weight_grams = Some(sacks(sacks_count));
        self.kit
            .tickets
            .set_service(self.kit.company_id, ticket.clone());
        ticket
    }

    async fn link(&self, contract: Uuid, ticket: &ServiceTicketInfo) -> Result<(), UseCaseError> {
        RegisterServiceTicketLinksUseCase::new(self.repositories.clone(), self.kit.ports.clone())
            .handle(
                &self.kit.owner(),
                RegisterServiceTicketLinksRequest {
                    service_contract_id: contract,
                    ticket_ids: vec![ticket.id],
                },
            )
            .await
            .map(|_| ())
    }

    async fn unlink(
        &self,
        contract: Uuid,
        ticket: &ServiceTicketInfo,
    ) -> Result<Option<WaiverShortfallCharge>, UseCaseError> {
        RemoveServiceTicketLinkUseCase::new(self.repositories.clone())
            .handle(
                &self.kit.owner(),
                RemoveServiceTicketLinkRequest {
                    service_contract_id: contract,
                    ticket_id: ticket.id,
                },
            )
            .await
            .map(|response| response.shortfall_charge)
    }

    async fn exit(&self, sacks_count: i64) -> Result<(), UseCaseError> {
        let exit = MovementRegistered {
            origin: None,
            grain_debt_action_id: None,
            price_per_sack: None,
            due_on: None,
            residue_of_ticket_id: None,
            reverses_transfer_purpose: None,
            actor_user_id: None,
            covered_quantity: None,
            movement_id: Uuid::now_v7(),
            company_id: self.kit.company_id,
            product_id: self.kit.soybean.id,
            category: "grain".to_string(),
            kind: MovementKind::Exit,
            transfer_purpose: None,
            counterparty_id: None,
            source_ticket_id: None,
            input_purchase_id: None,
            purchase_id: None,
            reverses_id: None,
            occurred_at: moment(ON),
            changes: vec![BalanceChange {
                company_id: self.kit.company_id,
                product_id: self.kit.soybean.id,
                owner_id: Some(self.kit.producer),
                harvest_id: Some(self.kit.harvest.id),
                delta: -sacks(sacks_count),
            }],
        };
        ApplyMovementUseCase::new(self.repositories.clone(), self.kit.ports.clone())
            .handle(
                &self.kit.system(),
                ApplyMovementRequest {
                    movement: exit,
                    inbox: inbox("finance.MovementRegistered"),
                },
            )
            .await
            .map(|_| ())
    }

    async fn rows(&self) -> Vec<ChargeRow> {
        sqlx::query_as(
            "SELECT quantity, original_quantity, status, cancel_cause, cancel_ticket_id, version
             FROM finance.waiver_shortfall_charges WHERE company_id = $1
             ORDER BY created_at, id",
        )
        .bind(self.kit.company_id)
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    async fn charges(&self, contract: Uuid) -> Vec<WaiverShortfallCharge> {
        self.repositories
            .service_contracts
            .shortfall_charges(self.kit.company_id, &[contract])
            .await
            .unwrap()
    }
}

async fn run(pool: &PgPool, sql: &'static str) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::raw_sql(AssertSqlSafe(sql)).execute(&mut *tx).await?;
    tx.commit().await
}

fn conflict<T>(result: &Result<T, UseCaseError>) -> bool {
    matches!(
        result,
        Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
    )
}

#[sqlx::test(migrations = false)]
async fn an_unlink_charges_the_shortfall_and_later_links_reduce_and_cancel_it(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract().await.id();
    let (first, small, big) = (pg.ticket(490), pg.ticket(100), pg.ticket(490));
    pg.link(contract, &first).await.unwrap();
    pg.exit(400).await.unwrap();

    let created = pg.unlink(contract, &first).await.unwrap().unwrap();
    assert_eq!(
        pg.rows().await,
        [(sacks(400), sacks(400), "pending".to_string(), None, None, 1)]
    );
    let loaded = pg.charges(contract).await.remove(0);
    assert_eq!(
        (
            loaded.id(),
            loaded.quantity(),
            loaded.ticket_id(),
            loaded.created_by()
        ),
        (
            created.id(),
            created.quantity(),
            first.id,
            created.created_by()
        )
    );

    pg.link(contract, &small).await.unwrap();
    assert_eq!(
        pg.rows().await,
        [(sacks(300), sacks(400), "pending".to_string(), None, None, 2)]
    );
    let reduction: (i64, i64, String, Option<Uuid>, Option<Uuid>) = sqlx::query_as(
        "SELECT quantity_before, quantity_after, cause, ticket_id, withdrawal_id
         FROM finance.waiver_shortfall_charge_reductions WHERE charge_id = $1",
    )
    .bind(created.id())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        reduction,
        (
            sacks(400),
            sacks(300),
            "ticket_linked".to_string(),
            Some(small.id),
            None
        )
    );

    pg.link(contract, &big).await.unwrap();
    assert_eq!(
        pg.rows().await,
        [(
            sacks(300),
            sacks(400),
            "canceled".to_string(),
            Some("ticket_linked".to_string()),
            Some(big.id),
            3
        )]
    );
    let stored = pg.charges(contract).await.remove(0);
    assert_eq!(stored.status(), ShortfallChargeStatus::Canceled);
    assert_eq!(stored.reason(), Some("Novo ticket vinculado ao contrato"));
}

#[sqlx::test(migrations = false)]
async fn an_approval_writes_its_receivable_and_a_dismissal_its_reason(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract().await.id();
    let (first, second) = (pg.ticket(100), pg.ticket(100));
    pg.link(contract, &first).await.unwrap();
    pg.link(contract, &second).await.unwrap();
    pg.exit(200).await.unwrap();
    let approved = pg.unlink(contract, &first).await.unwrap().unwrap();
    let dismissed = pg.unlink(contract, &second).await.unwrap().unwrap();

    let charge = ApproveShortfallChargeUseCase::new(pg.repositories.clone(), pg.kit.ports.clone())
        .handle(
            &pg.kit.owner(),
            ApproveShortfallChargeRequest {
                id: approved.id(),
                version: approved.version(),
                fee_per_sack: Some(200),
                due_on: None,
            },
        )
        .await
        .unwrap()
        .data;
    DismissShortfallChargeUseCase::new(pg.repositories.clone())
        .handle(
            &pg.kit.owner(),
            DismissShortfallChargeRequest {
                id: dismissed.id(),
                version: dismissed.version(),
                reason: "Cliente parceiro".to_string(),
            },
        )
        .await
        .unwrap();

    let title: (String, Uuid, i64) = sqlx::query_as(
        "SELECT t.origin, t.origin_id, i.amount FROM finance.titles t
         JOIN finance.installments i ON i.title_id = t.id WHERE t.id = $1",
    )
    .bind(charge.title_id().unwrap())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        title,
        ("waiver_shortfall_charge".to_string(), approved.id(), 20_000)
    );
    let statuses = pg
        .repositories
        .titles
        .origin_statuses(
            pg.kit.company_id,
            &[
                crate::enterprise::value_objects::title_origin::TitleOrigin::WaiverShortfallCharge(
                    approved.id(),
                ),
            ],
        )
        .await
        .unwrap();
    assert_eq!(statuses[&approved.id()], "approved");
    let stored = pg.charges(contract).await;
    let reloaded = stored
        .iter()
        .find(|stored| stored.id() == approved.id())
        .unwrap();
    assert_eq!(charge.version(), approved.version() + 1);
    assert_eq!(reloaded.version(), charge.version());
    let dismissed = stored
        .iter()
        .find(|charge| charge.id() == dismissed.id())
        .unwrap();
    assert_eq!(dismissed.reason(), Some("Cliente parceiro"));
    assert_eq!(dismissed.status(), ShortfallChargeStatus::Dismissed);
}

#[sqlx::test(migrations = false)]
async fn a_leveling_read_before_another_change_is_refused_as_a_conflict(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract().await;
    let mut changes = Changes::audited(ActionPerformed::new(
        &Caller::system(None),
        "finance.test",
        "service_contract",
        contract.id(),
    ));
    changes.service.waiver_guards.push(WaiverGuard {
        company_id: pg.kit.company_id,
        service_contract_id: contract.id(),
        partner_id: contract.partner_id(),
        product_id: contract.product_id(),
        amounts: WaiverAmounts {
            measured: sacks(1),
            waived: 0,
        },
    });

    let refused = pg.repositories.unit_of_work.commit(changes).await;

    assert!(matches!(
        refused,
        Err(RepositoryError::Conflict(name)) if name == WAIVER_LEVELING_CHANGED
    ));
}

#[sqlx::test(migrations = false)]
async fn an_unlink_and_a_withdrawal_at_once_on_two_contracts_never_deadlock(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let older = pg.contract().await.id();
    let newer = pg.contract().await.id();
    for round in 0..4 {
        let (left, right) = (pg.ticket(50), pg.ticket(50));
        pg.link(older, &left).await.unwrap();
        pg.link(newer, &right).await.unwrap();
        let (contract, ticket) = if round % 2 == 0 {
            (older, &left)
        } else {
            (newer, &right)
        };

        let (unlinked, exited) = tokio::join!(pg.unlink(contract, ticket), pg.exit(30));

        assert!(unlinked.is_ok() || conflict(&unlinked), "{unlinked:?}");
        assert!(exited.is_ok() || conflict(&exited), "{exited:?}");
    }
}

#[sqlx::test(migrations = false)]
async fn an_approval_and_a_leveling_that_cancels_the_same_charge_never_both_win(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract().await.id();
    let first = pg.ticket(100);
    pg.link(contract, &first).await.unwrap();
    pg.exit(100).await.unwrap();
    let charge = pg.unlink(contract, &first).await.unwrap().unwrap();
    let back = pg.ticket(100);

    let approve = ApproveShortfallChargeUseCase::new(pg.repositories.clone(), pg.kit.ports.clone());
    let owner = pg.kit.owner();

    let (approved, linked) = tokio::join!(
        approve.handle(
            &owner,
            ApproveShortfallChargeRequest {
                id: charge.id(),
                version: charge.version(),
                fee_per_sack: Some(200),
                due_on: None,
            },
        ),
        pg.link(contract, &back)
    );

    let stored = pg.charges(contract).await.remove(0);
    match stored.status() {
        ShortfallChargeStatus::Approved => assert!(approved.is_ok(), "{linked:?}"),
        ShortfallChargeStatus::Canceled => {
            assert!(linked.is_ok());
            assert!(conflict(&approved), "{:?}", approved.map(|_| ()));
        }
        other => panic!("{other:?}: {:?} {linked:?}", approved.map(|_| ())),
    }
}

#[sqlx::test(migrations = false)]
async fn the_company_purge_deletes_and_counts_charges_and_reductions(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract().await.id();
    let (first, small) = (pg.ticket(100), pg.ticket(10));
    pg.link(contract, &first).await.unwrap();
    pg.exit(100).await.unwrap();
    let charge = pg.unlink(contract, &first).await.unwrap().unwrap();
    pg.link(contract, &small).await.unwrap();
    ApproveShortfallChargeUseCase::new(pg.repositories.clone(), pg.kit.ports.clone())
        .handle(
            &pg.kit.owner(),
            ApproveShortfallChargeRequest {
                id: charge.id(),
                version: charge.version() + 1,
                fee_per_sack: Some(200),
                due_on: None,
            },
        )
        .await
        .unwrap();

    let counts = PgCompanyDataRepository::new(pool.clone())
        .count(pg.kit.company_id)
        .await
        .unwrap();
    assert_eq!(
        (
            counts.waiver_shortfall_charges,
            counts.waiver_shortfall_charge_reductions
        ),
        (1, 1)
    );
    PurgeCompanyFinanceUseCase::new(
        Arc::new(PgCompanyDataRepository::new(pool.clone())),
        pg.repositories.unit_of_work.clone(),
        pg.kit.storage.clone(),
    )
    .handle(
        &pg.kit.system(),
        PurgeCompanyFinanceRequest {
            inbox: inbox("finance.CompanyPurged"),
        },
    )
    .await
    .unwrap();

    assert!(pg.rows().await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn the_database_refuses_charges_and_reductions_out_of_their_checks(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract().await.id();
    let first = pg.ticket(100);
    pg.link(contract, &first).await.unwrap();
    pg.exit(100).await.unwrap();
    let charge = pg.unlink(contract, &first).await.unwrap().unwrap();

    for (sql, name) in [
        (
            "UPDATE finance.waiver_shortfall_charges SET quantity = original_quantity + 1",
            "waiver_shortfall_charges_original_check",
        ),
        (
            "UPDATE finance.waiver_shortfall_charges SET status = 'canceled', decided_at = now(),
               reason = 'x'",
            "waiver_shortfall_charges_cancel_check",
        ),
        (
            "UPDATE finance.waiver_shortfall_charges SET status = 'dismissed', decided_at = now()",
            "waiver_shortfall_charges_reason_check",
        ),
        (
            "UPDATE finance.waiver_shortfall_charges SET status = 'approved', decided_at = now()",
            "waiver_shortfall_charges_approved_check",
        ),
        (
            "UPDATE finance.waiver_shortfall_charges SET fee_per_sack = 0",
            "waiver_shortfall_charges_fee_check",
        ),
    ] {
        let error = sqlx::query(AssertSqlSafe(sql))
            .execute(&pool)
            .await
            .unwrap_err();
        assert_eq!(
            error.as_database_error().and_then(|db| db.constraint()),
            Some(name)
        );
    }
    let reduction = sqlx::query(
        "INSERT INTO finance.waiver_shortfall_charge_reductions
           (id, company_id, charge_id, quantity_before, quantity_after, cause, ticket_id,
            withdrawal_id, created_at)
         VALUES ($1, $2, $3, 10, 5, 'ticket_linked', NULL, NULL, now())",
    )
    .bind(Uuid::now_v7())
    .bind(pg.kit.company_id)
    .bind(charge.id())
    .execute(&pool)
    .await
    .unwrap_err();
    assert_eq!(
        reduction.as_database_error().and_then(|db| db.constraint()),
        Some("waiver_shortfall_charge_reductions_subject_check")
    );
}

#[sqlx::test(migrations = false)]
async fn the_migration_widens_the_origin_with_or_without_sale_allocation_and_goes_down_when_empty(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let origins = || async {
        let def: String = sqlx::query_scalar(
            "SELECT pg_get_constraintdef(oid) FROM pg_constraint
             WHERE conrelid = 'finance.titles'::regclass AND conname = 'titles_origin_check'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        def
    };
    assert!(origins().await.contains("waiver_shortfall_charge"));

    super::testing::revert_after(&pool, "20261202100300").await;
    run(&pool, DOWN).await.unwrap();
    assert!(!origins().await.contains("waiver_shortfall_charge"));
    let column: Option<String> = sqlx::query_scalar(
        "SELECT column_name::text FROM information_schema.columns
         WHERE table_schema = 'finance' AND table_name = 'settings'
           AND column_name = 'shortfall_charge_term_business_days'",
    )
    .fetch_optional(&pool)
    .await
    .unwrap();
    assert!(column.is_none());

    sqlx::raw_sql(
        "ALTER TABLE finance.titles DROP CONSTRAINT titles_origin_check;
         ALTER TABLE finance.titles ADD CONSTRAINT titles_origin_check CHECK (origin IN
           ('manual', 'purchase', 'sale', 'fixation', 'withdrawal', 'freight', 'input_purchase',
            'brokerage', 'monthly_withholding', 'employee_payment', 'intercompany_receivable',
            'intercompany_payable', 'service_statement', 'sale_allocation'))",
    )
    .execute(&pool)
    .await
    .unwrap();
    run(&pool, UP).await.unwrap();
    run(&pool, VALIDATE_UP).await.unwrap();
    let widened = origins().await;
    assert!(widened.contains("sale_allocation") && widened.contains("waiver_shortfall_charge"));
    super::testing::reapply_after(&pool, "20261202100400").await;

    let contract = pg.contract().await.id();
    let first = pg.ticket(100);
    pg.link(contract, &first).await.unwrap();
    pg.exit(100).await.unwrap();
    pg.unlink(contract, &first).await.unwrap().unwrap();
    let refused = run(&pool, DOWN).await.unwrap_err().to_string();
    assert!(
        refused.contains("waiver shortfall charges exist"),
        "{refused}"
    );
}

#[sqlx::test(migrations = false)]
async fn the_migration_refuses_an_unknown_origin_set(pool: PgPool) {
    Pg::new(&pool).await;
    super::testing::revert_after(&pool, "20261202100300").await;
    run(&pool, DOWN).await.unwrap();
    sqlx::raw_sql(
        "ALTER TABLE finance.titles DROP CONSTRAINT titles_origin_check;
         ALTER TABLE finance.titles ADD CONSTRAINT titles_origin_check
           CHECK (origin IN ('manual', 'purchase'))",
    )
    .execute(&pool)
    .await
    .unwrap();

    let refused = run(&pool, UP).await.unwrap_err().to_string();

    assert!(refused.contains("not in a known shape"), "{refused}");
}

impl Pg {
    fn exit_movement(&self, sacks_count: i64) -> MovementRegistered {
        MovementRegistered {
            origin: None,
            grain_debt_action_id: None,
            price_per_sack: None,
            due_on: None,
            residue_of_ticket_id: None,
            reverses_transfer_purpose: None,
            actor_user_id: None,
            covered_quantity: None,
            movement_id: Uuid::now_v7(),
            company_id: self.kit.company_id,
            product_id: self.kit.soybean.id,
            category: "grain".to_string(),
            kind: MovementKind::Exit,
            transfer_purpose: None,
            counterparty_id: None,
            source_ticket_id: None,
            input_purchase_id: None,
            purchase_id: None,
            reverses_id: None,
            occurred_at: moment(ON),
            changes: vec![BalanceChange {
                company_id: self.kit.company_id,
                product_id: self.kit.soybean.id,
                owner_id: Some(self.kit.producer),
                harvest_id: Some(self.kit.harvest.id),
                delta: -sacks(sacks_count),
            }],
        }
    }

    async fn apply(&self, movement: MovementRegistered) -> Result<(), UseCaseError> {
        ApplyMovementUseCase::new(self.repositories.clone(), self.kit.ports.clone())
            .handle(
                &self.kit.system(),
                ApplyMovementRequest {
                    movement,
                    inbox: inbox("finance.MovementRegistered"),
                },
            )
            .await
            .map(|_| ())
    }

    async fn withdrawal_of(&self, movement_id: Uuid) -> Uuid {
        sqlx::query_scalar("SELECT id FROM finance.withdrawals WHERE movement_id = $1")
            .bind(movement_id)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn uncovered_beyond_charges(&self, contract: Uuid) -> i64 {
        sqlx::query_scalar(
            "SELECT (GREATEST(0,
                 COALESCE((SELECT SUM(a.quantity) FROM finance.withdrawal_waiver_allocations a
                           JOIN finance.withdrawals w ON w.id = a.withdrawal_id
                           WHERE a.service_contract_id = $1 AND a.ended_at IS NULL
                             AND w.status IN ('pending', 'priced')), 0)
               - COALESCE((SELECT SUM(measured_grams) FROM finance.service_ticket_links
                           WHERE service_contract_id = $1), 0))
               - COALESCE((SELECT SUM(quantity) FROM finance.waiver_shortfall_charges
                           WHERE service_contract_id = $1 AND status <> 'canceled'), 0))::bigint",
        )
        .bind(contract)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }
}

#[sqlx::test(migrations = false)]
async fn a_waived_withdrawal_canceled_reduces_the_charge_and_one_reversed_cancels_it(pool: PgPool) {
    use crate::application::usecases::withdrawal::cancel::{
        CancelWithdrawalRequest, CancelWithdrawalUseCase,
    };
    let pg = Pg::new(&pool).await;
    let contract = pg.contract().await.id();
    let ticket = pg.ticket(40);
    pg.link(contract, &ticket).await.unwrap();
    let (first, second) = (pg.exit_movement(20), pg.exit_movement(20));
    pg.apply(first.clone()).await.unwrap();
    pg.apply(second.clone()).await.unwrap();
    pg.unlink(contract, &ticket).await.unwrap().unwrap();
    let first_id = pg.withdrawal_of(first.movement_id).await;
    let second_id = pg.withdrawal_of(second.movement_id).await;

    CancelWithdrawalUseCase::new(pg.repositories.clone())
        .handle(
            &pg.kit.member(&["withdrawal:update"]),
            CancelWithdrawalRequest { id: first_id },
        )
        .await
        .unwrap();

    let reduction: (i64, i64, String, Option<Uuid>, Option<Uuid>, Option<Uuid>) = sqlx::query_as(
        "SELECT quantity_before, quantity_after, cause, ticket_id, withdrawal_id, movement_id
             FROM finance.waiver_shortfall_charge_reductions WHERE company_id = $1",
    )
    .bind(pg.kit.company_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        reduction,
        (
            sacks(40),
            sacks(20),
            "withdrawal_canceled".to_string(),
            None,
            Some(first_id),
            None
        )
    );
    let rows = pg.rows().await;
    assert_eq!(
        (rows[0].0, rows[0].1, rows[0].2.as_str(), rows[0].5),
        (sacks(20), sacks(40), "pending", 2)
    );

    let reversal = MovementRegistered {
        movement_id: Uuid::now_v7(),
        kind: MovementKind::Reversal,
        reverses_id: Some(second.movement_id),
        changes: second
            .changes
            .iter()
            .map(|change| BalanceChange {
                delta: -change.delta,
                ..change.clone()
            })
            .collect(),
        ..second.clone()
    };
    pg.apply(reversal.clone()).await.unwrap();

    let canceled: (
        String,
        Option<String>,
        Option<Uuid>,
        Option<Uuid>,
        Option<Uuid>,
        String,
    ) = sqlx::query_as(
        "SELECT status, cancel_cause, cancel_ticket_id, cancel_withdrawal_id,
                    cancel_movement_id, reason
             FROM finance.waiver_shortfall_charges WHERE company_id = $1",
    )
    .bind(pg.kit.company_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        canceled,
        (
            "canceled".to_string(),
            Some("withdrawal_reversed".to_string()),
            None,
            Some(second_id),
            Some(reversal.movement_id),
            "Retirada isenta estornada".to_string()
        )
    );
    assert_eq!(pg.uncovered_beyond_charges(contract).await, 0);
}

#[sqlx::test(migrations = false)]
async fn a_canceled_withdrawal_spilled_over_two_contracts_levels_both(pool: PgPool) {
    use crate::application::usecases::withdrawal::cancel::{
        CancelWithdrawalRequest, CancelWithdrawalUseCase,
    };
    let pg = Pg::new(&pool).await;
    let older = pg.contract().await.id();
    let newer = pg.contract().await.id();
    let (left, right) = (pg.ticket(40), pg.ticket(30));
    pg.link(older, &left).await.unwrap();
    pg.link(newer, &right).await.unwrap();
    let exit = pg.exit_movement(70);
    pg.apply(exit.clone()).await.unwrap();
    pg.unlink(older, &left).await.unwrap().unwrap();
    pg.unlink(newer, &right).await.unwrap().unwrap();

    CancelWithdrawalUseCase::new(pg.repositories.clone())
        .handle(
            &pg.kit.owner(),
            CancelWithdrawalRequest {
                id: pg.withdrawal_of(exit.movement_id).await,
            },
        )
        .await
        .unwrap();

    let statuses: Vec<(i64, String, Option<String>)> = sqlx::query_as(
        "SELECT quantity, status, cancel_cause FROM finance.waiver_shortfall_charges
         WHERE company_id = $1 ORDER BY quantity",
    )
    .bind(pg.kit.company_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        statuses,
        vec![
            (
                sacks(30),
                "canceled".to_string(),
                Some("withdrawal_canceled".to_string())
            ),
            (
                sacks(40),
                "canceled".to_string(),
                Some("withdrawal_canceled".to_string())
            ),
        ]
    );
}

#[sqlx::test(migrations = false)]
async fn a_correction_and_a_withdrawal_at_once_never_deadlock_nor_leave_sacks_uncovered(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract().await.id();
    for _ in 0..4 {
        let ticket = pg.ticket(100);
        pg.link(contract, &ticket).await.unwrap();
        let correction = MovementRegistered {
            kind: MovementKind::Entry,
            source_ticket_id: Some(ticket.id),
            changes: vec![BalanceChange {
                company_id: pg.kit.company_id,
                product_id: pg.kit.soybean.id,
                owner_id: Some(pg.kit.producer),
                harvest_id: Some(pg.kit.harvest.id),
                delta: sacks(40),
            }],
            ..pg.exit_movement(0)
        };

        let (corrected, exited) = tokio::join!(pg.apply(correction), pg.exit(80));

        assert!(corrected.is_ok() || conflict(&corrected), "{corrected:?}");
        assert!(exited.is_ok() || conflict(&exited), "{exited:?}");
        assert!(pg.uncovered_beyond_charges(contract).await <= 0);
    }
}
