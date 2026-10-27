use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, EventEnvelope};
use shared_kernel::value_objects::{Address, AddressFields, Document, PartnerType, Phone};
use shared_kernel::{Page, PageRequest, RepositoryError, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::corrupt;
use crate::application::repositories::traits::partner_repository::{
    PartnerFilter, PartnerRepository,
};
use crate::enterprise::entities::partner::{Partner, PartnerRecord};
use crate::enterprise::value_objects::partner::state_registration::StateRegistration;

macro_rules! select_partners {
    () => {
        "SELECT p.id, p.company_id, p.name, p.phone, p.document, p.types, p.state_registration,
                p.created_at, p.deleted_at,
                a.street, a.number, a.complement, a.district, a.city, a.city_code, a.state, a.zip
         FROM party.partners p
         LEFT JOIN party.partner_addresses a ON a.partner_id = p.id"
    };
}

macro_rules! filter_partners {
    () => {
        " WHERE p.company_id = $1 AND p.deleted_at IS NULL
            AND ($2::text IS NULL OR $2 = ANY(p.types))
            AND ($3::text IS NULL
                 OR p.normalized_name LIKE '%' || $3 || '%'
                 OR p.document LIKE $4 || '%')"
    };
}

#[derive(sqlx::FromRow)]
pub(super) struct PartnerRow {
    pub id: Uuid,
    pub company_id: Uuid,
    pub name: String,
    pub phone: String,
    pub document: String,
    pub types: Vec<String>,
    pub state_registration: Option<String>,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    #[sqlx(flatten)]
    pub address: AddressRow,
}

#[derive(sqlx::FromRow)]
pub(super) struct AddressRow {
    pub street: Option<String>,
    pub number: Option<String>,
    pub complement: Option<String>,
    pub district: Option<String>,
    pub city: Option<String>,
    pub city_code: Option<String>,
    pub state: Option<String>,
    pub zip: Option<String>,
}

impl AddressRow {
    pub(super) fn into_address(self) -> Result<Option<Address>, RepositoryError> {
        let (
            Some(street),
            Some(number),
            Some(district),
            Some(city),
            Some(city_code),
            Some(state),
            Some(zip),
        ) = (
            self.street,
            self.number,
            self.district,
            self.city,
            self.city_code,
            self.state,
            self.zip,
        )
        else {
            return Ok(None);
        };

        Address::new(AddressFields {
            street,
            number,
            complement: self.complement,
            district,
            city,
            city_code,
            state,
            zip,
        })
        .map(Some)
        .map_err(corrupt)
    }
}

pub(super) fn partner_types(values: &[String]) -> Result<Vec<PartnerType>, RepositoryError> {
    values
        .iter()
        .map(|value| value.parse::<PartnerType>().map_err(corrupt))
        .collect()
}

impl PartnerRow {
    fn into_partner(self) -> Result<Partner, RepositoryError> {
        Partner::restore(PartnerRecord {
            id: self.id,
            company_id: self.company_id,
            name: self.name,
            phone: Phone::new(&self.phone).map_err(corrupt)?,
            document: Document::new(&self.document).map_err(corrupt)?,
            types: partner_types(&self.types)?,
            state_registration: self
                .state_registration
                .as_deref()
                .map(StateRegistration::new)
                .transpose()
                .map_err(corrupt)?,
            address: self.address.into_address()?,
            created_at: self.created_at,
            deleted_at: self.deleted_at,
        })
        .map_err(corrupt)
    }
}

pub struct PgPartnerRepository {
    pool: PgPool,
}

impl PgPartnerRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn types_of(partner: &Partner) -> Vec<&'static str> {
    partner.types().iter().map(PartnerType::as_str).collect()
}

