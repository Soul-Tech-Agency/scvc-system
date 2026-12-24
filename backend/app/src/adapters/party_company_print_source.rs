use async_trait::async_trait;
use printable_forms::{CompanyPrint, FiscalPrint};
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

pub struct PartyCompanyPrintSource {
    pool: PgPool,
}

impl PartyCompanyPrintSource {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl printable_forms::CompanyPrintSource for PartyCompanyPrintSource {
    async fn find(&self, company_id: Uuid) -> Result<Option<CompanyPrint>, UseCaseError> {
        let Some(company) = party::find_companies(&self.pool, &[company_id])
            .await?
            .into_iter()
            .find(|company| company.id == company_id)
        else {
            return Ok(None);
        };
        let fiscal = fiscal::find_profile_for_print(&self.pool, company_id)
            .await?
            .map(|profile| FiscalPrint {
                legal_name: profile.legal_name,
                trade_name: profile.trade_name,
                state_registration: profile.state_registration,
                address: profile.address,
            });
        Ok(Some(CompanyPrint {
            name: company.name,
            document: company.document,
            fiscal,
        }))
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use printable_forms::CompanyPrintSource;

    use super::*;
    use crate::adapters::testing::{company_of, sign_up};

    async fn profile_of(pool: &PgPool, company_id: Uuid) {
        sqlx::query(
            "INSERT INTO fiscal.profiles
               (company_id, legal_name, trade_name, state_registration, tax_regime, street,
                number, complement, district, city, city_code, state, zip, environment, series,
                next_number, updated_at)
             VALUES ($1, 'Cerealista Boa Safra Ltda', 'Boa Safra', '9012345678', 'normal',
                     'Rua das Flores', '100', NULL, 'Centro', 'Curitiba', '4106902', 'PR',
                     '80010000', 'homologation', 1, 2, $2)",
        )
        .bind(company_id)
        .bind(Utc::now())
        .execute(pool)
        .await
        .unwrap();
    }

    async fn ready(pool: &PgPool) -> (Uuid, Uuid) {
        party::migrate(pool).await.unwrap();
        fiscal::migrate(pool).await.unwrap();
        let ana = sign_up(pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let with_profile = company_of(pool, ana, "11.222.333/0001-81").await;
        let without_profile = company_of(pool, ana, "11.444.777/0001-61").await;
        profile_of(pool, with_profile).await;
        (with_profile, without_profile)
    }

    #[sqlx::test]
    async fn gives_the_name_the_document_and_the_four_fiscal_print_fields(pool: PgPool) {
        let (company_id, _) = ready(&pool).await;
        let source = PartyCompanyPrintSource::new(pool);

        let company = source.find(company_id).await.unwrap().unwrap();

        assert_eq!(company.name, "Cerealista");
        assert_eq!(company.document.as_str(), "11222333000181");
        let fiscal = company.fiscal.unwrap();
        assert_eq!(fiscal.legal_name, "Cerealista Boa Safra Ltda");
        assert_eq!(fiscal.trade_name.as_deref(), Some("Boa Safra"));
        assert_eq!(fiscal.state_registration, "9012345678");
        assert_eq!(fiscal.address.unwrap().city(), "Curitiba");
    }

    #[sqlx::test]
    async fn a_company_without_a_fiscal_profile_has_no_fiscal_print_data(pool: PgPool) {
        let (_, company_id) = ready(&pool).await;
        let source = PartyCompanyPrintSource::new(pool);

        let company = source.find(company_id).await.unwrap().unwrap();

        assert_eq!(company.fiscal, None);
    }

    #[sqlx::test]
    async fn a_corrupt_stored_address_keeps_the_other_fiscal_fields_and_prints_no_address(
        pool: PgPool,
    ) {
        let (company_id, _) = ready(&pool).await;
        sqlx::query("UPDATE fiscal.profiles SET state = 'XX' WHERE company_id = $1")
            .bind(company_id)
            .execute(&pool)
            .await
            .unwrap();
        let source = PartyCompanyPrintSource::new(pool);

        let fiscal = source
            .find(company_id)
            .await
            .unwrap()
            .unwrap()
            .fiscal
            .unwrap();

        assert_eq!(fiscal.legal_name, "Cerealista Boa Safra Ltda");
        assert_eq!(fiscal.address, None);
    }

    #[sqlx::test]
    async fn a_removed_or_unknown_company_is_none(pool: PgPool) {
        let (company_id, _) = ready(&pool).await;
        sqlx::query("UPDATE party.companies SET deleted_at = now() WHERE id = $1")
            .bind(company_id)
            .execute(&pool)
            .await
            .unwrap();
        let source = PartyCompanyPrintSource::new(pool);

        assert_eq!(source.find(company_id).await.unwrap(), None);
        assert_eq!(source.find(Uuid::now_v7()).await.unwrap(), None);
    }
}
