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
        concat!(
            " WHERE company_id = $1
            AND scale_id IN (SELECT s.id FROM weighing.scales s
                             WHERE s.company_id = $1 AND s.kind = 'scale')
            AND ($2::uuid IS NULL OR scale_id = $2)
            AND ($3::text IS NULL OR partner_type = $3)
            AND ($4::boolean IS NULL OR (partner_id IS NOT NULL OR own_stock) = $4)
            AND ($5::uuid IS NULL OR partner_id = $5)
            AND ($6::text IS NULL OR normalized_name LIKE '%' || $6 || '%'
                 OR ",
            normalized_code!(),
            " LIKE '%' || $6 || '%')"
        )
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

    async fn find_scale_alias(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ParticipantAlias>, RepositoryError> {
        sqlx::query_as::<_, ParticipantAliasRow>(concat!(
            select_aliases!(),
            " WHERE company_id = $1 AND id = $2
                AND scale_id IN (SELECT s.id FROM weighing.scales s
                                 WHERE s.company_id = $1 AND s.kind = 'scale')"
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
            " ORDER BY (partner_type = 'producer') DESC, created_at DESC, id DESC
              LIMIT $7 OFFSET $8"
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
    use rust_decimal::Decimal;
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

    const WIDEN: &str = include_str!(
        "../../../migrations/20261017201232_add_employee_and_supplier_partner_types.up.sql"
    );
    const NARROW: &str = include_str!(
        "../../../migrations/20261017201232_add_employee_and_supplier_partner_types.down.sql"
    );

    async fn run_sql(pool: &PgPool, sql: &'static str) -> Result<(), sqlx::Error> {
        sqlx::raw_sql(sql).execute(pool).await.map(|_| ())
    }

    async fn stored_types(pool: &PgPool) -> (Vec<(Uuid, String)>, Vec<(Uuid, String)>) {
        let aliases =
            sqlx::query_as("SELECT id, partner_type FROM weighing.participant_aliases ORDER BY id")
                .fetch_all(pool)
                .await
                .unwrap();
        let participants = sqlx::query_as(
            "SELECT ticket_id, partner_type FROM weighing.ticket_participants ORDER BY ticket_id, partner_type",
        )
        .fetch_all(pool)
        .await
        .unwrap();
        (aliases, participants)
    }

    async fn retype_an_alias(
        pool: &PgPool,
        id: Uuid,
        partner_type: &str,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE weighing.participant_aliases SET partner_type = $2 WHERE id = $1")
            .bind(id)
            .bind(partner_type)
            .execute(pool)
            .await
            .map(|_| ())
    }

    async fn retype_a_participant(
        pool: &PgPool,
        ticket_id: Uuid,
        from: &str,
        to: &str,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            "UPDATE weighing.ticket_participants SET partner_type = $3
             WHERE ticket_id = $1 AND partner_type = $2",
        )
        .bind(ticket_id)
        .bind(from)
        .bind(to)
        .execute(pool)
        .await
        .map(|_| ())
    }

    #[sqlx::test(migrations = false)]
    async fn the_down_file_refuses_to_narrow_the_checks_while_an_alias_or_a_participant_has_a_new_type(
        pool: PgPool,
    ) {
        let pg = PgWorld::new(pool.clone()).await;
        pg.import(pg.request()).await;
        let before = stored_types(&pool).await;
        let (alias_id, alias_type) = before.0[0].clone();
        let (ticket_id, participant_type) = before.1[0].clone();

        for new_type in ["employee", "supplier"] {
            retype_an_alias(&pool, alias_id, new_type).await.unwrap();
            let refused = run_sql(&pool, NARROW).await.unwrap_err().to_string();
            assert!(
                refused.contains("weighing has participants of type employee or supplier"),
                "alias {new_type}: {refused}"
            );
            retype_an_alias(&pool, alias_id, &alias_type).await.unwrap();

            retype_a_participant(&pool, ticket_id, &participant_type, new_type)
                .await
                .unwrap();
            let refused = run_sql(&pool, NARROW).await.unwrap_err().to_string();
            assert!(
                refused.contains("weighing has participants of type employee or supplier"),
                "participant {new_type}: {refused}"
            );
            retype_a_participant(&pool, ticket_id, new_type, &participant_type)
                .await
                .unwrap();
        }

        assert_eq!(stored_types(&pool).await, before);
        retype_an_alias(&pool, alias_id, "employee").await.unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn the_up_file_widens_both_checks_over_existing_tickets_and_the_down_file_reverts_them(
        pool: PgPool,
    ) {
        let pg = PgWorld::new(pool.clone()).await;
        pg.import(pg.request()).await;
        let before = stored_types(&pool).await;
        let (alias_id, alias_type) = before.0[0].clone();
        let (ticket_id, participant_type) = before.1[0].clone();
        run_sql(&pool, NARROW).await.unwrap();
        assert!(
            retype_an_alias(&pool, alias_id, "employee").await.is_err(),
            "alias"
        );
        assert!(
            retype_a_participant(&pool, ticket_id, &participant_type, "supplier")
                .await
                .is_err(),
            "participant"
        );

        run_sql(&pool, WIDEN).await.unwrap();

        assert_eq!(stored_types(&pool).await, before);
        retype_an_alias(&pool, alias_id, "employee").await.unwrap();
        retype_an_alias(&pool, alias_id, &alias_type).await.unwrap();
        retype_a_participant(&pool, ticket_id, &participant_type, "supplier")
            .await
            .unwrap();
        retype_a_participant(&pool, ticket_id, "supplier", &participant_type)
            .await
            .unwrap();
        assert_eq!(stored_types(&pool).await, before);
    }

    #[sqlx::test(migrations = false)]
    async fn the_checks_still_refuse_an_unknown_role(pool: PgPool) {
        let pg = PgWorld::new(pool.clone()).await;
        pg.import(pg.request()).await;
        let (aliases, participants) = stored_types(&pool).await;

        for role in ["foreman", "Employee", "funcionario", ""] {
            assert!(
                retype_an_alias(&pool, aliases[0].0, role).await.is_err(),
                "alias {role}"
            );
            assert!(
                retype_a_participant(&pool, participants[0].0, &participants[0].1, role)
                    .await
                    .is_err(),
                "participant {role}"
            );
        }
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
            name: "MAGNO ANTÔNIO".to_string(),
        }];
        request.discounts = vec![ImportedDiscountRequest {
            external_id: "9".to_string(),
            name: "Grãos ardidos".to_string(),
            measured_value: None,
            discount_percentage: None,
            weight_kg: Decimal::from(10),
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
                partner_id: Some(pg.world.magno),
                partner_type: Some(PartnerType::Producer),
                ..ParticipantAliasFilter::default()
            })
            .await,
            (vec!["15".to_string()], 1)
        );
        assert_eq!(
            participant_codes(ParticipantAliasFilter {
                search: Some(NormalizedName::new("magno antonio")),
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

    #[sqlx::test(migrations = false)]
    async fn the_producers_come_first_and_then_the_newest_codes(pool: PgPool) {
        let pg = PgWorld::new(pool.clone()).await;
        for (external_id, participants) in [
            ("9001", [("producer", "15"), ("driver", "7")]),
            ("9002", [("producer", "16"), ("carrier", "9")]),
        ] {
            let mut request = pg.request();
            request.external_id = external_id.to_string();
            request.participants = participants
                .map(|(partner_type, code)| ImportedParticipantRequest {
                    partner_type: partner_type.to_string(),
                    external_id: code.to_string(),
                    name: String::new(),
                })
                .into();
            pg.import(request).await;
        }

        let listed = PgParticipantAliasRepository::new(pool)
            .list(
                pg.company_id(),
                &ParticipantAliasFilter::default(),
                &first_page(),
            )
            .await
            .unwrap();

        let codes: Vec<&str> = listed
            .items
            .iter()
            .map(ParticipantAlias::external_id)
            .collect();
        assert_eq!(codes, ["16", "15", "9", "7"]);
    }

    #[sqlx::test(migrations = false)]
    async fn the_code_lists_search_also_matches_the_code_normalized_like_a_name(pool: PgPool) {
        let pg = PgWorld::new(pool.clone()).await;
        pg.import(pg.request()).await;
        let mut request = pg.request();
        request.external_id = "9002".to_string();
        request.product = Some(ImportedCodeRequest {
            external_id: "GRÃO-01".to_string(),
            name: String::new(),
        });
        request.participants = vec![ImportedParticipantRequest {
            partner_type: "producer".to_string(),
            external_id: "PRD-087".to_string(),
            name: String::new(),
        }];
        request.discounts = vec![ImportedDiscountRequest {
            external_id: "UMD.2".to_string(),
            name: String::new(),
            measured_value: None,
            discount_percentage: None,
            weight_kg: Decimal::from(10),
        }];
        pg.import(request).await;
        let participants = PgParticipantAliasRepository::new(pool.clone());
        let products = PgProductAliasRepository::new(pool.clone());
        let discounts = PgDiscountAliasRepository::new(pool.clone());
        let company_id = pg.company_id();

        for (search, expected) in [("prd087", "PRD-087"), ("Prd-08", "PRD-087"), ("15", "15")] {
            let page = participants
                .list(
                    company_id,
                    &ParticipantAliasFilter {
                        search: Some(NormalizedName::new(search)),
                        ..ParticipantAliasFilter::default()
                    },
                    &first_page(),
                )
                .await
                .unwrap();
            let codes: Vec<&str> = page.items.iter().map(|alias| alias.external_id()).collect();
            assert_eq!((codes, page.total), (vec![expected], 1), "{search}");
        }
        for (search, expected) in [("grao01", "GRÃO-01"), ("Grao-0", "GRÃO-01"), ("3", "3")] {
            let page = products
                .list(
                    company_id,
                    &ProductAliasFilter {
                        search: Some(NormalizedName::new(search)),
                        ..ProductAliasFilter::default()
                    },
                    &first_page(),
                )
                .await
                .unwrap();
            let codes: Vec<&str> = page.items.iter().map(|alias| alias.external_id()).collect();
            assert_eq!((codes, page.total), (vec![expected], 1), "{search}");
        }
        for (search, expected) in [("umd2", "UMD.2"), ("Umd-", "UMD.2"), ("1", "1")] {
            let page = discounts
                .list(
                    company_id,
                    &DiscountAliasFilter {
                        search: Some(NormalizedName::new(search)),
                        ..DiscountAliasFilter::default()
                    },
                    &first_page(),
                )
                .await
                .unwrap();
            let codes: Vec<&str> = page.items.iter().map(|alias| alias.external_id()).collect();
            assert_eq!((codes, page.total), (vec![expected], 1), "{search}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_code_search_keeps_the_other_filters_counts_its_total_and_stays_inside_one_company(
        pool: PgPool,
    ) {
        let pg = PgWorld::new(pool.clone()).await;
        pg.import(pg.request()).await;
        let mut request = pg.request();
        request.external_id = "9002".to_string();
        request.product = Some(ImportedCodeRequest {
            external_id: "GRÃO-01".to_string(),
            name: String::new(),
        });
        request.participants = vec![
            ImportedParticipantRequest {
                partner_type: "producer".to_string(),
                external_id: "PRD-087".to_string(),
                name: "Silo 15".to_string(),
            },
            ImportedParticipantRequest {
                partner_type: "driver".to_string(),
                external_id: "PRD-087".to_string(),
                name: String::new(),
            },
        ];
        request.discounts = vec![ImportedDiscountRequest {
            external_id: "UMD.2".to_string(),
            name: "Ardidos 1".to_string(),
            measured_value: None,
            discount_percentage: None,
            weight_kg: Decimal::from(10),
        }];
        pg.import(request).await;
        pg.link().await;
        let participants = PgParticipantAliasRepository::new(pool.clone());
        let products = PgProductAliasRepository::new(pool.clone());
        let discounts = PgDiscountAliasRepository::new(pool.clone());
        let company_id = pg.company_id();
        let search = |text: &str| Some(NormalizedName::new(text));
        let participant_codes = |filter: ParticipantAliasFilter| {
            let participants = &participants;
            async move {
                let page = participants
                    .list(company_id, &filter, &first_page())
                    .await
                    .unwrap();
                let mut found: Vec<String> = page
                    .items
                    .iter()
                    .map(|alias| {
                        format!("{}:{}", alias.partner_type().as_str(), alias.external_id())
                    })
                    .collect();
                found.sort();
                (found, page.total)
            }
        };
        let product_codes = |filter: ProductAliasFilter| {
            let products = &products;
            async move {
                let page = products
                    .list(company_id, &filter, &first_page())
                    .await
                    .unwrap();
                let mut found: Vec<String> = page
                    .items
                    .iter()
                    .map(|alias| alias.external_id().to_string())
                    .collect();
                found.sort();
                (found, page.total)
            }
        };
        let discount_codes = |filter: DiscountAliasFilter| {
            let discounts = &discounts;
            async move {
                let page = discounts
                    .list(company_id, &filter, &first_page())
                    .await
                    .unwrap();
                let mut found: Vec<String> = page
                    .items
                    .iter()
                    .map(|alias| alias.external_id().to_string())
                    .collect();
                found.sort();
                (found, page.total)
            }
        };

        assert_eq!(
            participant_codes(ParticipantAliasFilter {
                search: search("087"),
                ..ParticipantAliasFilter::default()
            })
            .await,
            (
                vec!["driver:PRD-087".to_string(), "producer:PRD-087".to_string()],
                2
            )
        );
        assert_eq!(
            participant_codes(ParticipantAliasFilter {
                search: search("prd087"),
                partner_type: Some(PartnerType::Driver),
                ..ParticipantAliasFilter::default()
            })
            .await,
            (vec!["driver:PRD-087".to_string()], 1)
        );
        assert_eq!(
            participant_codes(ParticipantAliasFilter {
                search: search("prd087"),
                linked: Some(true),
                ..ParticipantAliasFilter::default()
            })
            .await,
            (Vec::new(), 0)
        );
        assert_eq!(
            participant_codes(ParticipantAliasFilter {
                search: search("15"),
                partner_id: Some(pg.world.magno),
                ..ParticipantAliasFilter::default()
            })
            .await,
            (vec!["producer:15".to_string()], 1)
        );
        assert_eq!(
            participant_codes(ParticipantAliasFilter {
                search: search("15"),
                ..ParticipantAliasFilter::default()
            })
            .await,
            (
                vec!["producer:15".to_string(), "producer:PRD-087".to_string()],
                2
            ),
            "the code of one and the name of the other"
        );
        assert_eq!(
            participant_codes(ParticipantAliasFilter {
                search: search("prd087"),
                scale_id: Some(Uuid::now_v7()),
                ..ParticipantAliasFilter::default()
            })
            .await,
            (Vec::new(), 0)
        );
        let one_per_page = participants
            .list(
                company_id,
                &ParticipantAliasFilter {
                    search: search("087"),
                    ..ParticipantAliasFilter::default()
                },
                &PageRequest::new(Some(2), Some(1)).unwrap(),
            )
            .await
            .unwrap();
        assert_eq!((one_per_page.items.len(), one_per_page.total), (1, 2));

        assert_eq!(
            product_codes(ProductAliasFilter {
                search: search("grao01"),
                linked: Some(false),
                ..ProductAliasFilter::default()
            })
            .await,
            (vec!["GRÃO-01".to_string()], 1)
        );
        assert_eq!(
            product_codes(ProductAliasFilter {
                search: search("grao01"),
                linked: Some(true),
                ..ProductAliasFilter::default()
            })
            .await,
            (Vec::new(), 0)
        );
        assert_eq!(
            product_codes(ProductAliasFilter {
                search: search("3"),
                product_id: Some(pg.world.soybean),
                ..ProductAliasFilter::default()
            })
            .await,
            (vec!["3".to_string()], 1)
        );
        assert_eq!(
            product_codes(ProductAliasFilter {
                search: search("grao01"),
                scale_id: Some(Uuid::now_v7()),
                ..ProductAliasFilter::default()
            })
            .await,
            (Vec::new(), 0)
        );

        assert_eq!(
            discount_codes(DiscountAliasFilter {
                search: search("md2"),
                ..DiscountAliasFilter::default()
            })
            .await,
            (vec!["UMD.2".to_string()], 1)
        );
        assert_eq!(
            discount_codes(DiscountAliasFilter {
                search: search("1"),
                ..DiscountAliasFilter::default()
            })
            .await,
            (vec!["1".to_string(), "UMD.2".to_string()], 2),
            "the code of one and the name of the other"
        );
        assert_eq!(
            discount_codes(DiscountAliasFilter {
                search: search("md2"),
                scale_id: Some(Uuid::now_v7()),
                moisture: None,
                impurity: None,
            })
            .await,
            (Vec::new(), 0)
        );

        let elsewhere = Uuid::now_v7();
        assert_eq!(
            participants
                .list(
                    elsewhere,
                    &ParticipantAliasFilter {
                        search: search("prd087"),
                        ..ParticipantAliasFilter::default()
                    },
                    &first_page(),
                )
                .await
                .unwrap()
                .total,
            0
        );
        assert_eq!(
            products
                .list(
                    elsewhere,
                    &ProductAliasFilter {
                        search: search("grao01"),
                        ..ProductAliasFilter::default()
                    },
                    &first_page(),
                )
                .await
                .unwrap()
                .total,
            0
        );
        assert_eq!(
            discounts
                .list(
                    elsewhere,
                    &DiscountAliasFilter {
                        search: search("md2"),
                        ..DiscountAliasFilter::default()
                    },
                    &first_page(),
                )
                .await
                .unwrap()
                .total,
            0
        );
    }
}
