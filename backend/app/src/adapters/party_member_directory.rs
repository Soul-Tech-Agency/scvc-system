use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use tasks::Person;
use uuid::Uuid;

pub struct PartyMemberDirectory {
    pool: PgPool,
}

impl PartyMemberDirectory {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn names_of_members(
        &self,
        company_id: Uuid,
        user_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        if user_ids.is_empty() {
            return Ok(HashMap::new());
        }
        Ok(party::find_member_contacts(&self.pool, company_id)
            .await?
            .into_iter()
            .filter(|member| user_ids.contains(&member.user_id))
            .map(|member| (member.user_id, member.name))
            .collect())
    }
}

#[async_trait]
impl fiscal::MemberDirectory for PartyMemberDirectory {
    async fn names(
        &self,
        company_id: Uuid,
        user_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        self.names_of_members(company_id, user_ids).await
    }
}

#[async_trait]
impl tasks::MemberDirectory for PartyMemberDirectory {
    async fn members(
        &self,
        company_id: Uuid,
        user_ids: &[Uuid],
    ) -> Result<HashSet<Uuid>, UseCaseError> {
        Ok(self
            .names_of_members(company_id, user_ids)
            .await?
            .into_keys()
            .collect())
    }

    async fn all(&self, company_id: Uuid) -> Result<Vec<(Uuid, String)>, UseCaseError> {
        Ok(party::find_member_contacts(&self.pool, company_id)
            .await?
            .into_iter()
            .map(|member| (member.user_id, member.name))
            .collect())
    }

    async fn people(
        &self,
        company_id: Uuid,
        user_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Person>, UseCaseError> {
        let mut people: HashMap<Uuid, Person> = user_ids
            .iter()
            .map(|user_id| (*user_id, Person::default()))
            .collect();
        for found in party::find_member_people(&self.pool, company_id, user_ids).await? {
            people.insert(
                found.user_id,
                Person {
                    name: Some(found.name),
                    member: found.current,
                },
            );
        }
        Ok(people)
    }
}

#[async_trait]
impl printable_forms::MemberNames for PartyMemberDirectory {
    async fn names(
        &self,
        company_id: Uuid,
        user_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        if user_ids.is_empty() {
            return Ok(HashMap::new());
        }
        Ok(party::find_current_member_names(&self.pool, company_id)
            .await?
            .into_iter()
            .filter(|member| user_ids.contains(&member.user_id))
            .map(|member| (member.user_id, member.name))
            .collect())
    }
}

#[async_trait]
impl inventory::UserDirectory for PartyMemberDirectory {
    async fn names(
        &self,
        company_id: Uuid,
        user_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        self.names_of_members(company_id, user_ids).await
    }
}

#[async_trait]
impl finance::MemberDirectory for PartyMemberDirectory {
    async fn names(
        &self,
        _company_id: Uuid,
        user_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        if user_ids.is_empty() {
            return Ok(HashMap::new());
        }
        Ok(party::find_user_contacts(&self.pool, user_ids)
            .await?
            .into_iter()
            .map(|user| (user.user_id, user.name))
            .collect())
    }

    async fn company_names(
        &self,
        company_id: Uuid,
        user_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        self.names_of_members(company_id, user_ids).await
    }
}

#[cfg(test)]
mod tests {
    use tasks::MemberDirectory;

    use super::*;
    use crate::adapters::testing::{add_member, company_of, sign_up};

