use chrono::NaiveDate;
use shared_kernel::{Actor, PageMeta, UseCaseError};
use uuid::Uuid;

use std::collections::HashMap;

use super::{hide_payroll, label_ids};

use crate::application::repositories::traits::title_repository::{Presence, TitleFilter};
use crate::application::usecases::document::sees_payroll;
use crate::application::usecases::document::summary::{TitleDocumentsSummary, title_summaries};
use crate::application::usecases::{
    Labels, Ports, Repositories, hides_pay, invalid, load_labels, page, parse,
};
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::period::DatePeriod;

#[derive(Default)]
pub struct ListTitlesRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub kind: Option<String>,
    pub partner_id: Option<Uuid>,
    pub category_id: Option<Uuid>,
    pub status: Option<String>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub origin: Option<String>,
    pub origin_id: Option<Uuid>,
    pub planting_id: Option<Uuid>,
    pub machine_id: Option<Uuid>,
    pub receipt: Option<String>,
    pub invoice: Option<String>,
    pub mismatch: Option<bool>,
    pub payroll: Option<bool>,
    pub q: Option<String>,
    pub not_charged: Option<bool>,
}

impl ListTitlesRequest {
    pub(super) fn filter(self, actor: &Actor) -> Result<TitleFilter, UseCaseError> {
        Ok(TitleFilter {
            kind: parse(self.kind.as_deref())?,
            partner_id: self.partner_id,
            category_id: self.category_id,
            status: parse(self.status.as_deref())?,
            due: DatePeriod::new(self.from, self.to)?,
            origin: parse(self.origin.as_deref())?,
            origin_id: self.origin_id,
            planting_id: self.planting_id,
            machine_id: self.machine_id,
            receipt: parse::<Presence>(self.receipt.as_deref())?,
            invoice: parse::<Presence>(self.invoice.as_deref())
                .map_err(|_| invalid("invoice", "Use with ou without."))?,
            mismatch: self.mismatch == Some(true),
            payroll: self.payroll,
            q: self.q.filter(|q| !q.trim().is_empty()),
            hide_payroll: !sees_payroll(actor),
            hide_pay: hides_pay(actor),
            not_charged: self.not_charged == Some(true),
            offsettable: false,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TitleTotals {
    pub open_amount: i64,
    pub overdue_amount: i64,
}

pub struct ListTitlesResponse {
    pub data: Vec<Title>,
    pub meta: PageMeta,
    pub totals: TitleTotals,
    pub labels: Labels,
    pub documents: HashMap<Uuid, TitleDocumentsSummary>,
}

pub struct ListTitlesUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl ListTitlesUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListTitlesRequest,
    ) -> Result<ListTitlesResponse, UseCaseError> {
        actor.require("title:read")?;
        let page = page(request.page, request.per_page)?;
        let filter = request.filter(actor)?;

        let mut titles = self
            .repositories
            .titles
            .list(actor.company_id(), &filter, today(), &page)
            .await?;
        hide_payroll(&self.repositories, actor, titles.items.iter_mut().collect()).await?;
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(titles.items.iter(), &[]),
        )
        .await?;
        let ids: Vec<Uuid> = titles.items.iter().map(Title::id).collect();
        let documents = title_summaries(
            &self.repositories,
            self.ports.partners.as_ref(),
            actor,
            &ids,
        )
        .await?;

        Ok(ListTitlesResponse {
            meta: PageMeta::new(&page, titles.total),
            totals: TitleTotals {
                open_amount: titles.open_amount,
                overdue_amount: titles.overdue_amount,
            },
            data: titles.items,
            labels,
            documents,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, WITHOUT_PAY, date};
    use crate::enterprise::entities::offset::ReversalDraft;
    use crate::enterprise::entities::title::{InstallmentDraft, TitleDraft};
    use crate::enterprise::value_objects::reversal_reason::ReversalReason;
    use crate::enterprise::value_objects::title_kind::TitleKind;
    use crate::enterprise::value_objects::title_origin::TitleOrigin;

    fn request() -> ListTitlesRequest {
        ListTitlesRequest {
            page: None,
            per_page: None,
            kind: None,
            partner_id: None,
            category_id: None,
            status: None,
            from: None,
            to: None,
            origin: None,
            origin_id: None,
            planting_id: None,
            machine_id: None,
            receipt: None,
            invoice: None,
            mismatch: None,
            payroll: None,
            q: None,
            not_charged: None,
        }
    }

    #[tokio::test]
    async fn who_may_not_see_the_pay_gets_neither_the_payroll_bills_nor_their_amounts() {
        let kit = Kit::new();
        let power = kit.manual_title(TitleKind::Payable, "2026-04-10", 80_000);
        let salaries = kit.category("Salários").id();
        kit.store.seed(|state| {
            for category in &mut state.categories {
                if category.id() == salaries {
                    category.mark_payroll(true).unwrap();
                }
            }
        });
        let salary = Title::new(TitleDraft {
            company_id: kit.company_id,
            kind: TitleKind::Payable,
            partner_id: Some(kit.supplier),
            description: "Salário",
            category_id: salaries,
            origin: TitleOrigin::Manual,
            installments: vec![InstallmentDraft {
                due_on: date("2026-04-10"),
                amount: 300_000,
            }],
        })
        .unwrap();
        kit.store_title(&salary);
        let usecase = ListTitlesUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let shown = usecase
            .handle(&kit.member(&["title:read", WITHOUT_PAY]), request())
            .await
            .unwrap();
        assert_eq!(shown.data.len(), 1);
        assert_eq!(shown.data[0].id(), power.id());
        assert_eq!((shown.meta.total, shown.totals.open_amount), (1, 80_000));

        let today = usecase
            .handle(&kit.member(&["title:read"]), request())
            .await
            .unwrap();
        assert_eq!((today.meta.total, today.totals.open_amount), (2, 380_000));
    }

    fn seed(kit: &Kit, kind: TitleKind, due_on: &str, amount: i64, settled: i64) -> Title {
        let category = match kind {
            TitleKind::Payable => kit.expense(),
            TitleKind::Receivable => kit.income(),
        };
        let mut title = Title::new(TitleDraft {
            company_id: kit.company_id,
            kind,
            partner_id: Some(kit.supplier),
            description: "Conta",
            category_id: category.id(),
            origin: TitleOrigin::Manual,
            installments: vec![InstallmentDraft {
                due_on: date(due_on),
                amount,
            }],
        })
        .unwrap();
        if settled > 0 {
            title.settle(1, settled).unwrap();
        }
        kit.store.seed(|state| state.titles.push(title.clone()));
        title
    }

    #[tokio::test]
    async fn the_sale_filter_keeps_the_allocation_receivables_and_names_their_sale() {
        use crate::application::usecases::sale::update::{UpdateSaleRequest, UpdateSaleUseCase};
        use crate::enterprise::value_objects::contract_kind::ContractKind;
        use crate::enterprise::value_objects::payment_modality::PaymentModality;
        use crate::enterprise::value_objects::pricing::Pricing;

        let kit = Kit::new();
        let contract = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let allocated = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        let typed = kit.sale(kit.buyer, 10, "2026-03-10T15:00:00Z");
        let update = UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let allocation_id = update
            .handle(
                &kit.owner(),
                UpdateSaleRequest {
                    id: allocated.id(),
                    buyer_id: None,
                    price_per_sack: None,
                    contract_id: Some(contract.id()),
                    version: None,
                    confirm_end_allocations: None,
                    confirm_over_contract: None,
                    due_on: None,
                },
            )
            .await
            .unwrap()
            .data
            .whole_allocation_id()
            .unwrap();
        update
            .handle(
                &kit.owner(),
                UpdateSaleRequest {
                    id: typed.id(),
                    buyer_id: None,
                    price_per_sack: Some(6_500),
                    contract_id: None,
                    version: None,
                    confirm_end_allocations: None,
                    confirm_over_contract: None,
                    due_on: None,
                },
            )
            .await
            .unwrap();
        seed(&kit, TitleKind::Receivable, "2999-01-10", 9_000, 0);

        let response = ListTitlesUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["title:read"]),
                ListTitlesRequest {
                    origin: Some("sale".to_string()),
                    ..request()
                },
            )
            .await
            .unwrap();

        let mut origins: Vec<TitleOrigin> = response.data.iter().map(Title::origin).collect();
        origins.sort_by_key(|origin| origin.kind().as_str());
        assert_eq!(
            origins,
            [
                TitleOrigin::Sale(typed.id()),
                TitleOrigin::SaleAllocation(allocation_id)
            ]
        );
        assert_eq!(
            response.labels.sale_of_allocation(allocation_id),
            Some(allocated.id())
        );
        assert_eq!(response.labels.sale_of_allocation(typed.id()), None);
    }

    #[tokio::test]
    async fn the_sale_of_an_allocation_is_found_for_a_moved_one_too() {
        use crate::application::usecases::sale::update::{UpdateSaleRequest, UpdateSaleUseCase};
        use crate::enterprise::value_objects::contract_kind::ContractKind;
        use crate::enterprise::value_objects::payment_modality::PaymentModality;
        use crate::enterprise::value_objects::pricing::Pricing;

        let kit = Kit::new();
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        let mut allocations = Vec::new();
        for (pricing, modality, days) in [
            (Pricing::ToBeFixed, PaymentModality::OnFixation, Some(5)),
            (Pricing::Fixed(7_000), PaymentModality::OnDelivery, None),
        ] {
            let contract = kit.contract(ContractKind::Sale, 1_000, pricing, modality, days, None);
            let version = kit
                .repositories
                .sales
                .find(kit.company_id, sale.id())
                .await
                .unwrap()
                .map(|stored| stored.version());
            let moved = UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    UpdateSaleRequest {
                        id: sale.id(),
                        buyer_id: None,
                        price_per_sack: None,
                        contract_id: Some(contract.id()),
                        version,
                        confirm_end_allocations: Some(true),
                        confirm_over_contract: None,
                        due_on: None,
                    },
                )
                .await
                .unwrap()
                .data;
            allocations.push(moved.whole_allocation_id().unwrap());
        }

        let found = kit
            .repositories
            .sales
            .sales_of_allocations(kit.company_id, &allocations)
            .await
            .unwrap();

        assert_eq!(found.get(&allocations[1]), Some(&sale.id()));
        assert_eq!(found.get(&allocations[0]), Some(&sale.id()));
        assert!(
            kit.repositories
                .sales
                .sales_of_allocations(Uuid::now_v7(), &allocations)
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[tokio::test]
    async fn open_includes_partial_and_overdue_and_the_totals_cover_the_filtered_set() {
        let kit = Kit::new();
        let overdue = seed(&kit, TitleKind::Payable, "2020-01-10", 1_000, 0);
        let partial = seed(&kit, TitleKind::Payable, "2999-01-10", 2_000, 500);
        seed(&kit, TitleKind::Payable, "2999-02-10", 300, 300);
        seed(&kit, TitleKind::Receivable, "2999-01-10", 9_000, 0);

        let response = ListTitlesUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["title:read"]),
                ListTitlesRequest {
                    kind: Some("payable".to_string()),
                    status: Some("open".to_string()),
                    per_page: Some(1),
                    ..request()
                },
            )
            .await
            .unwrap();

        assert_eq!(response.meta.total, 2);
        assert_eq!(response.data, std::slice::from_ref(&overdue));
        assert_eq!(response.totals.open_amount, 2_500);
        assert_eq!(response.totals.overdue_amount, 1_000);
        assert!(partial.next_due_on().is_some());
    }

