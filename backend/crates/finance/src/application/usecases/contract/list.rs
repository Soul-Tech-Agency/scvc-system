use shared_kernel::{Actor, DomainError, PageMeta, UseCaseError};
use uuid::Uuid;

use super::figures::{ContractView, owe, views};
use super::label_ids;
use crate::application::repositories::traits::contract_repository::ContractFilter;
use crate::application::usecases::{Labels, Ports, Repositories, load_labels, page, parse};

pub struct ListContractsRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub kind: Option<String>,
    pub partner_id: Option<Uuid>,
    pub product_id: Option<Uuid>,
    pub harvest_id: Option<Uuid>,
    pub payment_modality: Option<String>,
    pub status: Option<String>,
    pub number: Option<String>,
    pub broker_id: Option<Uuid>,
    pub signed: Option<String>,
}

pub struct ListContractsResponse {
    pub data: Vec<ContractView>,
    pub meta: PageMeta,
    pub labels: Labels,
}

pub struct ListContractsUseCase {
    repositories: Repositories,
    ports: Ports,
}

fn open_filter(status: Option<&str>) -> Result<Option<bool>, DomainError> {
    match status.filter(|status| !status.is_empty()) {
        None => Ok(None),
        Some("open") => Ok(Some(true)),
        Some("closed") => Ok(Some(false)),
        Some(_) => Err(DomainError::Invalid {
            field: "status",
            message: "Situação inválida: use open ou closed.".to_string(),
        }),
    }
}

fn signed_filter(signed: Option<&str>) -> Result<Option<bool>, DomainError> {
    match signed.filter(|signed| !signed.is_empty()) {
        None => Ok(None),
        Some("true") => Ok(Some(true)),
        Some("false") => Ok(Some(false)),
        Some(_) => Err(DomainError::Invalid {
            field: "signed",
            message: "Filtro de via assinada inválido: use true ou false.".to_string(),
        }),
    }
}

pub struct ContractFilterInput {
    pub kind: Option<String>,
    pub partner_id: Option<Uuid>,
    pub product_id: Option<Uuid>,
    pub harvest_id: Option<Uuid>,
    pub payment_modality: Option<String>,
    pub status: Option<String>,
    pub number: Option<String>,
    pub broker_id: Option<Uuid>,
    pub signed: Option<String>,
}

impl ContractFilterInput {
    pub fn into_filter(self) -> Result<ContractFilter, UseCaseError> {
        Ok(ContractFilter {
            kind: parse(self.kind.as_deref())?,
            partner_id: self.partner_id,
            product_id: self.product_id,
            harvest_id: self.harvest_id,
            payment_modality: parse(self.payment_modality.as_deref())?,
            open: open_filter(self.status.as_deref())?,
            number: self
                .number
                .as_deref()
                .map(str::trim)
                .filter(|number| !number.is_empty())
                .map(str::to_string),
            broker_id: self.broker_id,
            signed: signed_filter(self.signed.as_deref())?,
        })
    }
}