    #[sqlx::test]
    async fn fiscal_names_only_the_members_of_the_company_it_receives(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let carla = sign_up(&pool, "carla@example.com", "+5514977777777", "11144477735").await;
        let company_id = company_of(&pool, ana, "11.222.333/0001-81").await;
        let other_company = company_of(&pool, carla, "11.444.777/0001-61").await;
        let directory = PartyMemberDirectory::new(pool);

        let names = fiscal::MemberDirectory::names(&directory, company_id, &[ana, carla])
            .await
            .unwrap();
        assert_eq!(names.len(), 1);
        assert!(names.contains_key(&ana));
        assert!(
            fiscal::MemberDirectory::names(&directory, other_company, &[ana])
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[sqlx::test]
    async fn printable_forms_names_only_the_members_of_the_company_it_receives(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let carla = sign_up(&pool, "carla@example.com", "+5514977777777", "11144477735").await;
        let company_id = company_of(&pool, ana, "11.222.333/0001-81").await;
        let other_company = company_of(&pool, carla, "11.444.777/0001-61").await;
        let directory = PartyMemberDirectory::new(pool);

        let names = printable_forms::MemberNames::names(&directory, company_id, &[ana, carla])
            .await
            .unwrap();
        assert_eq!(names.len(), 1);
        assert!(names.contains_key(&ana));
        assert!(
            printable_forms::MemberNames::names(&directory, other_company, &[ana])
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[sqlx::test]
    async fn inventory_names_only_the_members_of_the_company_it_receives(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let carla = sign_up(&pool, "carla@example.com", "+5514977777777", "11144477735").await;
        let company_id = company_of(&pool, ana, "11.222.333/0001-81").await;
        let other_company = company_of(&pool, carla, "11.444.777/0001-61").await;
        let directory = PartyMemberDirectory::new(pool);

        let names = inventory::UserDirectory::names(&directory, company_id, &[ana, carla])
            .await
            .unwrap();
        assert_eq!(names.len(), 1);
        assert!(names.contains_key(&ana));
        assert!(
            inventory::UserDirectory::names(&directory, other_company, &[ana])
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[sqlx::test]
    async fn finance_company_names_leave_out_another_company_and_a_removed_member(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let bruno = sign_up(&pool, "bruno@example.com", "+5514988888888", "39053344705").await;
        let carla = sign_up(&pool, "carla@example.com", "+5514977777777", "11144477735").await;
        let company_id = company_of(&pool, ana, "11.222.333/0001-81").await;
        company_of(&pool, carla, "11.444.777/0001-61").await;
        add_member(&pool, ana, company_id, "bruno@example.com", &[]).await;
        sqlx::query(
            "UPDATE party.members SET deleted_at = now() WHERE company_id = $1 AND user_id = $2",
        )
        .bind(company_id)
        .bind(bruno)
        .execute(&pool)
        .await
        .unwrap();
        let directory = PartyMemberDirectory::new(pool);

        let names =
            finance::MemberDirectory::company_names(&directory, company_id, &[ana, bruno, carla])
                .await
                .unwrap();

        assert_eq!(names.into_keys().collect::<Vec<_>>(), [ana]);
    }

    #[sqlx::test]
    async fn answers_only_the_members_of_the_company_it_receives(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let bruno = sign_up(&pool, "bruno@example.com", "+5514988888888", "39053344705").await;
        let carla = sign_up(&pool, "carla@example.com", "+5514977777777", "11144477735").await;
        let company_id = company_of(&pool, ana, "11.222.333/0001-81").await;
        let other_company = company_of(&pool, carla, "11.444.777/0001-61").await;
        add_member(&pool, ana, company_id, "bruno@example.com", &[]).await;
        let directory = PartyMemberDirectory::new(pool);

        let members = directory
            .members(company_id, &[ana, bruno, carla, Uuid::now_v7()])
            .await
            .unwrap();
        assert_eq!(members, HashSet::from([ana, bruno]));
        assert_eq!(
            directory
                .members(other_company, &[ana, bruno])
                .await
                .unwrap(),
            HashSet::new()
        );
        assert!(directory.members(company_id, &[]).await.unwrap().is_empty());
    }

    #[sqlx::test]
    async fn people_holds_only_names_and_never_names_someone_outside_the_company(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let carla = sign_up(&pool, "carla@example.com", "+5514977777777", "11144477735").await;
        let company_id = company_of(&pool, ana, "11.222.333/0001-81").await;
        let other_company = company_of(&pool, carla, "11.444.777/0001-61").await;
        let unknown = Uuid::now_v7();
        let directory = PartyMemberDirectory::new(pool);

        let people = directory
            .people(company_id, &[ana, carla, unknown])
            .await
            .unwrap();

        assert_eq!(
            people[&ana],
            Person {
                name: Some("Pessoa".to_string()),
                member: true
            }
        );
        assert_eq!(people[&carla], Person::default());
        assert_eq!(people[&unknown], Person::default());
        let other = directory.people(other_company, &[ana]).await.unwrap();
        assert_eq!(other[&ana], Person::default());
        let printed = format!("{people:?}");
        assert!(!printed.contains("example.com"));
        for phone in ["5514999999999", "5514977777777"] {
            assert!(!printed.contains(phone), "{phone}");
        }
    }

    #[sqlx::test]
    async fn tasks_keeps_the_name_of_who_left_and_never_offers_them_again(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let bruno = sign_up(&pool, "bruno@example.com", "+5514988888888", "39053344705").await;
        let carla = sign_up(&pool, "carla@example.com", "+5514977777777", "11144477735").await;
        let company_id = company_of(&pool, ana, "11.222.333/0001-81").await;
        let other_company = company_of(&pool, carla, "11.444.777/0001-61").await;
        add_member(&pool, ana, company_id, "bruno@example.com", &[]).await;
        sqlx::query(
            "UPDATE party.members SET deleted_at = now() WHERE company_id = $1 AND user_id = $2",
        )
        .bind(company_id)
        .bind(bruno)
        .execute(&pool)
        .await
        .unwrap();
        let directory = PartyMemberDirectory::new(pool);

        let people = directory.people(company_id, &[ana, bruno]).await.unwrap();
        assert!(people[&ana].member);
        assert_eq!(
            people[&bruno],
            Person {
                name: Some("Pessoa".to_string()),
                member: false
            }
        );
        let elsewhere = directory.people(other_company, &[bruno]).await.unwrap();
        assert_eq!(elsewhere[&bruno], Person::default());
        assert_eq!(
            directory.members(company_id, &[ana, bruno]).await.unwrap(),
            HashSet::from([ana])
        );
        assert_eq!(
            directory.all(company_id).await.unwrap(),
            [(ana, "Pessoa".to_string())]
        );
    }

    #[sqlx::test]
    async fn finance_gets_only_the_names_of_the_users_it_asks_for(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let carla = sign_up(&pool, "carla@example.com", "+5514977777777", "11144477735").await;
        let removed = sign_up(&pool, "rui@example.com", "+5514966666666", "29537914852").await;
        let company_id = company_of(&pool, ana, "11.222.333/0001-81").await;
        company_of(&pool, carla, "11.444.777/0001-61").await;
        sqlx::query("UPDATE party.users SET deleted_at = now() WHERE id = $1")
            .bind(removed)
            .execute(&pool)
            .await
            .unwrap();
        let directory = PartyMemberDirectory::new(pool);

        let names = finance::MemberDirectory::names(
            &directory,
            company_id,
            &[ana, removed, Uuid::now_v7()],
        )
        .await
        .unwrap();

        assert_eq!(names, HashMap::from([(ana, "Pessoa".to_string())]));
        assert!(!names.contains_key(&carla));
        assert!(
            finance::MemberDirectory::names(&directory, company_id, &[])
                .await
                .unwrap()
                .is_empty()
        );
        let printed = format!("{names:?}");
        assert!(!printed.contains("example.com"));
        for phone in ["5514999999999", "5514977777777", "5514966666666"] {
            assert!(!printed.contains(phone), "{phone}");
        }
    }
}
