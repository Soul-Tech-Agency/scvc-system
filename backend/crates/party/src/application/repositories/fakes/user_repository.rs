use std::sync::Mutex;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::value_objects::{Document, Email, Phone};
use uuid::Uuid;

use crate::application::repositories::traits::user_repository::{
    Purge, TakenFields, UserRepository,
};
use crate::enterprise::entities::company::Company;
use crate::enterprise::entities::user::User;
use crate::enterprise::value_objects::contact::Contact;

#[derive(Default)]
pub struct FakeUserRepository {
    users: Mutex<Vec<User>>,
    actions: Mutex<Vec<ActionPerformed>>,
    events: Mutex<Vec<EventEnvelope>>,
    inbox: Mutex<Vec<InboxEntry>>,
    companies: Mutex<Vec<Company>>,
}

impl FakeUserRepository {
    pub fn with(users: Vec<User>) -> Self {
        Self {
            users: Mutex::new(users),
            ..Self::default()
        }
    }

    pub fn stored(&self, id: Uuid) -> Option<User> {
        self.users
            .lock()
            .unwrap()
            .iter()
            .find(|user| user.id() == id)
            .cloned()
    }

    pub fn actions(&self) -> Vec<ActionPerformed> {
        self.actions.lock().unwrap().clone()
    }

    pub fn events(&self) -> Vec<EventEnvelope> {
        self.events.lock().unwrap().clone()
    }

    pub fn inbox(&self) -> Vec<InboxEntry> {
        self.inbox.lock().unwrap().clone()
    }

    pub fn companies(&self) -> Vec<Company> {
        self.companies.lock().unwrap().clone()
    }

    pub fn contact_taken_by_another(&self, user_id: Uuid, contact: &Contact) -> bool {
        self.active()
            .iter()
            .any(|user| user.id() != user_id && keeps(user, contact))
    }

    pub fn change_contact(&self, user_id: Uuid, contact: &Contact) -> bool {
        let mut users = self.users.lock().unwrap();
        let Some(user) = users
            .iter_mut()
            .find(|user| user.id() == user_id && user.deleted_at().is_none())
        else {
            return false;
        };
        user.change_contact(contact);
        true
    }

    fn active(&self) -> Vec<User> {
        self.users
            .lock()
            .unwrap()
            .iter()
            .filter(|user| user.deleted_at().is_none())
            .cloned()
            .collect()
    }

    fn replace(&self, user: &User) -> Result<(), RepositoryError> {
        let mut users = self.users.lock().unwrap();
        let Some(index) = users
            .iter()
            .position(|stored| stored.id() == user.id() && stored.deleted_at().is_none())
        else {
            return Err(RepositoryError::Conflict("party.users".to_string()));
        };
        users[index] = user.clone();
        Ok(())
    }

    fn record(&self, action: &ActionPerformed, events: &[EventEnvelope]) {
        self.actions.lock().unwrap().push(action.clone());
        self.events.lock().unwrap().extend_from_slice(events);
    }
}

fn keeps(user: &User, contact: &Contact) -> bool {
    user.has_contact(contact) && (matches!(contact, Contact::Email(_)) || user.proves(contact))
}

fn collides(stored: &User, user: &User) -> bool {
    stored.id() == user.id()
        || (stored.deleted_at().is_none()
            && user.deleted_at().is_none()
            && ((user.email().is_some() && stored.email() == user.email())
                || (stored.phone() == user.phone() && stored.holds_phone())
                || (stored.document() == user.document()
                    && stored.is_confirmed()
                    && user.is_confirmed())))
}

#[async_trait]
impl UserRepository for FakeUserRepository {
    async fn find_by_id(&self, id: Uuid) -> Result<Option<User>, RepositoryError> {
        Ok(self.active().into_iter().find(|user| user.id() == id))
    }

    async fn find_by_contact(&self, contact: &Contact) -> Result<Option<User>, RepositoryError> {
        Ok(self
            .active()
            .into_iter()
            .filter(|user| user.has_contact(contact))
            .min_by_key(|user| {
                (
                    user.phone_proven_at().is_none(),
                    !user.holds_phone(),
                    user.created_at(),
                    user.id(),
                )
            }))
    }

    async fn list_by_document(&self, document: &Document) -> Result<Vec<User>, RepositoryError> {
        Ok(self
            .active()
            .into_iter()
            .filter(|user| user.document() == document)
            .collect())
    }

