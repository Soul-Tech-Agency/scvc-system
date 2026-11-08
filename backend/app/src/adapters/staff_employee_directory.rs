use std::collections::HashMap;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use staff::{EmployeePartners, EmployeePerson as StaffPerson};
use tasks::{CurrentEmployee, EmployeePerson};
use uuid::Uuid;

/// Most partner ids sent to `staff` in one `Only` filter. Above it the whole company is read and
/// filtered here, so the SQL never receives an open-ended list.
const MAX_ONLY: usize = 200;

/// `tasks`' view of the company's employees, built on `staff::find_employee_people` and the names
/// of `party`. The company is always the caller's, passed by the use case from the actor.
pub struct StaffEmployeeDirectory {
    pool: PgPool,
}

impl StaffEmployeeDirectory {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn rows(
        &self,
        company_id: Uuid,
        partner_ids: Option<&[Uuid]>,
        today: NaiveDate,
    ) -> Result<Vec<StaffPerson>, UseCaseError> {
        let ids = partner_ids.map(unique);
        let partners = match ids.as_deref() {
            Some(ids) if ids.len() <= MAX_ONLY => EmployeePartners::Only(ids),
            _ => EmployeePartners::All,
        };
        let mut rows = staff::find_employee_people(&self.pool, company_id, partners, today).await?;
        if let Some(ids) = ids.as_deref() {
            rows.retain(|row| ids.contains(&row.partner_id));
        }
        Ok(rows)
    }

    async fn names(
        &self,
        company_id: Uuid,
        partner_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        if partner_ids.is_empty() {
            return Ok(HashMap::new());
        }
        Ok(party::find_partners(&self.pool, company_id, partner_ids)
            .await?
            .into_iter()
            .map(|partner| (partner.id, partner.name))
            .collect())
    }
}

fn unique(ids: &[Uuid]) -> Vec<Uuid> {
    let mut ids = ids.to_vec();
    ids.sort();
    ids.dedup();
    ids
}

#[async_trait]
impl tasks::EmployeeDirectory for StaffEmployeeDirectory {
    async fn current(
        &self,
        company_id: Uuid,
        today: NaiveDate,
    ) -> Result<Vec<CurrentEmployee>, UseCaseError> {
        let current: Vec<StaffPerson> = self
            .rows(company_id, None, today)
            .await?
            .into_iter()
            .filter(|row| row.current)
            .collect();
        let ids: Vec<Uuid> = current.iter().map(|row| row.partner_id).collect();
        let mut names = self.names(company_id, &ids).await?;
        Ok(current
            .into_iter()
            .map(|row| CurrentEmployee {
                partner_id: row.partner_id,
                user_id: row.user_id,
                name: names.remove(&row.partner_id),
            })
            .collect())
    }

    async fn people(
        &self,
        company_id: Uuid,
        partner_ids: &[Uuid],
        today: NaiveDate,
    ) -> Result<HashMap<Uuid, EmployeePerson>, UseCaseError> {
        if partner_ids.is_empty() {
            return Ok(HashMap::new());
        }
        let rows = self.rows(company_id, Some(partner_ids), today).await?;
        let ids: Vec<Uuid> = rows.iter().map(|row| row.partner_id).collect();
        let mut names = self.names(company_id, &ids).await?;
        Ok(rows
            .into_iter()
            .map(|row| {
                (
                    row.partner_id,
                    EmployeePerson {
                        name: names.remove(&row.partner_id),
                        current: row.current,
                        user_id: row.user_id,
                    },
                )
            })
            .collect())
    }

