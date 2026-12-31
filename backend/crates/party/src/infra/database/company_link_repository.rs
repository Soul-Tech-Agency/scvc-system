use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::repositories::traits::company_link_repository::{
    CompanyLinkRepository, CompanyLinkView,
};
use crate::enterprise::entities::company_link::{CompanyLink, CompanyLinkRecord};

macro_rules! select_links {
    () => {
        "SELECT l.id, l.farm_company_id, l.grain_merchant_company_id, l.partner_id, l.created_by,
                l.created_at, f.name AS farm_name, g.name AS grain_merchant_name,
                p.name AS partner_name, p.deleted_at IS NOT NULL AS partner_removed
         FROM party.company_links l
         JOIN party.companies f ON f.id = l.farm_company_id
         JOIN party.companies g ON g.id = l.grain_merchant_company_id
         JOIN party.partners p ON p.id = l.partner_id
         WHERE f.deleted_at IS NULL AND g.deleted_at IS NULL"
    };
}

#[derive(sqlx::FromRow)]
struct LinkRow {
    id: Uuid,
    farm_company_id: Uuid,
    grain_merchant_company_id: Uuid,
    partner_id: Uuid,
    created_by: Uuid,
    created_at: DateTime<Utc>,
    farm_name: String,
    grain_merchant_name: String,
    partner_name: String,
    partner_removed: bool,
}

impl From<LinkRow> for CompanyLinkView {
    fn from(row: LinkRow) -> Self {
        Self {
            link: CompanyLink::restore(CompanyLinkRecord {
                id: row.id,
                farm_company_id: row.farm_company_id,
                grain_merchant_company_id: row.grain_merchant_company_id,
                partner_id: row.partner_id,
                created_by: row.created_by,
                created_at: row.created_at,
            }),
            farm_name: row.farm_name,
            grain_merchant_name: row.grain_merchant_name,
            partner_name: row.partner_name,
            partner_removed: row.partner_removed,
        }
    }
}

pub struct PgCompanyLinkRepository {
    pool: PgPool,
}

impl PgCompanyLinkRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl CompanyLinkRepository for PgCompanyLinkRepository {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<CompanyLinkView>, RepositoryError> {
        let row = sqlx::query_as::<_, LinkRow>(concat!(
            select_links!(),
            " AND l.id = $2 AND (l.farm_company_id = $1 OR l.grain_merchant_company_id = $1)"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(CompanyLinkView::from))
    }

    async fn list(
        &self,
        company_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<CompanyLinkView>, RepositoryError> {
        let items = sqlx::query_as::<_, LinkRow>(concat!(
            select_links!(),
            " AND (l.farm_company_id = $1 OR l.grain_merchant_company_id = $1)
              ORDER BY l.created_at DESC, l.id DESC LIMIT $2 OFFSET $3"
        ))
        .bind(company_id)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(CompanyLinkView::from)
        .collect();

        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM party.company_links l
             JOIN party.companies f ON f.id = l.farm_company_id
             JOIN party.companies g ON g.id = l.grain_merchant_company_id
             WHERE f.deleted_at IS NULL AND g.deleted_at IS NULL
               AND (l.farm_company_id = $1 OR l.grain_merchant_company_id = $1)",
        )
        .bind(company_id)
        .fetch_one(&self.pool)
        .await?;

        Ok(Page { items, total })
    }

