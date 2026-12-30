use shared_kernel::events::{ActionPerformed, BalanceChange, MovementRegistered};
use shared_kernel::value_objects::MovementKind;
use shared_kernel::{Caller, PageRequest};
use sqlx::{AssertSqlSafe, PgPool};
use uuid::Uuid;

use super::repositories as pg_repositories;
use super::testing::{migrate, reapply_after, revert_after};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::repositories::traits::withdrawal_repository::WithdrawalFilter;
use crate::application::usecases::Repositories;
use crate::application::usecases::fixtures::{Kit, inbox, moment, sacks};
use crate::application::usecases::movement::apply::{ApplyMovementRequest, ApplyMovementUseCase};
use crate::application::usecases::settings::update::{
    UpdateSettingsRequest, UpdateSettingsUseCase,
};
use crate::application::usecases::withdrawal::update::{
    UpdateWithdrawalRequest, UpdateWithdrawalUseCase,
};
use crate::enterprise::entities::withdrawal::{Withdrawal, WithdrawalDraft};
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::fee_exemption::FeeExemption;

const DOWN: &str = include_str!(
    "../../../migrations/20261203100000_add_shareholder_withdrawal_fee_exemption.down.sql"
);

struct Pg {
    pool: PgPool,
    kit: Kit,
    repositories: Repositories,
}

impl Pg {
    async fn new(pool: &PgPool) -> Self {
        migrate(pool).await;
        Self::joined(pool)
    }

    fn joined(pool: &PgPool) -> Self {
        Self {
            pool: pool.clone(),
            kit: Kit::new(),
            repositories: pg_repositories(pool),
        }
    }

    fn settings_request(&self) -> UpdateSettingsRequest {
        UpdateSettingsRequest {
            withdrawal_markup_per_sack: None,
            drying_cleaning_fee_per_sack: None,
            shareholder_ids: None,
            buyer_payment_business_days: None,
            producer_payment_business_days: None,
            shortfall_charge_term_business_days: None,
            shareholder_withdrawals_fee_free: None,
        }
    }

    async fn update_settings(&self, request: UpdateSettingsRequest) {
        UpdateSettingsUseCase::new(self.repositories.clone(), self.kit.ports.clone())
            .handle(&self.kit.owner(), request)
            .await
            .unwrap();
    }

    async fn switch_on(&self, fee: i64) {
        self.update_settings(UpdateSettingsRequest {
            drying_cleaning_fee_per_sack: Some(fee),
            shareholder_ids: Some(vec![self.kit.producer]),
            shareholder_withdrawals_fee_free: Some(true),
            ..self.settings_request()
        })
        .await;
    }

