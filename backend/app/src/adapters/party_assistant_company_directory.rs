use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

pub struct PartyAssistantCompanyDirectory {
    pool: PgPool,
}

impl PartyAssistantCompanyDirectory {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl auth::AssistantCompanyDirectory for PartyAssistantCompanyDirectory {
    async fn companies_of(
        &self,
        user_id: Uuid,
    ) -> Result<Vec<auth::AssistantCompany>, UseCaseError> {
        Ok(party::find_assistant_companies(&self.pool, user_id)
            .await?
            .into_iter()
            .map(|company| auth::AssistantCompany {
                company_id: company.company_id,
                name: company.name,
                owner: company.owner,
                assistant_enabled: company.assistant_enabled,
            })
            .collect())
    }

    async fn company_names(
        &self,
        company_ids: &[Uuid],
    ) -> Result<Vec<auth::AssistantCompanyName>, UseCaseError> {
        Ok(party::find_companies(&self.pool, company_ids)
            .await?
            .into_iter()
            .map(|company| auth::AssistantCompanyName {
                company_id: company.id,
                name: company.name,
            })
            .collect())
    }
}
