use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use shared_kernel::value_objects::{Channel, Document, Email, Phone};
use uuid::Uuid;

use super::required_name;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct User {
    id: Uuid,
    name: String,
    email: Email,
    phone: Phone,
    document: Document,
    confirmed_at: Option<DateTime<Utc>>,
    email_verified_at: Option<DateTime<Utc>>,
    phone_verified_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl User {
    pub(crate) fn new(
        name: &str,
        email: Email,
        phone: Phone,
        document: Document,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            id: Uuid::now_v7(),
            name: required_name(name)?,
            email,
            phone,
            document,
            confirmed_at: None,
            email_verified_at: None,
            phone_verified_at: None,
            created_at: Utc::now(),
            deleted_at: None,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn restore(
        id: Uuid,
        name: String,
        email: Email,
        phone: Phone,
        document: Document,
        confirmed_at: Option<DateTime<Utc>>,
        email_verified_at: Option<DateTime<Utc>>,
        phone_verified_at: Option<DateTime<Utc>>,
        created_at: DateTime<Utc>,
        deleted_at: Option<DateTime<Utc>>,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            id,
            name: required_name(&name)?,
            email,
            phone,
            document,
            confirmed_at,
            email_verified_at,
            phone_verified_at,
            created_at,
            deleted_at,
        })
    }

    pub(crate) fn id(&self) -> Uuid {
        self.id
    }

    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn email(&self) -> &Email {
        &self.email
    }

    pub(crate) fn phone(&self) -> &Phone {
        &self.phone
    }

    pub(crate) fn document(&self) -> &Document {
        &self.document
    }

    pub(crate) fn confirmed_at(&self) -> Option<DateTime<Utc>> {
        self.confirmed_at
    }

    pub(crate) fn email_verified_at(&self) -> Option<DateTime<Utc>> {
        self.email_verified_at
    }

    pub(crate) fn phone_verified_at(&self) -> Option<DateTime<Utc>> {
        self.phone_verified_at
    }

    pub(crate) fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub(crate) fn deleted_at(&self) -> Option<DateTime<Utc>> {
        self.deleted_at
    }

    pub(crate) fn is_confirmed(&self) -> bool {
        self.confirmed_at.is_some()
    }

    pub(crate) fn rename(&mut self, name: &str) -> Result<(), DomainError> {
        self.name = required_name(name)?;
        Ok(())
    }

    pub(crate) fn confirm(&mut self, at: DateTime<Utc>) {
        if self.confirmed_at.is_none() {
            self.confirmed_at = Some(at);
        }
    }

    pub(crate) fn verify_contact(
        &mut self,
        channel: Channel,
        destination: &str,
        at: DateTime<Utc>,
    ) -> bool {
        let (current, verified_at) = match channel {
            Channel::Email => (self.email.as_str(), &mut self.email_verified_at),
            Channel::WhatsApp => (self.phone.as_str(), &mut self.phone_verified_at),
        };
        if current != destination {
            return false;
        }
        *verified_at = Some(at);
        true
    }

    pub(crate) fn remove(&mut self, at: DateTime<Utc>) {
        if self.deleted_at.is_none() {
            self.deleted_at = Some(at);
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn user() -> User {
        user_with("ana@example.com", "+5514999999999", "52998224725")
    }

    pub(crate) fn user_with(email: &str, phone: &str, document: &str) -> User {
        User::new(
            "Ana",
            Email::new(email).unwrap(),
            Phone::new(phone).unwrap(),
            Document::new(document).unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn a_new_user_has_no_verified_contact() {
        let user = user();

        assert_eq!(user.email_verified_at(), None);
        assert_eq!(user.phone_verified_at(), None);
    }

    #[test]
    fn verifies_the_current_contact_of_the_channel() {
        let mut user = user();
        let at = Utc::now();

        assert!(user.verify_contact(Channel::Email, "ana@example.com", at));
        assert_eq!(user.email_verified_at(), Some(at));
        assert_eq!(user.phone_verified_at(), None);
        assert!(user.verify_contact(Channel::WhatsApp, "+5514999999999", at));
        assert_eq!(user.phone_verified_at(), Some(at));
    }

    #[test]
    fn a_contact_no_longer_the_users_is_not_verified() {
        let mut user = user();

        assert!(!user.verify_contact(Channel::Email, "old@example.com", Utc::now()));
        assert!(!user.verify_contact(Channel::WhatsApp, "ana@example.com", Utc::now()));
        assert_eq!(user.email_verified_at(), None);
        assert_eq!(user.phone_verified_at(), None);
    }

    #[test]
    fn new_user_is_unconfirmed_and_not_removed() {
        let user = user();

        assert!(!user.is_confirmed());
        assert_eq!(user.deleted_at(), None);
        assert_eq!(user.name(), "Ana");
    }

    #[test]
    fn new_trims_the_name() {
        let user = User::new(
            "  Ana Souza ",
            Email::new("ana@example.com").unwrap(),
            Phone::new("14999999999").unwrap(),
            Document::new("52998224725").unwrap(),
        )
        .unwrap();

        assert_eq!(user.name(), "Ana Souza");
    }

    #[test]
    fn rejects_an_empty_name() {
        let result = User::new(
            "   ",
            Email::new("ana@example.com").unwrap(),
            Phone::new("14999999999").unwrap(),
            Document::new("52998224725").unwrap(),
        );

        assert!(matches!(
            result,
            Err(DomainError::Invalid { field: "name", .. })
        ));
    }

    #[test]
    fn rename_rejects_an_empty_name() {
        let mut user = user();

        assert!(user.rename("").is_err());
        assert_eq!(user.name(), "Ana");
    }

    #[test]
    fn confirm_keeps_the_first_confirmation() {
        let mut user = user();
        let first = Utc::now();

        user.confirm(first);
        user.confirm(first + chrono::Duration::hours(1));

        assert_eq!(user.confirmed_at(), Some(first));
    }

    #[test]
    fn remove_sets_deleted_at_once() {
        let mut user = user();
        let first = Utc::now();

        user.remove(first);
        user.remove(first + chrono::Duration::hours(1));

        assert_eq!(user.deleted_at(), Some(first));
    }
}
