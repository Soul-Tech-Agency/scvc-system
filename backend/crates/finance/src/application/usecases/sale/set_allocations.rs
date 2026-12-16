use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::reallocation::{LineRequest, MAX_LINES, Target, reallocate};
use super::{label_ids, sale_json};
use crate::application::usecases::brokerage::{books_json, brokers, write_books};
use crate::application::usecases::{Labels, Ports, Repositories, invalid, load_labels};
use crate::enterprise::entities::sale::{RemainderPricing, Sale};
use shared_kernel::value_objects::MovementKind;

pub struct SetSaleAllocationsRequest {
    pub id: Uuid,
    pub version: i64,
    pub allocations: Vec<LineRequest>,
    pub remainder_price_per_sack: Option<i64>,
    pub confirm_over_contract: bool,
}

pub struct SetSaleAllocationsResponse {
    pub data: Sale,
    pub labels: Labels,
}

pub struct SetSaleAllocationsUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl SetSaleAllocationsUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SetSaleAllocationsRequest,
    ) -> Result<SetSaleAllocationsResponse, UseCaseError> {
        actor.require("sale:update")?;
        request
            .remainder_price_per_sack
            .map(|price| capped_money("remainder_price_per_sack", price))
            .transpose()?;
        if request.allocations.len() > MAX_LINES {
            return Err(invalid(
                "allocations",
                "A venda aceita no máximo 20 contratos.",
            ));
        }

        let stored = self
            .repositories
            .sales
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("sale"))?;
        stored.check_pending()?;
        if request.version != stored.version() {
            return Err(UseCaseError::Repository(RepositoryError::Conflict(
                "finance.sales".to_string(),
            )));
        }
        if stored.movement_kind() == MovementKind::Transfer {
            return Err(invalid(
                "allocations",
                "Venda para produtor pela lousa não vai para contrato.",
            ));
        }
        let remainder = match request.remainder_price_per_sack {
            Some(price) => RemainderPricing::Typed(price),
            None => RemainderPricing::Unpriced,
        };
        let Some(done) = reallocate(
            &self.repositories,
            &self.ports,
            actor,
            &stored,
            stored.clone(),
            Target {
                lines: &request.allocations,
                remainder,
                confirm_over_contract: Some(request.confirm_over_contract),
                paths: true,
            },
        )
        .await?
        else {
            return self.respond(actor, stored).await;
        };

        let sale = done.sale;
        let mut changes = done.changes;
        let books = done.books;
        let mut subjects: Vec<Uuid> = stored
            .buyer_id()
            .into_iter()
            .chain(done.contracts.iter().flat_map(|contract| {
                std::iter::once(contract.partner_id())
                    .chain(contract.additional_buyer_ids().iter().copied())
            }))
            .chain(brokers(&books))
            .collect();
        subjects.sort();
        subjects.dedup();
        let over_contract: Vec<serde_json::Value> = done
            .over_contract
            .iter()
            .map(|over| {
                json!({
                    "contract_id": over.contract_id,
                    "number": over.number,
                    "excess": over.excess,
                })
            })
            .collect();
        changes.actions.push(
            ActionPerformed::new(actor, "finance.sale.allocations.set", "sale", sale.id())
                .before(sale_json(&stored))
                .after(json!({
                    "sale": sale_json(&sale),
                    "confirm_over_contract": request.confirm_over_contract,
                    "over_contract": over_contract,
                    "created_title_ids": done.created_title_ids,
                    "removed_title_ids": done.removed_title_ids,
                    "commissions": books_json(&books),
                }))
                .subject_ids(subjects),
        );
        write_books(&books, &mut changes);
        self.repositories.unit_of_work.commit(changes).await?;

        let saved = self
            .repositories
            .sales
            .find(actor.company_id(), sale.id())
            .await?
            .unwrap_or(sale);
        self.respond(actor, saved).await
    }

    async fn respond(
        &self,
        actor: &Actor,
        sale: Sale,
    ) -> Result<SetSaleAllocationsResponse, UseCaseError> {
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(actor, std::iter::once(&sale)),
        )
        .await?;
        Ok(SetSaleAllocationsResponse { data: sale, labels })
    }
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;

    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, date, sacks};
    use crate::enterprise::entities::contract::Contract;
    use crate::enterprise::entities::title::Title;
    use crate::enterprise::value_objects::commercial_status::CommercialStatus;
    use crate::enterprise::value_objects::commission_origin::CommissionOrigin;
    use crate::enterprise::value_objects::commission_rate::CommissionRate;
    use crate::enterprise::value_objects::commission_status::CommissionStatus;
    use crate::enterprise::value_objects::contract_kind::ContractKind;
    use crate::enterprise::value_objects::payment_modality::PaymentModality;
    use crate::enterprise::value_objects::pricing::Pricing;
    use crate::enterprise::value_objects::title_origin::TitleOrigin;

    struct Ticket832 {
        kit: Kit,
        sale: Sale,
        c007: Contract,
        c008: Contract,
    }

    fn ticket_832() -> Ticket832 {
        let kit = Kit::new();
        let c007 = kit.contract(
            ContractKind::Sale,
            2_000,
            Pricing::Fixed(12_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let c007 = kit.numbered(c007, "007/2026");
        let c008 = kit.contract(
            ContractKind::Sale,
            2_000,
            Pricing::Fixed(12_200),
            PaymentModality::Term,
            Some(30),
            None,
        );
        let c008 = kit.numbered(c008, "008/2026");
        kit.brokerage(&c008, CommissionRate::PerSack(10), Some("2026-06-30"));
        let sale = kit.sale(kit.buyer, 1_312, "2026-03-05T15:00:00Z");
        Ticket832 {
            kit,
            sale,
            c007,
            c008,
        }
    }

    fn line(contract: &Contract, quantity: i64) -> LineRequest {
        LineRequest {
            contract_id: contract.id(),
            quantity,
        }
    }

    fn request(sale: &Sale, allocations: Vec<LineRequest>) -> SetSaleAllocationsRequest {
        SetSaleAllocationsRequest {
            id: sale.id(),
            version: sale.version(),
            allocations,
            remainder_price_per_sack: None,
            confirm_over_contract: false,
        }
    }

    async fn set(kit: &Kit, request: SetSaleAllocationsRequest) -> Result<Sale, UseCaseError> {
        SetSaleAllocationsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), request)
            .await
            .map(|response| response.data)
    }

    fn receivable_of(kit: &Kit, origin: TitleOrigin) -> Option<Title> {
        kit.store
            .live_titles()
            .into_iter()
            .find(|title| title.origin() == origin)
    }

    fn share(sale: &Sale, contract: &Contract) -> Uuid {
        sale.allocation_of(contract.id()).unwrap().id()
    }

    async fn delivered(kit: &Kit, contract: &Contract) -> i64 {
        kit.repositories
            .contracts
            .totals(kit.company_id, &[contract.id()])
            .await
            .unwrap()
            .get(&contract.id())
            .map_or(0, |totals| totals.delivered)
    }

    #[tokio::test]
    async fn ticket_832_split_in_two_gives_each_contract_its_share_receivable_and_commission() {
        let t = ticket_832();

        let sale = set(
            &t.kit,
            request(
                &t.sale,
                vec![line(&t.c007, 19_819_800), line(&t.c008, 58_900_200)],
            ),
        )
        .await
        .unwrap();

        assert_eq!(sale.status(), CommercialStatus::Priced);
        assert_eq!(sale.unallocated_quantity(), 0);
        assert_eq!(sale.version(), t.sale.version() + 1);
        assert_eq!(delivered(&t.kit, &t.c007).await, 19_819_800);
        assert_eq!(delivered(&t.kit, &t.c008).await, 58_900_200);
        let first =
            receivable_of(&t.kit, TitleOrigin::SaleAllocation(share(&sale, &t.c007))).unwrap();
        assert_eq!(first.amount(), 3_963_960);
        assert_eq!(first.installments()[0].due_on(), date("2026-03-05"));
        assert_eq!(
            first.description(),
            "Venda de Soja em 05/03/2026 · contrato 007/2026"
        );
        assert_eq!(first.partner_id(), Some(t.kit.buyer));
        let second =
            receivable_of(&t.kit, TitleOrigin::SaleAllocation(share(&sale, &t.c008))).unwrap();
        assert_eq!(second.amount(), 11_976_374);
        assert_eq!(second.installments()[0].due_on(), date("2026-04-04"));
        let commissions = t.kit.commissions();
        assert_eq!(commissions.len(), 1);
        assert_eq!(
            commissions[0].origin(),
            CommissionOrigin::SaleAllocation(share(&sale, &t.c008))
        );
        assert_eq!(commissions[0].value(), Some(9_817));
        assert!(receivable_of(&t.kit, TitleOrigin::Sale(sale.id())).is_none());
    }

    #[tokio::test]
    async fn lines_above_the_ticket_change_nothing() {
        let t = ticket_832();

        let result = set(
            &t.kit,
            request(
                &t.sale,
                vec![line(&t.c007, 19_819_800), line(&t.c008, 60_000_000)],
            ),
        )
        .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "allocation_exceeds_sale",
                ..
            }))
        ));
        assert!(t.kit.store.live_titles().is_empty());
        assert!(t.kit.store.actions().is_empty());
    }

    #[tokio::test]
    async fn an_unallocated_remainder_has_no_receivable_and_keeps_the_sale_pending() {
        let t = ticket_832();

        let sale = set(&t.kit, request(&t.sale, vec![line(&t.c007, 19_819_800)]))
            .await
            .unwrap();

        assert_eq!(sale.unallocated_quantity(), 58_900_200);
        assert_eq!(sale.status(), CommercialStatus::Pending);
        assert_eq!(t.kit.store.live_titles().len(), 1);
        assert!(receivable_of(&t.kit, TitleOrigin::Sale(sale.id())).is_none());
    }

    #[tokio::test]
    async fn a_typed_remainder_price_gives_the_remainder_its_receivable_due_on_the_sale_date() {
        let t = ticket_832();

        let sale = set(
            &t.kit,
            SetSaleAllocationsRequest {
                remainder_price_per_sack: Some(6_000),
                ..request(&t.sale, vec![line(&t.c007, 19_819_800)])
            },
        )
        .await
        .unwrap();

        assert_eq!(sale.status(), CommercialStatus::Priced);
        assert_eq!(sale.price_per_sack(), Some(6_000));
        let remainder = receivable_of(&t.kit, TitleOrigin::Sale(sale.id())).unwrap();
        assert_eq!(remainder.amount(), 5_890_020);
        assert_eq!(remainder.installments()[0].due_on(), date("2026-03-05"));
        assert_eq!(remainder.description(), "Venda de Soja em 05/03/2026");
    }

    #[tokio::test]
    async fn moving_quantity_redoes_the_changed_shares_and_their_commission() {
        let t = ticket_832();
        let first = set(
            &t.kit,
            request(
                &t.sale,
                vec![line(&t.c007, 19_819_800), line(&t.c008, 57_900_200)],
            ),
        )
        .await
        .unwrap();
        let old_share = share(&first, &t.c008);

        let moved = set(
            &t.kit,
            request(
                &first,
                vec![line(&t.c007, 20_819_800), line(&t.c008, 56_900_200)],
            ),
        )
        .await
        .unwrap();

        assert_ne!(share(&moved, &t.c008), old_share);
        assert!(receivable_of(&t.kit, TitleOrigin::SaleAllocation(old_share)).is_none());
        let commissions = t.kit.commissions();
        assert_eq!(commissions[0].status(), CommissionStatus::Canceled);
        assert_eq!(commissions[1].value(), Some(9_483));
        assert_eq!(
            commissions[1].origin(),
            CommissionOrigin::SaleAllocation(share(&moved, &t.c008))
        );
        assert_eq!(delivered(&t.kit, &t.c008).await, 56_900_200);
        assert_eq!(t.kit.store.live_titles().len(), 3);
        let action = t
            .kit
            .store
            .actions()
            .into_iter()
            .rfind(|action| action.action == "finance.sale.allocations.set")
            .unwrap();
        assert!(action.subject_ids.contains(&t.kit.buyer));
        assert!(action.subject_ids.contains(&t.kit.broker));
        assert_eq!(
            action.after.as_ref().unwrap()["removed_title_ids"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
    }

    #[tokio::test]
    async fn a_settled_share_is_not_moved_and_names_its_receivable_and_line() {
        let t = ticket_832();
        let first = set(
            &t.kit,
            request(
                &t.sale,
                vec![line(&t.c007, 19_819_800), line(&t.c008, 57_900_200)],
            ),
        )
        .await
        .unwrap();
        let receivable =
            receivable_of(&t.kit, TitleOrigin::SaleAllocation(share(&first, &t.c008))).unwrap();
        t.kit.pay(&receivable, 1_000);

        let result = set(
            &t.kit,
            request(
                &first,
                vec![line(&t.c007, 20_819_800), line(&t.c008, 56_900_200)],
            ),
        )
        .await;

        let Err(UseCaseError::Detailed {
            code, field, keys, ..
        }) = result
        else {
            panic!("expected a detailed refusal, got {result:?}");
        };
        assert_eq!(code, "title_has_settlements");
        assert_eq!(field, Some(Cow::Borrowed("allocations[1].quantity")));
        assert_eq!(keys.title_id, Some(receivable.id()));
        assert_eq!(keys.contract_id, Some(t.c008.id()));
    }

    #[tokio::test]
    async fn a_priced_sale_is_not_split_again_until_the_note_locks_exist() {
        let t = ticket_832();
        let priced = set(
            &t.kit,
            request(
                &t.sale,
                vec![line(&t.c007, 19_819_800), line(&t.c008, 58_900_200)],
            ),
        )
        .await
        .unwrap();
        assert_eq!(priced.status(), CommercialStatus::Priced);

        let result = set(
            &t.kit,
            request(
                &priced,
                vec![line(&t.c007, 20_819_800), line(&t.c008, 57_900_200)],
            ),
        )
        .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "sale_not_pending",
                ..
            }))
        ));
        assert_eq!(t.kit.store.live_titles().len(), 3);
    }

    #[tokio::test]
    async fn an_unchanged_settled_share_stays_while_another_changes() {
        let t = ticket_832();
        let first = set(
            &t.kit,
            request(
                &t.sale,
                vec![line(&t.c007, 19_819_800), line(&t.c008, 50_000_000)],
            ),
        )
        .await
        .unwrap();
        let settled =
            receivable_of(&t.kit, TitleOrigin::SaleAllocation(share(&first, &t.c008))).unwrap();
        t.kit.pay(&settled, 1_000);

        let second = set(
            &t.kit,
            request(
                &first,
                vec![line(&t.c007, 28_720_000), line(&t.c008, 50_000_000)],
            ),
        )
        .await
        .unwrap();

        assert_eq!(share(&second, &t.c008), share(&first, &t.c008));
        assert!(
            receivable_of(&t.kit, TitleOrigin::SaleAllocation(share(&first, &t.c008))).is_some()
        );
        assert_eq!(second.unallocated_quantity(), 0);
    }

    #[tokio::test]
    async fn a_paid_commission_keeps_its_share() {
        let t = ticket_832();
        let first = set(&t.kit, request(&t.sale, vec![line(&t.c008, 58_900_200)]))
            .await
            .unwrap();
        let brokerage = t.kit.brokerages()[0].id();
        t.kit.pay(&t.kit.broker_payable(brokerage).unwrap(), 9_817);

        let result = set(&t.kit, request(&first, vec![line(&t.c008, 50_000_000)])).await;

        assert!(matches!(
            result,
            Err(UseCaseError::Detailed {
                code: "title_has_settlements",
                ..
            })
        ));
        assert_eq!(t.kit.commissions()[0].status(), CommissionStatus::Earned);
    }

    #[tokio::test]
    async fn ticket_876_in_one_put_takes_three_contracts_in_line_order() {
        let kit = Kit::new();
        let contracts: Vec<Contract> = ["008/2026", "009/2026", "010/2026"]
            .into_iter()
            .map(|number| {
                let contract = kit.contract(
                    ContractKind::Sale,
                    1_000,
                    Pricing::Fixed(12_000),
                    PaymentModality::OnDelivery,
                    None,
                    None,
                );
                kit.numbered(contract, number)
            })
            .collect();
        let sale = kit.sale(kit.buyer, 1_000, "2026-03-05T15:00:00Z");
        let sale = Sale::clone(&sale);
        let grams = [8_640_000, 9_279_600, 35_760_400];

        let saved = set(
            &kit,
            request(
                &sale,
                contracts
                    .iter()
                    .zip(grams)
                    .map(|(contract, quantity)| line(contract, quantity))
                    .collect(),
            ),
        )
        .await
        .unwrap();

        let positions: Vec<(Uuid, i16)> = saved
            .allocations()
            .active()
            .iter()
            .map(|allocation| (allocation.target_id(), allocation.position()))
            .collect();
        assert_eq!(
            positions,
            contracts
                .iter()
                .zip(1..)
                .map(|(contract, position)| (contract.id(), position))
                .collect::<Vec<_>>()
        );
        for (contract, quantity) in contracts.iter().zip(grams) {
            assert_eq!(delivered(&kit, contract).await, quantity);
        }
        assert_eq!(saved.unallocated_quantity(), sacks(1_000) - 53_680_000);
    }

    #[tokio::test]
    async fn a_line_past_the_contract_needs_the_confirmation_and_is_then_saved() {
        let kit = Kit::new();
        let contract = kit.contract(
            ContractKind::Sale,
            100,
            Pricing::Fixed(12_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let contract = kit.numbered(contract, "008/2026");
        let other = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::Fixed(12_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let sale = kit.sale(kit.buyer, 300, "2026-03-05T15:00:00Z");
        let lines = vec![line(&other, sacks(10)), line(&contract, sacks(244))];

        let refused = set(&kit, request(&sale, lines.clone())).await;

        let Err(UseCaseError::Detailed {
            code,
            message,
            field,
            keys,
        }) = refused
        else {
            panic!("expected allocation_over_contract, got {refused:?}");
        };
        assert_eq!(code, "allocation_over_contract");
        assert_eq!(field, Some(Cow::Borrowed("allocations[1].quantity")));
        assert_eq!(keys.over_contract.len(), 1);
        assert_eq!(keys.over_contract[0].contract_id, contract.id());
        assert_eq!(keys.over_contract[0].number, "008/2026");
        assert_eq!(keys.over_contract[0].excess, 8_640_000);
        assert_eq!(
            message,
            "Esta alocação passa a quantidade do contrato 008/2026 em 8.640 kg (144,00 sc). Confirme para lançar assim."
        );

        let saved = set(
            &kit,
            SetSaleAllocationsRequest {
                confirm_over_contract: true,
                ..request(&sale, lines)
            },
        )
        .await
        .unwrap();

        assert_eq!(saved.allocations().active().len(), 2);
        let action = kit
            .store
            .actions()
            .into_iter()
            .find(|action| action.action == "finance.sale.allocations.set")
            .unwrap();
        let after = action.after.unwrap();
        assert_eq!(after["confirm_over_contract"], true);
        assert_eq!(after["over_contract"][0]["excess"], 8_640_000);
    }

    #[tokio::test]
    async fn a_share_kept_unchanged_is_not_rechecked_against_its_contract() {
        let kit = Kit::new();
        let contract = kit.contract(
            ContractKind::Sale,
            100,
            Pricing::Fixed(12_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let other = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::Fixed(12_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let sale = kit.sale(kit.buyer, 300, "2026-03-05T15:00:00Z");
        let first = set(
            &kit,
            SetSaleAllocationsRequest {
                confirm_over_contract: true,
                ..request(&sale, vec![line(&contract, sacks(150))])
            },
        )
        .await
        .unwrap();
        kit.store.seed(|state| {
            for stored in &mut state.contracts {
                if stored.id() == contract.id() {
                    stored.close();
                }
            }
        });

        let second = set(
            &kit,
            request(
                &first,
                vec![line(&contract, sacks(150)), line(&other, sacks(150))],
            ),
        )
        .await
        .unwrap();

        assert_eq!(second.unallocated_quantity(), 0);
    }

    #[tokio::test]
    async fn a_contract_on_two_lines_is_refused_on_the_later_line() {
        let t = ticket_832();

        let result = set(
            &t.kit,
            request(
                &t.sale,
                vec![
                    line(&t.c007, 10_000_000),
                    line(&t.c008, 1_000_000),
                    line(&t.c007, 9_819_800),
                ],
            ),
        )
        .await;

        let Err(UseCaseError::Detailed {
            code, field, keys, ..
        }) = result
        else {
            panic!("expected a refusal on the later line, got {result:?}");
        };
        assert_eq!(code, "invalid");
        assert_eq!(field, Some(Cow::Borrowed("allocations[2].contract_id")));
        assert_eq!(keys.contract_id, Some(t.c007.id()));
        assert!(t.kit.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_line_without_quantity_is_refused_on_its_path() {
        let t = ticket_832();

        let result = set(
            &t.kit,
            request(&t.sale, vec![line(&t.c007, 1), line(&t.c008, 0)]),
        )
        .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Detailed { code: "invalid", field: Some(ref field), .. })
                if field == "allocations[1].quantity"
        ));
    }

    #[tokio::test]
    async fn more_than_twenty_lines_are_refused() {
        let t = ticket_832();

        let result = set(&t.kit, request(&t.sale, vec![line(&t.c007, 1); 21])).await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "allocations",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn a_contract_of_another_buyer_is_refused_on_its_line_and_another_companys_is_not_found()
    {
        let t = ticket_832();
        let foreign = t.kit.contract_of_another_company(ContractKind::Sale, None);
        let sale = t.kit.sale(t.kit.producer, 1_312, "2026-03-05T15:00:00Z");

        let mismatch = set(&t.kit, request(&sale, vec![line(&t.c007, 1)])).await;
        let missing = set(&t.kit, request(&t.sale, vec![line(&foreign, 1)])).await;

        assert!(matches!(
            mismatch,
            Err(UseCaseError::Detailed { code: "contract_mismatch", field: Some(ref field), .. })
                if field == "allocations[0].contract_id"
        ));
        assert!(matches!(missing, Err(UseCaseError::NotFound("contract"))));
    }

    #[tokio::test]
    async fn a_closed_contract_takes_no_new_share() {
        let t = ticket_832();
        t.kit.store.seed(|state| {
            for stored in &mut state.contracts {
                stored.close();
            }
        });

        let result = set(&t.kit, request(&t.sale, vec![line(&t.c007, 1)])).await;

        assert!(matches!(
            result,
            Err(UseCaseError::Detailed {
                code: "contract_closed",
                ..
            })
        ));
    }

    #[tokio::test]
    async fn a_sale_to_a_producer_is_never_allocated() {
        use crate::application::usecases::fixtures::moment;
        use crate::enterprise::entities::sale::SaleDraft;

        let t = ticket_832();
        let transfer = Sale::new(SaleDraft {
            company_id: t.kit.company_id,
            movement_id: Uuid::now_v7(),
            movement_kind: MovementKind::Transfer,
            ticket_id: None,
            buyer_id: Some(t.kit.buyer),
            product_id: t.kit.soybean.id,
            quantity: sacks(10),
            occurred_at: moment("2026-03-05T15:00:00Z"),
            harvest_id: Some(t.kit.harvest.id),
        })
        .unwrap();
        t.kit.store_sale(&transfer);

        let result = set(&t.kit, request(&transfer, vec![line(&t.c007, 1)])).await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "allocations",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn a_stale_version_is_a_conflict_and_a_reader_cannot_split() {
        let t = ticket_832();

        let stale = set(
            &t.kit,
            SetSaleAllocationsRequest {
                version: t.sale.version() + 1,
                ..request(&t.sale, vec![line(&t.c007, 1)])
            },
        )
        .await;
        let reader =
            SetSaleAllocationsUseCase::new(t.kit.repositories.clone(), t.kit.ports.clone())
                .handle(
                    &t.kit.member(&["sale:read"]),
                    request(&t.sale, vec![line(&t.c007, 1)]),
                )
                .await;

        assert!(matches!(
            stale,
            Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
        ));
        assert!(matches!(
            reader,
            Err(UseCaseError::Forbidden("sale:update"))
        ));
    }

    #[tokio::test]
    async fn another_companys_sale_is_not_found() {
        let t = ticket_832();

        let result =
            SetSaleAllocationsUseCase::new(t.kit.repositories.clone(), t.kit.ports.clone())
                .handle(
                    &crate::application::usecases::fixtures::owner(Uuid::now_v7()),
                    request(&t.sale, vec![]),
                )
                .await;

        assert!(matches!(result, Err(UseCaseError::NotFound("sale"))));
    }

    #[tokio::test]
    async fn the_same_list_writes_nothing_and_an_empty_one_removes_every_share() {
        let t = ticket_832();
        let first = set(&t.kit, request(&t.sale, vec![line(&t.c007, 19_819_800)]))
            .await
            .unwrap();

        let same = set(&t.kit, request(&first, vec![line(&t.c007, 19_819_800)]))
            .await
            .unwrap();
        assert_eq!(same.version(), first.version());

        let cleared = set(&t.kit, request(&first, vec![])).await.unwrap();

        assert!(cleared.allocations().active().is_empty());
        assert_eq!(cleared.unallocated_quantity(), cleared.quantity());
        assert!(t.kit.store.live_titles().is_empty());
        assert_eq!(cleared.contract_id(), None);
    }

    #[tokio::test]
    async fn a_share_a_fixar_takes_its_contracts_fixations_and_waits_for_the_rest() {
        let kit = Kit::new();
        let to_be_fixed = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            Some(0),
            None,
        );
        let fixation = kit.fixation(&to_be_fixed, 300, 12_500, "2026-03-01");
        let sale = kit.sale(kit.buyer, 600, "2026-03-05T15:00:00Z");

        let saved = set(&kit, request(&sale, vec![line(&to_be_fixed, sacks(596))]))
            .await
            .unwrap();

        let allocation = share(&saved, &to_be_fixed);
        assert_eq!(saved.status(), CommercialStatus::Pending);
        assert_eq!(
            saved
                .allocation_items(allocation)
                .filter(|item| !item.is_priced())
                .map(|item| item.quantity())
                .sum::<i64>(),
            sacks(296)
        );
        let receivable = receivable_of(&kit, TitleOrigin::Fixation(fixation.id())).unwrap();
        assert_eq!(receivable.amount(), 300 * 12_500);
        assert!(receivable_of(&kit, TitleOrigin::SaleAllocation(allocation)).is_none());
    }

    #[tokio::test]
    async fn a_fixation_receivable_may_shrink_down_to_what_was_settled_on_it_but_no_lower() {
        let kit = Kit::new();
        let to_be_fixed = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            Some(0),
            None,
        );
        let fixation = kit.fixation(&to_be_fixed, 100, 60_000, "2026-03-01");
        let sale = kit.sale(kit.buyer, 120, "2026-03-05T15:00:00Z");
        let first = set(&kit, request(&sale, vec![line(&to_be_fixed, sacks(100))]))
            .await
            .unwrap();
        let receivable = receivable_of(&kit, TitleOrigin::Fixation(fixation.id())).unwrap();
        assert_eq!(receivable.amount(), 6_000_000);
        kit.pay(&receivable, 4_200_000);

        let lower = set(&kit, request(&first, vec![line(&to_be_fixed, sacks(50))])).await;
        let accepted = set(&kit, request(&first, vec![line(&to_be_fixed, sacks(70))]))
            .await
            .unwrap();

        let Err(UseCaseError::Detailed {
            code, keys, field, ..
        }) = lower
        else {
            panic!("expected title_has_settlements, got {lower:?}");
        };
        assert_eq!(code, "title_has_settlements");
        assert_eq!(keys.title_id, Some(receivable.id()));
        assert_eq!(field, Some(Cow::Borrowed("allocations[0].quantity")));
        assert_eq!(accepted.unallocated_quantity(), sacks(50));
        assert_eq!(
            receivable_of(&kit, TitleOrigin::Fixation(fixation.id()))
                .unwrap()
                .amount(),
            4_200_000
        );
    }

    #[tokio::test]
    async fn a_remainder_price_needs_a_remainder_and_more_than_zero() {
        let t = ticket_832();

        let none_left = set(
            &t.kit,
            SetSaleAllocationsRequest {
                remainder_price_per_sack: Some(6_000),
                ..request(&t.sale, vec![line(&t.c007, 78_720_000)])
            },
        )
        .await;
        let zero = set(
            &t.kit,
            SetSaleAllocationsRequest {
                remainder_price_per_sack: Some(0),
                ..request(&t.sale, vec![line(&t.c007, 1_000)])
            },
        )
        .await;

        for result in [none_left, zero] {
            assert!(matches!(
                result,
                Err(UseCaseError::Domain(DomainError::Invalid {
                    field: "remainder_price_per_sack",
                    ..
                }))
            ));
        }
        assert!(t.kit.store.live_titles().is_empty());
        assert!(t.kit.store.actions().is_empty());
        assert_eq!(delivered(&t.kit, &t.c007).await, 0);
    }

    #[tokio::test]
    async fn a_paid_commission_refusal_names_the_brokers_payable_the_contract_and_the_line() {
        let t = ticket_832();
        let first = set(&t.kit, request(&t.sale, vec![line(&t.c008, 58_900_200)]))
            .await
            .unwrap();
        let brokerage = t.kit.brokerages()[0].id();
        let payable = t.kit.broker_payable(brokerage).unwrap();
        t.kit.pay(&payable, 9_817);
        let before = t.kit.commissions();

        let result = set(&t.kit, request(&first, vec![line(&t.c008, 50_000_000)])).await;

        let Err(UseCaseError::Detailed {
            code, field, keys, ..
        }) = result
        else {
            panic!("expected a detailed refusal, got {result:?}");
        };
        assert_eq!(code, "title_has_settlements");
        assert_eq!(field, Some(Cow::Borrowed("allocations[0].quantity")));
        assert_eq!(keys.title_id, Some(payable.id()));
        assert_eq!(keys.contract_id, Some(t.c008.id()));
        assert_eq!(t.kit.commissions(), before);
        assert_eq!(delivered(&t.kit, &t.c008).await, 58_900_200);
        assert!(
            receivable_of(&t.kit, TitleOrigin::SaleAllocation(share(&first, &t.c008))).is_some()
        );
    }

    #[tokio::test]
    async fn a_removed_line_with_a_settled_receivable_is_refused_on_allocations() {
        let t = ticket_832();
        let first = set(
            &t.kit,
            request(
                &t.sale,
                vec![line(&t.c007, 19_819_800), line(&t.c008, 57_900_200)],
            ),
        )
        .await
        .unwrap();
        let receivable =
            receivable_of(&t.kit, TitleOrigin::SaleAllocation(share(&first, &t.c007))).unwrap();
        t.kit.pay(&receivable, 1_000);

        let result = set(&t.kit, request(&first, vec![line(&t.c008, 57_900_200)])).await;

        let Err(UseCaseError::Detailed {
            code, field, keys, ..
        }) = result
        else {
            panic!("expected a detailed refusal, got {result:?}");
        };
        assert_eq!(code, "title_has_settlements");
        assert_eq!(field, Some(Cow::Borrowed("allocations")));
        assert_eq!(keys.title_id, Some(receivable.id()));
        assert_eq!(keys.contract_id, Some(t.c007.id()));
    }

    #[tokio::test]
    async fn the_audit_records_the_list_before_and_after_and_the_touched_titles() {
        let t = ticket_832();

        let saved = set(
            &t.kit,
            request(
                &t.sale,
                vec![line(&t.c007, 19_819_800), line(&t.c008, 58_900_200)],
            ),
        )
        .await
        .unwrap();

        let actions = t.kit.store.actions();
        let action = actions
            .iter()
            .find(|action| action.action == "finance.sale.allocations.set")
            .unwrap();
        assert_eq!(action.entity, "sale");
        assert_eq!(action.entity_id, saved.id());
        assert_eq!(
            action.before.as_ref().unwrap()["allocations"]
                .as_array()
                .unwrap()
                .len(),
            0
        );
        let after = action.after.as_ref().unwrap();
        assert_eq!(after["sale"]["allocations"].as_array().unwrap().len(), 2);
        assert_eq!(after["confirm_over_contract"], false);
        assert_eq!(after["created_title_ids"].as_array().unwrap().len(), 2);
        assert!(after["removed_title_ids"].as_array().unwrap().is_empty());
        for subject in [t.kit.buyer, t.kit.broker] {
            assert!(action.subject_ids.contains(&subject));
        }
        assert!(action.personal_fields.is_empty());
    }

    #[tokio::test]
    async fn a_barter_share_is_offset_on_its_own_receivable_and_cannot_be_moved_while_offset() {
        use crate::enterprise::entities::input_purchase::{
            InputPurchase, InputPurchaseDraft, InputPurchaseItem,
        };
        use crate::enterprise::entities::title::{InstallmentDraft, TitleDraft};
        use crate::enterprise::value_objects::title_kind::TitleKind;

        let kit = Kit::new();
        let category = kit.expense();
        let purchase = InputPurchase::new(InputPurchaseDraft {
            company_id: kit.company_id,
            supplier_id: kit.buyer,
            invoice_number: None,
            purchased_on: date("2025-09-10"),
            category_id: category.id(),
            items: vec![InputPurchaseItem::new(kit.diesel.id, 1, 12_000_000).unwrap()],
        })
        .unwrap();
        let payable = Title::new(TitleDraft {
            company_id: kit.company_id,
            kind: TitleKind::Payable,
            partner_id: Some(kit.buyer),
            description: "Compra de insumos",
            category_id: category.id(),
            origin: TitleOrigin::InputPurchase(purchase.id()),
            installments: vec![InstallmentDraft {
                due_on: date("2026-04-30"),
                amount: 12_000_000,
            }],
        })
        .unwrap();
        let mut barter = kit.contract(
            ContractKind::Sale,
            1_500,
            Pricing::Fixed(12_000),
            PaymentModality::Term,
            Some(30),
            None,
        );
        barter.set_barter(vec![purchase.id()]).unwrap();
        let plain = kit.contract(
            ContractKind::Sale,
            1_500,
            Pricing::Fixed(12_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        kit.store.seed(|state| {
            state.input_purchases.push(purchase.clone());
            state.titles.push(payable.clone());
            state.contracts.retain(|stored| stored.id() != barter.id());
            state.contracts.push(barter.clone());
        });
        let sale = kit.sale(kit.buyer, 1_000, "2026-03-05T15:00:00Z");

        let first = set(
            &kit,
            request(
                &sale,
                vec![line(&plain, sacks(300)), line(&barter, sacks(400))],
            ),
        )
        .await
        .unwrap();

        let offsets = kit.store.state().offsets.clone();
        assert_eq!(offsets.len(), 1);
        assert_eq!(offsets[0].contract_id(), Some(barter.id()));
        assert_eq!(offsets[0].sale_id(), Some(sale.id()));
        let receivable =
            receivable_of(&kit, TitleOrigin::SaleAllocation(share(&first, &barter))).unwrap();
        assert_eq!(receivable.amount(), 4_800_000);
        assert_eq!(offsets[0].amount(), 4_800_000);
        let plain_receivable =
            receivable_of(&kit, TitleOrigin::SaleAllocation(share(&first, &plain))).unwrap();
        assert!(!plain_receivable.has_settlements());

        let moved = set(
            &kit,
            request(
                &first,
                vec![line(&plain, sacks(300)), line(&barter, sacks(350))],
            ),
        )
        .await;

        let Err(UseCaseError::Detailed { code, keys, .. }) = moved else {
            panic!("expected title_has_settlements, got {moved:?}");
        };
        assert_eq!(code, "title_has_settlements");
        assert_eq!(keys.contract_id, Some(barter.id()));
        assert!(
            kit.store
                .state()
                .offsets
                .iter()
                .all(|offset| !offset.is_removed())
        );
        assert_eq!(delivered(&kit, &barter).await, sacks(400));
    }
}
