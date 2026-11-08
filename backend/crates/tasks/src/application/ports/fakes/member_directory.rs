use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::member_directory::{MemberDirectory, Person};

#[derive(Default)]
pub struct FakeMemberDirectory {
    people: Mutex<HashMap<(Uuid, Uuid), Person>>,
}

impl FakeMemberDirectory {
    pub fn add(&self, company_id: Uuid, user_id: Uuid, name: &str) {
        self.people.lock().unwrap().insert(
            (company_id, user_id),
            Person {
                name: Some(name.to_string()),
                member: true,
            },
        );
    }

    pub fn leave(&self, company_id: Uuid, user_id: Uuid) {
        if let Some(person) = self.people.lock().unwrap().get_mut(&(company_id, user_id)) {
            person.member = false;
        }
    }

    pub fn purge(&self, company_id: Uuid, user_id: Uuid) {
        if let Some(person) = self.people.lock().unwrap().get_mut(&(company_id, user_id)) {
            person.member = false;
            person.name = None;
        }
    }
}

#[async_trait]
impl MemberDirectory for FakeMemberDirectory {
    async fn members(
        &self,
        company_id: Uuid,
        user_ids: &[Uuid],
    ) -> Result<HashSet<Uuid>, UseCaseError> {
        let people = self.people.lock().unwrap();
        Ok(user_ids
            .iter()
            .filter(|id| {
                people
                    .get(&(company_id, **id))
                    .is_some_and(|person| person.member)
            })
            .copied()
            .collect())
    }

    async fn all(&self, company_id: Uuid) -> Result<Vec<(Uuid, String)>, UseCaseError> {
        let people = self.people.lock().unwrap();
        Ok(people
            .iter()
            .filter(|((company, _), person)| *company == company_id && person.member)
            .filter_map(|((_, id), person)| person.name.clone().map(|name| (*id, name)))
            .collect())
    }

    async fn people(
        &self,
        company_id: Uuid,
        user_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Person>, UseCaseError> {
        let people = self.people.lock().unwrap();
        Ok(user_ids
            .iter()
            .filter_map(|id| {
                people
                    .get(&(company_id, *id))
                    .map(|person| (*id, person.clone()))
            })
            .collect())
    }
}
