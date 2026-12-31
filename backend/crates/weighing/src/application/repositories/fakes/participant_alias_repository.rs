use async_trait::async_trait;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::value_objects::PartnerType;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::paginate;
use super::store::FakeStore;
use crate::application::repositories::traits::participant_alias_repository::{
    ParticipantAliasFilter, ParticipantAliasRepository,
};
use crate::enterprise::entities::participant_alias::ParticipantAlias;
use crate::enterprise::value_objects::normalized_name::NormalizedName;
use crate::enterprise::value_objects::participant_link::ParticipantLink;

#[async_trait]
impl ParticipantAliasRepository for FakeStore {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ParticipantAlias>, RepositoryError> {
        Ok(self
            .participant_alias(id)
            .filter(|alias| alias.company_id() == company_id))
    }

    async fn find_scale_alias(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ParticipantAlias>, RepositoryError> {
        Ok(ParticipantAliasRepository::find_by_id(self, company_id, id)
            .await?
            .filter(|alias| !self.is_manual_scale(alias.scale_id())))
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<ParticipantAlias>, RepositoryError> {
        Ok(self
            .participant_aliases()
            .into_iter()
            .filter(|alias| alias.company_id() == company_id && ids.contains(&alias.id()))
            .collect())
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &ParticipantAliasFilter,
        page: &PageRequest,
    ) -> Result<Page<ParticipantAlias>, RepositoryError> {
        let mut aliases: Vec<ParticipantAlias> = self
            .participant_aliases()
            .into_iter()
            .filter(|alias| alias.company_id() == company_id)
            .filter(|alias| !self.is_manual_scale(alias.scale_id()))
            .filter(|alias| filter.scale_id.is_none_or(|id| alias.scale_id() == id))
            .filter(|alias| {
                filter
                    .partner_type
                    .is_none_or(|partner_type| alias.partner_type() == partner_type)
            })
            .filter(|alias| {
                filter
                    .linked
                    .is_none_or(|linked| alias.link().is_linked() == linked)
            })
            .filter(|alias| {
                filter
                    .partner_id
                    .is_none_or(|id| alias.partner_id() == Some(id))
            })
            .filter(|alias| {
                filter.search.as_ref().is_none_or(|search| {
                    alias.normalized_name().as_str().contains(search.as_str())
                        || NormalizedName::new(alias.external_id())
                            .as_str()
                            .contains(search.as_str())
                })
            })
            .collect();
        aliases.sort_by_key(|alias| {
            std::cmp::Reverse((
                alias.partner_type() == PartnerType::Producer,
                alias.created_at(),
                alias.id(),
            ))
        });
        Ok(paginate(aliases, page))
    }

    async fn save(
        &self,
        alias: &ParticipantAlias,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut aliases = self.participant_aliases.lock().unwrap();
        let Some(index) = aliases.iter().position(|stored| {
            stored.id() == alias.id() && stored.company_id() == alias.company_id()
        }) else {
            return Err(RepositoryError::Conflict(
                "weighing.participant_aliases".to_string(),
            ));
        };
        aliases[index] = alias.clone();
        drop(aliases);
        self.record(action, &[]);
        Ok(())
    }

    async fn count_linked(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
    ) -> Result<i64, RepositoryError> {
        Ok(self
            .participant_aliases()
            .iter()
            .filter(|alias| {
                alias.company_id() == company_id && alias.partner_id() == Some(partner_id)
            })
            .count() as i64)
    }

    async fn unlink_partner(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        if !self.first_entry(inbox) {
            return Ok(false);
        }
        for alias in self.participant_aliases.lock().unwrap().iter_mut() {
            if alias.company_id() == company_id && alias.partner_id() == Some(partner_id) {
                alias.relink(ParticipantLink::Unlinked).unwrap();
            }
        }
        self.record(action, &[]);
        Ok(true)
    }

    async fn record_inbox(&self, inbox: &InboxEntry) -> Result<(), RepositoryError> {
        self.first_entry(inbox);
        Ok(())
    }
}
