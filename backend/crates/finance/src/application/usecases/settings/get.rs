use shared_kernel::{Actor, UseCaseError};

use super::{Shareholder, shareholders};
use crate::application::usecases::{Ports, Repositories};
use crate::enterprise::entities::settings::Settings;

pub struct GetSettingsRequest;

pub struct GetSettingsResponse {
    pub data: Settings,
    pub shareholders: Vec<Shareholder>,
}

pub struct GetSettingsUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl GetSettingsUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        _request: GetSettingsRequest,
    ) -> Result<GetSettingsResponse, UseCaseError> {
        let settings = self.repositories.settings.get(actor.company_id()).await?;
        let shareholders = shareholders(&self.ports, actor, &settings).await?;
        Ok(GetSettingsResponse {
            data: settings,
            shareholders,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use uuid::Uuid;

    use super::*;
    use crate::application::usecases::fixtures::Kit;

    #[tokio::test]
    async fn any_member_reads_the_defaults_before_anything_is_set() {
        let kit = Kit::new();

        let settings = GetSettingsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.member(&[]), GetSettingsRequest)
            .await
            .unwrap()
            .data;

        assert_eq!(settings.company_id(), kit.company_id);
        assert_eq!(settings.withdrawal_markup_per_sack(), 1_000);
        assert_eq!(settings.drying_cleaning_fee_per_sack(), None);
    }

    #[tokio::test]
    async fn reads_the_settings_of_the_active_company_only() {
        let kit = Kit::new();
        let other = Kit::new();
        other.settings(Some(500));

        let settings = GetSettingsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), GetSettingsRequest)
            .await
            .unwrap()
            .data;

        assert_eq!(settings.drying_cleaning_fee_per_sack(), None);
    }

    async fn names_seen_by(kit: &Kit, actor: &Actor) -> Vec<(Uuid, Option<String>)> {
        GetSettingsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(actor, GetSettingsRequest)
            .await
            .unwrap()
            .shareholders
            .into_iter()
            .map(|shareholder| (shareholder.partner_id, shareholder.partner_name))
            .collect()
    }

    #[tokio::test]
    async fn the_shareholders_names_show_only_with_partner_or_receiving_capacity_read() {
        let kit = Kit::new();
        let marco = Uuid::now_v7();
        let carlito = Uuid::now_v7();
        kit.partners.set(kit.company_id, marco, "Marco");
        kit.partners.set(kit.company_id, carlito, "Carlito");
        let mut settings = Settings::defaults(kit.company_id);
        settings.set_shareholders(vec![marco, carlito]);
        kit.store.seed(|state| state.settings.push(settings));
        let named = vec![
            (carlito, Some("Carlito".to_string())),
            (marco, Some("Marco".to_string())),
        ];
        let integration = |granted: &str| {
            Actor::integration(
                None,
                Uuid::now_v7(),
                kit.company_id,
                BTreeSet::from([granted.to_string()]),
            )
        };

        assert_eq!(names_seen_by(&kit, &kit.owner()).await, named);
        assert_eq!(
            names_seen_by(&kit, &kit.member(&["partner:read"])).await,
            named
        );
        assert_eq!(
            names_seen_by(&kit, &kit.member(&["receiving_capacity:read"])).await,
            named
        );
        assert_eq!(
            names_seen_by(&kit, &integration("partner:read")).await,
            named
        );
        let mut hidden = vec![(marco, None), (carlito, None)];
        hidden.sort();
        assert_eq!(
            names_seen_by(&kit, &kit.member(&["withdrawal:read"])).await,
            hidden
        );
        assert_eq!(
            names_seen_by(&kit, &integration("withdrawal:read")).await,
            hidden
        );
    }

    #[tokio::test]
    async fn the_partner_directory_is_not_asked_for_names_without_the_permission() {
        let kit = Kit::new();
        let marco = Uuid::now_v7();
        kit.partners.set(kit.company_id, marco, "Marco");
        let mut settings = Settings::defaults(kit.company_id);
        settings.set_shareholders(vec![marco]);
        kit.store.seed(|state| state.settings.push(settings));
        let integration = |granted: &str| {
            Actor::integration(
                None,
                Uuid::now_v7(),
                kit.company_id,
                BTreeSet::from([granted.to_string()]),
            )
        };

        assert_eq!(
            names_seen_by(&kit, &kit.member(&["title:read"])).await,
            vec![(marco, None)]
        );
        assert_eq!(
            names_seen_by(&kit, &integration("title:read")).await,
            vec![(marco, None)]
        );
        assert_eq!(kit.partners.name_lookups(), 0);
        assert_eq!(
            names_seen_by(&kit, &integration("receiving_capacity:read")).await,
            vec![(marco, Some("Marco".to_string()))]
        );
        assert_eq!(kit.partners.name_lookups(), 1);
    }
}
