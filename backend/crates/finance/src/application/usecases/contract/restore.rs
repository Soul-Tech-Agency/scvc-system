use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::figures::{ContractView, owe, view};
use super::{contract_json, detail_label_ids, find_even_removed, kind_name};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::{
    Labels, Ports, Repositories, conflict, load_labels, require_partners, rule,
};
use crate::enterprise::entities::contract::Contract;

const PARTNER_REMOVED: &str = "O cadastro de um parceiro deste contrato foi removido, por isso o contrato não pode voltar. Cadastre o parceiro de novo, se precisar, e digite o contrato outra vez.";

pub struct RestoreContractRequest {
    pub id: Uuid,
    pub version: i64,
}

pub struct RestoreContractResponse {
    pub data: ContractView,
    pub labels: Labels,
}

/// Brings a contract removed by mistake back as it was, without what left with it: its links, its
/// barter and its broker (#162).
pub struct RestoreContractUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl RestoreContractUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RestoreContractRequest,
    ) -> Result<RestoreContractResponse, UseCaseError> {
        actor.require("contract:delete")?;
        if actor.caller().assistant_connection_id().is_some() {
            return Err(UseCaseError::Forbidden("contract:delete"));
        }
        let company_id = actor.company_id();
        let stored = find_even_removed(&self.repositories, company_id, request.id).await?;
        if stored.version() != request.version {
            return Err(RepositoryError::Conflict("finance.contracts".to_string()).into());
        }
        if !stored.is_removed() {
            return Err(UseCaseError::NotFound("contract"));
        }
        self.refuse_removed_partner(&stored).await?;
        self.refuse_taken_number(&stored).await?;
        let mut contract = stored.clone();
        contract.bring_back();

        let people = self
            .repositories
            .contracts
            .people(company_id, &[contract.id()])
            .await?;
        let action =
            ActionPerformed::new(actor, "finance.contract.restore", "contract", contract.id())
                .before(contract_json(&stored))
                .after(contract_json(&contract))
                .personal_fields(["/notes"])
                .read_permission("contract:read")
                .subject_ids(people);
        let mut changes = Changes::audited(action);
        changes.contracts.push(Stored::Changed(contract));
        self.repositories.unit_of_work.commit(changes).await?;

        let restored = find_even_removed(&self.repositories, company_id, stored.id()).await?;
        let mut data = view(&self.repositories, company_id, restored).await?;
        owe(&self.repositories, actor, std::slice::from_mut(&mut data)).await?;
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            company_id,
            detail_label_ids(actor, &data),
        )
        .await?;
        Ok(RestoreContractResponse { data, labels })
    }

    /// As in the registration: no live contract has a removed partner or buyer.
    async fn refuse_removed_partner(&self, contract: &Contract) -> Result<(), UseCaseError> {
        match require_partners(&self.ports, contract.company_id(), &contract.buyer_ids()).await {
            Err(UseCaseError::NotFound(_)) => {
                Err(rule("contract_partner_removed", PARTNER_REMOVED))
            }
            checked => checked,
        }
    }

    async fn refuse_taken_number(&self, contract: &Contract) -> Result<(), UseCaseError> {
        let Some(number) = contract.number() else {
            return Ok(());
        };
        let kind = contract.kind();
        if !self
            .repositories
            .contracts
            .number_taken(contract.company_id(), kind, number, None)
            .await?
        {
            return Ok(());
        }
        Err(conflict(
            "contract_number_in_use",
            &format!(
                "Já existe um contrato de {} com o número {}. Mude o número dele antes de trazer este de volta.",
                kind_name(kind),
                number.as_str()
            ),
        ))
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::contract::remove::{
        RemoveContractRequest, RemoveContractUseCase,
    };
    use crate::application::usecases::fixtures::{Kit, owner, sacks};
    use crate::enterprise::entities::contract_link::ContractLink;
    use crate::enterprise::value_objects::commission_rate::CommissionRate;
    use crate::enterprise::value_objects::contract_kind::ContractKind;
    use crate::enterprise::value_objects::payment_modality::PaymentModality;
    use crate::enterprise::value_objects::pricing::Pricing;

    fn contract(kit: &Kit, kind: ContractKind) -> Contract {
        let contract = kit.contract(
            kind,
            500,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        kit.numbered(contract, "900/2026")
    }

    async fn remove(kit: &Kit, contract: &Contract) -> Contract {
        RemoveContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                RemoveContractRequest {
                    id: contract.id(),
                    reason: Some("Digitado duas vezes".to_string()),
                },
            )
            .await
            .unwrap()
            .data
            .contract
    }

    async fn restore(
        kit: &Kit,
        actor: &Actor,
        contract: &Contract,
    ) -> Result<RestoreContractResponse, UseCaseError> {
        RestoreContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                actor,
                RestoreContractRequest {
                    id: contract.id(),
                    version: contract.version(),
                },
            )
            .await
    }

    #[tokio::test]
    async fn brings_it_back_closed_as_it_was_and_tells_it_in_the_history() {
        let kit = Kit::new();
        let mut closed = contract(&kit, ContractKind::Sale);
        closed.close();
        kit.store
            .seed(|state| state.contracts = vec![closed.clone()]);
        let removed = remove(&kit, &closed).await;

        let restored = restore(&kit, &kit.owner(), &removed).await.unwrap().data;

        assert!(!restored.contract.is_removed());
        assert_eq!(restored.contract.closed_at(), closed.closed_at());
        assert_eq!(restored.contract.number(), closed.number());
        assert_eq!(restored.contract.version(), removed.version() + 1);
        assert_eq!(restored.removal, None);
        let action = kit.store.actions().pop().unwrap();
        assert_eq!(action.action, "finance.contract.restore");
        assert_eq!(action.personal_fields, ["/notes"]);
        assert_eq!(action.read_permission.as_deref(), Some("contract:read"));
        assert_eq!(action.subject_ids, [kit.buyer]);
    }

    #[tokio::test]
    async fn the_links_and_the_broker_that_left_with_it_do_not_come_back() {
        let kit = Kit::new();
        let sale = contract(&kit, ContractKind::Sale);
        let purchase = contract(&kit, ContractKind::Purchase);
        let link = ContractLink::new(kit.company_id, sale.id(), purchase.id(), sacks(500)).unwrap();
        kit.store.seed(|state| state.links.push(link));
        kit.brokerage(&sale, CommissionRate::Fixed(5_000), None);
        let removed = remove(&kit, &sale).await;

        restore(&kit, &kit.owner(), &removed).await.unwrap();

        assert!(kit.store.state().links.is_empty());
        assert!(kit.brokerages().is_empty());
        assert!(kit.commissions().is_empty());
    }

    #[tokio::test]
    async fn a_number_used_meanwhile_keeps_it_out_and_says_which_contract_to_change() {
        let kit = Kit::new();
        let removed = remove(&kit, &contract(&kit, ContractKind::Sale)).await;
        contract(&kit, ContractKind::Purchase);
        restore(&kit, &kit.owner(), &removed).await.unwrap();
        let removed = remove(&kit, &removed).await;
        contract(&kit, ContractKind::Sale);
        let commits = kit.store.commits();

        let refused = restore(&kit, &kit.owner(), &removed).await;

        let Err(UseCaseError::Conflict { code, message }) = refused else {
            panic!("two contracts got the same number");
        };
        assert_eq!(code, "contract_number_in_use");
        assert_eq!(
            message,
            "Já existe um contrato de venda com o número 900/2026. Mude o número dele antes de trazer este de volta."
        );
        assert_eq!(kit.store.commits(), commits);
    }

    #[tokio::test]
    async fn a_partner_or_a_buyer_removed_meanwhile_keeps_it_out_and_says_what_to_do() {
        let kit = Kit::new();
        let mut several = contract(&kit, ContractKind::Sale);
        several.set_additional_buyers(vec![kit.supplier]).unwrap();
        kit.store
            .seed(|state| state.contracts = vec![several.clone()]);
        let removed = remove(&kit, &several).await;
        let commits = kit.store.commits();

        for gone in [kit.buyer, kit.supplier] {
            kit.partners.remove(kit.company_id, gone);
            let refused = restore(&kit, &kit.owner(), &removed).await;
            kit.partners.set(kit.company_id, gone, "Empresa Exemplo");

            let Err(UseCaseError::Domain(DomainError::Rule { code, message })) = refused else {
                panic!("a contract came back with a removed partner");
            };
            assert_eq!(code, "contract_partner_removed");
            assert_eq!(message, PARTNER_REMOVED);
        }
        assert_eq!(kit.store.commits(), commits);
        assert!(restore(&kit, &kit.owner(), &removed).await.is_ok());
    }

    #[tokio::test]
    async fn the_second_of_two_people_gets_a_conflict_and_a_live_contract_is_not_found() {
        let kit = Kit::new();
        let removed = remove(&kit, &contract(&kit, ContractKind::Sale)).await;
        let restored = restore(&kit, &kit.owner(), &removed).await.unwrap().data;

        let second = restore(&kit, &kit.owner(), &removed).await;
        let live = restore(&kit, &kit.owner(), &restored.contract).await;

        assert!(matches!(
            second,
            Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
        ));
        assert!(matches!(live, Err(UseCaseError::NotFound("contract"))));
        assert_eq!(kit.store.commits(), 2);
    }

    #[tokio::test]
    async fn who_removes_brings_back_but_never_the_assistant_nor_another_company() {
        let kit = Kit::new();
        let removed = remove(&kit, &contract(&kit, ContractKind::Sale)).await;
        let allowed = ["contract:delete".to_string()];
        let key = Actor::integration(None, Uuid::now_v7(), kit.company_id, allowed.into());

        let missing = restore(&kit, &kit.member(&["contract:update"]), &removed).await;
        let assistant = kit.owner().with_assistant_connection(Uuid::now_v7());
        let assistant = restore(&kit, &assistant, &removed).await;
        let other = restore(&kit, &owner(Uuid::now_v7()), &removed).await;

        for refused in [missing, assistant] {
            assert!(matches!(
                refused,
                Err(UseCaseError::Forbidden("contract:delete"))
            ));
        }
        assert!(matches!(other, Err(UseCaseError::NotFound("contract"))));
        let restored = restore(&kit, &key, &removed).await.unwrap().data;
        assert!(!restored.contract.is_removed());
    }

    #[tokio::test]
    async fn a_closed_month_does_not_keep_it_out() {
        let kit = Kit::new();
        let sale = contract(&kit, ContractKind::Sale);
        let removed = remove(&kit, &sale).await;
        kit.store
            .close_month(kit.company_id, sale.created_at().date_naive());

        assert!(restore(&kit, &kit.owner(), &removed).await.is_ok());
    }
}
