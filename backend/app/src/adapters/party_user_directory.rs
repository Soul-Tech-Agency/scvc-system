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
                phone: user.phone,
                confirmed: user.confirmed,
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
        let response = party::router(pool.clone(), party::PERMISSIONS.into())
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
                            "confirmation_channel": "email"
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
