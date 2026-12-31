//! The producer's note that arrives after the purchase was answered without one (#155, G-7).
use chrono::NaiveDate;
use shared_kernel::UseCaseError;

use crate::application::usecases::Repositories;
use crate::application::usecases::period_lock::closed_months;
use crate::application::usecases::withholding::choose_taxes;
use crate::enterprise::entities::purchase::{Purchase, PurchaseWithholding};
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::competence::Resolved;
use crate::enterprise::value_objects::producer_note::ProducerNote;

/// What the note would change in the purchase, with the taxes its producer withholds today:
/// computed at each reading, never stored.
pub struct LateNote {
    /// Something was settled on the producer's bill, so nothing changes any more.
    pub paid: bool,
    pub taxes: Vec<PurchaseWithholding>,
    /// `None` without a price, as the two below.
    pub withheld: Option<i64>,
    pub current_net: Option<i64>,
    pub new_net: Option<i64>,
    /// The closed month that refuses the change.
    pub closed_month: Option<NaiveDate>,
}

/// `None` when there is nothing to say: no note linked, no tax to withhold, or a purchase that has
/// a note or was undone.
pub async fn late_note(
    repositories: &Repositories,
    purchase: &Purchase,
    bill: Option<&Title>,
) -> Result<Option<LateNote>, UseCaseError> {
    let company_id = purchase.company_id();
    if purchase.producer_note() != Some(ProducerNote::WithoutNote)
        || purchase.check_open().is_err()
        || !repositories
            .purchase_withholdings
            .has_note(company_id, purchase.id())
            .await?
    {
        return Ok(None);
    }
    let taxes = choose_taxes(repositories, company_id, purchase.producer_id(), None).await?;
    let mut with_note = purchase.clone();
    with_note.answer_note(ProducerNote::WithNote)?;
    if taxes.is_empty() || with_note.withhold(&taxes).is_err() {
        return Ok(None);
    }

    let paid = bill.is_some_and(Title::has_settlements);
    let mut months = Vec::new();
    if !paid {
        months.push(purchase.competence().month());
        if purchase.status() == CommercialStatus::Pending
            && let Resolved::Known(resolution) = repositories
                .competence
                .resolve(company_id, purchase.id(), today())
                .await?
        {
            months.push(resolution.month);
        }
    }

    Ok(Some(LateNote {
        paid,
        taxes: taxes
            .iter()
            .filter_map(|tax| {
                with_note
                    .withholdings()
                    .iter()
                    .find(|withholding| withholding.tax_id() == tax.id())
                    .cloned()
            })
            .collect(),
        withheld: with_note.withheld_value(),
        current_net: purchase.net_value(),
        new_net: with_note.net_value(),
        closed_month: closed_months(repositories, company_id, &months)
            .await?
            .first()
            .copied(),
    }))
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;
    use uuid::Uuid;

    use super::super::get::{GetPurchaseRequest, GetPurchaseUseCase};
    use super::super::update::{UpdatePurchaseRequest, UpdatePurchaseUseCase};
    use super::*;
    use crate::application::usecases::fixtures::{Kit, date, sacks};
    use crate::enterprise::entities::purchase::PurchaseDraft;
    use crate::enterprise::entities::title::{InstallmentDraft, TitleDraft};
    use crate::enterprise::value_objects::competence::FiscalDate;
    use crate::enterprise::value_objects::title_kind::TitleKind;
    use crate::enterprise::value_objects::title_origin::TitleOrigin;

    const VALUE: i64 = 1_000_000;

    fn answered(kit: &Kit, note: Option<ProducerNote>) -> Purchase {
        let mut purchase = Purchase::new(PurchaseDraft {
            company_id: kit.company_id,
            producer_id: kit.producer,
            product_id: kit.soybean.id,
            quantity: sacks(100),
            purchased_on: date("2026-11-05"),
            purchased_at: None,
            harvest_id: None,
        })
        .unwrap();
        if let Some(note) = note {
            purchase.answer_note(note).unwrap();
        }
        purchase
    }

    fn store(kit: &Kit, purchase: &Purchase) {
        kit.store
            .seed(|state| state.purchases.push(purchase.clone()));
    }

    /// 100 sacas at R$ 100,00, with the producer's bill of R$ 10.000,00.
    fn bought(kit: &Kit, note: Option<ProducerNote>) -> (Purchase, Title) {
        let mut purchase = answered(kit, note);
        purchase
            .price_by_contract(Uuid::now_v7(), 10_000, None)
            .unwrap();
        store(kit, &purchase);
        let bill = Title::new(TitleDraft {
            company_id: kit.company_id,
            kind: TitleKind::Payable,
            partner_id: Some(kit.producer),
            description: "Compra de Soja",
            category_id: kit.expense().id(),
            origin: TitleOrigin::Purchase(purchase.id()),
            installments: vec![InstallmentDraft {
                due_on: date("2026-11-05"),
                amount: VALUE,
            }],
        })
        .unwrap();
        kit.store_title(&bill);
        (purchase, bill)
    }

    fn link_a_note(kit: &Kit, purchase: &Purchase, issued_on: &str) {
        let note = FiscalDate {
            invoice_id: Uuid::now_v7(),
            issued_on: Some(date(issued_on)),
        };
        kit.store.seed(|state| {
            state
                .competence_sources
                .insert(purchase.id(), (vec![note], vec![]));
        });
    }

    async fn read_in(kit: &Kit, purchase: &Purchase, farm: bool) -> Option<LateNote> {
        GetPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["purchase:read"]),
                GetPurchaseRequest {
                    id: purchase.id(),
                    farm,
                },
            )
            .await
            .unwrap()
            .late_note
    }

    async fn read(kit: &Kit, purchase: &Purchase) -> Option<LateNote> {
        read_in(kit, purchase, false).await
    }

    async fn accept(kit: &Kit, purchase: &Purchase) -> Result<Purchase, UseCaseError> {
        UpdatePurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdatePurchaseRequest {
                    id: purchase.id(),
                    producer_note: Some(ProducerNote::WithNote),
                    ..UpdatePurchaseRequest::default()
                },
            )
            .await
            .map(|response| response.data)
    }

    fn figures(note: &LateNote) -> (bool, Option<i64>, Option<i64>, Option<i64>) {
        (note.paid, note.withheld, note.current_net, note.new_net)
    }

    const OFFER: (bool, Option<i64>, Option<i64>, Option<i64>) =
        (false, Some(16_300), Some(VALUE), Some(983_700));

    #[tokio::test]
    async fn a_late_note_before_the_payment_offers_the_tax_and_writes_nothing() {
        let kit = Kit::new();
        kit.withholding_tax("Senar", 20, false);
        kit.withholding_tax("Funrural", 163, true);
        let (purchase, bill) = bought(&kit, Some(ProducerNote::WithoutNote));
        assert!(read(&kit, &purchase).await.is_none());

        link_a_note(&kit, &purchase, "2026-11-20");
        let offer = read(&kit, &purchase).await.unwrap();

        assert_eq!(figures(&offer), OFFER);
        assert_eq!(offer.closed_month, None);
        let taxes: Vec<_> = offer
            .taxes
            .iter()
            .map(|tax| (tax.name(), tax.rate().as_decimal()))
            .collect();
        assert_eq!(taxes, [("Funrural", "1.63".to_string())]);
        assert_eq!(kit.store.commits(), 0);
        assert_eq!(kit.store.titles(), [bill]);

        let accepted = accept(&kit, &purchase).await.unwrap();
        assert_eq!(accepted.withheld_value(), offer.withheld);
        assert_eq!(accepted.net_value(), offer.new_net);
        assert!(read(&kit, &purchase).await.is_none());
    }

    #[tokio::test]
    async fn a_note_after_any_payment_to_the_producer_only_warns() {
        for paid in [1, 400_000, VALUE] {
            let kit = Kit::new();
            kit.withholding_tax("Funrural", 163, true);
            let (purchase, bill) = bought(&kit, Some(ProducerNote::WithoutNote));
            let bill = kit.pay(&bill, paid);
            link_a_note(&kit, &purchase, "2026-11-20");

            let warning = read(&kit, &purchase).await.unwrap();

            assert_eq!(
                figures(&warning),
                (true, Some(16_300), Some(VALUE), Some(983_700)),
                "{paid}"
            );
            assert_eq!(warning.taxes.len(), 1, "{paid}");
            assert!(
                matches!(
                    accept(&kit, &purchase).await,
                    Err(UseCaseError::Domain(DomainError::Rule {
                        code: "title_has_settlements",
                        ..
                    }))
                ),
                "{paid}"
            );
            assert_eq!(kit.store.commits(), 0, "{paid}");
            assert_eq!(kit.store.titles(), [bill], "{paid}");
        }
    }

    #[tokio::test]
    async fn the_late_note_follows_what_the_producer_was_paid() {
        let kit = Kit::new();
        kit.withholding_tax("Funrural", 163, true);
        let (purchase, bill) = bought(&kit, Some(ProducerNote::WithoutNote));
        link_a_note(&kit, &purchase, "2026-11-20");
        assert_eq!(figures(&read(&kit, &purchase).await.unwrap()), OFFER);

        let mut paid = kit.pay(&bill, 400_000);
        assert!(read(&kit, &purchase).await.unwrap().paid);

        paid.unsettle(1, 400_000).unwrap();
        kit.store_title(&paid);
        assert_eq!(figures(&read(&kit, &purchase).await.unwrap()), OFFER);
    }

    #[tokio::test]
    async fn the_late_note_offers_nothing_it_can_not_do() {
        let kit = Kit::new();
        let funrural = kit.withholding_tax("Funrural", 163, true);
        for note in [
            None,
            Some(ProducerNote::WithNote),
            Some(ProducerNote::NoteToCome),
        ] {
            let (purchase, _) = bought(&kit, note);
            link_a_note(&kit, &purchase, "2026-11-20");
            assert!(read(&kit, &purchase).await.is_none(), "{note:?}");
        }
        for title_kept in [false, true] {
            let mut undone = bought(&kit, Some(ProducerNote::WithoutNote)).0;
            undone.undo(title_kept, None);
            kit.store.seed(|state| {
                state.purchases.retain(|stored| stored.id() != undone.id());
                state.purchases.push(undone.clone());
            });
            link_a_note(&kit, &undone, "2026-11-20");
            assert!(read(&kit, &undone).await.is_none(), "{title_kept}");
        }

        let (purchase, _) = bought(&kit, Some(ProducerNote::WithoutNote));
        link_a_note(&kit, &purchase, "2026-11-20");
        assert!(read(&kit, &purchase).await.is_some());
        assert!(read_in(&kit, &purchase, true).await.is_none());
        kit.store
            .close_month(kit.company_id, purchase.competence().month());
        let closed = read(&kit, &purchase).await.unwrap();
        assert_eq!(figures(&closed), OFFER);
        assert_eq!(closed.closed_month, Some(date("2026-11-01")));
        assert!(matches!(
            accept(&kit, &purchase).await,
            Err(UseCaseError::PeriodClosed { month, .. }) if month == date("2026-11-01")
        ));

        kit.producer_setting(&funrural, false);
        assert!(read(&kit, &purchase).await.is_none());
    }

    #[tokio::test]
    async fn a_late_note_of_a_purchase_without_a_price_has_no_amounts_yet() {
        let kit = Kit::new();
        kit.withholding_tax("Funrural", 163, true);
        let purchase = answered(&kit, Some(ProducerNote::WithoutNote));
        store(&kit, &purchase);
        link_a_note(&kit, &purchase, "2026-12-02");

        let offer = read(&kit, &purchase).await.unwrap();
        assert_eq!(figures(&offer), (false, None, None, None));
        assert_eq!(offer.taxes[0].name(), "Funrural");
        assert_eq!(offer.closed_month, None);

        kit.store.close_month(kit.company_id, date("2026-12-01"));
        let closed = read(&kit, &purchase).await.unwrap();
        assert_eq!(closed.closed_month, Some(date("2026-12-01")));
        assert!(matches!(
            accept(&kit, &purchase).await,
            Err(UseCaseError::PeriodClosed { month, .. }) if month == date("2026-12-01")
        ));
    }
}
