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

fn to_member(contact: party::MemberContact) -> notification::MemberRecipient {
    notification::MemberRecipient {
        user_id: contact.user_id,
        name: contact.name,
        email: contact.email,
        phone: contact.phone,
        owner: contact.owner,
    }
}

fn to_user(contact: party::UserContact) -> notification::UserRecipient {
    notification::UserRecipient {
        user_id: contact.user_id,
        name: contact.name,
        email: contact.email,
        phone: contact.phone,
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
            .map(to_member)
            .collect())
    }

    async fn users(&self, ids: &[Uuid]) -> Result<Vec<notification::UserRecipient>, UseCaseError> {
        Ok(party::find_user_contacts(&self.pool, ids)
            .await?
            .into_iter()
            .map(to_user)
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::value_objects::{Email, Phone};

    use super::*;

    #[test]
    fn maps_a_member_and_a_user() {
        let user_id = Uuid::now_v7();
        let email = Email::new("ana@example.com").unwrap();
        let phone = Phone::new("+5514999999999").unwrap();

        let member = to_member(party::MemberContact {
            user_id,
            name: "Ana".into(),
            email: email.clone(),
            phone: phone.clone(),
            owner: true,
        });
        let user = to_user(party::UserContact {
            user_id,
            name: "Ana".into(),
            email: email.clone(),
            phone: phone.clone(),
        });

        assert_eq!(member.user_id, user_id);
        assert_eq!(member.name, "Ana");
        assert_eq!(member.email, email);
        assert_eq!(member.phone, phone);
        assert!(member.owner);
        assert_eq!(user.user_id, user_id);
        assert_eq!(user.email, email);
        assert_eq!(user.phone, phone);
    }
}
