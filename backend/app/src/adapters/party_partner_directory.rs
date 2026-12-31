use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use shared_kernel::value_objects::Phone;
use sqlx::PgPool;
use uuid::Uuid;

const SEARCH_LIMIT: u32 = 200;
const CNPJ_LENGTH: usize = 14;

pub struct PartyPartnerDirectory {
    pool: PgPool,
}

impl PartyPartnerDirectory {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn exists_in(&self, company_id: Uuid, partner_id: Uuid) -> Result<bool, UseCaseError> {
        Ok(!party::find_partners(&self.pool, company_id, &[partner_id])
            .await?
            .is_empty())
    }

    async fn names_in(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        let partners = party::find_partners(&self.pool, company_id, ids).await?;
        Ok(partners
            .into_iter()
            .map(|partner| (partner.id, partner.name))
            .collect())
    }
}

#[async_trait]
impl inventory::PartnerDirectory for PartyPartnerDirectory {
    async fn exists(&self, company_id: Uuid, partner_id: Uuid) -> Result<bool, UseCaseError> {
        self.exists_in(company_id, partner_id).await
    }

    async fn names(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        self.names_in(company_id, ids).await
    }
}

#[async_trait]
impl farming::PartnerDirectory for PartyPartnerDirectory {
    async fn exists(&self, company_id: Uuid, partner_id: Uuid) -> Result<bool, UseCaseError> {
        self.exists_in(company_id, partner_id).await
    }

    async fn names(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        self.names_in(company_id, ids).await
    }
}

#[async_trait]
impl weighing::PartnerDirectory for PartyPartnerDirectory {
    async fn exists(&self, company_id: Uuid, partner_id: Uuid) -> Result<bool, UseCaseError> {
        self.exists_in(company_id, partner_id).await
    }

    async fn names(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        self.names_in(company_id, ids).await
    }
    async fn search_ids(
        &self,
        company_id: Uuid,
        term: &str,
        limit: u32,
    ) -> Result<Vec<Uuid>, UseCaseError> {
        Ok(
            party::search_partner_ids(&self.pool, company_id, term, limit.min(SEARCH_LIMIT))
                .await?,
        )
    }
}

#[async_trait]
impl finance::PartnerDirectory for PartyPartnerDirectory {
    async fn exists(&self, company_id: Uuid, partner_id: Uuid) -> Result<bool, UseCaseError> {
        self.exists_in(company_id, partner_id).await
    }

    async fn names(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        self.names_in(company_id, ids).await
    }

