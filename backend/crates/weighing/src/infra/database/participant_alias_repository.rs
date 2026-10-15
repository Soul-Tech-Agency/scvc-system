use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::value_objects::PartnerType;
use shared_kernel::{Page, PageRequest, RepositoryError, inbox, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use super::{INBOX, corrupt};
use crate::application::repositories::traits::participant_alias_repository::{
    ParticipantAliasFilter, ParticipantAliasRepository,
};
use crate::enterprise::entities::participant_alias::{ParticipantAlias, ParticipantAliasRecord};

macro_rules! select_aliases {
    () => {
        "SELECT id, company_id, scale_id, partner_type, external_id, name, partner_id, own_stock,
                created_at
         FROM weighing.participant_aliases"
    };
}

macro_rules! filter_aliases {
    () => {
        " WHERE company_id = $1
            AND ($2::uuid IS NULL OR scale_id = $2)
            AND ($3::text IS NULL OR partner_type = $3)
            AND ($4::boolean IS NULL OR (partner_id IS NOT NULL OR own_stock) = $4)
            AND ($5::uuid IS NULL OR partner_id = $5)
            AND ($6::text IS NULL OR normalized_name LIKE '%' || $6 || '%')"
    };
}

#[derive(sqlx::FromRow)]
pub(super) struct ParticipantAliasRow {
    id: Uuid,
    company_id: Uuid,
    scale_id: Uuid,
    partner_type: String,
    external_id: String,
    name: Option<String>,
    partner_id: Option<Uuid>,
    own_stock: bool,
    created_at: DateTime<Utc>,
}

impl ParticipantAliasRow {
    pub(super) fn into_alias(self) -> Result<ParticipantAlias, RepositoryError> {
        ParticipantAlias::restore(ParticipantAliasRecord {
            id: self.id,
            company_id: self.company_id,
            scale_id: self.scale_id,
            partner_type: self.partner_type.parse::<PartnerType>().map_err(corrupt)?,
            external_id: self.external_id,
            name: self.name,
            partner_id: self.partner_id,
            own_stock: self.own_stock,
            created_at: self.created_at,
        })
        .map_err(corrupt)
    }
}

pub struct PgParticipantAliasRepository {
    pool: PgPool,
}

impl PgParticipantAliasRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl ParticipantAliasRepository for PgParticipantAliasRepository {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ParticipantAlias>, RepositoryError> {
        sqlx::query_as::<_, ParticipantAliasRow>(concat!(
            select_aliases!(),
            " WHERE company_id = $1 AND id = $2"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(ParticipantAliasRow::into_alias)
        .transpose()
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<ParticipantAlias>, RepositoryError> {
        sqlx::query_as::<_, ParticipantAliasRow>(concat!(
            select_aliases!(),
            " WHERE company_id = $1 AND id = ANY($2)"
        ))
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(ParticipantAliasRow::into_alias)
        .collect()
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &ParticipantAliasFilter,
        page: &PageRequest,
    ) -> Result<Page<ParticipantAlias>, RepositoryError> {
        let partner_type = filter
            .partner_type
            .map(|partner_type| partner_type.as_str());
        let search = filter.search.as_ref().map(|search| search.as_str());
        let items = sqlx::query_as::<_, ParticipantAliasRow>(concat!(
            select_aliases!(),
            filter_aliases!(),
            " ORDER BY created_at DESC, id DESC LIMIT $7 OFFSET $8"
        ))
        .bind(company_id)
        .bind(filter.scale_id)
        .bind(partner_type)
        .bind(filter.linked)
        .bind(filter.partner_id)
        .bind(search)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(ParticipantAliasRow::into_alias)
        .collect::<Result<_, _>>()?;
        let total: i64 = sqlx::query_scalar(concat!(
            "SELECT count(*) FROM weighing.participant_aliases",
            filter_aliases!()
        ))
        .bind(company_id)
        .bind(filter.scale_id)
        .bind(partner_type)
        .bind(filter.linked)
        .bind(filter.partner_id)
        .bind(search)
        .fetch_one(&self.pool)
        .await?;
        Ok(Page { items, total })
    }

    async fn save(
        &self,
        alias: &ParticipantAlias,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let updated = sqlx::query(
            "UPDATE weighing.participant_aliases SET partner_id = $3, own_stock = $4
             WHERE id = $1 AND company_id = $2",
        )
        .bind(alias.id())
        .bind(alias.company_id())
        .bind(alias.partner_id())
        .bind(alias.own_stock())
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() != 1 {
            return Err(RepositoryError::Conflict(
                "weighing.participant_aliases".to_string(),
            ));
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn count_linked(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
    ) -> Result<i64, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT count(*) FROM weighing.participant_aliases
             WHERE company_id = $1 AND partner_id = $2",
        )
        .bind(company_id)
        .bind(partner_id)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn unlink_partner(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
        action: &ActionPerformed,
        entry: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !inbox::record(&mut tx, INBOX, entry).await? {
            return Ok(false);
        }
        sqlx::query(
            "UPDATE weighing.participant_aliases SET partner_id = NULL
             WHERE company_id = $1 AND partner_id = $2",
        )
        .bind(company_id)
        .bind(partner_id)
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(true)
    }

    async fn record_inbox(&self, entry: &InboxEntry) -> Result<(), RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        inbox::record(&mut conn, INBOX, entry).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;

    use super::*;
    use crate::application::repositories::traits::discount_alias_repository::{
        DiscountAliasFilter, DiscountAliasRepository,
    };
    use crate::application::repositories::traits::product_alias_repository::{
        ProductAliasFilter, ProductAliasRepository,
    };
    use crate::application::usecases::ticket::register::{
        ImportedCodeRequest, ImportedDiscountRequest, ImportedParticipantRequest,
    };
    use crate::enterprise::value_objects::normalized_name::NormalizedName;
    use crate::infra::database::discount_alias_repository::PgDiscountAliasRepository;
    use crate::infra::database::product_alias_repository::PgProductAliasRepository;
    use crate::infra::database::testing::PgWorld;

    fn first_page() -> PageRequest {
        PageRequest::new(None, None).unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn the_code_lists_filter_by_link_owner_and_a_name_search_inside_one_company(
        pool: PgPool,
    ) {
        let pg = PgWorld::new(pool.clone()).await;
        pg.import(pg.request()).await;
        let mut request = pg.request();
        request.external_id = "9002".to_string();
        request.product = Some(ImportedCodeRequest {
            external_id: "4".to_string(),
            name: "MILHO EM GRÃO".to_string(),
        });
        request.participants = vec![ImportedParticipantRequest {
            partner_type: "producer".to_string(),
            external_id: "87".to_string(),
            name: "MARCO ANTÔNIO".to_string(),
        }];
        request.discounts = vec![ImportedDiscountRequest {
            external_id: "9".to_string(),
            name: "Grãos ardidos".to_string(),
            measured_value: None,
            discount_percentage: None,
            weight_kg: 10,
        }];
        pg.import(request).await;
        pg.link().await;
        sqlx::query(
            "UPDATE weighing.participant_aliases SET own_stock = true
             WHERE partner_type = 'producer' AND external_id = '87'",
        )
        .execute(&pool)
        .await
        .unwrap();
        let participants = PgParticipantAliasRepository::new(pool.clone());
        let products = PgProductAliasRepository::new(pool.clone());
        let discounts = PgDiscountAliasRepository::new(pool.clone());
        let company_id = pg.company_id();
        let participant_codes = |filter: ParticipantAliasFilter| {
            let participants = &participants;
            async move {
                let page = participants
                    .list(company_id, &filter, &first_page())
                    .await
                    .unwrap();
                let mut codes: Vec<String> = page
                    .items
                    .iter()
                    .map(|alias| alias.external_id().to_string())
                    .collect();
                codes.sort();
                (codes, page.total)
            }
        };

        assert_eq!(
            participant_codes(ParticipantAliasFilter {
                linked: Some(true),
                ..ParticipantAliasFilter::default()
            })
            .await,
            (vec!["15".to_string(), "87".to_string()], 2)
        );
        assert_eq!(
            participant_codes(ParticipantAliasFilter {
                linked: Some(false),
                ..ParticipantAliasFilter::default()
            })
            .await,
            (vec!["7".to_string()], 1)
        );
        assert_eq!(
            participant_codes(ParticipantAliasFilter {
                partner_id: Some(pg.world.marco),
                partner_type: Some(PartnerType::Producer),
                ..ParticipantAliasFilter::default()
            })
            .await,
            (vec!["15".to_string()], 1)
        );
        assert_eq!(
            participant_codes(ParticipantAliasFilter {
                search: Some(NormalizedName::new("marco antonio")),
                ..ParticipantAliasFilter::default()
            })
            .await,
            (vec!["87".to_string()], 1)
        );
        assert_eq!(
            participant_codes(ParticipantAliasFilter {
                partner_type: Some(PartnerType::Driver),
                scale_id: Some(pg.world.scale.id()),
                ..ParticipantAliasFilter::default()
            })
            .await,
            (vec!["7".to_string()], 1)
        );
        assert_eq!(
            participant_codes(ParticipantAliasFilter {
                scale_id: Some(Uuid::now_v7()),
                ..ParticipantAliasFilter::default()
            })
            .await,
            (Vec::new(), 0)
        );

        let linked_products = products
            .list(
                company_id,
                &ProductAliasFilter {
                    linked: Some(false),
                    search: Some(NormalizedName::new("milho em grao")),
                    ..ProductAliasFilter::default()
                },
                &first_page(),
            )
            .await
            .unwrap();
        let by_product = products
            .list(
                company_id,
                &ProductAliasFilter {
                    product_id: Some(pg.world.soybean),
                    ..ProductAliasFilter::default()
                },
                &first_page(),
            )
            .await
            .unwrap();
        let found_discounts = discounts
            .list(
                company_id,
                &DiscountAliasFilter {
                    search: Some(NormalizedName::new("ardidos")),
                    ..DiscountAliasFilter::default()
                },
                &first_page(),
            )
            .await
            .unwrap();
        assert_eq!(linked_products.total, 1);
        assert_eq!(linked_products.items[0].external_id(), "4");
        assert_eq!(by_product.total, 1);
        assert_eq!(by_product.items[0].external_id(), "3");
        assert_eq!(found_discounts.total, 1);
        assert_eq!(found_discounts.items[0].external_id(), "9");
        for page in [
            participants
                .list(
                    Uuid::now_v7(),
                    &ParticipantAliasFilter::default(),
                    &first_page(),
                )
                .await
                .unwrap()
                .total,
            products
                .list(
                    Uuid::now_v7(),
                    &ProductAliasFilter::default(),
                    &first_page(),
                )
                .await
                .unwrap()
                .total,
            discounts
                .list(
                    Uuid::now_v7(),
                    &DiscountAliasFilter::default(),
                    &first_page(),
                )
                .await
                .unwrap()
                .total,
        ] {
            assert_eq!(page, 0);
        }
    }
}
