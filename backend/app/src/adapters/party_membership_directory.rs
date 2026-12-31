use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use shared_kernel::value_objects::{IMPLIED_PERMISSIONS, Phone, effective_codes};
use sqlx::PgPool;
use uuid::Uuid;

pub struct PartyMembershipDirectory {
    pool: PgPool,
}

impl PartyMembershipDirectory {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn allows_in(
        &self,
        company_id: Uuid,
        user_id: Uuid,
        permission: &str,
    ) -> Result<bool, UseCaseError> {
        Ok(party::find_membership(&self.pool, company_id, user_id)
            .await?
            .is_some_and(|membership| {
                let granted: Vec<&String> = membership.permissions.iter().collect();
                membership.owner
                    || effective_codes(&granted, IMPLIED_PERMISSIONS).contains(permission)
            }))
    }
}

#[async_trait]
impl inventory::MembershipDirectory for PartyMembershipDirectory {
    async fn allows(
        &self,
        company_id: Uuid,
        user_id: Uuid,
        permission: &str,
    ) -> Result<bool, UseCaseError> {
        self.allows_in(company_id, user_id, permission).await
    }
}

#[async_trait]
impl weighing::MembershipDirectory for PartyMembershipDirectory {
    async fn allows(
        &self,
        company_id: Uuid,
        user_id: Uuid,
        permission: &str,
    ) -> Result<bool, UseCaseError> {
        self.allows_in(company_id, user_id, permission).await
    }

