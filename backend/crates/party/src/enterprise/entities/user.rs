use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use shared_kernel::value_objects::{Channel, Document, Email, Phone};
use uuid::Uuid;

use super::required_name;
use crate::enterprise::value_objects::contact::Contact;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct User {
    id: Uuid,
    name: String,
    email: Option<Email>,
    email_proven_at: Option<DateTime<Utc>>,
    phone: Phone,
    phone_proven_at: Option<DateTime<Utc>>,
    document: Document,
    confirmation_channel: Option<Channel>,
    confirmed_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    replacements: Vec<DateTime<Utc>>,
}

pub struct UserRecord {
    pub id: Uuid,
    pub name: String,
    pub email: Option<Email>,
    pub email_proven_at: Option<DateTime<Utc>>,
    pub phone: Phone,
    pub phone_proven_at: Option<DateTime<Utc>>,
    pub document: Document,
    pub confirmation_channel: Option<Channel>,
    pub confirmed_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub replacements: Vec<DateTime<Utc>>,
}

impl User {
    pub fn new(
        name: &str,
        email: Option<Email>,
        phone: Phone,
        document: Document,
        confirmation_channel: Channel,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            id: Uuid::now_v7(),
            name: required_name(name)?,
            email,
            email_proven_at: None,
            phone,
            phone_proven_at: None,
            document,
            confirmation_channel: Some(confirmation_channel),
            confirmed_at: None,
            created_at: shared_kernel::now(),
            deleted_at: None,
            replacements: Vec::new(),
        })
    }

    pub fn restore(record: UserRecord) -> Result<Self, DomainError> {
        Ok(Self {
            id: record.id,
            name: required_name(&record.name)?,
            email: record.email,
            email_proven_at: record.email_proven_at,
            phone: record.phone,
            phone_proven_at: record.phone_proven_at,
            document: record.document,
            confirmation_channel: record.confirmation_channel,
            confirmed_at: record.confirmed_at,
            created_at: record.created_at,
            deleted_at: record.deleted_at,
            replacements: record.replacements,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn email(&self) -> Option<&Email> {
        self.email.as_ref()
    }

    pub fn email_proven_at(&self) -> Option<DateTime<Utc>> {
        self.email_proven_at
    }

    pub fn phone(&self) -> &Phone {
        &self.phone
    }

    pub fn phone_proven_at(&self) -> Option<DateTime<Utc>> {
        self.phone_proven_at
    }

    pub fn proves(&self, contact: &Contact) -> bool {
        match contact {
            Contact::Email(_) => self.email_proven_at.is_some(),
            Contact::Phone(_) => self.phone_proven_at.is_some(),
        }
    }

    /// Nobody else signs up with this phone: it is proven, or waits for its sign-up code by WhatsApp.
    #[cfg(test)]
    pub fn holds_phone(&self) -> bool {
        self.phone_proven_at.is_some()
            || (!self.is_confirmed() && self.confirmation_channel != Some(Channel::Email))
    }

    pub fn document(&self) -> &Document {
        &self.document
    }

    pub fn confirmation_channel(&self) -> Option<Channel> {
        self.confirmation_channel
    }

    pub fn confirmed_at(&self) -> Option<DateTime<Utc>> {
        self.confirmed_at
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn deleted_at(&self) -> Option<DateTime<Utc>> {
        self.deleted_at
    }

    pub fn replacements(&self) -> &[DateTime<Utc>] {
        &self.replacements
    }

    pub fn is_confirmed(&self) -> bool {
        self.confirmed_at.is_some()
    }

    pub fn rename(&mut self, name: &str) -> Result<(), DomainError> {
        self.name = required_name(name)?;
        Ok(())
    }

    pub fn has_contact(&self, contact: &Contact) -> bool {
        match contact {
            Contact::Email(email) => self.email.as_ref() == Some(email),
            Contact::Phone(phone) => &self.phone == phone,
        }
    }

    pub fn change_contact(&mut self, contact: &Contact) {
        match contact {
            Contact::Email(email) => {
                self.email = Some(email.clone());
                self.email_proven_at = Some(shared_kernel::now());
            }
            Contact::Phone(phone) => {
                self.phone = phone.clone();
                self.phone_proven_at = Some(shared_kernel::now());
            }
        }
    }

    pub fn confirm(&mut self, at: DateTime<Utc>, channel: Option<Channel>) {
        if self.confirmed_at.is_none() {
            self.confirmed_at = Some(at);
            if channel == Some(Channel::Email) && self.email.is_some() {
                self.email_proven_at = Some(at);
            }
            if channel == Some(Channel::WhatsApp) {
                self.phone_proven_at = Some(at);
            }
        }
    }

    pub fn remove(&mut self) {
        if self.deleted_at.is_none() {
            self.deleted_at = Some(shared_kernel::now());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn new_user(name: &str) -> Result<User, DomainError> {
        User::new(
            name,
            Some(Email::new("ana@example.com").unwrap()),
            Phone::new("+5514999999999").unwrap(),
            Document::new("52998224725").unwrap(),
            Channel::Email,
        )
    }

    fn without_email() -> User {
        User::new(
            "José",
            None,
            Phone::new("(14) 99999-9999").unwrap(),
            Document::new("52998224725").unwrap(),
            Channel::WhatsApp,
        )
        .unwrap()
    }

    #[test]
    fn a_new_user_is_unconfirmed_and_not_removed() {
        let user = new_user("Ana").unwrap();

        assert!(!user.is_confirmed());
        assert_eq!(user.deleted_at(), None);
        assert_eq!(user.name(), "Ana");
    }

    #[test]
    fn trims_the_name() {
        assert_eq!(new_user("  Ana Souza ").unwrap().name(), "Ana Souza");
    }

    #[test]
    fn rejects_an_empty_name() {
        assert!(matches!(
            new_user("   "),
            Err(DomainError::Invalid { field: "name", .. })
        ));
    }

    #[test]
    fn rename_rejects_an_empty_name_and_keeps_the_old_one() {
        let mut user = new_user("Ana").unwrap();

        assert!(user.rename(" ").is_err());
        assert_eq!(user.name(), "Ana");
    }

    #[test]
    fn confirm_keeps_the_first_confirmation() {
        let mut user = new_user("Ana").unwrap();
        let first = Utc::now();

        user.confirm(first, None);
        user.confirm(first + chrono::Duration::hours(1), None);

        assert_eq!(user.confirmed_at(), Some(first));
    }

    #[test]
    fn has_contact_compares_the_contact_of_its_own_kind() {
        let user = new_user("Ana").unwrap();

        assert!(user.has_contact(&Contact::parse("ana@example.com").unwrap()));
        assert!(user.has_contact(&Contact::parse("(14) 99999-9999").unwrap()));
        assert!(!user.has_contact(&Contact::parse("nova@example.com").unwrap()));
        assert!(!user.has_contact(&Contact::parse("(14) 97777-6666").unwrap()));
    }

    #[test]
    fn change_contact_replaces_only_the_email_or_only_the_phone() {
        let mut user = new_user("Ana").unwrap();

        user.change_contact(&Contact::parse("nova@example.com").unwrap());
        assert_eq!(user.email().unwrap().as_str(), "nova@example.com");
        assert_eq!(user.phone().as_str(), "+5514999999999");

        user.change_contact(&Contact::parse("(14) 97777-6666").unwrap());
        assert_eq!(user.email().unwrap().as_str(), "nova@example.com");
        assert_eq!(user.phone().as_str(), "+5514977776666");
        assert_eq!(user.document().as_str(), "52998224725");
    }

    #[test]
    fn remove_sets_deleted_at_once() {
        let mut user = new_user("Ana").unwrap();

        user.remove();
        let removed_at = user.deleted_at();
        user.remove();

        assert!(removed_at.is_some());
        assert_eq!(user.deleted_at(), removed_at);
    }

    #[test]
    fn restore_keeps_the_stored_id() {
        let user = new_user("Ana").unwrap();
        let restored = User::restore(UserRecord {
            id: user.id(),
            name: user.name().to_string(),
            email: user.email().cloned(),
            email_proven_at: None,
            phone: user.phone().clone(),
            phone_proven_at: None,
            document: user.document().clone(),
            confirmation_channel: Some(Channel::Email),
            confirmed_at: None,
            created_at: user.created_at(),
            deleted_at: None,
            replacements: Vec::new(),
        })
        .unwrap();

        assert_eq!(restored, user);
    }

    #[test]
    fn a_user_can_have_no_email() {
        let user = without_email();

        assert_eq!(user.email(), None);
        assert_eq!(user.phone().as_str(), "+5514999999999");
        assert!(!user.is_confirmed());
    }

    #[test]
    fn a_user_without_email_has_no_email_contact() {
        let user = without_email();

        assert!(!user.has_contact(&Contact::parse("jose@example.com").unwrap()));
        assert!(user.has_contact(&Contact::parse("(14) 99999-9999").unwrap()));
    }

    #[test]
    fn change_contact_adds_an_email_to_a_user_without_one() {
        let mut user = without_email();

        user.change_contact(&Contact::parse(" Jose@Example.com ").unwrap());

        assert_eq!(user.email().unwrap().as_str(), "jose@example.com");
        assert_eq!(user.phone().as_str(), "+5514999999999");
    }

    #[test]
    fn restore_keeps_a_missing_email() {
        let user = without_email();
        let restored = User::restore(UserRecord {
            id: user.id(),
            name: user.name().to_string(),
            email: None,
            email_proven_at: None,
            phone: user.phone().clone(),
            phone_proven_at: None,
            document: user.document().clone(),
            confirmation_channel: Some(Channel::WhatsApp),
            confirmed_at: None,
            created_at: user.created_at(),
            deleted_at: None,
            replacements: Vec::new(),
        })
        .unwrap();

        assert_eq!(restored, user);
    }

    #[test]
    fn ac15_confirming_an_email_code_proves_the_email() {
        let mut user = new_user("Ana").unwrap();
        let at = Utc::now();

        user.confirm(at, Some(Channel::Email));

        assert_eq!(user.email_proven_at(), Some(at));
    }

    #[test]
    fn ac11_confirming_a_whatsapp_code_leaves_the_email_unproven() {
        let mut user = new_user("Ana").unwrap();

        user.confirm(Utc::now(), Some(Channel::WhatsApp));

        assert!(user.is_confirmed());
        assert_eq!(user.email_proven_at(), None);
    }

    #[test]
    fn a_later_confirmation_proves_nothing() {
        let mut user = new_user("Ana").unwrap();

        user.confirm(Utc::now(), Some(Channel::WhatsApp));
        user.confirm(Utc::now(), Some(Channel::Email));

        assert_eq!(user.email_proven_at(), None);
    }

    #[test]
    fn ac15_changing_the_email_proves_it_and_changing_the_phone_keeps_the_proof() {
        let mut user = new_user("Ana").unwrap();
        user.confirm(Utc::now(), Some(Channel::WhatsApp));

        user.change_contact(&Contact::parse("(14) 97777-6666").unwrap());
        assert_eq!(user.email_proven_at(), None);

        user.change_contact(&Contact::parse("nova@example.com").unwrap());
        let proven_at = user.email_proven_at();
        assert!(proven_at.is_some());

        user.change_contact(&Contact::parse("(14) 96666-5555").unwrap());
        assert_eq!(user.email_proven_at(), proven_at);
    }

    #[test]
    fn a_new_user_keeps_the_channel_chosen_for_the_confirmation() {
        assert_eq!(
            without_email().confirmation_channel(),
            Some(Channel::WhatsApp)
        );
        assert_eq!(
            new_user("Ana").unwrap().confirmation_channel(),
            Some(Channel::Email)
        );
    }
    #[test]
    fn ac22_confirming_a_whatsapp_code_proves_the_phone() {
        let mut user = new_user("Ana").unwrap();
        let at = Utc::now();

        user.confirm(at, Some(Channel::WhatsApp));

        assert_eq!(user.phone_proven_at(), Some(at));
    }

    #[test]
    fn ac18_confirming_an_email_code_leaves_the_phone_unproven() {
        let mut user = new_user("Ana").unwrap();

        user.confirm(Utc::now(), Some(Channel::Email));

        assert!(user.is_confirmed());
        assert_eq!(user.phone_proven_at(), None);
    }

    #[test]
    fn an_event_without_the_channel_proves_no_phone() {
        let mut user = new_user("Ana").unwrap();

        user.confirm(Utc::now(), None);

        assert_eq!(user.phone_proven_at(), None);
    }

    #[test]
    fn ac22_changing_the_phone_proves_it_and_changing_the_email_keeps_the_proof() {
        let mut user = new_user("Ana").unwrap();
        user.confirm(Utc::now(), Some(Channel::Email));

        user.change_contact(&Contact::parse("nova@example.com").unwrap());
        assert_eq!(user.phone_proven_at(), None);

        user.change_contact(&Contact::parse("(14) 97777-6666").unwrap());
        let proven_at = user.phone_proven_at();
        assert!(proven_at.is_some());

        user.change_contact(&Contact::parse("outra@example.com").unwrap());
        assert_eq!(user.phone_proven_at(), proven_at);
    }

    #[test]
    fn a_contact_is_proven_only_when_its_own_proof_is_set() {
        let mut user = new_user("Ana").unwrap();
        let email = Contact::parse("ana@example.com").unwrap();
        let phone = Contact::parse("(14) 99999-9999").unwrap();
        assert!(!user.proves(&email));
        assert!(!user.proves(&phone));

        user.confirm(Utc::now(), Some(Channel::Email));
        assert!(user.proves(&email));
        assert!(!user.proves(&phone));

        user.change_contact(&phone);
        assert!(user.proves(&phone));
    }
}
