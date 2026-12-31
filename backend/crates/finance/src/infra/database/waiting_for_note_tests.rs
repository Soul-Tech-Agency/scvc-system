//! #155, part 1 against Postgres: which links take a purchase off the list of the ones that wait
//! for the producer's note, and what each guide says.
use std::collections::BTreeSet;

use shared_kernel::PageRequest;

use super::*;
use crate::application::repositories::traits::purchase_withholding_repository::WaitingGuide;

impl Case {
    async fn waiting_guides(&self, company_id: Uuid) -> Vec<WaitingGuide> {
        self.docs
            .repositories
            .purchase_withholdings
            .guides_waiting_for_note(company_id, None)
            .await
            .unwrap()
    }

    async fn waiting(&self) -> BTreeSet<Uuid> {
        self.waiting_guides(self.docs.company_id())
            .await
            .into_iter()
            .flat_map(|guide| guide.purchase_ids)
            .collect()
    }

    /// A note of September, as `fiscal` tells it.
    async fn tell(&self, invoice_id: Uuid, direction: &str, status: &str, link: (&str, Uuid)) {
        ProjectFiscalNoteUseCase::new(self.docs.repositories.documents.clone())
            .handle(
                &Actor::system(None, self.docs.company_id()),
                &FiscalNoteChanged {
                    company_id: self.docs.company_id(),
                    invoice_id,
                    access_key: None,
                    direction: direction.to_string(),
                    status: status.to_string(),
                    operation: Some(link.0.to_string()),
                    operation_id: Some(link.1),
                    version: if status == "active" { 1 } else { 2 },
                    issued_on: Some(date("2026-09-10")),
                    replay: false,
                    number: None,
                    homologation: false,
                },
            )
            .await
            .unwrap();
    }
}

fn ids(purchases: &[&Purchase]) -> BTreeSet<Uuid> {
    purchases.iter().map(|purchase| purchase.id()).collect()
}

#[sqlx::test(migrations = false)]
async fn a_linked_note_takes_the_purchase_off_the_waiting_list(pool: PgPool) {
    let case = Case::new(&pool).await;
    let invoiced = case.purchase("2026-09-05").await;
    let billed = case.purchase("2026-09-06").await;
    let attached = case.purchase("2026-09-07").await;
    let waits = case.purchase("2026-09-08").await;
    let all = ids(&[&invoiced, &billed, &attached, &waits]);
    assert_eq!(case.waiting().await, all);

    let (of_purchase, of_bill) = (Uuid::now_v7(), Uuid::now_v7());
    let purchase = ("purchase", invoiced.id());
    let bill = ("title", case.payable_of(&billed).await);
    case.tell(of_purchase, "received", "active", purchase).await;
    case.tell(of_bill, "received", "active", bill).await;
    let no_key = LinkTarget::Title(case.payable_of(&attached).await);
    let document = case
        .docs
        .attach(form(DocType::NotaFiscal, &[no_key]), pdf("nota"))
        .await
        .view
        .document
        .id();
    let issued = ("purchase", waits.id());
    case.tell(Uuid::now_v7(), "issued", "active", issued).await;
    let another_paper = LinkTarget::Title(case.payable_of(&waits).await);
    case.docs
        .attach(form(DocType::Outro, &[another_paper]), pdf("romaneio"))
        .await;
    assert_eq!(case.waiting().await, ids(&[&waits]));

    case.tell(of_purchase, "received", "inactive", purchase)
        .await;
    case.tell(of_bill, "received", "inactive", bill).await;
    let link: Uuid = sqlx::query_scalar(
        "SELECT id FROM finance.document_links WHERE document_id = $1 AND unlinked_at IS NULL",
    )
    .bind(document)
    .fetch_one(&pool)
    .await
    .unwrap();
    UnlinkDocumentUseCase::new(case.docs.documents())
        .handle(&case.docs.owner(), document, link)
        .await
        .unwrap();
    assert_eq!(case.waiting().await, all);
}

#[sqlx::test(migrations = false)]
async fn each_guide_says_what_waits_in_it_and_whether_it_was_paid(pool: PgPool) {
    let case = Case::new(&pool).await;
    let october = case.purchase("2026-10-05").await;
    let last = case.purchase("2026-09-06").await;
    let first = case.purchase("2026-09-05").await;
    let undone = case.purchase("2026-09-07").await;
    case.settle_month("2026-09-01", 1_000).await;
    RejectPurchaseUseCase::new(case.docs.repositories.clone())
        .handle(
            &Actor::system(None, case.docs.company_id()),
            RejectPurchaseRequest {
                purchase_id: undone.id(),
                code: "insufficient_stock".to_string(),
                inbox: inbox("finance.PurchaseRejected"),
            },
        )
        .await
        .unwrap();
    let september = case.month("2026-09-01").await.unwrap();
    assert_eq!(september.amount(), 3 * FUNRURAL);
    case.settle_month("2026-09-01", 3 * FUNRURAL - 1_000).await;
    case.settle_month("2026-10-01", 1_000).await;

    let company_id = case.docs.company_id();
    let guides = case.waiting_guides(company_id).await;
    let told: Vec<_> = guides
        .iter()
        .map(|guide| {
            (
                guide.title_description.as_str(),
                guide.month,
                guide.due_on,
                guide.paid,
                guide.amount,
            )
        })
        .collect();
    assert_eq!(
        told,
        [
            (
                "Funrural retido em 09/2026",
                month("2026-09-01"),
                date("2026-10-20"),
                true,
                2 * FUNRURAL
            ),
            (
                "Funrural retido em 10/2026",
                month("2026-10-01"),
                date("2026-11-20"),
                false,
                FUNRURAL
            ),
        ]
    );
    assert_eq!(guides[0].title_id, september.id());
    assert_eq!(guides[1].purchase_ids, [october.id()]);

    let repository = &case.docs.repositories.purchase_withholdings;
    let only_september = repository
        .guides_waiting_for_note(company_id, Some(september.id()))
        .await
        .unwrap();
    assert_eq!(only_september, guides[..1]);
    for (page, purchase) in [(1, &first), (2, &last)] {
        let page = PageRequest::new(Some(page), Some(1)).unwrap();
        let rows = repository
            .purchases_waiting_for_note(company_id, september.id(), &page)
            .await
            .unwrap();
        assert_eq!((rows.total, rows.items.len()), (2, 1));
        let row = &rows.items[0];
        assert_eq!(row.purchase_id, purchase.id());
        assert_eq!((row.gross_value, row.amount), (3_000_000, FUNRURAL));
        assert_eq!(
            (row.tax_name.as_str(), row.rate),
            ("Funrural", case.funrural.rate())
        );
        assert_eq!(row.producer_note, Some(ProducerNote::WithNote));
    }

    let stranger = Uuid::now_v7();
    assert!(case.waiting_guides(stranger).await.is_empty());
    let foreign = repository
        .purchases_waiting_for_note(
            stranger,
            september.id(),
            &PageRequest::new(None, None).unwrap(),
        )
        .await
        .unwrap();
    assert_eq!((foreign.total, foreign.items.len()), (0, 0));
}
