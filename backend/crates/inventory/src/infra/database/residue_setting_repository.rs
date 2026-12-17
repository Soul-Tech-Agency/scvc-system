use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::events::{ActionPerformed, EventEnvelope};
use shared_kernel::{RepositoryError, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::write_error;
use crate::application::repositories::traits::residue_setting_repository::{
    ResidueSettingChange, ResidueSettingRepository,
};
use crate::enterprise::entities::residue_setting::ResidueSetting;

pub struct PgResidueSettingRepository {
    pool: PgPool,
}

impl PgResidueSettingRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn conflict() -> RepositoryError {
    RepositoryError::Conflict("inventory.products".to_string())
}

pub(super) async fn clear_residue_marks(
    conn: &mut PgConnection,
    company_id: Uuid,
    product_ids: &[Uuid],
) -> Result<(), RepositoryError> {
    sqlx::query(
        "UPDATE inventory.products AS p SET is_residue = false
         WHERE p.company_id = $1 AND p.id = ANY($2) AND p.is_residue
           AND NOT EXISTS (
             SELECT 1 FROM inventory.products AS g
             WHERE g.company_id = p.company_id AND g.residue_product_id = p.id)
           AND NOT EXISTS (
             SELECT 1 FROM inventory.stock_balances AS b
             WHERE b.company_id = p.company_id AND b.product_id = p.id
               AND b.owner_id IS NOT NULL AND b.quantity < 0)",
    )
    .bind(company_id)
    .bind(product_ids)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

#[async_trait]
impl ResidueSettingRepository for PgResidueSettingRepository {
    async fn list(&self, company_id: Uuid) -> Result<Vec<ResidueSetting>, RepositoryError> {
        let rows: Vec<(Uuid, Option<Uuid>)> = sqlx::query_as(
            "SELECT id, residue_product_id FROM inventory.products
             WHERE company_id = $1 AND category = 'grain' AND deleted_at IS NULL
             ORDER BY name, id",
        )
        .bind(company_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(grain, residue)| ResidueSetting::restore(grain, residue))
            .collect())
    }

    async fn save(
        &self,
        company_id: Uuid,
        changes: &[ResidueSettingChange],
        actions: &[ActionPerformed],
    ) -> Result<(), RepositoryError> {
        let grains: Vec<Uuid> = changes
            .iter()
            .map(|change| change.setting.grain_product_id())
            .collect();
        let residues: Vec<Option<Uuid>> = changes
            .iter()
            .map(|change| change.setting.residue_product_id())
            .collect();
        let new_residues: Vec<Uuid> = residues.iter().flatten().copied().collect();
        let old_residues: Vec<Uuid> = changes
            .iter()
            .filter_map(|change| change.expected_residue_product_id)
            .filter(|id| !new_residues.contains(id))
            .collect();
        let mut locked: Vec<Uuid> = grains
            .iter()
            .chain(&new_residues)
            .chain(&old_residues)
            .copied()
            .collect();
        locked.sort();
        locked.dedup();

        let mut tx = self.pool.begin().await?;
        let rows: Vec<(Uuid, bool, String, Option<Uuid>)> = sqlx::query_as(
            "SELECT id, deleted_at IS NULL, category, residue_product_id
             FROM inventory.products
             WHERE company_id = $1 AND id = ANY($2)
             ORDER BY id
             FOR UPDATE",
        )
        .bind(company_id)
        .bind(&locked)
        .fetch_all(&mut *tx)
        .await
        .map_err(write_error)?;
        let stored: HashMap<Uuid, (bool, String, Option<Uuid>)> = rows
            .into_iter()
            .map(|(id, active, category, residue)| (id, (active, category, residue)))
            .collect();
        for change in changes {
            let Some((true, category, current)) = stored.get(&change.setting.grain_product_id())
            else {
                return Err(conflict());
            };
            if category != "grain" || *current != change.expected_residue_product_id {
                return Err(conflict());
            }
        }
        if new_residues
            .iter()
            .any(|id| !matches!(stored.get(id), Some((true, category, _)) if category != "grain"))
        {
            return Err(conflict());
        }

        sqlx::query(
            "UPDATE inventory.products AS p SET residue_product_id = c.residue
             FROM UNNEST($2::uuid[], $3::uuid[]) AS c(grain, residue)
             WHERE p.company_id = $1 AND p.id = c.grain",
        )
        .bind(company_id)
        .bind(&grains)
        .bind(&residues)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "UPDATE inventory.products SET is_residue = true
             WHERE company_id = $1 AND id = ANY($2) AND NOT is_residue",
        )
        .bind(company_id)
        .bind(&new_residues)
        .execute(&mut *tx)
        .await?;
        clear_residue_marks(&mut tx, company_id, &old_residues).await?;

        let envelopes: Vec<EventEnvelope> = actions.iter().map(ActionPerformed::envelope).collect();
        outbox::enqueue_events(&mut tx, &envelopes).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::traits::product_repository::ProductRepository;
    use crate::application::usecases::fixtures::{diesel, soybean};
    use crate::enterprise::entities::product::Product;
    use crate::enterprise::value_objects::product::category::ProductCategory;
    use crate::enterprise::value_objects::product::measurement_unit::MeasurementUnit;
    use crate::enterprise::value_objects::product::sub_items::FeedType;
    use crate::infra::database::product_repository::PgProductRepository;
    use crate::infra::database::testing::{action, migrate, outbox_types};

    fn meal(company_id: Uuid) -> Product {
        Product::new(
            company_id,
            "Resíduo de Soja",
            ProductCategory::AnimalFeed(FeedType::SoybeanMeal),
            MeasurementUnit::Kilogram,
        )
        .unwrap()
    }

    async fn store(pool: &PgPool, products: &[&Product]) {
        let repository = PgProductRepository::new(pool.clone());
        for product in products {
            repository
                .register(product, &action(product.id()))
                .await
                .unwrap();
        }
    }

    fn change(
        grain: &Product,
        residue: Option<&Product>,
        expected: Option<Uuid>,
    ) -> ResidueSettingChange {
        ResidueSettingChange {
            setting: ResidueSetting::restore(grain.id(), residue.map(Product::id)),
            expected_residue_product_id: expected,
        }
    }

    async fn is_residue(pool: &PgPool, id: Uuid) -> bool {
        sqlx::query_scalar("SELECT is_residue FROM inventory.products WHERE id = $1")
            .bind(id)
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn saves_the_setting_marks_the_residue_and_lists_only_grains(pool: PgPool) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let (grain, residue, fuel) = (soybean(company_id), meal(company_id), diesel(company_id));
        store(&pool, &[&grain, &residue, &fuel]).await;
        let repository = PgResidueSettingRepository::new(pool.clone());

        repository
            .save(
                company_id,
                &[change(&grain, Some(&residue), None)],
                &[action(grain.id())],
            )
            .await
            .unwrap();

        assert_eq!(
            repository.list(company_id).await.unwrap(),
            vec![ResidueSetting::restore(grain.id(), Some(residue.id()))]
        );
        assert!(repository.list(Uuid::now_v7()).await.unwrap().is_empty());
        assert!(is_residue(&pool, residue.id()).await);
        assert!(
            outbox_types(&pool)
                .await
                .contains(&"ActionPerformed".to_string())
        );
    }

    #[sqlx::test(migrations = false)]
    async fn clearing_keeps_the_mark_while_a_partner_owes_the_residue(pool: PgPool) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let (grain, owed, free) = (soybean(company_id), meal(company_id), {
            let mut other = meal(company_id);
            other.rename("Quirera").unwrap();
            other
        });
        store(&pool, &[&grain, &owed, &free]).await;
        sqlx::query(
            "INSERT INTO inventory.stock_balances (company_id, product_id, owner_id, harvest_id, quantity, value)
             VALUES ($1, $2, $3, NULL, -1000, 0)",
        )
        .bind(company_id)
        .bind(owed.id())
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await
        .unwrap();
        let repository = PgResidueSettingRepository::new(pool.clone());
        repository
            .save(company_id, &[change(&grain, Some(&owed), None)], &[])
            .await
            .unwrap();

        repository
            .save(
                company_id,
                &[change(&grain, Some(&free), Some(owed.id()))],
                &[],
            )
            .await
            .unwrap();
        assert!(is_residue(&pool, owed.id()).await);
        assert!(is_residue(&pool, free.id()).await);

        repository
            .save(company_id, &[change(&grain, None, Some(free.id()))], &[])
            .await
            .unwrap();
        assert!(!is_residue(&pool, free.id()).await);
    }

    #[sqlx::test(migrations = false)]
    async fn a_stale_expected_value_or_a_removed_residue_is_a_conflict_and_writes_nothing(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let (grain, residue) = (soybean(company_id), meal(company_id));
        let mut removed = meal(company_id);
        removed.rename("Removido").unwrap();
        removed.remove();
        store(&pool, &[&grain, &residue, &removed]).await;
        let repository = PgResidueSettingRepository::new(pool.clone());
        let events_before = outbox_types(&pool).await.len();

        for wrong in [
            change(&grain, Some(&residue), Some(residue.id())),
            change(&grain, Some(&removed), None),
        ] {
            assert!(matches!(
                repository
                    .save(company_id, &[wrong], &[action(grain.id())])
                    .await,
                Err(RepositoryError::Conflict(_))
            ));
        }
        assert_eq!(
            repository.list(company_id).await.unwrap(),
            vec![ResidueSetting::restore(grain.id(), None)]
        );
        assert!(!is_residue(&pool, residue.id()).await);
        assert_eq!(outbox_types(&pool).await.len(), events_before);
    }

    #[sqlx::test(migrations = false)]
    async fn a_grain_as_residue_product_is_a_conflict_and_writes_nothing(pool: PgPool) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let grain = soybean(company_id);
        let mut other = soybean(company_id);
        other.rename("Soja descarte").unwrap();
        store(&pool, &[&grain, &other]).await;
        let repository = PgResidueSettingRepository::new(pool.clone());

        assert!(matches!(
            repository
                .save(company_id, &[change(&grain, Some(&other), None)], &[])
                .await,
            Err(RepositoryError::Conflict(_))
        ));
        assert!(!is_residue(&pool, other.id()).await);
    }

    #[sqlx::test(migrations = false)]
    async fn a_residue_product_cannot_be_removed_or_purged(pool: PgPool) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let (grain, residue) = (soybean(company_id), meal(company_id));
        store(&pool, &[&grain, &residue]).await;
        PgResidueSettingRepository::new(pool.clone())
            .save(company_id, &[change(&grain, Some(&residue), None)], &[])
            .await
            .unwrap();
        let products = PgProductRepository::new(pool.clone());

        assert_eq!(
            products.residue_of(company_id, residue.id()).await.unwrap(),
            Some("Soja".to_string())
        );
        assert_eq!(
            products
                .residue_of(Uuid::now_v7(), residue.id())
                .await
                .unwrap(),
            None
        );
        let mut removing = residue.clone();
        removing.remove();
        assert!(matches!(
            products.save(&removing, &action(residue.id())).await,
            Err(RepositoryError::Conflict(_))
        ));
        assert!(matches!(
            products.purge(&residue, &action(residue.id()), &[]).await,
            Err(RepositoryError::Conflict(_))
        ));
        assert!(
            products
                .find_by_id(company_id, residue.id())
                .await
                .unwrap()
                .is_some()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn removing_a_grain_clears_its_setting_so_its_residue_product_may_be_removed_and_purged(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let (grain, residue) = (soybean(company_id), meal(company_id));
        store(&pool, &[&grain, &residue]).await;
        PgResidueSettingRepository::new(pool.clone())
            .save(company_id, &[change(&grain, Some(&residue), None)], &[])
            .await
            .unwrap();
        let products = PgProductRepository::new(pool.clone());
        let mut removed_grain = grain.clone();
        removed_grain.remove();
        products
            .save(&removed_grain, &action(grain.id()))
            .await
            .unwrap();

        let held = products.residue_of(company_id, residue.id()).await.unwrap();
        let mut removed_residue = residue.clone();
        removed_residue.remove();
        let removal = products.save(&removed_residue, &action(residue.id())).await;
        let purge = products
            .purge(&removed_residue, &action(residue.id()), &[])
            .await;

        let cleared: Option<Uuid> =
            sqlx::query_scalar("SELECT residue_product_id FROM inventory.products WHERE id = $1")
                .bind(grain.id())
                .fetch_one(&pool)
                .await
                .unwrap();

        assert_eq!(cleared, None);
        assert_eq!(held, None);
        assert!(removal.is_ok(), "{removal:?}");
        assert!(purge.is_ok(), "{purge:?}");
    }

    #[sqlx::test(migrations = false)]
    async fn removing_a_grain_keeps_the_residue_mark_while_a_partner_owes_the_residue(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let (grain, residue) = (soybean(company_id), meal(company_id));
        store(&pool, &[&grain, &residue]).await;
        PgResidueSettingRepository::new(pool.clone())
            .save(company_id, &[change(&grain, Some(&residue), None)], &[])
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO inventory.stock_balances (company_id, product_id, owner_id, harvest_id, quantity, value)
             VALUES ($1, $2, $3, NULL, -1000, 0)",
        )
        .bind(company_id)
        .bind(residue.id())
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await
        .unwrap();
        let products = PgProductRepository::new(pool.clone());
        let mut removed_grain = grain.clone();
        removed_grain.remove();

        products
            .save(&removed_grain, &action(grain.id()))
            .await
            .unwrap();

        assert!(is_residue(&pool, residue.id()).await);
        assert_eq!(
            products.residue_of(company_id, residue.id()).await.unwrap(),
            None
        );
        assert!(
            products
                .is_residue_product(company_id, residue.id())
                .await
                .unwrap()
        );
    }

    fn find_key<'a>(value: &'a serde_json::Value, key: &str) -> Option<&'a serde_json::Value> {
        match value {
            serde_json::Value::Object(fields) => fields
                .get(key)
                .or_else(|| fields.values().find_map(|inner| find_key(inner, key))),
            serde_json::Value::Array(items) => items.iter().find_map(|inner| find_key(inner, key)),
            _ => None,
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_removal_audit_records_the_residue_setting_it_cleared(pool: PgPool) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let (grain, residue) = (soybean(company_id), meal(company_id));
        store(&pool, &[&grain, &residue]).await;
        PgResidueSettingRepository::new(pool.clone())
            .save(company_id, &[change(&grain, Some(&residue), None)], &[])
            .await
            .unwrap();
        let mut removed_grain = grain.clone();
        removed_grain.remove();
        let removal = shared_kernel::events::ActionPerformed::new(
            &shared_kernel::Caller::system(None),
            "inventory.product.remove",
            "product",
            grain.id(),
        )
        .before(serde_json::json!({ "id": grain.id() }))
        .after(serde_json::json!({ "id": grain.id() }));

        PgProductRepository::new(pool.clone())
            .save(&removed_grain, &removal)
            .await
            .unwrap();

        let payloads: Vec<serde_json::Value> = sqlx::query_scalar(
            "SELECT payload FROM outbox.events
             WHERE event_type = 'ActionPerformed' AND payload::text LIKE '%inventory.product.remove%'",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(payloads.len(), 1);
        let before = find_key(&payloads[0], "before").unwrap();
        let after = find_key(&payloads[0], "after").unwrap();
        assert_eq!(
            before["residue_product_id"],
            serde_json::json!(residue.id())
        );
        assert_eq!(after["residue_product_id"], serde_json::Value::Null);
        assert!(after.get("residue_product_id").is_some());
    }
}
