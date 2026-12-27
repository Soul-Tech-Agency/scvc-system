use chrono::NaiveDate;
use shared_kernel::{Actor, PageMeta, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::purchase_withholding_repository::{
    PurchaseWithholdingFilter, WithheldEntry, WithheldTotal,
};
use crate::application::usecases::{
    LabelIds, Labels, Ports, Repositories, invalid, load_labels, page,
};
use crate::enterprise::value_objects::period::DatePeriod;
use crate::enterprise::value_objects::withholding_status::WithholdingStatus;

pub struct ListPurchaseWithholdingsRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub tax_id: Option<Uuid>,
    pub producer_id: Option<Uuid>,
    pub status: Option<String>,
    pub period: Option<String>,
}

pub struct ListPurchaseWithholdingsResponse {
    pub data: Vec<WithheldEntry>,
    pub meta: PageMeta,
    pub totals: Vec<WithheldTotal>,
    pub labels: Labels,
}

pub struct ListPurchaseWithholdingsUseCase {
    repositories: Repositories,
    ports: Ports,
}

fn by_competence(value: Option<&str>) -> Result<bool, UseCaseError> {
    match value.filter(|value| !value.is_empty()) {
        Some("purchased_on") => Ok(false),
        None | Some("competence") => Ok(true),
        Some(_) => Err(invalid("period", "Período inválido.")),
    }
}

fn listed_status(value: Option<&str>) -> Result<Option<WithholdingStatus>, UseCaseError> {
    match value.filter(|value| !value.is_empty()) {
        None => Ok(None),
        Some("withheld") => Ok(Some(WithholdingStatus::Withheld)),
        Some("reverted") => Ok(Some(WithholdingStatus::Reverted)),
        Some(_) => Err(invalid("status", "Situação inválida.")),
    }
}

impl ListPurchaseWithholdingsUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListPurchaseWithholdingsRequest,
    ) -> Result<ListPurchaseWithholdingsResponse, UseCaseError> {
        actor.require("purchase:read")?;
        let page = page(request.page, request.per_page)?;
        let filter = PurchaseWithholdingFilter {
            period: DatePeriod::new(Some(request.from), Some(request.to))?,
            by_competence: by_competence(request.period.as_deref())?,
            tax_id: request.tax_id,
            producer_id: request.producer_id,
            status: listed_status(request.status.as_deref())?,
        };

        let listed = self
            .repositories
            .purchase_withholdings
            .list(actor.company_id(), &filter, &page)
            .await?;
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            LabelIds {
                partners: listed.items.iter().map(|entry| entry.producer_id).collect(),
                products: listed.items.iter().map(|entry| entry.product_id).collect(),
                ..LabelIds::default()
            },
        )
        .await?;

        Ok(ListPurchaseWithholdingsResponse {
            meta: PageMeta::new(&page, listed.total),
            data: listed.items,
            totals: listed.totals,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, date, sacks};
    use crate::enterprise::entities::purchase::{Purchase, PurchaseDraft};
    use crate::enterprise::entities::withholding_tax::WithholdingTax;

    fn purchase(kit: &Kit, purchased_on: &str, taxes: &[WithholdingTax], priced: bool) -> Purchase {
        let mut purchase = Purchase::new(PurchaseDraft {
            company_id: kit.company_id,
            producer_id: kit.producer,
            product_id: kit.soybean.id,
            quantity: sacks(500),
            purchased_on: date(purchased_on),
            purchased_at: None,
            harvest_id: None,
        })
        .unwrap();
        purchase.withhold(taxes).unwrap();
        if priced {
            purchase
                .price_by_contract(Uuid::now_v7(), 6_000, None)
                .unwrap();
        }
        kit.store
            .seed(|state| state.purchases.push(purchase.clone()));
        purchase
    }

    fn request(from: &str, to: &str) -> ListPurchaseWithholdingsRequest {
        ListPurchaseWithholdingsRequest {
            page: None,
            per_page: None,
            from: date(from),
            to: date(to),
            tax_id: None,
            producer_id: None,
            status: None,
            period: None,
        }
    }

    #[tokio::test]
    async fn lists_the_priced_withholdings_of_the_period_with_totals_and_the_reverted_apart() {
        let kit = Kit::new();
        let funrural = kit.withholding_tax("Funrural", 163, true);
        let senar = kit.withholding_tax("Senar", 20, true);
        let first = purchase(&kit, "2026-03-10", &[funrural.clone(), senar.clone()], true);
        let mut second = purchase(&kit, "2026-03-25", std::slice::from_ref(&funrural), true);
        second.undo(false, None);
        second.cancel_withholdings(&[funrural.id()]);
        kit.store.seed(|state| state.purchases[1] = second.clone());
        let mut canceled = purchase(&kit, "2026-03-26", std::slice::from_ref(&funrural), true);
        canceled.undo(false, None);
        canceled.cancel_withholdings(&[]);
        kit.store.seed(|state| state.purchases[2] = canceled);
        purchase(&kit, "2026-03-27", std::slice::from_ref(&funrural), false);
        purchase(&kit, "2026-04-02", std::slice::from_ref(&funrural), true);

        let response =
            ListPurchaseWithholdingsUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.member(&["purchase:read"]),
                    request("2026-03-01", "2026-03-31"),
                )
                .await
                .unwrap();

        let rows: Vec<(Uuid, &str, i64, WithholdingStatus)> = response
            .data
            .iter()
            .map(|entry| {
                (
                    entry.purchase_id,
                    entry.tax_name.as_str(),
                    entry.amount,
                    entry.status,
                )
            })
            .collect();
        assert_eq!(
            rows,
            [
                (second.id(), "Funrural", 48_900, WithholdingStatus::Reverted),
                (first.id(), "Funrural", 48_900, WithholdingStatus::Withheld),
                (first.id(), "Senar", 6_000, WithholdingStatus::Withheld),
            ]
        );
        assert_eq!(response.data[1].gross_value, 3_000_000);
        assert_eq!(response.data[1].rate.as_decimal(), "1.63");
        assert_eq!(response.meta.total, 3);
        let totals: Vec<(&str, i64, i64)> = response
            .totals
            .iter()
            .map(|total| (total.name.as_str(), total.amount, total.reverted))
            .collect();
        assert_eq!(totals, [("Funrural", 97_800, 48_900), ("Senar", 6_000, 0)]);
        assert_eq!(response.labels.partner(kit.producer), Some("João da Silva"));
        assert_eq!(
            response
                .labels
                .product(kit.soybean.id)
                .map(|product| product.name.as_str()),
            Some("Soja")
        );
    }

    #[tokio::test]
    async fn rows_come_newest_day_first_then_newest_purchase_then_tax_name() {
        let kit = Kit::new();
        let senar = kit.withholding_tax("Senar", 20, true);
        let funrural = kit.withholding_tax("Funrural", 163, true);
        let older = purchase(&kit, "2026-03-10", &[senar.clone(), funrural.clone()], true);
        let newer = purchase(&kit, "2026-03-10", std::slice::from_ref(&funrural), true);
        let last_day = purchase(&kit, "2026-03-20", std::slice::from_ref(&funrural), true);
        let first_day = purchase(&kit, "2026-03-01", std::slice::from_ref(&senar), true);

        let response =
            ListPurchaseWithholdingsUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&kit.owner(), request("2026-03-01", "2026-03-31"))
                .await
                .unwrap();

        let order: Vec<(Uuid, &str)> = response
            .data
            .iter()
            .map(|entry| (entry.purchase_id, entry.tax_name.as_str()))
            .collect();
        assert_eq!(
            order,
            [
                (last_day.id(), "Funrural"),
                (newer.id(), "Funrural"),
                (older.id(), "Funrural"),
                (older.id(), "Senar"),
                (first_day.id(), "Senar"),
            ]
        );
    }

    #[tokio::test]
    async fn the_period_includes_both_of_its_days_and_leaves_the_others_out() {
        let kit = Kit::new();
        let funrural = kit.withholding_tax("Funrural", 163, true);
        for day in ["2026-02-28", "2026-03-01", "2026-03-31", "2026-04-01"] {
            purchase(&kit, day, std::slice::from_ref(&funrural), true);
        }

        let response =
            ListPurchaseWithholdingsUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&kit.owner(), request("2026-03-01", "2026-03-31"))
                .await
                .unwrap();

        let days: Vec<_> = response
            .data
            .iter()
            .map(|entry| entry.purchased_on)
            .collect();
        assert_eq!(days, [date("2026-03-31"), date("2026-03-01")]);
        assert_eq!(response.totals[0].amount, 97_800);
    }

    #[tokio::test]
    async fn the_status_filter_keeps_only_the_withheld_or_only_the_reverted() {
        let kit = Kit::new();
        let funrural = kit.withholding_tax("Funrural", 163, true);
        let withheld = purchase(&kit, "2026-03-10", std::slice::from_ref(&funrural), true);
        let mut undone = purchase(&kit, "2026-03-25", std::slice::from_ref(&funrural), true);
        undone.undo(false, None);
        undone.cancel_withholdings(&[funrural.id()]);
        kit.store.seed(|state| state.purchases[1] = undone.clone());
        let usecase =
            ListPurchaseWithholdingsUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let with_status = |status: &str| ListPurchaseWithholdingsRequest {
            status: Some(status.to_string()),
            ..request("2026-03-01", "2026-03-31")
        };

        let only_withheld = usecase
            .handle(&kit.owner(), with_status("withheld"))
            .await
            .unwrap();
        let only_reverted = usecase
            .handle(&kit.owner(), with_status("reverted"))
            .await
            .unwrap();
        let canceled = usecase.handle(&kit.owner(), with_status("canceled")).await;

        let ids = |response: &ListPurchaseWithholdingsResponse| -> Vec<Uuid> {
            response
                .data
                .iter()
                .map(|entry| entry.purchase_id)
                .collect()
        };
        assert_eq!(ids(&only_withheld), [withheld.id()]);
        assert_eq!(only_withheld.totals[0].reverted, 0);
        assert_eq!(ids(&only_reverted), [undone.id()]);
        assert_eq!(only_reverted.totals[0].reverted, 48_900);
        assert!(matches!(
            canceled,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "status",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn the_totals_cover_the_whole_filtered_set_and_the_page_is_bounded() {
        let kit = Kit::new();
        let funrural = kit.withholding_tax("Funrural", 163, true);
        for day in ["2026-03-10", "2026-03-11", "2026-03-12"] {
            purchase(&kit, day, std::slice::from_ref(&funrural), true);
        }
        let usecase =
            ListPurchaseWithholdingsUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let paged = |page, per_page| ListPurchaseWithholdingsRequest {
            page,
            per_page,
            ..request("2026-03-01", "2026-03-31")
        };

        let second = usecase
            .handle(&kit.owner(), paged(Some(2), Some(1)))
            .await
            .unwrap();

        assert_eq!(second.data.len(), 1);
        assert_eq!(second.data[0].purchased_on, date("2026-03-11"));
        assert_eq!(
            (second.meta.page, second.meta.per_page, second.meta.total),
            (2, 1, 3)
        );
        assert_eq!(second.totals[0].amount, 146_700);
        for (page, per_page, field) in [
            (Some(0), None, "page"),
            (None, Some(0), "per_page"),
            (None, Some(101), "per_page"),
        ] {
            assert!(matches!(
                usecase.handle(&kit.owner(), paged(page, per_page)).await,
                Err(UseCaseError::Domain(DomainError::Invalid { field: got, .. })) if got == field
            ));
        }
    }

    #[tokio::test]
    async fn filters_by_tax_producer_and_status() {
        let kit = Kit::new();
        let funrural = kit.withholding_tax("Funrural", 163, true);
        let senar = kit.withholding_tax("Senar", 20, true);
        purchase(&kit, "2026-03-10", &[funrural.clone(), senar.clone()], true);
        let usecase =
            ListPurchaseWithholdingsUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let by_tax = usecase
            .handle(
                &kit.owner(),
                ListPurchaseWithholdingsRequest {
                    tax_id: Some(senar.id()),
                    ..request("2026-03-01", "2026-03-31")
                },
            )
            .await
            .unwrap();
        let reverted = usecase
            .handle(
                &kit.owner(),
                ListPurchaseWithholdingsRequest {
                    status: Some("reverted".to_string()),
                    ..request("2026-03-01", "2026-03-31")
                },
            )
            .await
            .unwrap();
        let other_producer = usecase
            .handle(
                &kit.owner(),
                ListPurchaseWithholdingsRequest {
                    producer_id: Some(kit.buyer),
                    ..request("2026-03-01", "2026-03-31")
                },
            )
            .await
            .unwrap();

        assert_eq!(by_tax.data.len(), 1);
        assert_eq!(by_tax.data[0].tax_id, senar.id());
        assert!(reverted.data.is_empty());
        assert!(other_producer.data.is_empty());
    }

    #[tokio::test]
    async fn another_company_sees_nothing_and_a_bad_period_or_status_is_invalid() {
        let kit = Kit::new();
        let other = Kit::new();
        let funrural = kit.withholding_tax("Funrural", 163, true);
        purchase(&kit, "2026-03-10", &[funrural], true);
        let usecase =
            ListPurchaseWithholdingsUseCase::new(other.repositories.clone(), other.ports.clone());

        let foreign = usecase
            .handle(&other.owner(), request("2026-03-01", "2026-03-31"))
            .await
            .unwrap();
        assert!(foreign.data.is_empty() && foreign.totals.is_empty());
        assert!(matches!(
            usecase
                .handle(&other.owner(), request("2026-03-31", "2026-03-01"))
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "to",
                ..
            }))
        ));
        for status in ["paid", "canceled"] {
            match usecase
                .handle(
                    &other.owner(),
                    ListPurchaseWithholdingsRequest {
                        status: Some(status.to_string()),
                        ..request("2026-03-01", "2026-03-31")
                    },
                )
                .await
            {
                Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => {
                    assert_eq!(field, "status");
                    assert_eq!(message, "Situação inválida.");
                }
                other => panic!(
                    "expected invalid status for {status}, got {:?}",
                    other.err()
                ),
            }
        }
    }

    #[tokio::test]
    async fn requires_purchase_read() {
        let kit = Kit::new();

        assert!(matches!(
            ListPurchaseWithholdingsUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.member(&["withholding_tax:read"]),
                    request("2026-03-01", "2026-03-31")
                )
                .await,
            Err(UseCaseError::Forbidden("purchase:read"))
        ));
    }

    #[tokio::test]
    async fn the_period_follows_the_competence_by_default_and_rows_carry_it() {
        use crate::enterprise::value_objects::competence::{
            Competence, CompetenceSource, Resolution,
        };

        let kit = Kit::new();
        let funrural = kit.withholding_tax("Funrural", 163, true);
        let mut moved = purchase(&kit, "2026-09-28", std::slice::from_ref(&funrural), true);
        moved.set_competence(Competence::resolved(&Resolution {
            month: date("2026-10-01"),
            source: CompetenceSource::FiscalInvoice,
            warnings: vec![],
            ignored: vec![],
        }));
        kit.store.seed(|state| state.purchases[0] = moved.clone());
        let usecase =
            ListPurchaseWithholdingsUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let october = |period: Option<&str>| ListPurchaseWithholdingsRequest {
            period: period.map(str::to_string),
            ..request("2026-10-01", "2026-10-31")
        };

        let by_purchase = usecase
            .handle(&kit.owner(), october(Some("purchased_on")))
            .await
            .unwrap();
        let by_competence = usecase.handle(&kit.owner(), october(None)).await.unwrap();
        let named = usecase
            .handle(&kit.owner(), october(Some("competence")))
            .await
            .unwrap();
        let wrong = usecase.handle(&kit.owner(), october(Some("month"))).await;

        assert!(by_purchase.data.is_empty());
        assert_eq!(by_competence.data.len(), 1);
        assert_eq!(named.data.len(), 1);
        assert_eq!(by_competence.data[0].competence, date("2026-10-01"));
        assert_eq!(
            by_competence.data[0].competence_source,
            CompetenceSource::FiscalInvoice
        );
        assert_eq!(by_competence.data[0].competence_pending, None);
        assert!(matches!(
            wrong,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "period",
                ..
            }))
        ));
    }
}