    #[tokio::test]
    async fn a_reversed_title_has_its_own_filter_and_its_share_is_never_not_charged() {
        let kit = Kit::new();
        let mut title = Title::new(TitleDraft {
            company_id: kit.company_id,
            kind: TitleKind::Receivable,
            partner_id: Some(kit.buyer),
            description: "Fixação",
            category_id: kit.income().id(),
            origin: TitleOrigin::Fixation(Uuid::now_v7()),
            installments: vec![InstallmentDraft {
                due_on: date("2999-01-10"),
                amount: 1_000,
            }],
        })
        .unwrap();
        let planned = title
            .reverse(ReversalDraft {
                settled_on: today(),
                reason: ReversalReason::FixationReleased,
                month_closed: false,
                created_by: None,
                sale_id: None,
                amount: Some(1_000),
                due_on: None,
            })
            .unwrap();
        kit.store.seed(|state| {
            state.titles.push(title.clone());
            state.offsets.push(planned.offset);
            state.settlements.extend(planned.settlements);
        });
        let usecase = ListTitlesUseCase::new(kit.repositories.clone(), kit.ports.clone());

        for (status, listed) in [("settled", 0), ("not_charged", 0), ("reversed", 1)] {
            let response = usecase
                .handle(
                    &kit.member(&["title:read"]),
                    ListTitlesRequest {
                        status: Some(status.to_string()),
                        ..request()
                    },
                )
                .await
                .unwrap();

            assert_eq!(response.data.len(), listed, "{status}");
            if listed == 1 {
                let share = response.labels.reversed_share(title.id(), Some(1));
                assert_eq!(share, 1_000);
                assert_eq!(response.labels.not_charged_share(title.id(), None), 0);
            }
        }
    }