    async fn names(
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
impl staff::MembershipDirectory for PartyMembershipDirectory {
    async fn is_member(&self, company_id: Uuid, user_id: Uuid) -> Result<bool, UseCaseError> {
        Ok(party::find_membership(&self.pool, company_id, user_id)
            .await?
            .is_some())
    }

    async fn members(
        &self,
        company_id: Uuid,
        user_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, staff::DirectoryMember>, UseCaseError> {
        if user_ids.is_empty() {
            return Ok(HashMap::new());
        }
        Ok(party::find_member_contacts(&self.pool, company_id)
            .await?
            .into_iter()
            .filter(|member| user_ids.contains(&member.user_id))
            .map(|member| {
                (
                    member.user_id,
                    staff::DirectoryMember {
                        phone: member.phone.as_str().to_string(),
                        owner: member.owner,
                        since: member.joined_on,
                    },
                )
            })
            .collect())
    }

    async fn account_with_phone(
        &self,
        phone: &str,
    ) -> Result<Option<staff::DirectoryAccount>, UseCaseError> {
        let contact = party::Contact::Phone(Phone::new(phone)?);
        let Some(user) = party::find_user_by_contact(&self.pool, &contact)
            .await?
            .filter(|user| user.confirmed && user.phone_proven)
        else {
            return Ok(None);
        };
        Ok(party::find_user_contacts(&self.pool, &[user.id])
            .await?
            .into_iter()
            .next()
            .map(|user| staff::DirectoryAccount {
                user_id: user.user_id,
                name: user.name,
            }))
    }

    async fn user_names(&self, user_ids: &[Uuid]) -> Result<HashMap<Uuid, String>, UseCaseError> {
        if user_ids.is_empty() {
            return Ok(HashMap::new());
        }
        Ok(party::find_user_contacts(&self.pool, user_ids)
            .await?
            .into_iter()
            .map(|user| (user.user_id, user.name))
            .collect())
    }
}

#[async_trait]
impl drying::MembershipDirectory for PartyMembershipDirectory {
    async fn names(
        &self,
        company_id: Uuid,
        user_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        weighing::MembershipDirectory::names(self, company_id, user_ids).await
    }
}

#[async_trait]
impl procurement::MemberDirectory for PartyMembershipDirectory {
    async fn names(&self, ids: &[Uuid]) -> Result<HashMap<Uuid, String>, UseCaseError> {
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        Ok(party::find_user_contacts(&self.pool, ids)
            .await?
            .into_iter()
            .map(|user| (user.user_id, user.name))
            .collect())
    }

    async fn approvers(&self, company_id: Uuid) -> Result<Vec<Uuid>, UseCaseError> {
        let mut approvers = Vec::new();
        for member in party::find_member_contacts(&self.pool, company_id).await? {
            if member.owner
                || self
                    .allows_in(company_id, member.user_id, "purchase_approval:create")
                    .await?
            {
                approvers.push(member.user_id);
            }
        }
        Ok(approvers)
    }
}

#[cfg(test)]
mod tests {
    use inventory::MembershipDirectory;

    use super::*;
    use crate::adapters::testing::{add_member, company_of, sign_up};

    fn directory_member(phone: &str, owner: bool, since: &str) -> staff::DirectoryMember {
        staff::DirectoryMember {
            phone: phone.to_string(),
            owner,
            since: since.parse().unwrap(),
        }
    }

    async fn joined_at(pool: &PgPool, company_id: Uuid, user_id: Uuid, moment: &str) {
        sqlx::query(
            "UPDATE party.members SET created_at = $3::timestamptz
             WHERE company_id = $1 AND user_id = $2",
        )
        .bind(company_id)
        .bind(user_id)
        .bind(moment)
        .execute(pool)
        .await
        .unwrap();
    }

    #[sqlx::test]
    async fn allows_the_owner_and_a_member_with_the_permission_only(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let bruno = sign_up(&pool, "bruno@example.com", "+5514988888888", "39053344705").await;
        let carla = sign_up(&pool, "carla@example.com", "+5514977777777", "11144477735").await;
        let company_id = company_of(&pool, ana, "11.222.333/0001-81").await;
        add_member(
            &pool,
            ana,
            company_id,
            "bruno@example.com",
            &["movement:create"],
        )
        .await;
        add_member(
            &pool,
            ana,
            company_id,
            "carla@example.com",
            &["movement:read"],
        )
        .await;
        let directory = PartyMembershipDirectory::new(pool);

        assert!(
            directory
                .allows(company_id, ana, "movement:create")
                .await
                .unwrap()
        );
        assert!(
            directory
                .allows(company_id, ana, "stock_entry_exit:create")
                .await
                .unwrap()
        );
        assert!(
            directory
                .allows(company_id, bruno, "movement:create")
                .await
                .unwrap()
        );
        assert!(
            !directory
                .allows(company_id, carla, "movement:create")
                .await
                .unwrap()
        );
        assert!(
            !directory
                .allows(company_id, Uuid::now_v7(), "movement:create")
                .await
                .unwrap()
        );
        assert!(
            !directory
                .allows(Uuid::now_v7(), ana, "movement:create")
                .await
                .unwrap()
        );
    }

    #[sqlx::test]
    async fn weighing_gets_the_permission_check_and_the_names_of_the_members_only(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let bruno = sign_up(&pool, "bruno@example.com", "+5514988888888", "39053344705").await;
        let outsider = sign_up(&pool, "carla@example.com", "+5514977777777", "11144477735").await;
        let company_id = company_of(&pool, ana, "11.222.333/0001-81").await;
        add_member(
            &pool,
            ana,
            company_id,
            "bruno@example.com",
            &["ticket:read"],
        )
        .await;
        let directory = PartyMembershipDirectory::new(pool);

        assert!(
            weighing::MembershipDirectory::allows(&directory, company_id, bruno, "ticket:read")
                .await
                .unwrap()
        );
        assert!(
            !weighing::MembershipDirectory::allows(&directory, company_id, bruno, "ticket:update")
                .await
                .unwrap()
        );
        let names = weighing::MembershipDirectory::names(
            &directory,
            company_id,
            &[ana, bruno, outsider, Uuid::now_v7()],
        )
        .await
        .unwrap();
        assert_eq!(names.len(), 2);
        assert_eq!(names[&ana], "Pessoa");
        assert!(names.contains_key(&bruno));
        assert!(
            weighing::MembershipDirectory::names(&directory, Uuid::now_v7(), &[ana])
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[sqlx::test]
    async fn staff_gets_the_members_of_the_company_it_receives_and_names_only(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let bruno = sign_up(&pool, "bruno@example.com", "+5514988888888", "39053344705").await;
        let carla = sign_up(&pool, "carla@example.com", "+5514977777777", "11144477735").await;
        let company_id = company_of(&pool, ana, "11.222.333/0001-81").await;
        let other_company = company_of(&pool, carla, "11.444.777/0001-61").await;
        add_member(&pool, ana, company_id, "bruno@example.com", &[]).await;
        joined_at(&pool, company_id, ana, "2026-03-02T02:59:59Z").await;
        joined_at(&pool, company_id, bruno, "2026-03-02T03:00:00Z").await;
        let directory = PartyMembershipDirectory::new(pool);

        assert!(
            staff::MembershipDirectory::is_member(&directory, company_id, bruno)
                .await
                .unwrap()
        );
        assert!(
            !staff::MembershipDirectory::is_member(&directory, company_id, carla)
                .await
                .unwrap()
        );
        assert!(
            !staff::MembershipDirectory::is_member(&directory, other_company, bruno)
                .await
                .unwrap()
        );
        let members =
            staff::MembershipDirectory::members(&directory, company_id, &[ana, bruno, carla])
                .await
                .unwrap();
        assert_eq!(
            members,
            HashMap::from([
                (ana, directory_member("+5514999999999", true, "2026-03-01")),
                (
                    bruno,
                    directory_member("+5514988888888", false, "2026-03-02")
                ),
            ])
        );
        assert!(
            staff::MembershipDirectory::members(&directory, other_company, &[ana, bruno])
                .await
                .unwrap()
                .is_empty()
        );
        let names = staff::MembershipDirectory::user_names(&directory, &[bruno, carla])
            .await
            .unwrap();
        assert_eq!(
            names,
            HashMap::from([(bruno, "Pessoa".to_string()), (carla, "Pessoa".to_string())])
        );
    }

    #[sqlx::test]
    async fn staff_gets_the_current_membership_of_a_member_added_back(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let bruno = sign_up(&pool, "bruno@example.com", "+5514988888888", "39053344705").await;
        let company_id = company_of(&pool, ana, "11.222.333/0001-81").await;
        add_member(&pool, ana, company_id, "bruno@example.com", &[]).await;
        joined_at(&pool, company_id, bruno, "2026-03-02T12:00:00Z").await;
        sqlx::query("UPDATE party.members SET deleted_at = now() WHERE user_id = $1")
            .bind(bruno)
            .execute(&pool)
            .await
            .unwrap();
        let directory = PartyMembershipDirectory::new(pool.clone());

        assert!(
            staff::MembershipDirectory::members(&directory, company_id, &[bruno])
                .await
                .unwrap()
                .is_empty()
        );

        add_member(&pool, ana, company_id, "bruno@example.com", &[]).await;
        sqlx::query(
            "UPDATE party.members SET created_at = '2026-10-01T02:30:00Z'
             WHERE user_id = $1 AND deleted_at IS NULL",
        )
        .bind(bruno)
        .execute(&pool)
        .await
        .unwrap();

        assert_eq!(
            staff::MembershipDirectory::members(&directory, company_id, &[bruno])
                .await
                .unwrap(),
            HashMap::from([(
                bruno,
                directory_member("+5514988888888", false, "2026-09-30")
            )])
        );
    }

    #[sqlx::test]
    async fn staff_finds_only_a_confirmed_account_that_proved_the_phone(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let directory = PartyMembershipDirectory::new(pool.clone());
        let prove = |confirmed: bool, proven: bool| {
            sqlx::query(
                "UPDATE party.users SET confirmed_at = CASE WHEN $2 THEN now() END,
                                        phone_proven_at = CASE WHEN $3 THEN now() END
                 WHERE id = $1",
            )
            .bind(ana)
            .bind(confirmed)
            .bind(proven)
            .execute(&pool)
        };
        let found = || staff::MembershipDirectory::account_with_phone(&directory, "+5514999999999");

        for (confirmed, proven) in [(false, false), (true, false)] {
            prove(confirmed, proven).await.unwrap();
            assert_eq!(found().await.unwrap(), None, "{confirmed} {proven}");
        }
        prove(true, true).await.unwrap();
        assert_eq!(
            found().await.unwrap(),
            Some(staff::DirectoryAccount {
                user_id: ana,
                name: "Pessoa".to_string(),
            })
        );
        assert_eq!(
            staff::MembershipDirectory::account_with_phone(&directory, "+5514988888888")
                .await
                .unwrap(),
            None
        );
    }

    #[sqlx::test]
    async fn drying_gets_the_names_of_the_active_members_of_the_company_only(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let bruno = sign_up(&pool, "bruno@example.com", "+5514988888888", "39053344705").await;
        let carla = sign_up(&pool, "carla@example.com", "+5514977777777", "11144477735").await;
        let company_id = company_of(&pool, ana, "11.222.333/0001-81").await;
        company_of(&pool, carla, "11.444.777/0001-61").await;
        add_member(&pool, ana, company_id, "bruno@example.com", &[]).await;
        sqlx::query("UPDATE party.members SET deleted_at = now() WHERE user_id = $1")
            .bind(bruno)
            .execute(&pool)
            .await
            .unwrap();
        let directory = PartyMembershipDirectory::new(pool);

        let names =
            drying::MembershipDirectory::names(&directory, company_id, &[ana, bruno, carla])
                .await
                .unwrap();

        assert_eq!(names, HashMap::from([(ana, "Pessoa".to_string())]));
    }

    #[sqlx::test]
    async fn procurement_gets_the_owners_and_the_members_who_approve_purchases_as_approvers(
        pool: PgPool,
    ) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let bruno = sign_up(&pool, "bruno@example.com", "+5514988888888", "39053344705").await;
        sign_up(&pool, "carla@example.com", "+5514977777777", "11144477735").await;
        let davi = sign_up(&pool, "davi@example.com", "+5514966666666", "74382693020").await;
        let company_id = company_of(&pool, ana, "11.222.333/0001-81").await;
        let other_company = company_of(&pool, davi, "11.444.777/0001-61").await;
        add_member(
            &pool,
            ana,
            company_id,
            "bruno@example.com",
            &["purchase_approval:create"],
        )
        .await;
        add_member(
            &pool,
            ana,
            company_id,
            "carla@example.com",
            &["purchase_request:read"],
        )
        .await;
        let directory = PartyMembershipDirectory::new(pool);

        let mut approvers = procurement::MemberDirectory::approvers(&directory, company_id)
            .await
            .unwrap();
        approvers.sort_unstable();
        let mut expected = vec![ana, bruno];
        expected.sort_unstable();
        assert_eq!(approvers, expected);
        assert_eq!(
            procurement::MemberDirectory::approvers(&directory, other_company)
                .await
                .unwrap(),
            [davi]
        );
        assert_eq!(
            procurement::MemberDirectory::names(&directory, &[bruno, Uuid::now_v7()])
                .await
                .unwrap(),
            HashMap::from([(bruno, "Pessoa".to_string())])
        );
    }
}