    async fn exists(
        &self,
        farm_company_id: Uuid,
        grain_merchant_company_id: Uuid,
    ) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM party.company_links
             WHERE farm_company_id = $1 AND grain_merchant_company_id = $2)",
        )
        .bind(farm_company_id)
        .bind(grain_merchant_company_id)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn register(
        &self,
        link: &CompanyLink,
        actions: &[ActionPerformed],
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO party.company_links
             (id, farm_company_id, grain_merchant_company_id, partner_id, created_by, created_at)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(link.id())
        .bind(link.farm_company_id())
        .bind(link.grain_merchant_company_id())
        .bind(link.partner_id())
        .bind(link.created_by())
        .bind(link.created_at())
        .execute(&mut *tx)
        .await?;
        for action in actions {
            outbox::enqueue(&mut tx, action, &[]).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    async fn remove(
        &self,
        link: &CompanyLink,
        actions: &[ActionPerformed],
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let deleted = sqlx::query("DELETE FROM party.company_links WHERE id = $1")
            .bind(link.id())
            .execute(&mut *tx)
            .await?;
        if deleted.rows_affected() != 1 {
            return Err(RepositoryError::Conflict("party.company_links".to_string()));
        }
        for action in actions {
            outbox::enqueue(&mut tx, action, &[]).await?;
        }
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::events::InboxEntry;
    use shared_kernel::value_objects::{CompanyKind, Document};

    use super::*;
    use crate::application::repositories::traits::company_repository::CompanyRepository;
    use crate::application::repositories::traits::partner_repository::PartnerRepository;
    use crate::application::repositories::traits::user_repository::UserRepository;
    use crate::application::usecases::fixtures::{anonymous, bruno, nothing_open, partner};
    use crate::enterprise::entities::company::Company;
    use crate::enterprise::entities::partner::Partner;
    use crate::infra::database::company_repository::PgCompanyRepository;
    use crate::infra::database::partner_document_repository::PgPartnerDocumentRepository;
    use crate::infra::database::partner_repository::PgPartnerRepository;
    use crate::infra::database::testing::{migrate, outbox_types};
    use crate::infra::database::user_repository::PgUserRepository;

    struct Seeded {
        farm: Company,
        merchant: Company,
        record: Partner,
        link: CompanyLink,
    }

    fn action(id: Uuid) -> ActionPerformed {
        ActionPerformed::new(&anonymous(), "party.company_link.test", "company_link", id)
    }

    fn page() -> PageRequest {
        PageRequest::new(None, None).unwrap()
    }

    async fn company(
        pool: &PgPool,
        name: &str,
        document: &str,
        kind: CompanyKind,
        owner: Uuid,
    ) -> Company {
        let company = Company::new(name, Document::new(document).unwrap(), kind, owner).unwrap();
        PgCompanyRepository::new(pool.clone())
            .register(&company, &action(company.id()))
            .await
            .unwrap();
        company
    }

    async fn seed(pool: &PgPool) -> Seeded {
        migrate(pool).await;
        let owner = bruno();
        PgUserRepository::new(pool.clone())
            .register(&owner, &action(owner.id()), &[])
            .await
            .unwrap();
        let farm = company(
            pool,
            "Fazenda Boa Vista",
            "52998224725",
            CompanyKind::Farm,
            owner.id(),
        )
        .await;
        let merchant = company(
            pool,
            "Cerealista Central",
            "11222333000181",
            CompanyKind::GrainMerchant,
            owner.id(),
        )
        .await;
        let record = partner(merchant.id(), "Fazenda Boa Vista", "52998224725");
        PgPartnerRepository::new(pool.clone())
            .register(&record, &action(record.id()))
            .await
            .unwrap();
        let link = CompanyLink::new(&farm, &merchant, &record, &[], owner.id()).unwrap();
        PgCompanyLinkRepository::new(pool.clone())
            .register(&link, &[action(link.id()), action(link.id())])
            .await
            .unwrap();
        Seeded {
            farm,
            merchant,
            record,
            link,
        }
    }

    async fn links_left(pool: &PgPool) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM party.company_links")
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn registers_and_reads_the_link_from_either_side_with_the_names(pool: PgPool) {
        let seeded = seed(&pool).await;
        let repository = PgCompanyLinkRepository::new(pool.clone());

        for side in [seeded.farm.id(), seeded.merchant.id()] {
            let listed = repository.list(side, &page()).await.unwrap();
            assert_eq!(listed.total, 1);
            let view = &listed.items[0];
            assert_eq!(view.link.id(), seeded.link.id());
            assert_eq!(view.link.partner_id(), seeded.record.id());
            assert_eq!(view.farm_name, "Fazenda Boa Vista");
            assert_eq!(view.grain_merchant_name, "Cerealista Central");
            assert!(!view.partner_removed);
            assert!(
                repository
                    .find_by_id(side, seeded.link.id())
                    .await
                    .unwrap()
                    .is_some()
            );
        }
        assert!(
            repository
                .exists(seeded.farm.id(), seeded.merchant.id())
                .await
                .unwrap()
        );
        let audits: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM outbox.events WHERE event_type = 'ActionPerformed'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(audits >= 2);
    }

    #[sqlx::test(migrations = false)]
    async fn another_company_neither_lists_nor_finds_the_link(pool: PgPool) {
        let seeded = seed(&pool).await;
        let repository = PgCompanyLinkRepository::new(pool.clone());
        let stranger = Uuid::now_v7();

        assert_eq!(repository.list(stranger, &page()).await.unwrap().total, 0);
        assert!(
            repository
                .find_by_id(stranger, seeded.link.id())
                .await
                .unwrap()
                .is_none()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_second_link_of_the_same_pair_is_a_conflict_on_the_pair_key(pool: PgPool) {
        let seeded = seed(&pool).await;
        let twin = CompanyLink::new(
            &seeded.farm,
            &seeded.merchant,
            &seeded.record,
            &[],
            Uuid::now_v7(),
        )
        .unwrap();

        assert!(matches!(
            PgCompanyLinkRepository::new(pool.clone())
                .register(&twin, &[action(twin.id())])
                .await,
            Err(RepositoryError::Conflict(constraint)) if constraint == "company_links_pair_key"
        ));
        assert_eq!(links_left(&pool).await, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn a_removed_partner_keeps_the_link_and_reads_report_it(pool: PgPool) {
        let seeded = seed(&pool).await;
        let mut removed = seeded.record.clone();
        removed.remove();
        PgPartnerRepository::new(pool.clone())
            .save(&removed, seeded.record.document(), &action(removed.id()))
            .await
            .unwrap();

        let listed = PgCompanyLinkRepository::new(pool.clone())
            .list(seeded.farm.id(), &page())
            .await
            .unwrap();

        assert_eq!(listed.total, 1);
        assert!(listed.items[0].partner_removed);
    }

    #[sqlx::test(migrations = false)]
    async fn remove_deletes_the_link_and_records_the_audit(pool: PgPool) {
        let seeded = seed(&pool).await;
        let repository = PgCompanyLinkRepository::new(pool.clone());

        repository
            .remove(&seeded.link, &[action(seeded.link.id())])
            .await
            .unwrap();

        assert_eq!(links_left(&pool).await, 0);
        assert!(matches!(
            repository.remove(&seeded.link, &[]).await,
            Err(RepositoryError::Conflict(_))
        ));
    }

    #[sqlx::test(migrations = false)]
    async fn ac7_purging_the_partner_deletes_its_link(pool: PgPool) {
        let seeded = seed(&pool).await;

        PgPartnerRepository::new(pool.clone())
            .purge(
                &seeded.record,
                &action(seeded.record.id()),
                &[],
                &nothing_open(),
            )
            .await
            .unwrap();

        assert_eq!(links_left(&pool).await, 0);
    }

    async fn purge_company(pool: &PgPool, company_id: Uuid) {
        let companies = PgCompanyRepository::new(pool.clone());
        let loaded = companies.find_any(company_id).await.unwrap().unwrap();
        let entry = InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber: "party.test",
        };
        assert!(
            companies
                .purge(&loaded, &action(company_id), &[], &entry)
                .await
                .unwrap()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn ac7_purging_the_farm_deletes_its_links(pool: PgPool) {
        let seeded = seed(&pool).await;

        purge_company(&pool, seeded.farm.id()).await;

        assert_eq!(links_left(&pool).await, 0);
        assert!(
            outbox_types(&pool)
                .await
                .contains(&"ActionPerformed".to_string())
        );
    }

    #[sqlx::test(migrations = false)]
    async fn ac7_purging_the_grain_merchant_deletes_its_links(pool: PgPool) {
        let seeded = seed(&pool).await;

        purge_company(&pool, seeded.merchant.id()).await;

        assert_eq!(links_left(&pool).await, 0);
    }

    async fn exported_links(pool: &PgPool, company_id: Uuid) -> String {
        crate::infra::database::export::export_company(pool, company_id)
            .await
            .unwrap()
            .into_iter()
            .map(|entry| entry.into_parts())
            .find(|(path, _)| path == "companhia/vinculos_entre_companhias.csv")
            .map(|(_, bytes)| String::from_utf8(bytes).unwrap())
            .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn both_companies_export_the_link_and_only_the_grain_merchant_the_partner(pool: PgPool) {
        let seeded = seed(&pool).await;

        let farm = exported_links(&pool, seeded.farm.id()).await;
        let merchant = exported_links(&pool, seeded.merchant.id()).await;

        let link = seeded.link.id().to_string();
        let partner = seeded.record.id().to_string();
        assert!(farm.contains(&link) && farm.contains("Cerealista Central"));
        assert!(!farm.contains(&partner));
        assert!(merchant.contains(&link) && merchant.contains("Fazenda Boa Vista"));
        assert!(merchant.contains(&partner));
        assert!(!exported_links(&pool, Uuid::now_v7()).await.contains(&link));
    }

    #[sqlx::test(migrations = false)]
    async fn the_farm_query_gives_its_live_links_with_the_grain_merchants_name(pool: PgPool) {
        let seeded = seed(&pool).await;

        let links =
            crate::infra::database::queries::find_company_links_of_farm(&pool, seeded.farm.id())
                .await
                .unwrap();

        assert_eq!(
            links,
            [crate::application::queries::company::CompanyLinkSummary {
                link_id: seeded.link.id(),
                grain_merchant_company_id: seeded.merchant.id(),
                grain_merchant_name: "Cerealista Central".to_string(),
                partner_id: seeded.record.id(),
                partner_removed: false,
            }]
        );
        assert!(
            crate::infra::database::queries::find_company_links_of_farm(
                &pool,
                seeded.merchant.id()
            )
            .await
            .unwrap()
            .is_empty()
        );

        let mut removed = seeded.merchant.clone();
        removed.remove();
        PgCompanyRepository::new(pool.clone())
            .save(&removed, &action(removed.id()), &[])
            .await
            .unwrap();

        assert!(
            crate::infra::database::queries::find_company_links_of_farm(&pool, seeded.farm.id())
                .await
                .unwrap()
                .is_empty()
        );
    }

    async fn soft_remove(pool: &PgPool, company: &Company) {
        let mut removed = company.clone();
        removed.remove();
        PgCompanyRepository::new(pool.clone())
            .save(&removed, &action(removed.id()), &[])
            .await
            .unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn a_link_to_a_removed_company_is_neither_listed_found_nor_exported(pool: PgPool) {
        let seeded = seed(&pool).await;
        let repository = PgCompanyLinkRepository::new(pool.clone());

        soft_remove(&pool, &seeded.merchant).await;

        let listed = repository.list(seeded.farm.id(), &page()).await.unwrap();
        assert_eq!(listed.total, 0);
        assert!(listed.items.is_empty());
        assert!(
            repository
                .find_by_id(seeded.farm.id(), seeded.link.id())
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            !exported_links(&pool, seeded.farm.id())
                .await
                .contains(&seeded.link.id().to_string())
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_removed_farm_hides_its_link_from_the_grain_merchant(pool: PgPool) {
        let seeded = seed(&pool).await;
        let repository = PgCompanyLinkRepository::new(pool.clone());

        soft_remove(&pool, &seeded.farm).await;

        assert_eq!(
            repository
                .list(seeded.merchant.id(), &page())
                .await
                .unwrap()
                .total,
            0
        );
        assert!(
            repository
                .find_by_id(seeded.merchant.id(), seeded.link.id())
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            !exported_links(&pool, seeded.merchant.id())
                .await
                .contains(&seeded.link.id().to_string())
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_removed_company_still_exports_its_own_links(pool: PgPool) {
        let seeded = seed(&pool).await;

        soft_remove(&pool, &seeded.merchant).await;

        let merchant = exported_links(&pool, seeded.merchant.id()).await;
        assert!(merchant.contains(&seeded.link.id().to_string()));
        assert!(merchant.contains(&seeded.link.partner_id().to_string()));
    }

    async fn audits(pool: &PgPool, action: &str) -> Vec<(Uuid, serde_json::Value)> {
        sqlx::query_as(
            "SELECT (payload->'payload'->>'company_id')::uuid, payload->'payload'->'subject_ids'
             FROM outbox.events
             WHERE event_type = 'ActionPerformed' AND payload->'payload'->>'action' = $1
             ORDER BY payload->'payload'->>'company_id'",
        )
        .bind(action)
        .fetch_all(pool)
        .await
        .unwrap()
    }

    fn sorted(mut pairs: Vec<(Uuid, serde_json::Value)>) -> Vec<(Uuid, serde_json::Value)> {
        pairs.sort_by_key(|(company_id, _)| company_id.to_string());
        pairs
    }

    #[sqlx::test(migrations = false)]
    async fn ac5_two_links_of_the_same_pair_at_once_create_one_and_answer_the_other_a_conflict(
        pool: PgPool,
    ) {
        use std::sync::Arc;

        use shared_kernel::UseCaseError;

        use crate::application::usecases::company_link::register::{
            RegisterCompanyLinkRequest, RegisterCompanyLinkUseCase,
        };
        use crate::application::usecases::fixtures::owner_of;

        let seeded = seed(&pool).await;
        PgCompanyLinkRepository::new(pool.clone())
            .remove(&seeded.link, &[])
            .await
            .unwrap();
        let usecase = RegisterCompanyLinkUseCase::new(
            Arc::new(PgCompanyLinkRepository::new(pool.clone())),
            Arc::new(PgCompanyRepository::new(pool.clone())),
            Arc::new(PgPartnerRepository::new(pool.clone())),
            Arc::new(PgPartnerDocumentRepository::new(pool.clone())),
        );
        let actor = owner_of(&seeded.merchant, seeded.link.created_by());
        let request = || RegisterCompanyLinkRequest {
            farm_company_id: seeded.farm.id(),
            partner_id: seeded.record.id(),
        };

        let (first, second) = tokio::join!(
            usecase.handle(&actor, request()),
            usecase.handle(&actor, request())
        );

        let results = [first, second];
        assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1);
        assert!(results.iter().any(|result| matches!(
            result,
            Err(UseCaseError::Conflict { code, .. }) if *code == "company_link_exists"
        )));
        assert_eq!(links_left(&pool).await, 1);
        assert_eq!(
            audits(&pool, "party.company_link.create").await,
            sorted(vec![
                (seeded.farm.id(), serde_json::json!([])),
                (
                    seeded.merchant.id(),
                    serde_json::json!([seeded.record.id()])
                ),
            ])
        );
    }

    #[sqlx::test(migrations = false)]
    async fn ac6_the_farms_owner_removes_the_link_and_both_companies_get_the_audit(pool: PgPool) {
        use std::sync::Arc;

        use crate::application::usecases::company_link::remove::{
            RemoveCompanyLinkRequest, RemoveCompanyLinkUseCase,
        };
        use crate::application::usecases::fixtures::owner_of;

        let seeded = seed(&pool).await;
        let repository = Arc::new(PgCompanyLinkRepository::new(pool.clone()));

        RemoveCompanyLinkUseCase::new(repository.clone())
            .handle(
                &owner_of(&seeded.farm, seeded.link.created_by()),
                RemoveCompanyLinkRequest {
                    id: seeded.link.id(),
                },
            )
            .await
            .unwrap();

        assert_eq!(links_left(&pool).await, 0);
        assert!(
            repository
                .find_by_id(seeded.merchant.id(), seeded.link.id())
                .await
                .unwrap()
                .is_none()
        );
        assert_eq!(
            audits(&pool, "party.company_link.remove").await,
            sorted(vec![
                (seeded.farm.id(), serde_json::json!([])),
                (
                    seeded.merchant.id(),
                    serde_json::json!([seeded.record.id()])
                ),
            ])
        );
    }
}
