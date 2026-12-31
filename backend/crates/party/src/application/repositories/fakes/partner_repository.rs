use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::events::{ActionPerformed, EventEnvelope};
use shared_kernel::idempotency::{Attempt, CLAIMED, Stored};
use shared_kernel::value_objects::{Document, PartnerType};
use shared_kernel::{Page, PageRequest, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::paginate;
use crate::application::ports::partner_purge_guard::PartnerPurgeGuard;
use crate::application::repositories::traits::partner_repository::{
    PartnerFilter, PartnerName, PartnerRepository,
};
use crate::enterprise::entities::partner::Partner;

fn shares_a_document(stored: &Partner, other: &Partner) -> bool {
    stored.company_id() == other.company_id()
        && stored.deleted_at().is_none()
        && other.deleted_at().is_none()
        && stored.document().is_some()
        && stored.document() == other.document()
}

#[derive(Default)]
pub struct FakePartnerRepository {
    partners: Mutex<Vec<Partner>>,
    actions: Mutex<Vec<ActionPerformed>>,
    events: Mutex<Vec<EventEnvelope>>,
    attempts: Mutex<Vec<(Attempt, Uuid)>>,
}

impl FakePartnerRepository {
    pub fn with(partners: Vec<Partner>) -> Self {
        Self {
            partners: Mutex::new(partners),
            ..Self::default()
        }
    }

    pub fn stored(&self, id: Uuid) -> Option<Partner> {
        self.all().into_iter().find(|partner| partner.id() == id)
    }

    pub fn actions(&self) -> Vec<ActionPerformed> {
        self.actions.lock().unwrap().clone()
    }

    pub fn events(&self) -> Vec<EventEnvelope> {
        self.events.lock().unwrap().clone()
    }

    fn all(&self) -> Vec<Partner> {
        self.partners.lock().unwrap().clone()
    }

    fn record(&self, action: &ActionPerformed, events: &[EventEnvelope]) {
        self.actions.lock().unwrap().push(action.clone());
        self.events.lock().unwrap().extend_from_slice(events);
    }
}

#[async_trait]
impl PartnerRepository for FakePartnerRepository {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Partner>, RepositoryError> {
        Ok(self
            .find_any(company_id, id)
            .await?
            .filter(|partner| partner.deleted_at().is_none()))
    }

    async fn find_any(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Partner>, RepositoryError> {
        Ok(self
            .all()
            .into_iter()
            .find(|partner| partner.company_id() == company_id && partner.id() == id))
    }

    async fn names(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<PartnerName>, RepositoryError> {
        Ok(self
            .all()
            .into_iter()
            .filter(|partner| partner.company_id() == company_id && ids.contains(&partner.id()))
            .map(|partner| PartnerName {
                id: partner.id(),
                name: partner.name().to_string(),
                removed: partner.deleted_at().is_some(),
            })
            .collect())
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &PartnerFilter,
        page: &PageRequest,
    ) -> Result<Page<Partner>, RepositoryError> {
        let mut partners: Vec<Partner> = self
            .all()
            .into_iter()
            .filter(|partner| partner.company_id() == company_id && partner.deleted_at().is_none())
            .filter(|partner| {
                filter
                    .partner_type
                    .is_none_or(|partner_type| partner.types().contains(&partner_type))
            })
            .filter(|partner| {
                filter.search.as_ref().is_none_or(|search| {
                    partner
                        .normalized_name()
                        .as_str()
                        .contains(search.name.as_str())
                        || search.document.as_deref().is_some_and(|document| {
                            partner
                                .document()
                                .is_some_and(|stored| stored.as_str().starts_with(document))
                        })
                        || search.phone.as_deref().is_some_and(|digits| {
                            partner.phones().as_slice().iter().any(|phone| {
                                let number = &phone.phone().as_str()[1..];
                                number.starts_with(digits)
                                    || number.starts_with(&format!("55{digits}"))
                            })
                        })
                })
            })
            .filter(|partner| {
                filter
                    .incomplete
                    .is_none_or(|incomplete| partner.incomplete() == incomplete)
            })
            .filter(|partner| {
                filter.without_employees.as_ref().is_none_or(|former| {
                    !partner.types().contains(&PartnerType::Employee)
                        && !former.contains(&partner.id())
                })
            })
            .collect();
        partners.sort_by_key(|partner| std::cmp::Reverse((partner.created_at(), partner.id())));
        Ok(paginate(partners, page))
    }

    async fn document_taken(
        &self,
        company_id: Uuid,
        document: &Document,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        Ok(self.all().iter().any(|partner| {
            partner.company_id() == company_id
                && partner.deleted_at().is_none()
                && partner.document() == Some(document)
                && Some(partner.id()) != except
        }))
    }

    async fn register(
        &self,
        partner: &Partner,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut partners = self.partners.lock().unwrap();
        if partners
            .iter()
            .any(|stored| stored.id() == partner.id() || shares_a_document(stored, partner))
        {
            return Err(RepositoryError::Conflict("party.partners".to_string()));
        }
        partners.push(partner.clone());
        drop(partners);
        self.record(action, &[]);
        Ok(())
    }

    async fn register_attempt(
        &self,
        partner: &Partner,
        action: &ActionPerformed,
        attempt: &Attempt,
    ) -> Result<(), RepositoryError> {
        if self.find_attempt(attempt).await?.is_some() {
            return Err(RepositoryError::Conflict(CLAIMED.to_string()));
        }
        self.register(partner, action).await?;
        self.attempts
            .lock()
            .unwrap()
            .push((attempt.clone(), partner.id()));
        Ok(())
    }

    async fn find_attempt(&self, attempt: &Attempt) -> Result<Option<Stored>, RepositoryError> {
        Ok(self
            .attempts
            .lock()
            .unwrap()
            .iter()
            .find(|(saved, _)| {
                (saved.company_id, saved.caller_id, saved.key)
                    == (attempt.company_id, attempt.caller_id, attempt.key)
            })
            .map(|(saved, record_id)| Stored {
                request_hash: saved.request_hash.clone(),
                record_id: *record_id,
            }))
    }

    async fn save(
        &self,
        partner: &Partner,
        read_document: Option<&Document>,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut partners = self.partners.lock().unwrap();
        let Some(index) = partners.iter().position(|stored| {
            stored.id() == partner.id()
                && stored.company_id() == partner.company_id()
                && stored.deleted_at().is_none()
                && stored.document() == read_document
        }) else {
            return Err(RepositoryError::Conflict("party.partners".to_string()));
        };
        if partners
            .iter()
            .any(|stored| stored.id() != partner.id() && shares_a_document(stored, partner))
        {
            return Err(RepositoryError::Conflict(
                "party.partners_company_document_key".to_string(),
            ));
        }
        partners[index] = partner.clone();
        drop(partners);
        self.record(action, &[]);
        Ok(())
    }

    async fn update(
        &self,
        previous: &Partner,
        partner: &Partner,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        if self.stored(partner.id()).as_ref() != Some(previous) {
            return Err(RepositoryError::Conflict("party.partners".to_string()));
        }
        self.save(partner, previous.document(), action).await
    }

    async fn purge(
        &self,
        partner: &Partner,
        action: &ActionPerformed,
        events: &[EventEnvelope],
        guard: &PartnerPurgeGuard,
    ) -> Result<(), UseCaseError> {
        guard.check(partner.company_id(), partner.id()).await?;
        let mut partners = self.partners.lock().unwrap();
        let before = partners.len();
        partners.retain(|stored| {
            stored.id() != partner.id() || stored.company_id() != partner.company_id()
        });
        if partners.len() == before {
            return Err(RepositoryError::Conflict("party.partners".to_string()).into());
        }
        drop(partners);
        self.record(action, events);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{anonymous, nothing_open, partner};

    fn action(partner: &Partner) -> ActionPerformed {
        ActionPerformed::new(&anonymous(), "party.partner.test", "partner", partner.id())
    }

    #[tokio::test]
    async fn the_document_is_unique_within_the_company_among_partners_not_removed() {
        let company_id = Uuid::now_v7();
        let first = partner(company_id, "João", "52998224725");
        let twin = partner(company_id, "Outro", "52998224725");
        let elsewhere = partner(Uuid::now_v7(), "Outro", "52998224725");
        let repository = FakePartnerRepository::default();
        repository.register(&first, &action(&first)).await.unwrap();

        assert!(matches!(
            repository.register(&twin, &action(&twin)).await,
            Err(RepositoryError::Conflict(_))
        ));
        assert!(
            repository
                .register(&elsewhere, &action(&elsewhere))
                .await
                .is_ok()
        );

        let mut removed = first.clone();
        removed.remove();
        repository
            .save(&removed, removed.document(), &action(&removed))
            .await
            .unwrap();
        assert!(repository.register(&twin, &action(&twin)).await.is_ok());
    }

    #[tokio::test]
    async fn save_refuses_the_document_of_another_active_partner() {
        let company_id = Uuid::now_v7();
        let first = partner(company_id, "João", "52998224725");
        let mut second = partner(company_id, "Maria", "11144477735");
        let repository = FakePartnerRepository::with(vec![first.clone(), second.clone()]);
        let read = second.document().cloned();
        second
            .change_document(first.document().cloned(), None)
            .unwrap();

        assert!(matches!(
            repository
                .save(&second, read.as_ref(), &action(&second))
                .await,
            Err(RepositoryError::Conflict(_))
        ));
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn save_and_purge_stay_inside_the_company() {
        let existing = partner(Uuid::now_v7(), "João", "52998224725");
        let repository = FakePartnerRepository::with(vec![existing.clone()]);
        let mut moved = existing.clone();
        moved.rename("Outro nome").unwrap();
        let foreign = partner(Uuid::now_v7(), "Fora", "11144477735");

        assert!(matches!(
            repository
                .save(&foreign, foreign.document(), &action(&foreign))
                .await,
            Err(RepositoryError::Conflict(_))
        ));
        assert!(matches!(
            repository
                .purge(&foreign, &action(&foreign), &[], &nothing_open())
                .await,
            Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
        ));
        assert!(repository.stored(existing.id()).is_some());
        assert!(
            repository
                .save(&moved, moved.document(), &action(&moved))
                .await
                .is_ok()
        );
    }
}