async fn write_address(conn: &mut PgConnection, partner: &Partner) -> Result<(), RepositoryError> {
    let Some(address) = partner.address() else {
        sqlx::query("DELETE FROM party.partner_addresses WHERE partner_id = $1")
            .bind(partner.id())
            .execute(&mut *conn)
            .await?;
        return Ok(());
    };

    sqlx::query(
        "INSERT INTO party.partner_addresses
           (partner_id, street, number, complement, district, city, city_code, state, zip)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
         ON CONFLICT (partner_id) DO UPDATE SET
           street = EXCLUDED.street, number = EXCLUDED.number, complement = EXCLUDED.complement,
           district = EXCLUDED.district, city = EXCLUDED.city, city_code = EXCLUDED.city_code,
           state = EXCLUDED.state, zip = EXCLUDED.zip",
    )
    .bind(partner.id())
    .bind(address.street())
    .bind(address.number())
    .bind(address.complement())
    .bind(address.district())
    .bind(address.city())
    .bind(address.city_code())
    .bind(address.state())
    .bind(address.zip())
    .execute(&mut *conn)
    .await?;
    Ok(())
}

#[async_trait]
impl PartnerRepository for PgPartnerRepository {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Partner>, RepositoryError> {
        sqlx::query_as::<_, PartnerRow>(concat!(
            select_partners!(),
            " WHERE p.company_id = $1 AND p.id = $2 AND p.deleted_at IS NULL"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(PartnerRow::into_partner)
        .transpose()
    }

    async fn find_any(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Partner>, RepositoryError> {
        sqlx::query_as::<_, PartnerRow>(concat!(
            select_partners!(),
            " WHERE p.company_id = $1 AND p.id = $2"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(PartnerRow::into_partner)
        .transpose()
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &PartnerFilter,
        page: &PageRequest,
    ) -> Result<Page<Partner>, RepositoryError> {
        let partner_type = filter
            .partner_type
            .map(|partner_type| partner_type.as_str());
        let name = filter.search.as_ref().map(|search| search.name.as_str());
        let document = filter
            .search
            .as_ref()
            .and_then(|search| search.document.as_deref());

        let items = sqlx::query_as::<_, PartnerRow>(concat!(
            select_partners!(),
            filter_partners!(),
            " ORDER BY p.created_at DESC, p.id DESC LIMIT $5 OFFSET $6"
        ))
        .bind(company_id)
        .bind(partner_type)
        .bind(name)
        .bind(document)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(PartnerRow::into_partner)
        .collect::<Result<_, _>>()?;

        let total: i64 = sqlx::query_scalar(concat!(
            "SELECT count(*) FROM party.partners p",
            filter_partners!()
        ))
        .bind(company_id)
        .bind(partner_type)
        .bind(name)
        .bind(document)
        .fetch_one(&self.pool)
        .await?;

        Ok(Page { items, total })
    }

    async fn document_taken(
        &self,
        company_id: Uuid,
        document: &Document,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM party.partners
               WHERE company_id = $1 AND document = $2 AND deleted_at IS NULL
                 AND ($3::uuid IS NULL OR id <> $3))",
        )
        .bind(company_id)
        .bind(document.as_str())
        .bind(except)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn register(
        &self,
        partner: &Partner,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO party.partners
               (id, company_id, name, normalized_name, phone, document, types, state_registration,
                created_at, deleted_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(partner.id())
        .bind(partner.company_id())
        .bind(partner.name())
        .bind(partner.normalized_name().as_str())
        .bind(partner.phone().as_str())
        .bind(partner.document().as_str())
        .bind(types_of(partner))
        .bind(partner.state_registration().map(StateRegistration::as_str))
        .bind(partner.created_at())
        .bind(partner.deleted_at())
        .execute(&mut *tx)
        .await?;
        write_address(&mut tx, partner).await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn save(
        &self,
        partner: &Partner,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let updated = sqlx::query(
            "UPDATE party.partners SET
               name = $3, normalized_name = $4, phone = $5, document = $6, types = $7,
               state_registration = $8, deleted_at = $9
             WHERE id = $1 AND company_id = $2",
        )
        .bind(partner.id())
        .bind(partner.company_id())
        .bind(partner.name())
        .bind(partner.normalized_name().as_str())
        .bind(partner.phone().as_str())
        .bind(partner.document().as_str())
        .bind(types_of(partner))
        .bind(partner.state_registration().map(StateRegistration::as_str))
        .bind(partner.deleted_at())
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() != 1 {
            return Err(RepositoryError::Conflict("party.partners".to_string()));
        }
        write_address(&mut tx, partner).await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn purge(
        &self,
        partner: &Partner,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("DELETE FROM party.company_links WHERE partner_id = $1")
            .bind(partner.id())
            .execute(&mut *tx)
            .await?;
        let deleted = sqlx::query("DELETE FROM party.partners WHERE id = $1 AND company_id = $2")
            .bind(partner.id())
            .bind(partner.company_id())
            .execute(&mut *tx)
            .await?;
        if deleted.rows_affected() != 1 {
            return Err(RepositoryError::Conflict("party.partners".to_string()));
        }
        outbox::enqueue(&mut tx, action, events).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::events::PartnerPurged;

    use super::*;
    use crate::application::repositories::traits::company_repository::CompanyRepository;
    use crate::application::repositories::traits::partner_repository::PartnerSearch;
    use crate::application::repositories::traits::user_repository::UserRepository;
    use crate::application::usecases::fixtures::{anonymous, bruno, company_owned_by, partner};
    use crate::enterprise::entities::company::Company;
    use crate::infra::database::company_repository::PgCompanyRepository;
    use crate::infra::database::testing::{migrate, outbox_types};
    use crate::infra::database::user_repository::PgUserRepository;

    fn action(id: Uuid) -> ActionPerformed {
        ActionPerformed::new(&anonymous(), "party.partner.test", "partner", id)
    }

    async fn company(pool: &PgPool) -> Company {
        let owner = bruno();
        PgUserRepository::new(pool.clone())
            .register(&owner, &action(owner.id()), &[])
            .await
            .unwrap();
        let company = company_owned_by(owner.id());
        PgCompanyRepository::new(pool.clone())
            .register(&company, &action(company.id()))
            .await
            .unwrap();
        company
    }

    fn address() -> Address {
        Address::new(AddressFields {
            street: "Rua das Flores".to_string(),
            number: "100".to_string(),
            complement: Some("Sala 2".to_string()),
            district: "Centro".to_string(),
            city: "Bauru".to_string(),
            city_code: "3506003".to_string(),
            state: "SP".to_string(),
            zip: "17010000".to_string(),
        })
        .unwrap()
    }

    fn page() -> PageRequest {
        PageRequest::new(None, None).unwrap()
    }

    async fn names(
        repository: &PgPartnerRepository,
        company_id: Uuid,
        filter: PartnerFilter,
    ) -> Vec<String> {
        repository
            .list(company_id, &filter, &page())
            .await
            .unwrap()
            .items
            .iter()
            .map(|partner| partner.name().to_string())
            .collect()
    }

    #[sqlx::test(migrations = false)]
    async fn registers_and_loads_a_partner_with_its_address(pool: PgPool) {
        migrate(&pool).await;
        let company = company(&pool).await;
        let repository = PgPartnerRepository::new(pool);
        let mut expected = partner(company.id(), "João", "52998224725");
        expected
            .change_types(vec![PartnerType::Producer, PartnerType::Driver])
            .unwrap();
        expected.change_address(Some(address()));
        expected.change_state_registration(Some(StateRegistration::new("ISENTO").unwrap()));

        repository
            .register(&expected, &action(expected.id()))
            .await
            .unwrap();

        let loaded = repository
            .find_by_id(company.id(), expected.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(loaded.name(), expected.name());
        assert_eq!(loaded.types(), expected.types());
        assert_eq!(loaded.address(), Some(&address()));
        assert_eq!(loaded.state_registration(), expected.state_registration());
        assert_eq!(loaded.document(), expected.document());
        assert!(
            repository
                .find_by_id(Uuid::now_v7(), expected.id())
                .await
                .unwrap()
                .is_none()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn save_clears_the_address_and_remove_hides_the_partner(pool: PgPool) {
        migrate(&pool).await;
        let company = company(&pool).await;
        let repository = PgPartnerRepository::new(pool.clone());
        let mut stored = partner(company.id(), "João", "52998224725");
        stored.change_address(Some(address()));
        repository
            .register(&stored, &action(stored.id()))
            .await
            .unwrap();

        stored.change_address(None);
        repository
            .save(&stored, &action(stored.id()))
            .await
            .unwrap();
        let reloaded = repository
            .find_by_id(company.id(), stored.id())
            .await
            .unwrap()
            .unwrap();
        stored.remove();
        repository
            .save(&stored, &action(stored.id()))
            .await
            .unwrap();

        assert_eq!(reloaded.address(), None);
        let addresses: i64 = sqlx::query_scalar("SELECT count(*) FROM party.partner_addresses")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(addresses, 0);
        assert!(
            repository
                .find_by_id(company.id(), stored.id())
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            repository
                .find_any(company.id(), stored.id())
                .await
                .unwrap()
                .is_some()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn lists_filtered_by_type_and_search(pool: PgPool) {
        migrate(&pool).await;
        let company = company(&pool).await;
        let repository = PgPartnerRepository::new(pool);
        let joao = partner(company.id(), "JOÃO da Silva", "52998224725");
        let mut maria = partner(company.id(), "Maria Transportes", "11444777000161");
        maria.change_types(vec![PartnerType::Carrier]).unwrap();
        for partner in [&joao, &maria] {
            repository
                .register(partner, &action(partner.id()))
                .await
                .unwrap();
        }

        assert_eq!(
            names(&repository, company.id(), PartnerFilter::default()).await,
            ["Maria Transportes", "JOÃO da Silva"]
        );
        assert_eq!(
            names(
                &repository,
                company.id(),
                PartnerFilter {
                    partner_type: Some(PartnerType::Carrier),
                    search: None
                }
            )
            .await,
            ["Maria Transportes"]
        );
        assert_eq!(
            names(
                &repository,
                company.id(),
                PartnerFilter {
                    partner_type: None,
                    search: PartnerSearch::new("joao")
                }
            )
            .await,
            ["JOÃO da Silva"]
        );
        assert_eq!(
            names(
                &repository,
                company.id(),
                PartnerFilter {
                    partner_type: None,
                    search: PartnerSearch::new("11.444.777")
                }
            )
            .await,
            ["Maria Transportes"]
        );
        let page = repository
            .list(
                company.id(),
                &PartnerFilter {
                    partner_type: Some(PartnerType::Driver),
                    search: None,
                },
                &page(),
            )
            .await
            .unwrap();
        assert_eq!(page.total, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn stores_a_broker_alone_or_with_another_type_and_lists_it_by_type(pool: PgPool) {
        migrate(&pool).await;
        let company = company(&pool).await;
        let repository = PgPartnerRepository::new(pool);
        let mut alone = partner(company.id(), "Corretor Silva", "52998224725");
        alone.change_types(vec![PartnerType::Broker]).unwrap();
        let mut both = partner(company.id(), "Produtor e Corretor", "11144477735");
        both.change_types(vec![PartnerType::Producer, PartnerType::Broker])
            .unwrap();
        let other = partner(company.id(), "Só Produtor", "12345678909");
        for partner in [&alone, &both, &other] {
            repository
                .register(partner, &action(partner.id()))
                .await
                .unwrap();
        }

        let loaded = repository
            .find_by_id(company.id(), both.id())
            .await
            .unwrap()
            .unwrap();

        assert_eq!(
            loaded.types(),
            &[PartnerType::Producer, PartnerType::Broker]
        );
        assert_eq!(
            repository
                .find_by_id(company.id(), alone.id())
                .await
                .unwrap()
                .unwrap()
                .types(),
            &[PartnerType::Broker]
        );
        assert_eq!(
            names(
                &repository,
                company.id(),
                PartnerFilter {
                    partner_type: Some(PartnerType::Broker),
                    search: None
                }
            )
            .await,
            ["Produtor e Corretor", "Corretor Silva"]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn stores_an_employee_and_a_supplier_alone_or_with_another_type_and_lists_them_by_type(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let company = company(&pool).await;
        let repository = PgPartnerRepository::new(pool);
        let mut employee = partner(company.id(), "Funcionário José", "52998224725");
        employee.change_types(vec![PartnerType::Employee]).unwrap();
        let mut supplier = partner(company.id(), "Loja B", "11144477735");
        supplier.change_types(vec![PartnerType::Supplier]).unwrap();
        let mut both = partner(company.id(), "Produtor e Fornecedor", "12345678909");
        both.change_types(vec![
            PartnerType::Producer,
            PartnerType::Employee,
            PartnerType::Supplier,
        ])
        .unwrap();
        for partner in [&employee, &supplier, &both] {
            repository
                .register(partner, &action(partner.id()))
                .await
                .unwrap();
        }

        for (stored, types) in [
            (&employee, vec![PartnerType::Employee]),
            (&supplier, vec![PartnerType::Supplier]),
            (
                &both,
                vec![
                    PartnerType::Producer,
                    PartnerType::Employee,
                    PartnerType::Supplier,
                ],
            ),
        ] {
            assert_eq!(
                repository
                    .find_by_id(company.id(), stored.id())
                    .await
                    .unwrap()
                    .unwrap()
                    .types(),
                types.as_slice()
            );
        }
        for (partner_type, expected) in [
            (
                PartnerType::Employee,
                ["Produtor e Fornecedor", "Funcionário José"],
            ),
            (PartnerType::Supplier, ["Produtor e Fornecedor", "Loja B"]),
        ] {
            assert_eq!(
                names(
                    &repository,
                    company.id(),
                    PartnerFilter {
                        partner_type: Some(partner_type),
                        search: None
                    }
                )
                .await,
                expected
            );
        }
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

    async fn check_allows_supplier(pool: &PgPool) -> bool {
        let definition: String = sqlx::query_scalar(
            "SELECT pg_get_constraintdef(oid) FROM pg_constraint WHERE conname = 'partners_types_check'",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        definition.contains("supplier") && definition.contains("employee")
    }

    #[sqlx::test(migrations = false)]
    async fn the_down_file_refuses_to_narrow_the_check_while_an_employee_or_a_supplier_is_stored(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let company = company(&pool).await;
        let repository = PgPartnerRepository::new(pool.clone());

        for (types, document) in [
            (vec![PartnerType::Employee], "52998224725"),
            (vec![PartnerType::Supplier], "11144477735"),
            (
                vec![PartnerType::Producer, PartnerType::Supplier],
                "12345678909",
            ),
        ] {
            let mut stored = partner(company.id(), "Parceiro", document);
            stored.change_types(types.clone()).unwrap();
            repository
                .register(&stored, &action(stored.id()))
                .await
                .unwrap();

            let refused = run_sql(&pool, NARROW).await.unwrap_err().to_string();

            assert!(
                refused.contains("party.partners has partners of type employee or supplier"),
                "{types:?}: {refused}"
            );
            assert!(check_allows_supplier(&pool).await, "{types:?}");
            assert_eq!(
                repository
                    .find_by_id(company.id(), stored.id())
                    .await
                    .unwrap()
                    .unwrap()
                    .types(),
                types.as_slice()
            );
            sqlx::query("DELETE FROM party.partners WHERE id = $1")
                .bind(stored.id())
                .execute(&pool)
                .await
                .unwrap();
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_up_file_widens_the_check_over_existing_partners_and_the_down_file_reverts_it(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let company = company(&pool).await;
        let repository = PgPartnerRepository::new(pool.clone());
        run_sql(&pool, NARROW).await.unwrap();
        assert!(!check_allows_supplier(&pool).await);
        let mut customer = partner(company.id(), "Cliente", "52998224725");
        customer.change_types(vec![PartnerType::Customer]).unwrap();
        let mut broker = partner(company.id(), "Corretor e Produtor", "11144477735");
        broker
            .change_types(vec![PartnerType::Producer, PartnerType::Broker])
            .unwrap();
        for stored in [&customer, &broker] {
            repository
                .register(stored, &action(stored.id()))
                .await
                .unwrap();
        }
        let mut employee = partner(company.id(), "Funcionário", "12345678909");
        employee.change_types(vec![PartnerType::Employee]).unwrap();
        assert!(
            repository
                .register(&employee, &action(employee.id()))
                .await
                .is_err()
        );

        run_sql(&pool, WIDEN).await.unwrap();

        assert!(check_allows_supplier(&pool).await);
        for stored in [&customer, &broker] {
            let loaded = repository
                .find_by_id(company.id(), stored.id())
                .await
                .unwrap()
                .unwrap();
            assert_eq!(loaded.name(), stored.name());
            assert_eq!(loaded.types(), stored.types());
        }
        repository
            .register(&employee, &action(employee.id()))
            .await
            .unwrap();
        run_sql(&pool, NARROW).await.unwrap_err();
        assert!(check_allows_supplier(&pool).await);
    }

    #[sqlx::test(migrations = false)]
    async fn the_check_still_refuses_an_unknown_type_and_an_empty_list(pool: PgPool) {
        migrate(&pool).await;
        let company = company(&pool).await;

        for types in ["{foreman}", "{}", "{employee,foreman}", "{Employee}"] {
            let result = sqlx::query(
                "INSERT INTO party.partners (id, company_id, name, normalized_name, phone, document, types, created_at)
                 VALUES ($1, $2, 'X', 'x', '+5514999999999', '52998224725', $3::text[], now())",
            )
            .bind(Uuid::now_v7())
            .bind(company.id())
            .bind(types)
            .execute(&pool)
            .await;

            assert!(result.is_err(), "{types}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_document_is_unique_among_the_companys_active_partners(pool: PgPool) {
        migrate(&pool).await;
        let company = company(&pool).await;
        let repository = PgPartnerRepository::new(pool);
        let first = partner(company.id(), "João", "52998224725");
        repository
            .register(&first, &action(first.id()))
            .await
            .unwrap();
        let twin = partner(company.id(), "Outro", "52998224725");

        assert!(
            repository
                .document_taken(company.id(), first.document(), None)
                .await
                .unwrap()
        );
        assert!(
            !repository
                .document_taken(company.id(), first.document(), Some(first.id()))
                .await
                .unwrap()
        );
        assert!(matches!(
            repository.register(&twin, &action(twin.id())).await,
            Err(RepositoryError::Conflict(_))
        ));
    }

    #[sqlx::test(migrations = false)]
    async fn purge_deletes_the_partner_and_its_address(pool: PgPool) {
        migrate(&pool).await;
        let company = company(&pool).await;
        let repository = PgPartnerRepository::new(pool.clone());
        let mut stored = partner(company.id(), "João", "52998224725");
        stored.change_address(Some(address()));
        repository
            .register(&stored, &action(stored.id()))
            .await
            .unwrap();
        let event = EventEnvelope::new(
            &anonymous(),
            &PartnerPurged {
                partner_id: stored.id(),
                company_id: company.id(),
            },
        );

        repository
            .purge(&stored, &action(stored.id()), &[event])
            .await
            .unwrap();

        assert!(
            repository
                .find_any(company.id(), stored.id())
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            outbox_types(&pool)
                .await
                .contains(&"PartnerPurged".to_string())
        );
    }
}