    async fn exit(&self, owner: Uuid, sacks_count: i64) {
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
            occurred_at: moment("2026-11-10T15:00:00Z"),
            changes: vec![BalanceChange {
                company_id: self.kit.company_id,
                product_id: self.kit.soybean.id,
                owner_id: Some(owner),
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
            .unwrap();
    }

    fn draft(&self, producer: Uuid) -> Withdrawal {
        Withdrawal::new(WithdrawalDraft {
            company_id: self.kit.company_id,
            movement_id: Uuid::now_v7(),
            ticket_id: None,
            producer_id: producer,
            product_id: self.kit.soybean.id,
            quantity: sacks(100),
            occurred_at: moment("2026-11-10T15:00:00Z"),
            harvest_id: Some(self.kit.harvest.id),
        })
        .unwrap()
    }

    async fn save(&self, withdrawal: &Withdrawal) -> Uuid {
        let mut changes = Changes::audited(ActionPerformed::new(
            &Caller::system(None),
            "finance.test",
            "withdrawal",
            withdrawal.id(),
        ));
        changes.withdrawals.push(Stored::New(withdrawal.clone()));
        assert!(
            self.repositories
                .unit_of_work
                .commit(changes)
                .await
                .unwrap()
        );
        withdrawal.id()
    }

    async fn shareholders(&self, ids: &[Uuid]) {
        sqlx::query(
            "INSERT INTO finance.settings_shareholders (company_id, partner_id)
             SELECT $1, UNNEST($2::uuid[])",
        )
        .bind(self.kit.company_id)
        .bind(ids)
        .execute(&self.pool)
        .await
        .unwrap();
    }

    async fn listed(&self, filter: WithdrawalFilter) -> (Vec<Uuid>, i64) {
        let page = self
            .repositories
            .withdrawals
            .list(
                self.kit.company_id,
                &filter,
                &PageRequest::new(None, Some(100)).unwrap(),
            )
            .await
            .unwrap();
        let mut ids: Vec<Uuid> = page.items.iter().map(Withdrawal::id).collect();
        ids.sort();
        (ids, page.total)
    }

    async fn withdrawals(&self) -> Vec<Withdrawal> {
        self.repositories
            .withdrawals
            .list(
                self.kit.company_id,
                &WithdrawalFilter::default(),
                &PageRequest::new(None, Some(100)).unwrap(),
            )
            .await
            .unwrap()
            .items
    }
}

fn constraint(error: &sqlx::Error) -> Option<&str> {
    error
        .as_database_error()
        .and_then(|database| database.constraint())
}

async fn snapshot(pool: &PgPool, company_id: Uuid) -> serde_json::Value {
    sqlx::query_scalar(
        "SELECT jsonb_build_object(
           'withdrawals', (SELECT jsonb_agg(to_jsonb(w) - 'fee_exemption' - 'covered_quantity'
                                            ORDER BY w.id)
                           FROM finance.withdrawals w WHERE w.company_id = $1),
           'charges', (SELECT jsonb_agg(to_jsonb(c) ORDER BY c.withdrawal_id)
                       FROM finance.withdrawal_charges c
                       JOIN finance.withdrawals w ON w.id = c.withdrawal_id
                       WHERE w.company_id = $1),
           'titles', (SELECT jsonb_agg(to_jsonb(t) - 'origin_seq' - 'reversed_by_offset_id' ORDER BY t.id)
                      FROM finance.titles t WHERE t.company_id = $1),
           'installments', (SELECT jsonb_agg(to_jsonb(i) ORDER BY i.title_id, i.number)
                            FROM finance.installments i
                            JOIN finance.titles t ON t.id = i.title_id
                            WHERE t.company_id = $1),
           'settings', (SELECT jsonb_agg(to_jsonb(s) - 'shareholder_withdrawals_fee_free')
                        FROM finance.settings s WHERE s.company_id = $1),
           'shareholders', (SELECT jsonb_agg(partner_id ORDER BY partner_id)
                            FROM finance.settings_shareholders WHERE company_id = $1))",
    )
    .bind(company_id)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_switch_is_off_without_a_row_and_round_trips_through_postgres(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let off = pg
        .repositories
        .settings
        .get(pg.kit.company_id)
        .await
        .unwrap();

    pg.switch_on(150).await;
    let on = pg
        .repositories
        .settings
        .get(pg.kit.company_id)
        .await
        .unwrap();
    pg.update_settings(UpdateSettingsRequest {
        withdrawal_markup_per_sack: Some(1_200),
        ..pg.settings_request()
    })
    .await;
    let kept = pg
        .repositories
        .settings
        .get(pg.kit.company_id)
        .await
        .unwrap();
    pg.update_settings(UpdateSettingsRequest {
        shareholder_withdrawals_fee_free: Some(false),
        ..pg.settings_request()
    })
    .await;
    let turned_off = pg
        .repositories
        .settings
        .get(pg.kit.company_id)
        .await
        .unwrap();

    assert!(!off.shareholder_withdrawals_fee_free());
    assert!(on.shareholder_withdrawals_fee_free());
    assert!(on.exempts_shareholder(pg.kit.producer));
    assert!(kept.shareholder_withdrawals_fee_free());
    assert_eq!(kept.withdrawal_markup_per_sack(), 1_200);
    assert!(!turned_off.shareholder_withdrawals_fee_free());
    assert!(turned_off.exempts_shareholder(pg.kit.producer));
    assert_eq!(turned_off.drying_cleaning_fee_per_sack(), Some(150));
}

#[sqlx::test(migrations = false)]
async fn a_shareholders_exit_is_stored_exempt_without_a_title_and_a_hand_typed_fee_creates_it(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    pg.switch_on(150).await;

    pg.exit(pg.kit.producer, 300).await;
    let stored = pg.withdrawals().await.pop().unwrap();
    let column: Option<String> =
        sqlx::query_scalar("SELECT fee_exemption FROM finance.withdrawals WHERE id = $1")
            .bind(stored.id())
            .fetch_one(&pool)
            .await
            .unwrap();
    let titles = || async {
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM finance.titles WHERE company_id = $1 AND deleted_at IS NULL",
        )
        .bind(pg.kit.company_id)
        .fetch_one(&pool)
        .await
        .unwrap()
    };
    let before = titles().await;
    let charged = UpdateWithdrawalUseCase::new(pg.repositories.clone(), pg.kit.ports.clone())
        .handle(
            &pg.kit.member(&["withdrawal:update"]),
            UpdateWithdrawalRequest {
                id: stored.id(),
                fee_per_sack: Some(150),
            },
        )
        .await
        .unwrap()
        .data;

    assert_eq!(column.as_deref(), Some("shareholder"));
    assert_eq!(stored.fee_exemption(), Some(FeeExemption::Shareholder));
    assert_eq!(stored.status(), CommercialStatus::Priced);
    assert_eq!(stored.charge().unwrap().value(), 0);
    assert_eq!(before, 0);
    assert_eq!(charged.charge().unwrap().value(), 45_000);
    assert_eq!(titles().await, 1);
    let reread = pg
        .repositories
        .withdrawals
        .find(pg.kit.company_id, stored.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(reread.fee_exemption(), Some(FeeExemption::Shareholder));
}

#[sqlx::test(migrations = false)]
async fn the_database_refuses_an_exemption_out_of_its_checks(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let mut exempt = pg.draft(pg.kit.producer);
    exempt.exempt_as_shareholder().unwrap();
    let id = pg.save(&exempt).await;
    let pending = pg.save(&pg.draft(pg.kit.producer)).await;
    let refused = |sql: &'static str, id: Uuid| {
        let pool = pool.clone();
        async move {
            let error = sqlx::query(AssertSqlSafe(sql))
                .bind(id)
                .execute(&pool)
                .await
                .unwrap_err();
            constraint(&error).map(str::to_string)
        }
    };

    assert_eq!(
        refused(
            "UPDATE finance.withdrawals SET fee_exemption = 'family' WHERE id = $1",
            id
        )
        .await
        .as_deref(),
        Some("withdrawals_fee_exemption_check")
    );
    assert_eq!(
        refused(
            "UPDATE finance.withdrawals SET waived_quantity = 1 WHERE id = $1",
            id
        )
        .await
        .as_deref(),
        Some("withdrawals_fee_exemption_waiver_check")
    );
    assert_eq!(
        refused(
            "UPDATE finance.withdrawals SET status = 'pending' WHERE id = $1",
            id
        )
        .await
        .as_deref(),
        Some("withdrawals_fee_exemption_status_check")
    );
    assert_eq!(
        refused(
            "UPDATE finance.withdrawals SET fee_exemption = 'shareholder' WHERE id = $1",
            pending
        )
        .await
        .as_deref(),
        Some("withdrawals_fee_exemption_status_check")
    );
    let validated: Vec<bool> = sqlx::query_scalar(
        "SELECT convalidated FROM pg_constraint
         WHERE conname LIKE 'withdrawals_fee_exemption%' ORDER BY conname",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(validated, [true, true, true]);
}

#[sqlx::test(migrations = false)]
async fn the_lists_filter_the_mark_and_the_live_shareholder_withdrawals_with_a_fee(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let other = Pg::joined(&pool);
    let (shareholder, stranger, foreign_shareholder) =
        (pg.kit.producer, pg.kit.buyer, Uuid::now_v7());
    pg.shareholders(&[shareholder]).await;
    other.shareholders(&[foreign_shareholder]).await;
    let charged = |producer: Uuid, fee: i64| {
        let mut withdrawal = pg.draft(producer);
        withdrawal.charge_fee(fee).unwrap();
        withdrawal
    };

    let listed = pg.save(&charged(shareholder, 150)).await;
    let mut canceled = charged(shareholder, 150);
    canceled.undo(false);
    pg.save(&canceled).await;
    let mut reverted = charged(shareholder, 150);
    reverted.undo(true);
    pg.save(&reverted).await;
    pg.save(&charged(shareholder, 0)).await;
    pg.save(&pg.draft(shareholder)).await;
    pg.save(&charged(stranger, 150)).await;
    pg.save(&charged(foreign_shareholder, 150)).await;
    let mut exempt = pg.draft(shareholder);
    exempt.exempt_as_shareholder().unwrap();
    let exempt = pg.save(&exempt).await;
    let mut hand_typed = pg.draft(shareholder);
    hand_typed.exempt_as_shareholder().unwrap();
    hand_typed.charge_fee(200).unwrap();
    let hand_typed = pg.save(&hand_typed).await;
    let mut elsewhere = other.draft(foreign_shareholder);
    elsewhere.charge_fee(150).unwrap();
    other.save(&elsewhere).await;
    let mut other_exempt = other.draft(foreign_shareholder);
    other_exempt.exempt_as_shareholder().unwrap();
    other.save(&other_exempt).await;

    let mut with_fee = vec![listed, hand_typed];
    with_fee.sort();
    let mut marked = vec![exempt, hand_typed];
    marked.sort();
    assert_eq!(
        pg.listed(WithdrawalFilter {
            shareholder_with_fee: true,
            ..WithdrawalFilter::default()
        })
        .await,
        (with_fee, 2)
    );
    assert_eq!(
        pg.listed(WithdrawalFilter {
            fee_exemption: Some(FeeExemption::Shareholder),
            ..WithdrawalFilter::default()
        })
        .await,
        (marked, 2)
    );
    assert_eq!(
        pg.listed(WithdrawalFilter {
            fee_exemption: Some(FeeExemption::Shareholder),
            shareholder_with_fee: true,
            ..WithdrawalFilter::default()
        })
        .await,
        (vec![hand_typed], 1)
    );
    assert_eq!(pg.listed(WithdrawalFilter::default()).await.1, 9);
}

#[sqlx::test(migrations = false)]
async fn the_migrations_change_no_existing_withdrawal_charge_title_or_setting(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    pg.update_settings(UpdateSettingsRequest {
        drying_cleaning_fee_per_sack: Some(150),
        ..pg.settings_request()
    })
    .await;
    pg.exit(pg.kit.producer, 300).await;
    pg.exit(pg.kit.buyer, 100).await;
    pg.update_settings(UpdateSettingsRequest {
        shareholder_ids: Some(vec![pg.kit.producer]),
        ..pg.settings_request()
    })
    .await;
    revert_after(&pool, "20261202100400").await;
    let before = snapshot(&pool, pg.kit.company_id).await;

    reapply_after(&pool, "20261202100400").await;

    let after = snapshot(&pool, pg.kit.company_id).await;
    assert_eq!(after, before);
    assert_eq!(before["titles"].as_array().unwrap().len(), 2);
    let marks: Vec<Option<String>> =
        sqlx::query_scalar("SELECT fee_exemption FROM finance.withdrawals WHERE company_id = $1")
            .bind(pg.kit.company_id)
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(marks, [None, None]);
    assert!(
        !pg.repositories
            .settings
            .get(pg.kit.company_id)
            .await
            .unwrap()
            .shareholder_withdrawals_fee_free()
    );
}

#[sqlx::test(migrations = false)]
async fn the_down_file_refuses_while_an_exemption_or_the_switch_on_would_be_lost(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    pg.switch_on(150).await;
    pg.exit(pg.kit.producer, 100).await;
    revert_after(&pool, "20261203100000").await;
    let mark = sqlx::raw_sql(AssertSqlSafe(DOWN)).execute(&pool).await;
    sqlx::query("DELETE FROM finance.withdrawal_charges")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM finance.withdrawals")
        .execute(&pool)
        .await
        .unwrap();
    let switch = sqlx::raw_sql(AssertSqlSafe(DOWN)).execute(&pool).await;
    pg.update_settings(UpdateSettingsRequest {
        shareholder_withdrawals_fee_free: Some(false),
        ..pg.settings_request()
    })
    .await;
    let clean = sqlx::raw_sql(AssertSqlSafe(DOWN)).execute(&pool).await;

    assert!(
        switch
            .unwrap_err()
            .to_string()
            .contains("shareholder_withdrawals_fee_free")
    );
    assert!(mark.unwrap_err().to_string().contains("fee exemptions"));
    clean.unwrap();
    let columns: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM information_schema.columns
         WHERE table_schema = 'finance'
           AND column_name IN ('fee_exemption', 'shareholder_withdrawals_fee_free')",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(columns, 0);
}
