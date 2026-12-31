use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

pub struct PartyRecipientDirectory {
    pool: PgPool,
}

impl PartyRecipientDirectory {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl notification::RecipientDirectory for PartyRecipientDirectory {
    async fn members(
        &self,
        company_id: Uuid,
    ) -> Result<Vec<notification::MemberRecipient>, UseCaseError> {
        Ok(party::find_member_contacts(&self.pool, company_id)
            .await?
            .into_iter()
            .map(|member| notification::MemberRecipient {
                recipient: notification::Recipient {
                    user_id: member.user_id,
                    name: member.name,
                    email: member.email,
                    email_proven: member.email_proven,
                    phone: member.phone,
                    phone_proven: member.phone_proven,
                },
                owner: member.owner,
            })
            .collect())
    }

    async fn owners(&self, company_id: Uuid) -> Result<Vec<notification::Recipient>, UseCaseError> {
        Ok(party::find_owner_contacts(&self.pool, company_id)
            .await?
            .into_iter()
            .map(recipient)
            .collect())
    }

    async fn users(&self, ids: &[Uuid]) -> Result<Vec<notification::Recipient>, UseCaseError> {
        Ok(party::find_user_contacts(&self.pool, ids)
            .await?
            .into_iter()
            .map(recipient)
            .collect())
    }

