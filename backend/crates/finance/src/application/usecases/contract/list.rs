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
    pub complete: Option<String>,
    pub advance_balance: Option<String>,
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
        None | Some("removed") => Ok(None),
        Some("open") => Ok(Some(true)),
        Some("closed") => Ok(Some(false)),
        Some(_) => Err(DomainError::Invalid {
            field: "status",
            message: "Situação inválida: use open, closed ou removed.".to_string(),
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

fn complete_filter(complete: Option<&str>) -> Result<Option<bool>, DomainError> {
    match complete.filter(|complete| !complete.is_empty()) {
        None => Ok(None),
        Some("true") => Ok(Some(true)),
        Some("false") => Ok(Some(false)),
        Some(_) => Err(DomainError::Invalid {
            field: "complete",
            message: "Filtro de contrato completo inválido: use true ou false.".to_string(),
        }),
    }
}

fn balance_filter(left: Option<&str>) -> Result<Option<bool>, DomainError> {
    match left.filter(|left| !left.is_empty()) {
        None => Ok(None),
        Some("true") => Ok(Some(true)),
        Some("false") => Ok(Some(false)),
        Some(_) => Err(DomainError::Invalid {
            field: "advance_balance",
            message: "Filtro de saldo de adiantamento inválido: use true ou false.".to_string(),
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
    pub complete: Option<String>,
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
            complete: complete_filter(self.complete.as_deref())?,
            advance_balance: None,
            removed: self.status.as_deref() == Some("removed"),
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
        let mut filter = ContractFilterInput {
            kind: request.kind,
            partner_id: request.partner_id,
            product_id: request.product_id,
            harvest_id: request.harvest_id,
            payment_modality: request.payment_modality,
            status: request.status,
            number: request.number,
            broker_id: request.broker_id,
            signed: request.signed,
            complete: request.complete,
        }
        .into_filter()?;
        filter.advance_balance = balance_filter(request.advance_balance.as_deref())?;
        if filter.advance_balance.is_some() {
            actor.require("title:read")?;
        }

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
    use crate::application::usecases::contract::remove::{
        RemoveContractRequest, RemoveContractUseCase,
    };
    use crate::application::usecases::fixtures::{Kit, date, sacks};
    use crate::application::usecases::quality_standard::testing::{
        maximum, seed_contract_items, soybean_standard,
    };
    use crate::enterprise::entities::contract::Contract;
    use crate::enterprise::entities::purchase::{Purchase, PurchaseDraft};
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
            complete: None,
            advance_balance: None,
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

    fn fixed(kit: &Kit, kind: ContractKind, price: i64) -> Contract {
        kit.contract(
            kind,
            100,
            Pricing::Fixed(price),
            PaymentModality::OnDelivery,
            None,
            None,
        )
    }

    fn deliver(kit: &Kit, contract_id: Uuid, sacks_count: i64) {
        let mut sale = kit.sale(kit.buyer, sacks_count, "2026-03-10T15:00:00Z");
        sale.price_by_fixed_contract(contract_id, 6_500, None)
            .unwrap();
        kit.store_sale(&sale);
    }

    fn buy(kit: &Kit, contract_id: Uuid, sacks_count: i64) {
        let mut purchase = Purchase::new(PurchaseDraft {
            company_id: kit.company_id,
            producer_id: kit.producer,
            product_id: kit.soybean.id,
            quantity: sacks(sacks_count),
            purchased_on: date("2026-03-10"),
            purchased_at: None,
            harvest_id: Some(kit.harvest.id),
        })
        .unwrap();
        purchase
            .price_by_contract(contract_id, 6_000, None)
            .unwrap();
        kit.store.seed(|state| state.purchases.push(purchase));
    }

    fn sorted(mut ids: Vec<Uuid>) -> Vec<Uuid> {
        ids.sort();
        ids
    }

    #[tokio::test]
    async fn the_removed_ones_come_only_when_asked_the_latest_removal_first() {
        let kit = Kit::new();
        let live = fixed(&kit, ContractKind::Sale, 6_500);
        let older = fixed(&kit, ContractKind::Sale, 6_500);
        let newer = fixed(&kit, ContractKind::Purchase, 6_000);
        for contract in [&newer, &older] {
            RemoveContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    RemoveContractRequest {
                        id: contract.id(),
                        reason: Some("Digitado duas vezes".to_string()),
                    },
                )
                .await
                .unwrap();
        }
        let listed = async |status: Option<&str>| {
            let request = ListContractsRequest {
                status: status.map(str::to_string),
                ..request()
            };
            ListContractsUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&kit.member(&["contract:read"]), request)
                .await
                .unwrap()
        };
        let ids = |listed: &ListContractsResponse| -> Vec<Uuid> {
            listed.data.iter().map(|view| view.contract.id()).collect()
        };

        let removed = listed(Some("removed")).await;

        assert_eq!(ids(&removed), [older.id(), newer.id()]);
        assert_eq!(removed.meta.total, 2);
        assert_eq!(
            removed.data[0]
                .removal
                .as_ref()
                .and_then(|removal| removal.reason.as_deref()),
            Some("Digitado duas vezes")
        );
        assert_eq!(ids(&listed(None).await), [live.id()]);
        assert_eq!(ids(&listed(Some("open")).await), [live.id()]);
    }

    #[tokio::test]
    async fn the_complete_filter_and_flags_follow_delivered_on_both_kinds() {
        let kit = Kit::new();
        let full = fixed(&kit, ContractKind::Sale, 6_500);
        deliver(&kit, full.id(), 100);
        let over = fixed(&kit, ContractKind::Sale, 6_500);
        deliver(&kit, over.id(), 60);
        deliver(&kit, over.id(), 50);
        let short = fixed(&kit, ContractKind::Sale, 6_500);
        deliver(&kit, short.id(), 99);
        let canceled = fixed(&kit, ContractKind::Sale, 6_500);
        let mut undone = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        undone.allocate_to_be_fixed(canceled.id(), None).unwrap();
        undone.cancel().unwrap();
        kit.store_sale(&undone);
        let bought = fixed(&kit, ContractKind::Purchase, 6_000);
        buy(&kit, bought.id(), 100);
        let open_purchase = fixed(&kit, ContractKind::Purchase, 6_000);
        buy(&kit, open_purchase.id(), 40);
        let usecase = ListContractsUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let listed = |complete: Option<&str>| ListContractsRequest {
            complete: complete.map(str::to_string),
            per_page: Some(100),
            ..request()
        };

        let all = usecase.handle(&kit.owner(), listed(None)).await.unwrap();
        let complete = usecase
            .handle(&kit.owner(), listed(Some("true")))
            .await
            .unwrap();
        let incomplete = usecase
            .handle(&kit.owner(), listed(Some("false")))
            .await
            .unwrap();

        let flags = |id: Uuid| {
            let view = all
                .data
                .iter()
                .find(|view| view.contract.id() == id)
                .unwrap();
            (
                view.figures.complete,
                view.figures.over_delivered,
                view.figures.missing,
            )
        };
        assert_eq!(flags(full.id()), (true, false, Some(0)));
        assert_eq!(flags(over.id()), (true, true, Some(0)));
        assert_eq!(flags(short.id()), (false, false, Some(sacks(1))));
        assert_eq!(flags(canceled.id()), (false, false, Some(sacks(100))));
        assert_eq!(flags(bought.id()), (true, false, Some(0)));
        assert_eq!(flags(open_purchase.id()), (false, false, Some(sacks(60))));
        let ids = |response: &ListContractsResponse| {
            sorted(
                response
                    .data
                    .iter()
                    .map(|view| view.contract.id())
                    .collect(),
            )
        };
        assert_eq!(
            ids(&complete),
            sorted(vec![full.id(), over.id(), bought.id()])
        );
        assert_eq!(complete.meta.total, 3);
        assert_eq!(
            ids(&incomplete),
            sorted(vec![short.id(), canceled.id(), open_purchase.id()])
        );
        assert_eq!(incomplete.meta.total, 3);
    }

    #[tokio::test]
    async fn rejects_an_unknown_complete_filter() {
        let kit = Kit::new();

        let refused = ListContractsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                ListContractsRequest {
                    complete: Some("yes".to_string()),
                    ..request()
                },
            )
            .await;

        assert!(matches!(
            refused,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "complete",
                ..
            }))
        ));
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
        assert_eq!(listed.labels.partner(kit.broker), Some("Valdemar Corretor"));
        assert!(listed.data[0].owed.is_none());
    }
}
