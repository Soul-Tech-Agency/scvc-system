use std::collections::HashSet;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use sqlx::PgPool;
use uuid::Uuid;

use super::corrupt;
use super::queries::find_negative_partner_balances;
use crate::application::repositories::traits::grain_debt_repository::{
    GrainDebtHistoryFilter, GrainDebtRepository, OpenDebt, OpenDebtFilter, ProductDebtTotals,
};
use crate::enterprise::entities::grain_debt_action::{
    GrainDebtAction, GrainDebtActionRecord, GrainDebtActionReversal,
};

macro_rules! filter_actions {
    () => {
        " FROM inventory.grain_debt_actions a
          WHERE a.company_id = $1
            AND ($2::timestamptz IS NULL OR a.created_at >= $2)
            AND ($3::timestamptz IS NULL OR a.created_at <= $3)
            AND ($4::uuid IS NULL OR a.product_id = $4)
            AND ($5::uuid IS NULL OR a.owner_id = $5)
            AND ($6::text IS NULL OR a.kind = $6)"
    };
}

#[derive(sqlx::FromRow)]
struct ActionRow {
    id: Uuid,
    kind: String,
    owner_id: Uuid,
    product_id: Uuid,
    harvest_id: Option<Uuid>,
    from_harvest_id: Option<Uuid>,
    quantity: i64,
    price_per_sack: Option<i64>,
    due_on: Option<NaiveDate>,
    reference_board_price_id: Option<Uuid>,
    reference_price_per_sack: Option<i64>,
    reason: Option<String>,
    movement_id: Uuid,
    created_by: Uuid,
    created_at: DateTime<Utc>,
    reversal_movement_id: Option<Uuid>,
    reversed_by: Option<Uuid>,
    reversed_at: Option<DateTime<Utc>>,
    reversal_reason: Option<String>,
}

impl ActionRow {
    fn into_action(self) -> Result<GrainDebtAction, RepositoryError> {
        let reversal = match (
            self.reversal_movement_id,
            self.reversed_by,
            self.reversed_at,
        ) {
            (Some(movement_id), Some(reversed_by), Some(reversed_at)) => {
                Some(GrainDebtActionReversal {
                    movement_id,
                    reversed_by,
                    reversed_at,
                    reason: self.reversal_reason,
                })
            }
            _ => None,
        };
        GrainDebtAction::restore(GrainDebtActionRecord {
            id: self.id,
            kind: self.kind.parse().map_err(corrupt)?,
            owner_id: self.owner_id,
            product_id: self.product_id,
            harvest_id: self.harvest_id,
            from_harvest_id: self.from_harvest_id,
            quantity: self.quantity,
            price_per_sack: self.price_per_sack,
            due_on: self.due_on,
            reference_board_price_id: self.reference_board_price_id,
            reference_price_per_sack: self.reference_price_per_sack,
            reason: self.reason,
            movement_id: self.movement_id,
            created_by: self.created_by,
            created_at: self.created_at,
            reversal,
        })
        .map_err(corrupt)
    }
}

pub struct PgGrainDebtRepository {
    pool: PgPool,
}

impl PgGrainDebtRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl GrainDebtRepository for PgGrainDebtRepository {
    async fn open_debts(
        &self,
        company_id: Uuid,
        filter: &OpenDebtFilter,
    ) -> Result<Vec<OpenDebt>, RepositoryError> {
        let owners = filter.owner_id.map(|id| vec![id]);
        Ok(
            find_negative_partner_balances(&self.pool, company_id, owners.as_deref())
                .await?
                .into_iter()
                .filter(|balance| {
                    filter.product_id.is_none_or(|id| id == balance.product_id)
                        && filter
                            .harvest_id
                            .is_none_or(|id| Some(id) == balance.harvest_id)
                })
                .map(|balance| OpenDebt {
                    product_id: balance.product_id,
                    owner_id: balance.owner_id,
                    harvest_id: balance.harvest_id,
                    open_quantity: -balance.quantity,
                })
                .collect(),
        )
    }

