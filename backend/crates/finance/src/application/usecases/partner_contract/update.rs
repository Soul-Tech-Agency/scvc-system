use chrono::NaiveDate;
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    PartnerContractView, UPDATE, changed, check_version, ensure_number_free, find_contract,
    is_conflict_on, number_in_use, require_member, view_one,
};
use crate::application::usecases::{Labels, Ports, Repositories, require_partner};
use crate::enterprise::value_objects::contract_number::ContractNumber;

pub struct UpdatePartnerContractRequest {
    pub id: Uuid,
    pub version: i64,
    pub number: Option<Option<String>>,
    pub buyer_id: Option<Uuid>,
    pub quantity: Option<i64>,
    pub price_per_sack: Option<i64>,
    pub delivery_from: Option<NaiveDate>,
    pub delivery_until: Option<NaiveDate>,
    pub notes: Option<Option<String>>,
}

pub struct UpdatePartnerContractResponse {
    pub data: PartnerContractView,
    pub labels: Labels,
}

pub struct UpdatePartnerContractUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl UpdatePartnerContractUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdatePartnerContractRequest,
    ) -> Result<UpdatePartnerContractResponse, UseCaseError> {
        require_member(actor, UPDATE)?;
        request
            .price_per_sack
            .map(|price| capped_money("price_per_sack", price))
            .transpose()?;

        let stored = find_contract(&self.repositories, actor.company_id(), request.id).await?;
        check_version(&stored, request.version)?;
        let mut contract = stored.clone();
        let number = match request.number {
            Some(Some(typed)) => Some(ContractNumber::new(&typed)?),
            Some(None) => return Err(ContractNumber::missing().into()),
            None => None,
        };
        if let Some(buyer_id) = request.buyer_id {
            contract.set_buyer(buyer_id)?;
        }
        if let Some(quantity) = request.quantity {
            contract.set_quantity(quantity)?;
        }
        if let Some(price) = request.price_per_sack {
            contract.set_price(price)?;
        }
        if request.delivery_from.is_some() || request.delivery_until.is_some() {
            contract.set_delivery(
                request.delivery_from.unwrap_or(stored.delivery_from()),
                request.delivery_until.unwrap_or(stored.delivery_until()),
            )?;
        }
        if let Some(notes) = request.notes {
            contract.set_notes(notes.as_deref())?;
        }
        if contract.buyer_id() != stored.buyer_id() {
            require_partner(&self.ports, actor.company_id(), contract.buyer_id()).await?;
        }
        if let Some(number) = number
            && number != *stored.number()
        {
            ensure_number_free(
                &self.repositories,
                actor.company_id(),
                &number,
                Some(contract.id()),
            )
            .await?;
            contract.set_number(number);
        }

        if contract != stored
            && let Err(error) = self
                .repositories
                .unit_of_work
                .commit(changed(
                    actor,
                    "finance.partner_contract.update",
                    &stored,
                    &contract,
                ))
                .await
        {
            if is_conflict_on(&error, "partner_contracts_number_key") {
                return Err(number_in_use(contract.number()));
            }
            return Err(error.into());
        }
        let current = find_contract(&self.repositories, actor.company_id(), request.id).await?;
        let (data, labels) =
            view_one(&self.repositories, &self.ports, actor.company_id(), current).await?;
        Ok(UpdatePartnerContractResponse { data, labels })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::{DomainError, RepositoryError};

    use super::*;
    use crate::application::usecases::fixtures::{Kit, date, sacks};
    use crate::application::usecases::partner_contract::fixtures::{
        link, ready, registered, shareholders, stored, year,
    };
    use crate::enterprise::entities::partner_contract::PartnerContract;

    fn usecase(kit: &Kit) -> UpdatePartnerContractUseCase {
        UpdatePartnerContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
    }

    fn request(contract: &PartnerContract) -> UpdatePartnerContractRequest {
        UpdatePartnerContractRequest {
            id: contract.id(),
            version: contract.version(),
            number: None,
            buyer_id: None,
            quantity: None,
            price_per_sack: None,
            delivery_from: None,
            delivery_until: None,
            notes: None,
        }
    }

    #[tokio::test]
    async fn changes_the_terms_below_delivered_too_and_audits_both_buyers() {
        let kit = ready();
        let contract = registered(&kit).await;
        let withdrawal = kit.withdrawal(600, "2026-03-10T12:00:00Z");
        link(&kit, &withdrawal, &contract);
        let mut change = request(&contract);
        change.buyer_id = Some(kit.supplier);
        change.quantity = Some(sacks(500));
        change.price_per_sack = Some(14_000);
        change.delivery_until = Some(date("2026-06-30"));
        change.notes = Some(None);

        let response = usecase(&kit)
            .handle(&kit.member(&["partner_contract:update"]), change)
            .await
            .unwrap();

        let updated = &response.data.contract;
        assert_eq!(updated.buyer_id(), kit.supplier);
        assert_eq!(updated.quantity(), sacks(500));
        assert_eq!(updated.price_per_sack(), 14_000);
        assert_eq!(updated.delivery_until(), date("2026-06-30"));
        assert_eq!(updated.notes(), None);
        assert_eq!(updated.version(), 1);
        assert_eq!(response.data.over_delivered(), sacks(100));
        let action = kit.store.actions().pop().unwrap();
        assert_eq!(action.action, "finance.partner_contract.update");
        for partner in [kit.producer, kit.buyer, kit.supplier] {
            assert!(action.subject_ids.contains(&partner));
        }
        assert_eq!(
            action.read_permission.as_deref(),
            Some("partner_contract:read")
        );
    }

    #[tokio::test]
    async fn the_seller_leaving_the_shareholders_does_not_block_an_update() {
        let kit = ready();
        let contract = registered(&kit).await;
        shareholders(&kit, &[]);
        let mut change = request(&contract);
        change.quantity = Some(sacks(900));

        assert!(usecase(&kit).handle(&kit.owner(), change).await.is_ok());
    }

    #[tokio::test]
    async fn nothing_changed_writes_nothing() {
        let kit = ready();
        let contract = registered(&kit).await;
        let mut same = request(&contract);
        same.quantity = Some(contract.quantity());
        same.number = Some(Some(format!(" 001/{} ", year())));

        usecase(&kit).handle(&kit.owner(), same).await.unwrap();

        assert_eq!(kit.store.commits(), 1);
    }

    #[tokio::test]
    async fn a_stale_version_conflicts_and_a_closed_contract_keeps_its_terms_but_takes_a_number() {
        let kit = ready();
        let contract = registered(&kit).await;
        let mut stale = request(&contract);
        stale.version = 7;
        stale.quantity = Some(1);
        assert!(matches!(
            usecase(&kit).handle(&kit.owner(), stale).await,
            Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
        ));

        kit.store.seed(|state| {
            for stored in &mut state.partner_contracts {
                stored.close(uuid::Uuid::now_v7());
            }
        });
        let mut terms = request(&contract);
        terms.price_per_sack = Some(1);
        assert!(matches!(
            usecase(&kit).handle(&kit.owner(), terms).await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "partner_contract_closed",
                ..
            }))
        ));
        let mut renumber = request(&contract);
        renumber.number = Some(Some("CT-1".to_string()));
        usecase(&kit).handle(&kit.owner(), renumber).await.unwrap();
        assert_eq!(stored(&kit, contract.id()).number().as_str(), "CT-1");
    }

    #[tokio::test]
    async fn the_seller_cannot_be_the_buyer_a_null_number_is_invalid_and_a_taken_number_conflicts()
    {
        let kit = ready();
        let contract = registered(&kit).await;
        let other = registered(&kit).await;
        let mut self_sale = request(&contract);
        self_sale.buyer_id = Some(kit.producer);
        let mut no_number = request(&contract);
        no_number.number = Some(None);
        let mut taken = request(&contract);
        taken.number = Some(Some(other.number().as_str().to_string()));
        let mut stranger = request(&contract);
        stranger.buyer_id = Some(Kit::new().buyer);

        assert!(matches!(
            usecase(&kit).handle(&kit.owner(), self_sale).await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "buyer_id",
                ..
            }))
        ));
        assert!(matches!(
            usecase(&kit).handle(&kit.owner(), no_number).await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "number",
                ..
            }))
        ));
        assert!(matches!(
            usecase(&kit).handle(&kit.owner(), taken).await,
            Err(UseCaseError::Conflict {
                code: "partner_contract_number_in_use",
                ..
            })
        ));
        assert!(matches!(
            usecase(&kit).handle(&kit.owner(), stranger).await,
            Err(UseCaseError::NotFound("partner"))
        ));
    }

    #[tokio::test]
    async fn needs_partner_contract_update() {
        let kit = ready();
        let contract = registered(&kit).await;

        assert!(matches!(
            usecase(&kit)
                .handle(
                    &kit.member(&[
                        "partner_contract:create",
                        "partner_contract:read",
                        "contract:update"
                    ]),
                    request(&contract)
                )
                .await,
            Err(UseCaseError::Forbidden("partner_contract:update"))
        ));
    }

    #[tokio::test]
    async fn an_integration_key_with_the_permission_can_update() {
        let kit = ready();
        let contract = registered(&kit).await;
        let key = crate::application::usecases::partner_contract::fixtures::key(
            &kit,
            &["partner_contract:update"],
        );

        usecase(&kit)
            .handle(
                &key,
                UpdatePartnerContractRequest {
                    notes: Some(Some("Entrega em duas cargas".to_string())),
                    ..request(&contract)
                },
            )
            .await
            .unwrap();

        assert_eq!(
            stored(&kit, contract.id()).notes(),
            Some("Entrega em duas cargas")
        );
    }
}
