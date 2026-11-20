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

fn to_party(contact: &auth::Contact) -> party::Contact {
    match contact {
        auth::Contact::Email(email) => party::Contact::Email(email.clone()),
        auth::Contact::Phone(phone) => party::Contact::Phone(phone.clone()),
    }
}

fn to_directory(user: party::UserSummary) -> auth::DirectoryUser {
    auth::DirectoryUser {
        id: user.id,
        email: user.email,
        phone: user.phone,
        confirmed: user.confirmed,
    }
}

#[async_trait]
impl auth::UserDirectory for PartyUserDirectory {
    async fn find_by_contact(
        &self,
        contact: &auth::Contact,
    ) -> Result<Option<auth::DirectoryUser>, UseCaseError> {
        Ok(party::find_user_by_contact(&self.pool, &to_party(contact))
            .await?
            .map(to_directory))
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::value_objects::{Email, Phone};
    use uuid::Uuid;

    use super::*;

    #[test]
    fn maps_each_contact_kind() {
        let email = Email::new("ana@example.com").unwrap();
        let phone = Phone::new("+5514999999999").unwrap();

        assert!(matches!(
            to_party(&auth::Contact::Email(email.clone())),
            party::Contact::Email(mapped) if mapped == email
        ));
        assert!(matches!(
            to_party(&auth::Contact::Phone(phone.clone())),
            party::Contact::Phone(mapped) if mapped == phone
        ));
    }

    #[test]
    fn maps_the_user_field_by_field() {
        let summary = party::UserSummary {
            id: Uuid::now_v7(),
            email: Email::new("ana@example.com").unwrap(),
            phone: Phone::new("+5514999999999").unwrap(),
            confirmed: false,
        };

        let user = to_directory(summary.clone());

        assert_eq!(user.id, summary.id);
        assert_eq!(user.email, summary.email);
        assert_eq!(user.phone, summary.phone);
        assert!(!user.confirmed);
    }
}