    async fn residue_product_ids(
        &self,
        company_id: Uuid,
        product_ids: &[Uuid],
    ) -> Result<HashSet<Uuid>, RepositoryError> {
        let found: Vec<Uuid> = sqlx::query_scalar(
            "SELECT p.id FROM inventory.products p
             WHERE p.company_id = $1 AND p.id = ANY($2)
               AND (p.is_residue OR EXISTS (
                 SELECT 1 FROM inventory.products g
                 WHERE g.company_id = p.company_id AND g.residue_product_id = p.id))",
        )
        .bind(company_id)
        .bind(product_ids)
        .fetch_all(&self.pool)
        .await?;
        Ok(found.into_iter().collect())
    }

    async fn totals(&self, company_id: Uuid) -> Result<Vec<ProductDebtTotals>, RepositoryError> {
        let rows: Vec<(Uuid, i64, i64)> = sqlx::query_as(
            "SELECT b.product_id,
                    COALESCE(sum(-b.quantity) FILTER (
                      WHERE b.owner_id IS NOT NULL AND b.quantity < 0), 0)::bigint,
                    sum(b.quantity)::bigint
             FROM inventory.stock_balances b
             WHERE b.company_id = $1
             GROUP BY b.product_id
             HAVING bool_or(b.owner_id IS NOT NULL AND b.quantity < 0) OR sum(b.quantity) < 0
             ORDER BY b.product_id",
        )
        .bind(company_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(product_id, open_quantity, system_total_quantity)| ProductDebtTotals {
                    product_id,
                    open_quantity,
                    system_total_quantity,
                },
            )
            .collect())
    }

    async fn history(
        &self,
        company_id: Uuid,
        filter: &GrainDebtHistoryFilter,
        page: &PageRequest,
    ) -> Result<Page<GrainDebtAction>, RepositoryError> {
        let kind = filter.kind.map(|kind| kind.as_str());
        let total: i64 = sqlx::query_scalar(concat!("SELECT count(*)", filter_actions!()))
            .bind(company_id)
            .bind(filter.period.from())
            .bind(filter.period.to())
            .bind(filter.product_id)
            .bind(filter.owner_id)
            .bind(kind)
            .fetch_one(&self.pool)
            .await?;
        let rows: Vec<ActionRow> = sqlx::query_as(concat!(
            "SELECT a.id, a.kind, a.owner_id, a.product_id, a.harvest_id,
                    a.from_harvest_id, a.quantity, a.price_per_sack, a.due_on,
                    a.reference_board_price_id, a.reference_price_per_sack, a.reason,
                    a.movement_id, a.created_by, a.created_at, a.reversal_movement_id,
                    a.reversed_by, a.reversed_at, a.reversal_reason",
            filter_actions!(),
            " ORDER BY a.created_at DESC, a.id DESC LIMIT $7 OFFSET $8"
        ))
        .bind(company_id)
        .bind(filter.period.from())
        .bind(filter.period.to())
        .bind(filter.product_id)
        .bind(filter.owner_id)
        .bind(kind)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        Ok(Page {
            items: rows
                .into_iter()
                .map(ActionRow::into_action)
                .collect::<Result<_, _>>()?,
            total,
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Duration;
    use shared_kernel::value_objects::{MovementKind, TransferPurpose};

    use super::*;
    use crate::application::repositories::traits::company_stock_repository::{
        CompanyStockCounts, CompanyStockRepository,
    };
    use crate::application::repositories::traits::harvest_repository::HarvestRepository;
    use crate::application::repositories::traits::movement_repository::{
        MovementRecords, MovementRepository, NegativeBalance,
    };
    use crate::application::repositories::traits::product_repository::ProductRepository;
    use crate::application::usecases::fixtures::{inbox, soybean, soybean_harvest, urea};
    use crate::enterprise::entities::harvest::Harvest;
    use crate::enterprise::entities::movement::{Movement, MovementDraft, MovementLine};
    use crate::enterprise::entities::product::Product;
    use crate::enterprise::value_objects::grain_debt_action_kind::GrainDebtActionKind;
    use crate::enterprise::value_objects::movement::line_cost::LineCost;
    use crate::enterprise::value_objects::movement::origin::MovementOrigin;
    use crate::enterprise::value_objects::period::Period;
    use crate::infra::database::company_stock_repository::PgCompanyStockRepository;
    use crate::infra::database::harvest_repository::PgHarvestRepository;
    use crate::infra::database::movement_repository::PgMovementRepository;
    use crate::infra::database::product_repository::PgProductRepository;
    use crate::infra::database::testing::{action, migrate};

    struct Stock {
        company_id: Uuid,
        soybean: Product,
        urea: Product,
        harvest: Harvest,
    }

    async fn stock(pool: &PgPool) -> Stock {
        migrate(pool).await;
        let company_id = Uuid::now_v7();
        let (soybean, urea) = (soybean(company_id), urea(company_id));
        let products = PgProductRepository::new(pool.clone());
        for product in [&soybean, &urea] {
            products
                .register(product, &action(product.id()))
                .await
                .unwrap();
        }
        let harvest = soybean_harvest(company_id);
        PgHarvestRepository::new(pool.clone())
            .register(&harvest, &action(harvest.id()))
            .await
            .unwrap();
        Stock {
            company_id,
            soybean,
            urea,
            harvest,
        }
    }

    async fn balance(
        pool: &PgPool,
        company_id: Uuid,
        product_id: Uuid,
        owner_id: Option<Uuid>,
        harvest_id: Option<Uuid>,
        quantity: i64,
    ) {
        sqlx::query(
            "INSERT INTO inventory.stock_balances
               (company_id, product_id, owner_id, harvest_id, quantity, value)
             VALUES ($1, $2, $3, $4, $5, 0)",
        )
        .bind(company_id)
        .bind(product_id)
        .bind(owner_id)
        .bind(harvest_id)
        .bind(quantity)
        .execute(pool)
        .await
        .unwrap();
    }

    async fn movement(pool: &PgPool, company_id: Uuid, purpose: &str) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO inventory.movements
               (id, company_id, kind, origin, origin_id, transfer_purpose, occurred_at, created_at)
             VALUES ($1, $2, 'transfer', 'grain_debt', $3, $4, now(), now())",
        )
        .bind(id)
        .bind(company_id)
        .bind(Uuid::now_v7())
        .bind(purpose)
        .execute(pool)
        .await
        .unwrap();
        id
    }

    struct Row {
        kind: &'static str,
        company_id: Uuid,
        owner_id: Uuid,
        product_id: Uuid,
        harvest_id: Option<Uuid>,
        from_harvest_id: Option<Uuid>,
        price_per_sack: Option<i64>,
        reason: Option<String>,
        reference_price_per_sack: Option<i64>,
        reference_board_price_id: Option<Uuid>,
        created_at: DateTime<Utc>,
    }

    fn row(stock: &Stock, kind: &'static str, owner_id: Uuid) -> Row {
        Row {
            kind,
            company_id: stock.company_id,
            owner_id,
            product_id: stock.soybean.id(),
            harvest_id: Some(stock.harvest.id()),
            from_harvest_id: None,
            price_per_sack: (kind == "charge").then_some(6_000),
            reason: (kind == "waive").then(|| "Acordo com o produtor".to_string()),
            reference_price_per_sack: None,
            reference_board_price_id: None,
            created_at: Utc::now(),
        }
    }

    async fn insert(pool: &PgPool, row: Row) -> Result<Uuid, sqlx::Error> {
        let id = Uuid::now_v7();
        let purpose = match row.kind {
            "charge" => "sale",
            "waive" => "debt_waived",
            _ => "correction",
        };
        let movement_id = movement(pool, row.company_id, purpose).await;
        sqlx::query(
            "INSERT INTO inventory.grain_debt_actions
               (id, company_id, kind, owner_id, product_id, harvest_id, from_harvest_id, quantity,
                price_per_sack, reference_price_per_sack, reason, movement_id, created_by,
                created_at, reference_board_price_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7, 6000000, $8, $9, $10, $11, $12, $13, $14)",
        )
        .bind(id)
        .bind(row.company_id)
        .bind(row.kind)
        .bind(row.owner_id)
        .bind(row.product_id)
        .bind(row.harvest_id)
        .bind(row.from_harvest_id)
        .bind(row.price_per_sack)
        .bind(row.reference_price_per_sack)
        .bind(row.reason)
        .bind(movement_id)
        .bind(Uuid::now_v7())
        .bind(row.created_at)
        .bind(row.reference_board_price_id)
        .execute(pool)
        .await?;
        Ok(id)
    }

    fn check_violation(result: Result<Uuid, sqlx::Error>) -> String {
        let error = result.unwrap_err();
        let database = error.as_database_error().unwrap();
        database.constraint().unwrap().to_string()
    }

    #[sqlx::test(migrations = false)]
    async fn open_debts_are_the_partner_balances_below_zero_with_their_filters(pool: PgPool) {
        let stock = stock(&pool).await;
        let (ana, bruno) = (Uuid::now_v7(), Uuid::now_v7());
        let (company, soy, urea, harvest) = (
            stock.company_id,
            stock.soybean.id(),
            stock.urea.id(),
            Some(stock.harvest.id()),
        );
        balance(&pool, company, soy, Some(ana), harvest, -600_000).await;
        balance(&pool, company, soy, Some(bruno), harvest, -400_000).await;
        balance(&pool, company, soy, Some(bruno), None, 900_000).await;
        balance(&pool, company, urea, Some(ana), None, -50_000).await;
        balance(&pool, company, soy, None, harvest, 1_000_000).await;
        balance(&pool, Uuid::now_v7(), soy, Some(ana), harvest, -7).await;
        let repository = PgGrainDebtRepository::new(pool.clone());

        let all = repository
            .open_debts(company, &OpenDebtFilter::default())
            .await
            .unwrap();
        let of_ana = repository
            .open_debts(
                company,
                &OpenDebtFilter {
                    owner_id: Some(ana),
                    ..OpenDebtFilter::default()
                },
            )
            .await
            .unwrap();
        let in_harvest = repository
            .open_debts(
                company,
                &OpenDebtFilter {
                    product_id: Some(soy),
                    harvest_id: harvest,
                    ..OpenDebtFilter::default()
                },
            )
            .await
            .unwrap();

        assert_eq!(all.len(), 3);
        assert!(all.contains(&OpenDebt {
            product_id: urea,
            owner_id: ana,
            harvest_id: None,
            open_quantity: 50_000,
        }));
        assert_eq!(of_ana.len(), 2);
        assert_eq!(in_harvest.len(), 2);
        assert!(
            repository
                .open_debts(Uuid::now_v7(), &OpenDebtFilter::default())
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_residue_product_is_marked_or_is_some_grain_residue_product(pool: PgPool) {
        let stock = stock(&pool).await;
        let other = stock_in_other_company(&pool).await;
        sqlx::query("UPDATE inventory.products SET residue_product_id = $1 WHERE id = $2")
            .bind(stock.urea.id())
            .bind(stock.soybean.id())
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("UPDATE inventory.products SET is_residue = true WHERE id = $1")
            .bind(other.id())
            .execute(&pool)
            .await
            .unwrap();
        let repository = PgGrainDebtRepository::new(pool.clone());

        let found = repository
            .residue_product_ids(
                stock.company_id,
                &[stock.soybean.id(), stock.urea.id(), other.id()],
            )
            .await
            .unwrap();
        let marked = repository
            .residue_product_ids(other.company_id(), &[other.id()])
            .await
            .unwrap();

        assert_eq!(found, HashSet::from([stock.urea.id()]));
        assert_eq!(marked, HashSet::from([other.id()]));
    }

    async fn stock_in_other_company(pool: &PgPool) -> Product {
        let product = urea(Uuid::now_v7());
        PgProductRepository::new(pool.clone())
            .register(&product, &action(product.id()))
            .await
            .unwrap();
        product
    }

    #[sqlx::test(migrations = false)]
    async fn a_residue_product_of_another_company_is_refused(pool: PgPool) {
        let stock = stock(&pool).await;
        let other = stock_in_other_company(&pool).await;

        let error =
            sqlx::query("UPDATE inventory.products SET residue_product_id = $1 WHERE id = $2")
                .bind(other.id())
                .bind(stock.soybean.id())
                .execute(&pool)
                .await
                .unwrap_err();
        let itself =
            sqlx::query("UPDATE inventory.products SET residue_product_id = id WHERE id = $1")
                .bind(stock.soybean.id())
                .execute(&pool)
                .await
                .unwrap_err();

        assert_eq!(
            error.as_database_error().unwrap().constraint(),
            Some("products_residue_product_fkey")
        );
        assert_eq!(
            itself.as_database_error().unwrap().constraint(),
            Some("products_residue_product_check")
        );
    }

    #[sqlx::test(migrations = false)]
    async fn totals_count_every_balance_of_a_product_with_a_debt_or_a_negative_total(pool: PgPool) {
        let stock = stock(&pool).await;
        let (ana, bruno) = (Some(Uuid::now_v7()), Some(Uuid::now_v7()));
        let (company, soy, urea, harvest) = (
            stock.company_id,
            stock.soybean.id(),
            stock.urea.id(),
            Some(stock.harvest.id()),
        );
        balance(&pool, company, soy, ana, harvest, -600_000).await;
        balance(&pool, company, soy, bruno, None, 900_000).await;
        balance(&pool, company, soy, None, harvest, 100_000).await;
        balance(&pool, company, urea, ana, None, 5_000).await;
        balance(&pool, Uuid::now_v7(), soy, ana, harvest, -7).await;
        let repository = PgGrainDebtRepository::new(pool.clone());

        let totals = repository.totals(company).await.unwrap();

        assert_eq!(
            totals,
            [ProductDebtTotals {
                product_id: soy,
                open_quantity: 600_000,
                system_total_quantity: 400_000,
            }]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn history_lists_the_company_actions_newest_first_with_filters_and_reversal(
        pool: PgPool,
    ) {
        let stock = stock(&pool).await;
        let (ana, bruno) = (Uuid::now_v7(), Uuid::now_v7());
        let now = Utc::now();
        let charge = insert(
            &pool,
            Row {
                created_at: now - Duration::hours(3),
                ..row(&stock, "charge", ana)
            },
        )
        .await
        .unwrap();
        let waive = insert(
            &pool,
            Row {
                created_at: now - Duration::hours(2),
                reference_price_per_sack: Some(12_000),
                reference_board_price_id: Some(Uuid::now_v7()),
                ..row(&stock, "waive", bruno)
            },
        )
        .await
        .unwrap();
        let offset = insert(
            &pool,
            Row {
                created_at: now - Duration::hours(1),
                from_harvest_id: None,
                ..row(&stock, "offset", ana)
            },
        )
        .await
        .unwrap();
        let reversal = movement(&pool, stock.company_id, "sale").await;
        let reverser = Uuid::now_v7();
        sqlx::query(
            "UPDATE inventory.grain_debt_actions
             SET reversal_movement_id = $2, reversed_by = $3, reversed_at = now(),
                 reversal_reason = 'Lançado por engano'
             WHERE id = $1",
        )
        .bind(waive)
        .bind(reversal)
        .bind(reverser)
        .execute(&pool)
        .await
        .unwrap();
        let repository = PgGrainDebtRepository::new(pool.clone());
        let page = PageRequest::new(None, None).unwrap();

        let all = repository
            .history(stock.company_id, &GrainDebtHistoryFilter::default(), &page)
            .await
            .unwrap();
        let waivers = repository
            .history(
                stock.company_id,
                &GrainDebtHistoryFilter {
                    kind: Some(GrainDebtActionKind::Waive),
                    ..GrainDebtHistoryFilter::default()
                },
                &page,
            )
            .await
            .unwrap();
        let of_ana_before = repository
            .history(
                stock.company_id,
                &GrainDebtHistoryFilter {
                    owner_id: Some(ana),
                    period: Period::new(None, Some(now - Duration::minutes(90))).unwrap(),
                    ..GrainDebtHistoryFilter::default()
                },
                &page,
            )
            .await
            .unwrap();
        let second_page = repository
            .history(
                stock.company_id,
                &GrainDebtHistoryFilter::default(),
                &PageRequest::new(Some(2), Some(2)).unwrap(),
            )
            .await
            .unwrap();
        let elsewhere = repository
            .history(Uuid::now_v7(), &GrainDebtHistoryFilter::default(), &page)
            .await
            .unwrap();

        assert_eq!(
            all.items
                .iter()
                .map(GrainDebtAction::id)
                .collect::<Vec<_>>(),
            [offset, waive, charge]
        );
        assert_eq!(all.total, 3);
        let waived = &waivers.items[0];
        assert_eq!(waived.reason(), Some("Acordo com o produtor"));
        assert_eq!(waived.reference().price_per_sack, Some(12_000));
        let reversed = waived.reversal().unwrap();
        assert_eq!(
            (
                reversed.movement_id,
                reversed.reversed_by,
                reversed.reason.as_deref()
            ),
            (reversal, reverser, Some("Lançado por engano"))
        );
        assert_eq!(
            of_ana_before
                .items
                .iter()
                .map(GrainDebtAction::id)
                .collect::<Vec<_>>(),
            [charge]
        );
        assert_eq!((second_page.items.len(), second_page.total), (1, 3));
        assert_eq!(second_page.items[0].id(), charge);
        assert_eq!(elsewhere.total, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn a_waiver_reason_is_refused_under_10_characters_after_the_trim_over_200_or_with_a_control_character(
        pool: PgPool,
    ) {
        let stock = stock(&pool).await;
        let owner = Uuid::now_v7();
        let with = |reason: &str| Row {
            reason: Some(reason.to_string()),
            ..row(&stock, "waive", owner)
        };

        for reason in [
            "\u{00a0}  curto   \u{3000}",
            &"a".repeat(201),
            "Motivo com\u{0007} sino",
            "Motivo com\u{200b} invisível",
        ] {
            assert_eq!(
                check_violation(insert(&pool, with(reason)).await),
                "grain_debt_actions_reason_check"
            );
        }
        assert!(
            insert(&pool, with("Removido a pedido do titular"))
                .await
                .is_ok()
        );
        assert!(insert(&pool, with(&"a".repeat(200))).await.is_ok());
    }

    #[sqlx::test(migrations = false)]
    async fn an_action_is_refused_when_its_columns_do_not_fit_its_kind(pool: PgPool) {
        let stock = stock(&pool).await;
        let owner = Uuid::now_v7();

        let charge_without_price = Row {
            price_per_sack: None,
            ..row(&stock, "charge", owner)
        };
        let waive_without_reason = Row {
            reason: None,
            ..row(&stock, "waive", owner)
        };
        let offset_from_the_same_harvest = Row {
            from_harvest_id: Some(stock.harvest.id()),
            ..row(&stock, "offset", owner)
        };
        let offset_with_a_price = Row {
            price_per_sack: Some(1),
            ..row(&stock, "offset", owner)
        };
        let shareholder_charge = Row {
            price_per_sack: Some(6_000),
            ..row(&stock, "shareholder_charge", owner)
        };

        assert_eq!(
            check_violation(insert(&pool, charge_without_price).await),
            "gda_charge_shape"
        );
        assert_eq!(
            check_violation(insert(&pool, waive_without_reason).await),
            "gda_waive_shape"
        );
        assert_eq!(
            check_violation(insert(&pool, offset_from_the_same_harvest).await),
            "gda_offset_shape"
        );
        assert!(matches!(
            check_violation(insert(&pool, offset_with_a_price).await).as_str(),
            "gda_offset_shape" | "gda_price_only_charge"
        ));
        assert_eq!(
            check_violation(insert(&pool, shareholder_charge).await),
            "grain_debt_actions_kind_check"
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_reference_board_price_is_recorded_as_a_pair(pool: PgPool) {
        let stock = stock(&pool).await;
        let owner = Uuid::now_v7();

        let price_only = insert(
            &pool,
            Row {
                reference_price_per_sack: Some(12_000),
                ..row(&stock, "charge", owner)
            },
        )
        .await;
        let id_only = insert(
            &pool,
            Row {
                reference_board_price_id: Some(Uuid::now_v7()),
                ..row(&stock, "waive", owner)
            },
        )
        .await;
        let both = insert(
            &pool,
            Row {
                reference_price_per_sack: Some(12_000),
                reference_board_price_id: Some(Uuid::now_v7()),
                ..row(&stock, "charge", owner)
            },
        )
        .await;

        assert_eq!(
            check_violation(price_only),
            "grain_debt_actions_reference_pair_check"
        );
        assert_eq!(
            check_violation(id_only),
            "grain_debt_actions_reference_pair_check"
        );
        assert!(both.is_ok());
    }

    #[sqlx::test(migrations = false)]
    async fn an_action_never_points_to_a_product_of_another_company(pool: PgPool) {
        let stock = stock(&pool).await;
        let other = stock_in_other_company(&pool).await;

        let result = insert(
            &pool,
            Row {
                product_id: other.id(),
                harvest_id: None,
                ..row(&stock, "charge", Uuid::now_v7())
            },
        )
        .await;

        assert_eq!(check_violation(result), "grain_debt_actions_product_fkey");
    }

    #[sqlx::test(migrations = false)]
    async fn an_action_never_points_to_a_harvest_of_another_company(pool: PgPool) {
        let stock = stock(&pool).await;
        let other = soybean_harvest(Uuid::now_v7());
        PgHarvestRepository::new(pool.clone())
            .register(&other, &action(other.id()))
            .await
            .unwrap();

        let debt_harvest = insert(
            &pool,
            Row {
                harvest_id: Some(other.id()),
                ..row(&stock, "charge", Uuid::now_v7())
            },
        )
        .await;
        let source_harvest = insert(
            &pool,
            Row {
                from_harvest_id: Some(other.id()),
                ..row(&stock, "offset", Uuid::now_v7())
            },
        )
        .await;

        assert_eq!(
            check_violation(debt_harvest),
            "grain_debt_actions_harvest_fkey"
        );
        assert_eq!(
            check_violation(source_harvest),
            "grain_debt_actions_from_harvest_fkey"
        );
    }

    #[sqlx::test(migrations = false)]
    async fn an_action_never_points_to_a_movement_of_another_company(pool: PgPool) {
        let stock = stock(&pool).await;
        let foreign = movement(&pool, Uuid::now_v7(), "sale").await;
        let charge = insert(&pool, row(&stock, "charge", Uuid::now_v7()))
            .await
            .unwrap();

        let error = sqlx::query(
            "INSERT INTO inventory.grain_debt_actions
               (id, company_id, kind, owner_id, product_id, quantity, price_per_sack,
                movement_id, created_by, created_at)
             VALUES ($1, $2, 'charge', $3, $4, 1000, 6000, $5, $6, now())",
        )
        .bind(Uuid::now_v7())
        .bind(stock.company_id)
        .bind(Uuid::now_v7())
        .bind(stock.soybean.id())
        .bind(foreign)
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await
        .unwrap_err();
        let reversal = sqlx::query(
            "UPDATE inventory.grain_debt_actions
             SET reversal_movement_id = $2, reversed_by = $3, reversed_at = now()
             WHERE id = $1",
        )
        .bind(charge)
        .bind(foreign)
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await
        .unwrap_err();

        assert_eq!(
            error.as_database_error().unwrap().constraint(),
            Some("grain_debt_actions_movement_fkey")
        );
        assert_eq!(
            reversal.as_database_error().unwrap().constraint(),
            Some("grain_debt_actions_reversal_movement_fkey")
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_reversal_without_its_author_or_a_reason_on_a_charge_reversal_is_refused(
        pool: PgPool,
    ) {
        let stock = stock(&pool).await;
        let charge = insert(&pool, row(&stock, "charge", Uuid::now_v7()))
            .await
            .unwrap();
        let reversal = movement(&pool, stock.company_id, "sale").await;

        let without_author = sqlx::query(
            "UPDATE inventory.grain_debt_actions
             SET reversal_movement_id = $2, reversed_at = now() WHERE id = $1",
        )
        .bind(charge)
        .bind(reversal)
        .execute(&pool)
        .await
        .unwrap_err();
        let with_reason = sqlx::query(
            "UPDATE inventory.grain_debt_actions
             SET reversal_movement_id = $2, reversed_at = now(), reversed_by = $3,
                 reversal_reason = 'Lançado por engano'
             WHERE id = $1",
        )
        .bind(charge)
        .bind(reversal)
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await
        .unwrap_err();

        assert_eq!(
            without_author.as_database_error().unwrap().constraint(),
            Some("gda_reversal_shape")
        );
        assert_eq!(
            with_reason.as_database_error().unwrap().constraint(),
            Some("gda_reversal_reason")
        );
    }

    fn records(saved: &[Movement], _: &[NegativeBalance]) -> MovementRecords {
        MovementRecords {
            actions: saved.iter().map(|movement| action(movement.id())).collect(),
            events: Vec::new(),
        }
    }

    fn line(
        product: &Product,
        owner_id: Option<Uuid>,
        harvest_id: Option<Uuid>,
        quantity: i64,
    ) -> MovementLine {
        MovementLine::new(
            product.company_id(),
            product.id(),
            owner_id,
            harvest_id,
            quantity,
            LineCost::Known(0),
        )
    }

    fn draft(
        kind: MovementKind,
        origin: MovementOrigin,
        transfer_purpose: Option<TransferPurpose>,
        lines: Vec<MovementLine>,
    ) -> Movement {
        Movement::new(MovementDraft {
            company_id: lines[0].company_id(),
            kind,
            origin,
            transfer_purpose,
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: Utc::now(),
            lines,
        })
        .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn the_grain_debt_and_residue_movements_are_stored_and_decoded(pool: PgPool) {
        let stock = stock(&pool).await;
        let harvest = Some(stock.harvest.id());
        let partner = Some(Uuid::now_v7());
        let movements = PgMovementRepository::new(pool.clone());
        let entry = draft(
            MovementKind::Entry,
            MovementOrigin::Manual,
            None,
            vec![line(&stock.soybean, None, harvest, 60_000)],
        );
        let action_id = Uuid::now_v7();
        let waived = draft(
            MovementKind::Transfer,
            MovementOrigin::GrainDebtAction(action_id),
            Some(TransferPurpose::DebtWaived),
            vec![
                line(&stock.soybean, None, harvest, -10_000),
                line(&stock.soybean, partner, harvest, 10_000),
            ],
        );
        let residue = draft(
            MovementKind::Entry,
            MovementOrigin::TicketResidue(Uuid::now_v7()),
            None,
            vec![line(&stock.urea, None, None, 3_000)],
        );
        for movement in [&entry, &waived, &residue] {
            movements
                .register(std::slice::from_ref(movement), None, &records)
                .await
                .unwrap();
        }

        let found = movements
            .find_by_id(stock.company_id, waived.id())
            .await
            .unwrap()
            .unwrap();
        let found_residue = movements
            .find_by_id(stock.company_id, residue.id())
            .await
            .unwrap()
            .unwrap();
        let again = draft(
            MovementKind::Transfer,
            MovementOrigin::GrainDebtAction(action_id),
            Some(TransferPurpose::Sale),
            vec![
                line(&stock.soybean, None, harvest, -10_000),
                line(&stock.soybean, partner, harvest, 10_000),
            ],
        );
        let twice = movements
            .register(std::slice::from_ref(&again), None, &records)
            .await;

        assert_eq!(found.origin(), MovementOrigin::GrainDebtAction(action_id));
        assert_eq!(found.transfer_purpose(), Some(TransferPurpose::DebtWaived));
        assert_eq!(found_residue.origin(), residue.origin());
        assert!(twice.is_err());
        let stored: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM inventory.movements WHERE origin = 'grain_debt'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(stored, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn the_company_purge_deletes_its_grain_debt_actions(pool: PgPool) {
        let stock = stock(&pool).await;
        insert(&pool, row(&stock, "charge", Uuid::now_v7()))
            .await
            .unwrap();
        let repository = PgCompanyStockRepository::new(pool.clone());
        let record = |_: &CompanyStockCounts| action(stock.company_id);

        repository
            .purge(stock.company_id, &inbox("inventory.CompanyPurged"), &record)
            .await
            .unwrap()
            .unwrap();

        let left: i64 = sqlx::query_scalar("SELECT count(*) FROM inventory.grain_debt_actions")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(left, 0);
    }
}