impl ListContractsUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListContractsRequest,
    ) -> Result<ListContractsResponse, UseCaseError> {
        actor.require("contract:read")?;
        let page = page(request.page, request.per_page)?;
        let filter = ContractFilterInput {
            kind: request.kind,
            partner_id: request.partner_id,
            product_id: request.product_id,
            harvest_id: request.harvest_id,
            payment_modality: request.payment_modality,
            status: request.status,
            number: request.number,
            broker_id: request.broker_id,
            signed: request.signed,
        }
        .into_filter()?;

        let contracts = self
            .repositories
            .contracts
            .list(actor.company_id(), &filter, &page)
            .await?;
        let mut views = views(&self.repositories, actor.company_id(), contracts.items).await?;
        owe(&self.repositories, actor, &mut views).await?;
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(views.iter()),
        )
        .await?;

        Ok(ListContractsResponse {
            meta: PageMeta::new(&page, contracts.total),
            data: views,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::Kit;
    use crate::application::usecases::quality_standard::testing::{
        maximum, seed_contract_items, soybean_standard,
    };
    use crate::enterprise::value_objects::contract_kind::ContractKind;
    use crate::enterprise::value_objects::payment_modality::PaymentModality;
    use crate::enterprise::value_objects::pricing::Pricing;

    fn request() -> ListContractsRequest {
        ListContractsRequest {
            page: None,
            per_page: None,
            kind: None,
            partner_id: None,
            product_id: None,
            harvest_id: None,
            payment_modality: None,
            status: None,
            number: None,
            broker_id: None,
            signed: None,
        }
    }

    #[tokio::test]
    async fn finds_a_contract_by_its_whole_number_trimmed_and_without_case() {
        let kit = Kit::new();
        let fixed = |kind| {
            kit.contract(
                kind,
                500,
                Pricing::Fixed(6_500),
                PaymentModality::OnDelivery,
                None,
                None,
            )
        };
        let sale = kit.numbered(fixed(ContractKind::Sale), "CT-7781");
        kit.numbered(fixed(ContractKind::Sale), "CT-77810");
        let purchase = kit.numbered(fixed(ContractKind::Purchase), "004/2026");
        let mut removed = kit.numbered(fixed(ContractKind::Purchase), "005/2026");
        removed.remove();
        kit.store.seed(|state| {
            state.contracts.retain(|stored| stored.id() != removed.id());
            state.contracts.push(removed.clone());
        });
        let usecase = ListContractsUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let find = |number: &str| ListContractsRequest {
            number: Some(number.to_string()),
            ..request()
        };

        let by_buyers = usecase
            .handle(&kit.owner(), find(" ct-7781 "))
            .await
            .unwrap();
        let by_ours = usecase
            .handle(&kit.owner(), find("004/2026"))
            .await
            .unwrap();
        let by_removed = usecase
            .handle(&kit.owner(), find("005/2026"))
            .await
            .unwrap();
        let blank = usecase.handle(&kit.owner(), find("  ")).await.unwrap();

        assert_eq!(by_buyers.data.len(), 1);
        assert_eq!(by_buyers.data[0].contract.id(), sale.id());
        assert_eq!(by_ours.data.len(), 1);
        assert_eq!(by_ours.data[0].contract.id(), purchase.id());
        assert!(by_removed.data.is_empty());
        assert_eq!(blank.meta.total, 3);
    }

    #[tokio::test]
    async fn the_number_filter_stays_inside_the_company_and_combines_with_the_others() {
        let kit = Kit::new();
        let fixed = |kind| {
            kit.contract(
                kind,
                500,
                Pricing::Fixed(6_500),
                PaymentModality::OnDelivery,
                None,
                None,
            )
        };
        let own_sale = kit.numbered(fixed(ContractKind::Sale), "004/2026");
        kit.numbered(fixed(ContractKind::Purchase), "004/2026");
        kit.contract_of_another_company(ContractKind::Sale, Some("004/2026"));
        let usecase = ListContractsUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let all = usecase
            .handle(
                &kit.owner(),
                ListContractsRequest {
                    number: Some("004/2026".to_string()),
                    ..request()
                },
            )
            .await
            .unwrap();
        let sales = usecase
            .handle(
                &kit.owner(),
                ListContractsRequest {
                    number: Some("004/2026".to_string()),
                    kind: Some("sale".to_string()),
                    ..request()
                },
            )
            .await
            .unwrap();
        let none = usecase
            .handle(
                &kit.owner(),
                ListContractsRequest {
                    number: Some("004/2026".to_string()),
                    status: Some("closed".to_string()),
                    ..request()
                },
            )
            .await
            .unwrap();

        assert_eq!(all.meta.total, 2);
        assert_eq!(sales.meta.total, 1);
        assert_eq!(sales.data[0].contract.id(), own_sale.id());
        assert!(none.data.is_empty());
    }

    #[tokio::test]
    async fn a_contract_without_a_number_never_matches_the_filter() {
        let kit = Kit::new();
        kit.contract(
            ContractKind::Sale,
            500,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );

        let found = ListContractsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                ListContractsRequest {
                    number: Some("null".to_string()),
                    ..request()
                },
            )
            .await
            .unwrap();

        assert!(found.data.is_empty());
        assert_eq!(found.meta.total, 0);
    }

    #[tokio::test]
    async fn filters_by_kind_modality_and_open_or_closed() {
        let kit = Kit::new();
        let purchase = kit.contract(
            ContractKind::Purchase,
            500,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            None,
            None,
        );
        let mut closed = kit.contract(
            ContractKind::Sale,
            500,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        closed.close();
        kit.store.seed(|state| state.contracts[1] = closed.clone());
        let usecase = ListContractsUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let purchases = usecase
            .handle(
                &kit.member(&["contract:read"]),
                ListContractsRequest {
                    kind: Some("purchase".to_string()),
                    payment_modality: Some("on_fixation".to_string()),
                    ..request()
                },
            )
            .await
            .unwrap();
        let closed_ones = usecase
            .handle(
                &kit.owner(),
                ListContractsRequest {
                    status: Some("closed".to_string()),
                    ..request()
                },
            )
            .await
            .unwrap();

        assert_eq!(purchases.data.len(), 1);
        assert_eq!(purchases.data[0].contract.id(), purchase.id());
        assert_eq!(closed_ones.data.len(), 1);
        assert_eq!(closed_ones.data[0].contract.id(), closed.id());
    }

    #[tokio::test]
    async fn each_listed_contract_carries_its_own_items() {
        let kit = Kit::new();
        let fixed = |kind| {
            kit.contract(
                kind,
                500,
                Pricing::Fixed(6_500),
                PaymentModality::OnDelivery,
                None,
                None,
            )
        };
        let sale = fixed(ContractKind::Sale);
        let other_sale = fixed(ContractKind::Sale);
        let bare_sale = fixed(ContractKind::Sale);
        let purchase = fixed(ContractKind::Purchase);
        seed_contract_items(&kit, &sale, &soybean_standard());
        seed_contract_items(&kit, &other_sale, &[maximum("Umidade", "13", "percent")]);
        let usecase = ListContractsUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let listed = usecase
            .handle(&kit.member(&["contract:read"]), request())
            .await
            .unwrap();

        let names_of = |id| -> Vec<String> {
            listed
                .data
                .iter()
                .find(|view| view.contract.id() == id)
                .unwrap()
                .quality_items
                .items()
                .iter()
                .map(|item| item.name().to_string())
                .collect()
        };
        assert_eq!(listed.data.len(), 4);
        assert_eq!(names_of(sale.id()).len(), 5);
        assert_eq!(names_of(other_sale.id()), ["Umidade"]);
        assert!(names_of(bare_sale.id()).is_empty());
        assert!(names_of(purchase.id()).is_empty());
    }

    #[tokio::test]
    async fn rejects_an_unknown_status_and_needs_permission() {
        let kit = Kit::new();
        let usecase = ListContractsUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    ListContractsRequest {
                        status: Some("archived".to_string()),
                        ..request()
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "status",
                ..
            }))
        ));
        assert!(matches!(
            usecase.handle(&kit.member(&[]), request()).await,
            Err(UseCaseError::Forbidden("contract:read"))
        ));
    }

    #[tokio::test]
    async fn filters_by_the_broker_of_the_current_brokerage() {
        use crate::enterprise::value_objects::commission_rate::CommissionRate;

        let kit = Kit::new();
        let brokered = kit.contract(
            ContractKind::Sale,
            500,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let ended = kit.contract(
            ContractKind::Sale,
            500,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        kit.contract(
            ContractKind::Sale,
            500,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        kit.brokerage(&brokered, CommissionRate::PerSack(10), None);
        let mut old = kit.brokerage(&ended, CommissionRate::PerSack(10), None);
        old.end();
        kit.store.seed(|state| {
            state.brokerages.retain(|stored| stored.id() != old.id());
            state.brokerages.push(old);
        });

        let listed = ListContractsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["contract:read"]),
                ListContractsRequest {
                    broker_id: Some(kit.broker),
                    ..request()
                },
            )
            .await
            .unwrap();

        let ids: Vec<Uuid> = listed.data.iter().map(|view| view.contract.id()).collect();
        assert_eq!(ids, [brokered.id()]);
        assert_ne!(ids[0], ended.id());
        assert_eq!(listed.labels.partner(kit.broker), Some("Vinicius Corretor"));
        assert!(listed.data[0].owed.is_none());
    }
}