    async fn types(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Vec<shared_kernel::value_objects::PartnerType>>, UseCaseError> {
        Ok(party::find_partners(&self.pool, company_id, ids)
            .await?
            .into_iter()
            .map(|partner| (partner.id, partner.types))
            .collect())
    }

    async fn employee_ids(&self, company_id: Uuid) -> Result<Vec<Uuid>, UseCaseError> {
        Ok(
            crate::middleware::employee_partner_ids(&self.pool, company_id)
                .await?
                .into_iter()
                .map(|partner| partner.id)
                .collect(),
        )
    }

    async fn summaries(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, finance::PartnerSummary>, UseCaseError> {
        Ok(party::find_partner_documents(&self.pool, company_id, ids)
            .await?
            .into_iter()
            .map(|partner| {
                (
                    partner.id,
                    finance::PartnerSummary {
                        name: partner.name,
                        document: partner
                            .document
                            .map(|document| document.as_str().to_string()),
                    },
                )
            })
            .collect())
    }

    async fn primary_payment_accounts(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, finance::PartnerPaymentAccount>, UseCaseError> {
        let accounts = party::find_primary_payment_accounts(&self.pool, company_id, ids).await?;
        Ok(accounts
            .into_iter()
            .map(|account| (account.partner_id, payment_account(account)))
            .collect())
    }
}

fn payment_account(account: party::PaymentAccountSummary) -> finance::PartnerPaymentAccount {
    finance::PartnerPaymentAccount {
        method: account.method,
        pix: account
            .pix_key_type
            .zip(account.pix_key)
            .map(|(key_type, key)| finance::PartnerPix { key_type, key }),
        bank_account: match (
            account.bank_code,
            account.branch,
            account.number,
            account.account_kind,
        ) {
            (Some(bank_code), Some(branch), Some(number), Some(kind)) => {
                Some(finance::PartnerBankAccount {
                    bank_code,
                    branch,
                    number,
                    kind,
                })
            }
            _ => None,
        },
        holder: account
            .holder_name
            .zip(account.holder_document)
            .map(|(name, document)| finance::PartnerAccountHolder {
                name,
                document: document.as_str().to_string(),
            }),
        notes: account.notes,
    }
}

#[async_trait]
impl staff::PartnerDirectory for PartyPartnerDirectory {
    async fn find(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, staff::DirectoryPartner>, UseCaseError> {
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        let mut types: HashMap<Uuid, _> = party::find_partners(&self.pool, company_id, ids)
            .await?
            .into_iter()
            .map(|partner| (partner.id, partner.types))
            .collect();
        Ok(party::find_partner_details(&self.pool, company_id, ids)
            .await?
            .into_iter()
            .filter_map(|partner| {
                let types = types.remove(&partner.id)?;
                Some((
                    partner.id,
                    staff::DirectoryPartner {
                        name: partner.name,
                        document: partner
                            .document
                            .map(|document| document.as_str().to_string()),
                        types,
                    },
                ))
            })
            .collect())
    }

    async fn phone(&self, company_id: Uuid, id: Uuid) -> Result<Option<Phone>, UseCaseError> {
        Ok(
            party::find_partners_for_print(&self.pool, company_id, &[id])
                .await?
                .into_iter()
                .find(|partner| !partner.removed)
                .and_then(|partner| partner.phone),
        )
    }
}

#[async_trait]
impl payroll::PartnerDirectory for PartyPartnerDirectory {
    async fn find_by_documents(
        &self,
        company_id: Uuid,
        documents: &[String],
    ) -> Result<Vec<payroll::DirectoryPartner>, UseCaseError> {
        let documents: Vec<shared_kernel::value_objects::Document> = documents
            .iter()
            .filter_map(|document| shared_kernel::value_objects::Document::new(document).ok())
            .collect();
        if documents.is_empty() {
            return Ok(Vec::new());
        }
        Ok(
            party::find_partners_by_document(&self.pool, company_id, &documents)
                .await?
                .into_iter()
                .filter(|partner| !partner.removed)
                .map(|partner| payroll::DirectoryPartner {
                    id: partner.id,
                    document: partner.document.as_str().to_string(),
                    name: partner.name,
                })
                .collect(),
        )
    }

    async fn names(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        Ok(party::find_employee_partners(&self.pool, company_id, ids)
            .await?
            .into_iter()
            .filter(|partner| ids.contains(&partner.id))
            .map(|partner| (partner.id, partner.name))
            .collect())
    }

    async fn company_names(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        Ok(party::find_employee_partners(&self.pool, company_id, ids)
            .await?
            .into_iter()
            .filter(|partner| {
                ids.contains(&partner.id)
                    && partner
                        .document
                        .as_ref()
                        .is_some_and(|document| document.len() == CNPJ_LENGTH)
            })
            .map(|partner| (partner.id, partner.name))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use inventory::PartnerDirectory;

    use serde_json::json;

    use super::*;
    use crate::adapters::testing::{
        company_of, partner_of, partner_without_document_of, payment_account_of, second_cnpj_of,
        sign_up,
    };

    #[sqlx::test]
    async fn weighing_searches_the_company_s_partners_by_name(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let company_id = company_of(&pool, ana, "11.222.333/0001-81").await;
        let joao = partner_of(&pool, ana, company_id, "João da Silva", "39053344705").await;
        partner_of(&pool, ana, company_id, "Maria Souza", "11144477735").await;
        let directory = PartyPartnerDirectory::new(pool);

        let found = weighing::PartnerDirectory::search_ids(&directory, company_id, "silva", 200)
            .await
            .unwrap();
        let elsewhere =
            weighing::PartnerDirectory::search_ids(&directory, Uuid::now_v7(), "silva", 200)
                .await
                .unwrap();

        assert_eq!(found, [joao]);
        assert!(elsewhere.is_empty());
    }

    #[sqlx::test]
    async fn finds_the_partners_of_the_company_and_their_names(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let company_id = company_of(&pool, ana, "11.222.333/0001-81").await;
        let joao = partner_of(&pool, ana, company_id, "João da Silva", "39053344705").await;
        let directory = PartyPartnerDirectory::new(pool);

        assert!(directory.exists(company_id, joao).await.unwrap());
        assert!(!directory.exists(Uuid::now_v7(), joao).await.unwrap());
        assert!(!directory.exists(company_id, Uuid::now_v7()).await.unwrap());
        let names = directory
            .names(company_id, &[joao, Uuid::now_v7()])
            .await
            .unwrap();
        assert_eq!(names.len(), 1);
        assert_eq!(names[&joao], "João da Silva");
    }

    #[sqlx::test]
    async fn weighing_finance_and_farming_get_the_same_partners(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let company_id = company_of(&pool, ana, "11.222.333/0001-81").await;
        let joao = partner_of(&pool, ana, company_id, "João da Silva", "39053344705").await;
        let directory = PartyPartnerDirectory::new(pool);

        assert!(
            weighing::PartnerDirectory::exists(&directory, company_id, joao)
                .await
                .unwrap()
        );
        assert!(
            !finance::PartnerDirectory::exists(&directory, Uuid::now_v7(), joao)
                .await
                .unwrap()
        );
        let names = finance::PartnerDirectory::names(&directory, company_id, &[joao])
            .await
            .unwrap();
        assert_eq!(names[&joao], "João da Silva");
        assert!(
            weighing::PartnerDirectory::names(&directory, Uuid::now_v7(), &[joao])
                .await
                .unwrap()
                .is_empty()
        );
        assert!(
            farming::PartnerDirectory::exists(&directory, company_id, joao)
                .await
                .unwrap()
        );
        assert!(
            farming::PartnerDirectory::names(&directory, Uuid::now_v7(), &[joao])
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[sqlx::test]
    async fn finance_gets_each_partners_primary_payment_account(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let company_id = company_of(&pool, ana, "11.222.333/0001-81").await;
        let joao = partner_of(&pool, ana, company_id, "João da Silva", "39053344705").await;
        let pedro = partner_of(&pool, ana, company_id, "Pedro Souza", "11144477735").await;
        let maria = partner_of(&pool, ana, company_id, "Maria Lima", "52998224725").await;
        payment_account_of(
            &pool,
            ana,
            company_id,
            joao,
            json!({ "method": "pix", "pix": { "key_type": "document", "key": "390.533.447-05" } }),
        )
        .await;
        payment_account_of(
            &pool,
            ana,
            company_id,
            joao,
            json!({
                "method": "bank_account",
                "bank_account": { "bank_code": "001", "branch": "1234-5", "number": "12345-6", "kind": "savings" },
                "holder": { "name": "Maria da Silva", "document": "111.444.777-35" },
                "notes": "conta da esposa",
                "primary": true
            }),
        )
        .await;
        payment_account_of(&pool, ana, company_id, pedro, json!({ "method": "boleto" })).await;
        let directory = PartyPartnerDirectory::new(pool);

        let accounts = finance::PartnerDirectory::primary_payment_accounts(
            &directory,
            company_id,
            &[joao, pedro, maria],
        )
        .await
        .unwrap();
        let elsewhere = finance::PartnerDirectory::primary_payment_accounts(
            &directory,
            Uuid::now_v7(),
            &[joao],
        )
        .await
        .unwrap();

        assert_eq!(accounts.len(), 2);
        assert_eq!(
            accounts[&joao],
            finance::PartnerPaymentAccount {
                method: "bank_account".to_string(),
                pix: None,
                bank_account: Some(finance::PartnerBankAccount {
                    bank_code: "001".to_string(),
                    branch: "1234-5".to_string(),
                    number: "12345-6".to_string(),
                    kind: "savings".to_string(),
                }),
                holder: Some(finance::PartnerAccountHolder {
                    name: "Maria da Silva".to_string(),
                    document: "11144477735".to_string(),
                }),
                notes: Some("conta da esposa".to_string()),
            }
        );
        assert_eq!(
            accounts[&pedro],
            finance::PartnerPaymentAccount {
                method: "boleto".to_string(),
                pix: None,
                bank_account: None,
                holder: None,
                notes: None,
            }
        );
        assert!(elsewhere.is_empty());
    }

    #[sqlx::test]
    async fn finance_gets_the_name_and_document_only_of_the_partners_of_the_company(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let company_id = company_of(&pool, ana, "11.222.333/0001-81").await;
        let other_company = company_of(&pool, ana, "11.444.777/0001-61").await;
        let ours = partner_of(&pool, ana, company_id, "João da Silva", "39053344705").await;
        let theirs = partner_of(&pool, ana, other_company, "Maria Souza", "11144477735").await;
        let directory = PartyPartnerDirectory::new(pool);

        let found = finance::PartnerDirectory::summaries(
            &directory,
            company_id,
            &[ours, theirs, Uuid::now_v7()],
        )
        .await
        .unwrap();

        assert_eq!(found.len(), 1);
        assert_eq!(
            found[&ours],
            finance::PartnerSummary {
                name: "João da Silva".to_string(),
                document: Some("39053344705".to_string()),
            }
        );
        assert!(
            finance::PartnerDirectory::summaries(&directory, company_id, &[])
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[sqlx::test]
    async fn payroll_finds_the_partners_of_the_company_by_cpf_and_their_names(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let company_id = company_of(&pool, ana, "11.222.333/0001-81").await;
        let other_company = company_of(&pool, ana, "11.444.777/0001-61").await;
        let ours = partner_of(&pool, ana, company_id, "João da Silva", "39053344705").await;
        let theirs = partner_of(&pool, ana, other_company, "Maria Souza", "11144477735").await;
        let directory = PartyPartnerDirectory::new(pool.clone());

        let found = payroll::PartnerDirectory::find_by_documents(
            &directory,
            company_id,
            &[
                "39053344705".to_string(),
                "11144477735".to_string(),
                "not-a-cpf".to_string(),
            ],
        )
        .await
        .unwrap();
        let names = payroll::PartnerDirectory::names(&directory, company_id, &[ours, theirs])
            .await
            .unwrap();

        assert_eq!(
            found,
            [payroll::DirectoryPartner {
                id: ours,
                document: "39053344705".to_string(),
                name: "João da Silva".to_string(),
            }]
        );
        assert_eq!(names.len(), 1);
        assert_eq!(names[&ours], "João da Silva");
        sqlx::query("UPDATE party.partners SET deleted_at = now() WHERE id = $1")
            .bind(ours)
            .execute(&pool)
            .await
            .unwrap();
        let purged = Uuid::now_v7();
        let names = payroll::PartnerDirectory::names(&directory, company_id, &[ours, purged])
            .await
            .unwrap();
        assert_eq!(
            names.len(),
            1,
            "a removed partner keeps the name; a purged one is absent"
        );
        assert_eq!(names[&ours], "João da Silva");
        assert!(
            payroll::PartnerDirectory::find_by_documents(&directory, company_id, &[])
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[sqlx::test]
    async fn payroll_names_only_the_payees_with_a_cnpj_for_the_guides(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let company_id = company_of(&pool, ana, "11.222.333/0001-81").await;
        let person = partner_of(&pool, ana, company_id, "João da Silva", "39053344705").await;
        let agency = partner_of(&pool, ana, company_id, "Receita Fictícia", "11444777000161").await;
        let directory = PartyPartnerDirectory::new(pool);

        let names =
            payroll::PartnerDirectory::company_names(&directory, company_id, &[person, agency])
                .await
                .unwrap();
        let elsewhere =
            payroll::PartnerDirectory::company_names(&directory, Uuid::now_v7(), &[agency])
                .await
                .unwrap();

        assert_eq!(names.len(), 1);
        assert_eq!(names[&agency], "Receita Fictícia");
        assert!(elsewhere.is_empty());
    }

    #[sqlx::test]
    async fn payroll_finds_a_payee_by_any_of_its_cnpjs(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let company_id = company_of(&pool, ana, "11.222.333/0001-81").await;
        let agency = partner_of(&pool, ana, company_id, "Receita Fictícia", "11444777000161").await;
        second_cnpj_of(&pool, company_id, agency, "11444777000242").await;
        let directory = PartyPartnerDirectory::new(pool);

        let found = payroll::PartnerDirectory::find_by_documents(
            &directory,
            company_id,
            &["11444777000242".to_string()],
        )
        .await
        .unwrap();
        let names = payroll::PartnerDirectory::company_names(&directory, company_id, &[agency])
            .await
            .unwrap();

        assert_eq!(
            found,
            [payroll::DirectoryPartner {
                id: agency,
                document: "11444777000242".to_string(),
                name: "Receita Fictícia".to_string(),
            }]
        );
        assert_eq!(names[&agency], "Receita Fictícia");
    }

    #[sqlx::test]
    async fn finance_gets_a_bad_stored_document_as_none_not_an_error(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let company_id = company_of(&pool, ana, "11.222.333/0001-81").await;
        let joao = partner_of(&pool, ana, company_id, "João da Silva", "39053344705").await;
        sqlx::query("UPDATE party.partners SET document = '123' WHERE id = $1")
            .bind(joao)
            .execute(&pool)
            .await
            .unwrap();
        let directory = PartyPartnerDirectory::new(pool);

        let found = finance::PartnerDirectory::summaries(&directory, company_id, &[joao])
            .await
            .unwrap();

        assert_eq!(
            found[&joao],
            finance::PartnerSummary {
                name: "João da Silva".to_string(),
                document: None,
            }
        );
    }

    #[sqlx::test]
    async fn finance_gets_a_pix_key_with_its_type(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let company_id = company_of(&pool, ana, "11.222.333/0001-81").await;
        let joao = partner_of(&pool, ana, company_id, "João da Silva", "39053344705").await;
        payment_account_of(
            &pool,
            ana,
            company_id,
            joao,
            json!({ "method": "pix", "pix": { "key_type": "email", "key": "Joao@Example.com" } }),
        )
        .await;
        let directory = PartyPartnerDirectory::new(pool);

        let accounts =
            finance::PartnerDirectory::primary_payment_accounts(&directory, company_id, &[joao])
                .await
                .unwrap();

        assert_eq!(
            accounts[&joao].pix,
            Some(finance::PartnerPix {
                key_type: "email".to_string(),
                key: "joao@example.com".to_string(),
            })
        );
    }

    #[sqlx::test]
    async fn finance_gets_documents_without_punctuation_and_phones_in_e164(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let company_id = company_of(&pool, ana, "11.222.333/0001-81").await;
        let joao = partner_of(&pool, ana, company_id, "João da Silva", "39053344705").await;
        let pedro = partner_of(&pool, ana, company_id, "Pedro Souza", "11144477735").await;
        payment_account_of(
            &pool,
            ana,
            company_id,
            joao,
            json!({
                "method": "pix",
                "pix": { "key_type": "document", "key": "390.533.447-05" },
                "holder": { "name": "Armazém Boa Safra", "document": "11.222.333/0001-81" }
            }),
        )
        .await;
        payment_account_of(
            &pool,
            ana,
            company_id,
            pedro,
            json!({ "method": "pix", "pix": { "key_type": "phone", "key": "(14) 99999-8888" } }),
        )
        .await;
        let directory = PartyPartnerDirectory::new(pool);

        let accounts = finance::PartnerDirectory::primary_payment_accounts(
            &directory,
            company_id,
            &[joao, pedro],
        )
        .await
        .unwrap();

        assert_eq!(
            accounts[&joao].pix,
            Some(finance::PartnerPix {
                key_type: "document".to_string(),
                key: "39053344705".to_string(),
            })
        );
        assert_eq!(
            accounts[&joao].holder,
            Some(finance::PartnerAccountHolder {
                name: "Armazém Boa Safra".to_string(),
                document: "11222333000181".to_string(),
            })
        );
        assert_eq!(
            accounts[&pedro].pix,
            Some(finance::PartnerPix {
                key_type: "phone".to_string(),
                key: "+5514999998888".to_string(),
            })
        );
        assert_eq!(accounts[&pedro].holder, None);
    }

    #[sqlx::test]
    async fn finance_gets_the_types_only_of_the_partners_of_the_company(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let company_id = company_of(&pool, ana, "11.222.333/0001-81").await;
        let other_company = company_of(&pool, ana, "11.444.777/0001-61").await;
        let ours = partner_of(&pool, ana, company_id, "João da Silva", "39053344705").await;
        let theirs = partner_of(&pool, ana, other_company, "Maria Souza", "11144477735").await;
        let directory = PartyPartnerDirectory::new(pool);

        let types = finance::PartnerDirectory::types(
            &directory,
            company_id,
            &[ours, theirs, Uuid::now_v7()],
        )
        .await
        .unwrap();

        assert_eq!(types.len(), 1);
        assert_eq!(
            types[&ours],
            vec![shared_kernel::value_objects::PartnerType::Producer]
        );
        assert!(
            finance::PartnerDirectory::types(&directory, other_company, &[ours])
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[sqlx::test]
    async fn staff_finds_only_the_partners_of_the_company_it_receives(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let company_id = company_of(&pool, ana, "11.222.333/0001-81").await;
        let other_company = company_of(&pool, ana, "11.444.777/0001-61").await;
        let ours = partner_of(&pool, ana, company_id, "João da Silva", "39053344705").await;
        let theirs = partner_of(&pool, ana, other_company, "Maria Souza", "11144477735").await;
        let directory = PartyPartnerDirectory::new(pool);

        let found =
            staff::PartnerDirectory::find(&directory, company_id, &[ours, theirs, Uuid::now_v7()])
                .await
                .unwrap();

        assert_eq!(found.len(), 1);
        assert_eq!(
            found[&ours],
            staff::DirectoryPartner {
                name: "João da Silva".to_string(),
                document: Some("39053344705".to_string()),
                types: vec![shared_kernel::value_objects::PartnerType::Producer],
            }
        );
        assert!(
            staff::PartnerDirectory::find(&directory, other_company, &[ours])
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[sqlx::test]
    async fn staff_reads_the_main_phone_of_a_partner_of_the_company_not_removed(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let company_id = company_of(&pool, ana, "11.222.333/0001-81").await;
        let joao = partner_of(&pool, ana, company_id, "João da Silva", "39053344705").await;
        let ze = partner_without_document_of(&pool, ana, company_id, "Zé", &["employee"]).await;
        let directory = PartyPartnerDirectory::new(pool.clone());
        let phone = async |company_id, id| {
            staff::PartnerDirectory::phone(&directory, company_id, id)
                .await
                .unwrap()
                .map(|phone| phone.as_str().to_string())
        };

        assert_eq!(
            phone(company_id, joao).await.as_deref(),
            Some("+5514988887777")
        );
        assert_eq!(phone(company_id, ze).await, None);
        assert_eq!(phone(Uuid::now_v7(), joao).await, None);
        sqlx::query("UPDATE party.partners SET deleted_at = now() WHERE id = $1")
            .bind(joao)
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(phone(company_id, joao).await, None);
    }

    #[sqlx::test]
    async fn staff_finds_a_partner_without_a_document_with_none(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let company_id = company_of(&pool, ana, "11.222.333/0001-81").await;
        let other_company = company_of(&pool, ana, "11.444.777/0001-61").await;
        let ze = partner_without_document_of(&pool, ana, company_id, "Zé", &["employee"]).await;
        let directory = PartyPartnerDirectory::new(pool);

        let found = staff::PartnerDirectory::find(&directory, company_id, &[ze])
            .await
            .unwrap();

        assert_eq!(
            found.get(&ze),
            Some(&staff::DirectoryPartner {
                name: "Zé".to_string(),
                document: None,
                types: vec![shared_kernel::value_objects::PartnerType::Employee],
            })
        );
        assert!(
            staff::PartnerDirectory::find(&directory, other_company, &[ze])
                .await
                .unwrap()
                .is_empty()
        );
    }
}
