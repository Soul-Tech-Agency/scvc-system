//! #155, part 2 against Postgres: a note linked to a purchase answered without one, and what
//! accepting its tax writes.
use super::*;
use crate::application::usecases::purchase::get::{GetPurchaseRequest, GetPurchaseUseCase};
use crate::application::usecases::purchase::late_note::LateNote;
use crate::application::usecases::purchase::update::{
    UpdatePurchaseRequest, UpdatePurchaseUseCase,
};

const VALUE: i64 = 3_000_000;

impl Case {
    async fn answer(&self, purchase: &Purchase, note: ProducerNote) {
        UpdatePurchaseUseCase::new(self.docs.repositories.clone(), self.docs.kit.ports.clone())
            .handle(
                &self.docs.owner(),
                UpdatePurchaseRequest {
                    id: purchase.id(),
                    producer_note: Some(note),
                    ..UpdatePurchaseRequest::default()
                },
            )
            .await
            .unwrap();
    }

    async fn without_note(&self, purchased_on: &str) -> Purchase {
        let purchase = self.purchase(purchased_on).await;
        self.answer(&purchase, ProducerNote::WithoutNote).await;
        purchase
    }

    async fn late_note(&self, purchase: &Purchase) -> Option<LateNote> {
        GetPurchaseUseCase::new(self.docs.repositories.clone(), self.docs.kit.ports.clone())
            .handle(
                &self.docs.owner(),
                GetPurchaseRequest {
                    id: purchase.id(),
                    farm: false,
                },
            )
            .await
            .unwrap()
            .late_note
    }

    async fn bill(&self, purchase: &Purchase) -> Title {
        let id = self.payable_of(purchase).await;
        let company_id = self.docs.company_id();
        let titles = &self.docs.repositories.titles;
        titles.find(company_id, id).await.unwrap().unwrap()
    }
}

#[sqlx::test(migrations = false)]
async fn accepting_the_late_note_puts_the_tax_on_the_guide_of_the_notes_month(pool: PgPool) {
    let case = Case::new(&pool).await;
    let invoiced = case.without_note("2026-09-28").await;
    let attached = case.without_note("2026-09-29").await;
    let waits = case.without_note("2026-09-30").await;
    assert!(case.late_note(&invoiced).await.is_none());

    case.note(&invoiced, Some("2026-10-02"), 1, false).await;
    case.attach_key(&attached, &nfe_key("2610", "55")).await;

    assert!(case.late_note(&waits).await.is_none());
    for purchase in [&invoiced, &attached] {
        let offer = case.late_note(purchase).await.unwrap();
        assert!(!offer.paid);
        assert_eq!(offer.withheld, Some(FUNRURAL));
        assert_eq!(offer.current_net, Some(VALUE));
        assert_eq!(offer.new_net, Some(VALUE - FUNRURAL));
        assert_eq!(case.bill(purchase).await.amount(), VALUE);
        assert!(case.stored(purchase).await.withholdings().is_empty());
    }
    assert!(case.month("2026-09-01").await.is_none());
    assert!(case.month("2026-10-01").await.is_none());

    case.answer(&invoiced, ProducerNote::WithNote).await;

    assert_eq!(case.bill(&invoiced).await.amount(), VALUE - FUNRURAL);
    assert_eq!(case.amount("2026-10-01").await, FUNRURAL);
    assert!(case.month("2026-09-01").await.is_none());
    assert!(case.late_note(&invoiced).await.is_none());

    case.docs
        .settle(&case.bill(&attached).await, 400_000, 0, 0)
        .await;
    assert!(case.late_note(&attached).await.unwrap().paid);
    assert_eq!(case.amount("2026-10-01").await, FUNRURAL);

    let company_id = case.docs.company_id();
    let repository = &case.docs.repositories.purchase_withholdings;
    for (company, purchase, noted) in [
        (company_id, &invoiced, true),
        (company_id, &attached, true),
        (company_id, &waits, false),
        (Uuid::now_v7(), &invoiced, false),
    ] {
        let found = repository.has_note(company, purchase.id()).await.unwrap();
        assert_eq!(found, noted);
    }
}