    #[tokio::test]
    async fn filters_overdue_and_settled() {
        let kit = Kit::new();
        let overdue = seed(&kit, TitleKind::Payable, "2020-01-10", 1_000, 0);
        let settled = seed(&kit, TitleKind::Payable, "2020-01-10", 300, 300);
        let usecase = ListTitlesUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let late = usecase
            .handle(
                &kit.owner(),
                ListTitlesRequest {
                    status: Some("overdue".to_string()),
                    ..request()
                },
            )
            .await
            .unwrap();
        let done = usecase
            .handle(
                &kit.owner(),
                ListTitlesRequest {
                    status: Some("settled".to_string()),
                    ..request()
                },
            )
            .await
            .unwrap();

        assert_eq!(late.data, [overdue]);
        assert_eq!(done.data, [settled]);
    }

    #[tokio::test]
    async fn rejects_an_unknown_status_and_needs_permission() {
        let kit = Kit::new();
        let usecase = ListTitlesUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    ListTitlesRequest {
                        status: Some("late".to_string()),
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
            Err(UseCaseError::Forbidden("title:read"))
        ));
    }

    #[tokio::test]
    async fn filters_by_planting() {
        let kit = Kit::new();
        let planting = kit.planting("Talhão A", false);
        let mut named = seed(&kit, TitleKind::Payable, "2999-01-10", 1_000, 0);
        named.plant(Some(planting)).unwrap();
        kit.store_title(&named);
        seed(&kit, TitleKind::Payable, "2999-01-10", 2_000, 0);

        let response = ListTitlesUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                ListTitlesRequest {
                    planting_id: Some(planting),
                    ..request()
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data, std::slice::from_ref(&named));
        assert_eq!(
            response.labels.planting(planting).as_deref(),
            Some("Talhão A · Soja 2025/26")
        );
    }

    #[tokio::test]
    async fn filters_by_machine() {
        let kit = Kit::new();
        let machine = kit.machine("Trator azul", true);
        let mut named = seed(&kit, TitleKind::Payable, "2999-01-10", 1_000, 0);
        named.name_machine(Some(machine)).unwrap();
        kit.store_title(&named);
        seed(&kit, TitleKind::Payable, "2999-01-10", 2_000, 0);

        let response = ListTitlesUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                ListTitlesRequest {
                    machine_id: Some(machine),
                    ..request()
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data, std::slice::from_ref(&named));
        assert_eq!(response.labels.machine(machine), Some("Trator azul"));
    }
}
