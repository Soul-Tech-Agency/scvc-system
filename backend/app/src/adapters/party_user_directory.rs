use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::PgPool;

pub struct PartyUserDirectory {
    pool: PgPool,
}

impl PartyUserDirectory {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl auth::UserDirectory for PartyUserDirectory {
    async fn find_by_contact(
        &self,
        contact: &auth::Contact,
    ) -> Result<Option<auth::DirectoryUser>, UseCaseError> {
        let contact = match contact {
            auth::Contact::Email(email) => party::Contact::Email(email.clone()),
            auth::Contact::Phone(phone) => party::Contact::Phone(phone.clone()),
        };

        Ok(party::find_user_by_contact(&self.pool, &contact)
            .await?
            .map(|user| auth::DirectoryUser {
                id: user.id,
                email: user.email,
                email_proven: user.email_proven,
                phone: user.phone,
                phone_proven: user.phone_proven,
                confirmed: user.confirmed,
                confirmation_channel: user.confirmation_channel,
            }))
    }
}

#[cfg(test)]
mod tests {
    use auth::UserDirectory;
    use serde_json::json;
    use sqlx::PgPool;
    use tower::ServiceExt;

    use super::*;

    async fn sign_up(pool: &PgPool, email: &str, phone: &str, document: &str) {
        sign_up_by(pool, email, phone, document, "email").await;
    }

    async fn sign_up_by(pool: &PgPool, email: &str, phone: &str, document: &str, channel: &str) {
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
        .oneshot(
            axum::http::Request::post("/users")
                .header("content-type", "application/json")
                .extension(shared_kernel::Caller::new(
                    None,
                    shared_kernel::CallerKind::Anonymous,
                ))
                .body(axum::body::Body::from(
                    json!({
                        "name": "Ana",
                        "email": email,
                        "phone": phone,
                        "document": document,
                        "confirmation_channel": channel
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
        assert_eq!(response.status(), axum::http::StatusCode::CREATED);
    }

    fn contact(input: &str) -> auth::Contact {
        auth::Contact::parse(input).unwrap()
    }

    #[sqlx::test]
    async fn finds_a_user_by_email_or_phone_with_whether_they_are_confirmed(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let directory = PartyUserDirectory::new(pool);

        let by_email = directory
            .find_by_contact(&contact("ANA@example.com"))
            .await
            .unwrap()
            .unwrap();
        let by_phone = directory
            .find_by_contact(&contact("(14) 99999-9999"))
            .await
            .unwrap()
            .unwrap();

        assert_eq!(by_email, by_phone);
        assert_eq!(by_email.email.as_ref().unwrap().as_str(), "ana@example.com");
        assert_eq!(by_email.phone.as_str(), "+5514999999999");
        assert!(!by_email.confirmed);
    }

    #[sqlx::test]
    async fn ac16_m1_a_claim_with_an_email_does_not_log_in_by_that_email(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        sign_up(&pool, "pedro@example.com", "+5514988888888", "52998224725").await;
        sign_up_by(
            &pool,
            "jose@example.com",
            "+5514999999999",
            "52998224725",
            "whatsapp",
        )
        .await;
        let directory = PartyUserDirectory::new(pool);

        let claim = directory
            .find_by_contact(&contact("jose@example.com"))
            .await
            .unwrap()
            .unwrap();

        assert_eq!(
            claim.confirmation_channel,
            Some(shared_kernel::value_objects::Channel::WhatsApp)
        );
        assert!(!claim.email_proven);
        assert!(!claim.logs_in_with(&contact("jose@example.com")));
        assert!(claim.logs_in_with(&contact("(14) 99999-9999")));
    }

    #[sqlx::test]
    async fn an_unknown_contact_is_none(pool: PgPool) {
        party::migrate(&pool).await.unwrap();

        assert_eq!(
            PartyUserDirectory::new(pool)
                .find_by_contact(&contact("ninguem@example.com"))
                .await
                .unwrap(),
            None
        );
    }
}