    async fn partners_of_users(
        &self,
        company_id: Uuid,
        user_ids: &[Uuid],
        today: NaiveDate,
    ) -> Result<HashMap<Uuid, Uuid>, UseCaseError> {
        if user_ids.is_empty() {
            return Ok(HashMap::new());
        }
        Ok(self
            .rows(company_id, None, today)
            .await?
            .into_iter()
            .filter_map(|row| row.user_id.map(|user_id| (user_id, row.partner_id)))
            .filter(|(user_id, _)| user_ids.contains(user_id))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use tasks::EmployeeDirectory;

    use super::*;

    async fn employee(
        pool: &PgPool,
        company_id: Uuid,
        partner_id: Uuid,
        user_id: Option<Uuid>,
        terminated_on: Option<&str>,
    ) {
        sqlx::query(
            "INSERT INTO staff.employees
               (id, company_id, partner_id, kind, user_id, job_title, admitted_on, terminated_on,
                version, created_at)
             VALUES ($1, $2, $3, 'registered', $4, 'Operador', '2025-01-01', $5::date, 1, $6)",
        )
        .bind(Uuid::now_v7())
        .bind(company_id)
        .bind(partner_id)
        .bind(user_id)
        .bind(terminated_on)
        .bind(Utc::now())
        .execute(pool)
        .await
        .unwrap();
    }

    async fn migrate(pool: &PgPool) {
        party::migrate(pool).await.unwrap();
        staff::migrate(pool).await.unwrap();
    }

    async fn company(pool: &PgPool, company_id: Uuid, cnpj: &str) {
        sqlx::query(
            "INSERT INTO party.companies (id, name, document, kind, version, created_at)
             VALUES ($1, 'Fazenda', $2, 'farm', 1, now())",
        )
        .bind(company_id)
        .bind(cnpj)
        .execute(pool)
        .await
        .unwrap();
    }

    async fn named(pool: &PgPool, company_id: Uuid, partner_id: Uuid, name: &str, cpf: &str) {
        sqlx::query(
            "INSERT INTO party.partners (id, company_id, name, normalized_name, phone, document, types,
                created_at)
             VALUES ($1, $2, $3, lower($3), '+5514999999999', $4, '{employee}', now())",
        )
        .bind(partner_id)
        .bind(company_id)
        .bind(name)
        .bind(cpf)
        .execute(pool)
        .await
        .unwrap();
    }

    fn today() -> NaiveDate {
        Utc::now().date_naive()
    }

    #[test]
    fn the_only_filter_never_exceeds_its_cap_and_repeats_collapse() {
        let one = Uuid::now_v7();
        assert_eq!(unique(&[one, one]), [one]);
        const { assert!(MAX_ONLY <= 500) };
    }

    #[sqlx::test]
    async fn answers_only_for_the_company_it_receives_and_reads_the_current_record(pool: PgPool) {
        migrate(&pool).await;
        let (mine, other) = (Uuid::now_v7(), Uuid::now_v7());
        let (luiz, gone, theirs) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let account = Uuid::now_v7();
        employee(&pool, mine, luiz, Some(account), None).await;
        employee(&pool, mine, gone, None, Some("2025-06-01")).await;
        employee(&pool, other, theirs, Some(Uuid::now_v7()), None).await;
        company(&pool, mine, "11222333000181").await;
        company(&pool, other, "11444777000161").await;
        named(&pool, mine, luiz, "Luiz", "52998224725").await;
        named(&pool, other, theirs, "Outro", "11144477735").await;
        let directory = StaffEmployeeDirectory::new(pool);

        let people = directory
            .people(mine, &[luiz, gone, theirs, Uuid::now_v7()], today())
            .await
            .unwrap();
        assert!(people[&luiz].current);
        assert_eq!(people[&luiz].user_id, Some(account));
        assert_eq!(people[&luiz].name.as_deref(), Some("Luiz"));
        assert_eq!(people[&gone].name, None);
        assert!(!people[&gone].current);
        assert!(!people.contains_key(&theirs));
        assert_eq!(people.len(), 2);

        let partners = directory
            .partners_of_users(mine, &[account], today())
            .await
            .unwrap();
        assert_eq!(partners, HashMap::from([(account, luiz)]));
        assert!(
            directory
                .partners_of_users(other, &[account], today())
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[sqlx::test]
    async fn a_list_above_the_cap_still_answers_only_what_was_asked(pool: PgPool) {
        migrate(&pool).await;
        let company = Uuid::now_v7();
        let first = Uuid::now_v7();
        employee(&pool, company, first, None, None).await;
        employee(&pool, company, Uuid::now_v7(), None, None).await;
        let mut ids: Vec<Uuid> = (0..MAX_ONLY + 5).map(|_| Uuid::now_v7()).collect();
        ids.push(first);
        let directory = StaffEmployeeDirectory::new(pool);

        let people = directory.people(company, &ids, today()).await.unwrap();

        assert_eq!(people.keys().copied().collect::<Vec<_>>(), [first]);
    }
}