    async fn company_name(&self, company_id: Uuid) -> Result<Option<String>, UseCaseError> {
        Ok(party::find_companies(&self.pool, &[company_id])
            .await?
            .pop()
            .map(|company| company.name))
    }
}

fn recipient(user: party::UserContact) -> notification::Recipient {
    notification::Recipient {
        user_id: user.user_id,
        name: user.name,
        email: user.email,
        email_proven: user.email_proven,
        phone: user.phone,
        phone_proven: user.phone_proven,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use axum::body::{Body, to_bytes};
    use axum::http::Request;
    use notification::RecipientDirectory;
    use serde_json::{Value, json};
    use shared_kernel::{Actor, Caller, CallerKind};
    use tower::ServiceExt;

    use super::*;

    async fn call(pool: &PgPool, request: Request<Body>) -> Value {
        let guard = crate::adapters::partner_purge_guard(pool);
        let response = party::router(
            pool.clone(),
            party::PERMISSIONS.into(),
            guard,
            std::sync::Arc::new(crate::adapters::AuditPaymentAccountChanges::new(
                pool.clone(),
            )),
            std::sync::Arc::new(crate::adapters::PartyEmployeeHistory::new(pool.clone())),
            std::sync::Arc::new(crate::adapters::FiscalNoteDirectory::new(pool.clone())),
        )
        .oneshot(request)
        .await
        .unwrap();
        let status = response.status();
        let body: Value =
            serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap())
                .unwrap_or(Value::Null);
        assert!(status.is_success(), "{status} {body}");
        body
    }

    fn post(path: &str) -> axum::http::request::Builder {
        Request::post(path).header("content-type", "application/json")
    }

    async fn sign_up(pool: &PgPool, name: &str, email: &str, phone: &str, document: &str) -> Uuid {
        let body = json!({
            "name": name,
            "email": email,
            "phone": phone,
            "document": document,
            "confirmation_channel": "email"
        });
        let request = post("/users")
            .extension(Caller::new(None, CallerKind::Anonymous))
            .body(Body::from(body.to_string()))
            .unwrap();
        call(pool, request).await;
        sqlx::query_scalar(
            "UPDATE party.users SET confirmed_at = now(), email_proven_at = now(), phone_proven_at = now() WHERE email = $1 RETURNING id",
        )
        .bind(email)
        .fetch_one(pool)
        .await
        .unwrap()
    }

    async fn company_of(pool: &PgPool, owner: Uuid) -> Uuid {
        let body = json!({
            "name": "Cerealista Boa Safra",
            "document": "11.222.333/0001-81",
            "kind": "grain_merchant"
        });
        let request = post("/companies")
            .extension(Caller::new(None, CallerKind::User(owner)))
            .body(Body::from(body.to_string()))
            .unwrap();
        let created = call(pool, request).await;
        created["data"]["id"].as_str().unwrap().parse().unwrap()
    }

    async fn add_member(pool: &PgPool, owner: Uuid, company_id: Uuid, contact: &str) {
        let body = json!({ "contact": contact, "role": "restricted", "permissions": [] });
        let request = post("/members")
            .extension(Caller::new(None, CallerKind::User(owner)))
            .extension(Actor::user(None, owner, company_id, true, BTreeSet::new()))
            .body(Body::from(body.to_string()))
            .unwrap();
        call(pool, request).await;
    }

    #[sqlx::test]
    async fn lists_the_members_of_the_company_with_their_contacts_and_who_owns_it(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(
            &pool,
            "Ana",
            "ana@example.com",
            "+5514999999999",
            "52998224725",
        )
        .await;
        let bruno = sign_up(
            &pool,
            "Bruno",
            "bruno@example.com",
            "+5514988888888",
            "39053344705",
        )
        .await;
        let company_id = company_of(&pool, ana).await;
        add_member(&pool, ana, company_id, "bruno@example.com").await;
        let directory = PartyRecipientDirectory::new(pool);

        let members = directory.members(company_id).await.unwrap();

        assert_eq!(members.len(), 2);
        let owner = members
            .iter()
            .find(|member| member.recipient.user_id == ana)
            .unwrap();
        assert!(owner.owner);
        assert_eq!(owner.recipient.name, "Ana");
        assert_eq!(
            owner.recipient.email.as_ref().unwrap().as_str(),
            "ana@example.com"
        );
        assert_eq!(owner.recipient.phone.as_str(), "+5514999999999");
        let member = members
            .iter()
            .find(|member| member.recipient.user_id == bruno)
            .unwrap();
        assert!(!member.owner);
        assert!(directory.members(Uuid::now_v7()).await.unwrap().is_empty());
    }

    async fn two_users_in_a_company(pool: &PgPool) -> (Uuid, Uuid, Uuid) {
        let ana = sign_up(
            pool,
            "Ana",
            "ana@example.com",
            "+5514999999999",
            "52998224725",
        )
        .await;
        let bruno = sign_up(
            pool,
            "Bruno",
            "bruno@example.com",
            "+5514988888888",
            "39053344705",
        )
        .await;
        let company_id = company_of(pool, ana).await;
        add_member(pool, ana, company_id, "bruno@example.com").await;
        (ana, bruno, company_id)
    }

    async fn delete(pool: &PgPool, path: &str, caller: Caller, actor: Option<Actor>) {
        let mut builder = Request::delete(path).extension(caller);
        if let Some(actor) = actor {
            builder = builder.extension(actor);
        }
        call(pool, builder.body(Body::empty()).unwrap()).await;
    }

    #[sqlx::test]
    async fn a_member_removed_from_the_company_is_no_longer_a_recipient(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let (ana, bruno, company_id) = two_users_in_a_company(&pool).await;
        let member_id: Uuid = sqlx::query_scalar("SELECT id FROM party.members WHERE user_id = $1")
            .bind(bruno)
            .fetch_one(&pool)
            .await
            .unwrap();
        delete(
            &pool,
            &format!("/members/{member_id}"),
            Caller::new(None, CallerKind::User(ana)),
            Some(Actor::user(None, ana, company_id, true, BTreeSet::new())),
        )
        .await;
        let directory = PartyRecipientDirectory::new(pool);

        let members = directory.members(company_id).await.unwrap();

        assert_eq!(members.len(), 1);
        assert_eq!(members[0].recipient.user_id, ana);
        assert_eq!(directory.users(&[bruno]).await.unwrap().len(), 1);
    }

    #[sqlx::test]
    async fn a_removed_user_is_neither_a_member_contact_nor_a_user_contact(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let (ana, bruno, company_id) = two_users_in_a_company(&pool).await;
        delete(
            &pool,
            "/me",
            Caller::new(None, CallerKind::User(bruno)),
            None,
        )
        .await;
        let directory = PartyRecipientDirectory::new(pool);

        let members = directory.members(company_id).await.unwrap();
        let users = directory.users(&[ana, bruno]).await.unwrap();

        assert_eq!(members.len(), 1);
        assert_eq!(members[0].recipient.user_id, ana);
        assert_eq!(users.len(), 1);
        assert_eq!(users[0].user_id, ana);
    }

    #[sqlx::test]
    async fn a_removed_company_has_no_recipients(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let (ana, _, company_id) = two_users_in_a_company(&pool).await;
        delete(
            &pool,
            "/company",
            Caller::new(None, CallerKind::User(ana)),
            Some(Actor::user(None, ana, company_id, true, BTreeSet::new())),
        )
        .await;
        let directory = PartyRecipientDirectory::new(pool);

        assert!(directory.members(company_id).await.unwrap().is_empty());
    }

    #[sqlx::test]
    async fn the_owners_of_a_company_are_found_even_when_it_is_removed(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let (ana, _, company_id) = two_users_in_a_company(&pool).await;
        let directory = PartyRecipientDirectory::new(pool.clone());
        let before = directory.owners(company_id).await.unwrap();
        delete(
            &pool,
            "/company",
            Caller::new(None, CallerKind::User(ana)),
            Some(Actor::user(None, ana, company_id, true, BTreeSet::new())),
        )
        .await;

        let after = directory.owners(company_id).await.unwrap();

        assert_eq!(before.len(), 1);
        assert_eq!(after, before);
        assert_eq!(after[0].user_id, ana);
        assert_eq!(after[0].name, "Ana");
        assert_eq!(after[0].email.as_ref().unwrap().as_str(), "ana@example.com");
        assert!(directory.owners(Uuid::now_v7()).await.unwrap().is_empty());
    }

    #[sqlx::test]
    async fn the_owners_leave_out_restricted_members_and_owners_removed_from_the_company_or_the_system(
        pool: PgPool,
    ) {
        party::migrate(&pool).await.unwrap();
        let (ana, bruno, company_id) = two_users_in_a_company(&pool).await;
        let carla = sign_up(
            &pool,
            "Carla",
            "carla@example.com",
            "+5514977777777",
            "11144477735",
        )
        .await;
        add_member(&pool, ana, company_id, "carla@example.com").await;
        let directory = PartyRecipientDirectory::new(pool.clone());
        let ids = |owners: Vec<notification::Recipient>| {
            let mut ids: Vec<Uuid> = owners.into_iter().map(|owner| owner.user_id).collect();
            ids.sort();
            ids
        };
        let mut expected = vec![ana];

        let restricted_only = ids(directory.owners(company_id).await.unwrap());
        sqlx::query(
            "UPDATE party.members SET role = 'owner' WHERE company_id = $1 AND user_id = ANY($2)",
        )
        .bind(company_id)
        .bind([bruno, carla].as_slice())
        .execute(&pool)
        .await
        .unwrap();
        expected.extend([bruno, carla]);
        expected.sort();
        let three_owners = ids(directory.owners(company_id).await.unwrap());
        sqlx::query(
            "UPDATE party.members SET deleted_at = now() WHERE company_id = $1 AND user_id = $2",
        )
        .bind(company_id)
        .bind(bruno)
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query("UPDATE party.users SET deleted_at = now() WHERE id = $1")
            .bind(carla)
            .execute(&pool)
            .await
            .unwrap();
        let after_removals = ids(directory.owners(company_id).await.unwrap());

        assert_eq!(restricted_only, [ana]);
        assert_eq!(three_owners, expected);
        assert_eq!(after_removals, [ana]);
    }

    #[sqlx::test]
    async fn the_members_of_one_company_do_not_show_up_in_another(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let (ana, bruno, company_id) = two_users_in_a_company(&pool).await;
        let request = post("/companies")
            .extension(Caller::new(None, CallerKind::User(bruno)))
            .body(Body::from(
                json!({
                    "name": "Fazenda Santa Rita",
                    "document": "11.444.777/0001-61",
                    "kind": "farm"
                })
                .to_string(),
            ))
            .unwrap();
        let created = call(&pool, request).await;
        let other_company: Uuid = created["data"]["id"].as_str().unwrap().parse().unwrap();
        let directory = PartyRecipientDirectory::new(pool);

        let first = directory.members(company_id).await.unwrap();
        let second = directory.members(other_company).await.unwrap();

        assert_eq!(first.len(), 2);
        assert_eq!(second.len(), 1);
        assert_eq!(second[0].recipient.user_id, bruno);
        assert!(second[0].owner);
        assert_ne!(second[0].recipient.user_id, ana);
    }

    #[sqlx::test]
    async fn finds_the_contacts_of_users_by_id(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(
            &pool,
            "Ana",
            "ana@example.com",
            "+5514999999999",
            "52998224725",
        )
        .await;
        let directory = PartyRecipientDirectory::new(pool);

        let users = directory.users(&[ana, Uuid::now_v7()]).await.unwrap();

        assert_eq!(users.len(), 1);
        assert_eq!(users[0].user_id, ana);
        assert_eq!(users[0].name, "Ana");
        assert_eq!(users[0].email.as_ref().unwrap().as_str(), "ana@example.com");
        assert_eq!(users[0].phone.as_str(), "+5514999999999");
    }
}