    async fn find_taken(
        &self,
        email: Option<&Email>,
        phone: &Phone,
        document: &Document,
    ) -> Result<TakenFields, RepositoryError> {
        let users = self.active();
        let held = |confirmed: bool| {
            users
                .iter()
                .any(|user| user.document() == document && user.is_confirmed() == confirmed)
        };
        Ok(TakenFields {
            email: email.is_some() && users.iter().any(|user| user.email() == email),
            phone: users
                .iter()
                .any(|user| user.phone() == phone && user.holds_phone()),
            document: held(true),
            pending_document: held(false),
        })
    }

    async fn list_unconfirmed(
        &self,
        created_before: DateTime<Utc>,
    ) -> Result<Vec<User>, RepositoryError> {
        Ok(self
            .active()
            .into_iter()
            .filter(|user| !user.is_confirmed() && user.created_at() < created_before)
            .collect())
    }

    async fn register(
        &self,
        user: &User,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError> {
        let mut users = self.users.lock().unwrap();
        if users.iter().any(|stored| collides(stored, user)) {
            return Err(RepositoryError::Conflict("party.users".to_string()));
        }
        users.push(user.clone());
        drop(users);
        self.record(action, events);
        Ok(())
    }

    async fn save(&self, user: &User, action: &ActionPerformed) -> Result<(), RepositoryError> {
        self.replace(user)?;
        self.record(action, &[]);
        Ok(())
    }

    async fn confirm(
        &self,
        user: &User,
        action: &ActionPerformed,
        inbox: &InboxEntry,
        purges: &[Purge],
    ) -> Result<bool, RepositoryError> {
        if self.inbox.lock().unwrap().contains(inbox) {
            return Ok(false);
        }
        let held = self.list_by_document(user.document()).await?;
        if !held
            .iter()
            .any(|stored| stored.id() == user.id() && !stored.is_confirmed())
        {
            self.inbox.lock().unwrap().push(*inbox);
            return Ok(false);
        }
        let mut others: Vec<Uuid> = held
            .iter()
            .filter(|stored| stored.id() != user.id())
            .map(User::id)
            .collect();
        let mut purged: Vec<Uuid> = purges.iter().map(|purge| purge.user_id).collect();
        others.sort();
        purged.sort();
        if others != purged || held.iter().any(User::is_confirmed) {
            return Err(RepositoryError::Conflict("party.users".to_string()));
        }
        let phone = Contact::Phone(user.phone().clone());
        if user.proves(&phone) && self.contact_taken_by_another(user.id(), &phone) {
            return Err(RepositoryError::Conflict("party.users".to_string()));
        }
        self.inbox.lock().unwrap().push(*inbox);
        self.replace(user)?;
        self.users
            .lock()
            .unwrap()
            .retain(|stored| !purged.contains(&stored.id()));
        self.record(action, &[]);
        for purge in purges {
            self.record(&purge.action, &purge.events);
        }
        Ok(true)
    }

    async fn record_inbox(&self, inbox: &InboxEntry) -> Result<(), RepositoryError> {
        let mut entries = self.inbox.lock().unwrap();
        if !entries.contains(inbox) {
            entries.push(*inbox);
        }
        Ok(())
    }

    async fn remove(
        &self,
        user: &User,
        companies: &[Company],
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError> {
        self.replace(user)?;
        self.companies.lock().unwrap().extend_from_slice(companies);
        self.record(action, events);
        Ok(())
    }

    async fn purge(
        &self,
        user: &User,
        companies: &[Company],
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError> {
        let mut users = self.users.lock().unwrap();
        let before = users.len();
        users.retain(|stored| stored.id() != user.id() || stored.deleted_at().is_some());
        if users.len() == before {
            return Err(RepositoryError::Conflict("party.users".to_string()));
        }
        drop(users);
        self.companies.lock().unwrap().extend_from_slice(companies);
        self.record(action, events);
        Ok(())
    }

    async fn purge_unconfirmed(
        &self,
        user: &User,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<bool, RepositoryError> {
        let mut users = self.users.lock().unwrap();
        let before = users.len();
        users.retain(|stored| stored.id() != user.id() || stored.is_confirmed());
        if users.len() == before {
            return Ok(false);
        }
        drop(users);
        self.record(action, events);
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{
        ana, anonymous, bruno, confirmed_user, unconfirmed_user, unconfirmed_user_without_email,
    };

    fn action(user: &User) -> ActionPerformed {
        ActionPerformed::new(&anonymous(), "party.user.test", "user", user.id())
    }

    #[tokio::test]
    async fn each_contact_is_unique_among_the_users_not_removed() {
        let repository = FakeUserRepository::with(vec![ana()]);
        let same_email =
            confirmed_user("Outra", "ana@example.com", "+5514900000001", "11144477735");
        let same_phone = confirmed_user(
            "Outra",
            "outra@example.com",
            "+5514999999999",
            "11144477735",
        );
        let same_document = confirmed_user(
            "Outra",
            "outra@example.com",
            "+5514900000001",
            "52998224725",
        );

        for user in [same_email, same_phone, same_document] {
            assert!(matches!(
                repository.register(&user, &action(&user), &[]).await,
                Err(RepositoryError::Conflict(_))
            ));
        }
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn users_without_email_do_not_collide_on_it() {
        let repository = FakeUserRepository::default();
        let first = unconfirmed_user_without_email("José", "+5514999999999", "52998224725");
        let second = unconfirmed_user_without_email("Maria", "+5514988888888", "11144477735");

        for user in [&first, &second] {
            repository.register(user, &action(user), &[]).await.unwrap();
        }

        assert_eq!(repository.actions().len(), 2);
    }

    #[tokio::test]
    async fn a_removed_user_frees_the_contacts() {
        let mut gone = ana();
        gone.remove();
        let repository = FakeUserRepository::with(vec![gone]);
        let again = ana();

        assert!(
            repository
                .register(&again, &action(&again), &[])
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn confirm_does_not_touch_a_user_already_confirmed() {
        let user = ana();
        let repository = FakeUserRepository::with(vec![user.clone()]);
        let entry = InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber: "party.UserConfirmed",
        };

        let confirmed = repository
            .confirm(&user, &action(&user), &entry, &[])
            .await
            .unwrap();

        assert!(!confirmed);
        assert_eq!(repository.inbox(), [entry]);
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn ac9b_confirm_refuses_when_the_pending_users_changed() {
        let pedro = unconfirmed_user_without_email("Pedro", "+5514988888888", "52998224725");
        let late = unconfirmed_user_without_email("Pedro", "+5514977777777", "52998224725");
        let mut jose = unconfirmed_user_without_email("José", "+5514999999999", "52998224725");
        let repository = FakeUserRepository::with(vec![pedro.clone(), jose.clone(), late]);
        jose.confirm(Utc::now(), None);
        let purge = Purge {
            user_id: pedro.id(),
            action: action(&pedro),
            events: vec![],
        };
        let entry = InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber: "party.UserConfirmed",
        };

        let result = repository
            .confirm(&jose, &action(&jose), &entry, &[purge])
            .await;

        assert!(matches!(result, Err(RepositoryError::Conflict(_))));
        assert_eq!(repository.stored(pedro.id()), Some(pedro));
        assert!(!repository.stored(jose.id()).unwrap().is_confirmed());
        assert!(repository.inbox().is_empty());
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn confirm_with_a_repeated_entry_is_a_no_op() {
        let mut user = unconfirmed_user("Ana", "ana@example.com", "+5514999999999", "52998224725");
        let repository = FakeUserRepository::with(vec![user.clone()]);
        user.confirm(Utc::now(), None);
        let entry = InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber: "party.UserConfirmed",
        };

        assert!(
            repository
                .confirm(&user, &action(&user), &entry, &[])
                .await
                .unwrap()
        );
        assert!(
            !repository
                .confirm(&user, &action(&user), &entry, &[])
                .await
                .unwrap()
        );
        assert_eq!(repository.actions().len(), 1);
    }

    #[tokio::test]
    async fn writing_a_user_that_is_gone_is_a_conflict() {
        let user = bruno();
        let repository = FakeUserRepository::default();

        assert!(matches!(
            repository.save(&user, &action(&user)).await,
            Err(RepositoryError::Conflict(_))
        ));
        assert!(matches!(
            repository.remove(&user, &[], &action(&user), &[]).await,
            Err(RepositoryError::Conflict(_))
        ));
        assert!(matches!(
            repository.purge(&user, &[], &action(&user), &[]).await,
            Err(RepositoryError::Conflict(_))
        ));
    }
}
