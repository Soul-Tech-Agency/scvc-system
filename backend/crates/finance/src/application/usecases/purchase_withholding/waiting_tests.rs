//! The purchases that wait for the producer's note, guide by guide (#155, AC-1 to AC-6).
use chrono::NaiveDate;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::guides_waiting::{
    ListGuidesWaitingRequest, ListGuidesWaitingResponse, ListGuidesWaitingUseCase,
};
use super::purchases_waiting::{
    ListPurchasesWaitingRequest, ListPurchasesWaitingResponse, ListPurchasesWaitingUseCase,
};
use crate::application::usecases::fixtures::{Kit, date, owner, sacks};
use crate::application::usecases::title::get::{GetTitleRequest, GetTitleUseCase};
use crate::enterprise::entities::monthly_withholding::{MonthlyWithholding, describe};
use crate::enterprise::entities::purchase::{Purchase, PurchaseDraft};
use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
use crate::enterprise::entities::withholding_tax::WithholdingTax;
use crate::enterprise::value_objects::producer_note::ProducerNote;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

/// A purchase at R$ 100,00 per saca, before it is stored.
pub(super) fn draft(
    kit: &Kit,
    purchased_on: &str,
    sacks_count: i64,
    note: Option<ProducerNote>,
    taxes: &[WithholdingTax],
) -> Purchase {
    let mut purchase = Purchase::new(PurchaseDraft {
        company_id: kit.company_id,
        producer_id: kit.producer,
        product_id: kit.soybean.id,
        quantity: sacks(sacks_count),
        purchased_on: date(purchased_on),
        purchased_at: None,
        harvest_id: None,
    })
    .unwrap();
    if let Some(note) = note {
        purchase.answer_note(note).unwrap();
    }
    purchase.withhold(taxes).unwrap();
    purchase
}

pub(super) fn store(kit: &Kit, purchase: Purchase) -> Uuid {
    let id = purchase.id();
    kit.store.seed(|state| state.purchases.push(purchase));
    id
}

pub(super) fn priced(mut purchase: Purchase) -> Purchase {
    purchase
        .price_by_contract(Uuid::now_v7(), 10_000, None)
        .unwrap();
    purchase
}

/// The month's guide of a tax, as the purchases make it.
pub(super) fn guide(kit: &Kit, tax: &WithholdingTax, month: &str, amount: i64) -> Title {
    let monthly = MonthlyWithholding::new(tax, date(month));
    let title = Title::new(TitleDraft {
        company_id: kit.company_id,
        kind: TitleKind::Payable,
        partner_id: Some(kit.government),
        description: &describe(tax.name(), monthly.month()),
        category_id: kit.expense().id(),
        origin: TitleOrigin::MonthlyWithholding(monthly.id()),
        installments: vec![InstallmentDraft {
            due_on: monthly.due_on(),
            amount,
        }],
    })
    .unwrap();
    kit.store
        .seed(|state| state.monthly_withholdings.push(monthly));
    kit.store_title(&title);
    title
}

async fn guides(
    kit: &Kit,
    actor: &Actor,
    guides: Option<&str>,
    competence: Option<&str>,
) -> Result<ListGuidesWaitingResponse, UseCaseError> {
    ListGuidesWaitingUseCase::new(kit.repositories.clone())
        .handle(
            actor,
            ListGuidesWaitingRequest {
                guides: guides.map(str::to_string),
                competence: competence.map(date),
            },
        )
        .await
}

async fn purchases(
    kit: &Kit,
    actor: &Actor,
    title_id: Uuid,
    page: Option<u32>,
    per_page: Option<u32>,
) -> Result<ListPurchasesWaitingResponse, UseCaseError> {
    ListPurchasesWaitingUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            actor,
            ListPurchasesWaitingRequest {
                title_id,
                page,
                per_page,
            },
        )
        .await
}

fn names(response: &ListGuidesWaitingResponse) -> Vec<&str> {
    response
        .data
        .iter()
        .map(|guide| guide.title_description.as_str())
        .collect()
}

fn months(dates: &[&str]) -> Vec<NaiveDate> {
    dates.iter().copied().map(date).collect()
}

#[tokio::test]
async fn a_purchase_with_a_tax_withheld_and_no_note_waits_for_a_note() {
    let kit = Kit::new();
    let funrural = kit.withholding_tax("Funrural", 163, true);
    let taxes = std::slice::from_ref(&funrural);
    let buy = |day, count, note| store(&kit, priced(draft(&kit, day, count, note, taxes)));
    let not_asked = buy("2026-11-20", 60, None);
    let here = buy("2026-11-05", 200, Some(ProducerNote::WithNote));
    let to_come = buy("2026-11-10", 100, Some(ProducerNote::NoteToCome));
    let title = guide(&kit, &funrural, "2026-11-01", 58_680);

    let list = guides(&kit, &kit.owner(), None, None).await.unwrap();
    let rows = purchases(&kit, &kit.owner(), title.id(), None, None)
        .await
        .unwrap();

    assert_eq!(names(&list), ["Funrural retido em 11/2026"]);
    let waiting = &list.data[0];
    assert_eq!(waiting.title_id, title.id());
    assert_eq!(waiting.due_on, date("2026-12-18"));
    assert!(!waiting.paid);
    assert_eq!((waiting.purchase_ids.len(), waiting.amount), (3, 58_680));
    assert_eq!((list.purchases_count, list.amount), (3, 58_680));
    assert_eq!(list.months, months(&["2026-11-01"]));
    assert_eq!(list.paid_purchases_count, 0);
    let answers: Vec<_> = rows
        .data
        .iter()
        .map(|row| (row.purchase_id, row.amount, row.producer_note))
        .collect();
    assert_eq!(
        answers,
        [
            (here, 32_600, Some(ProducerNote::WithNote)),
            (to_come, 16_300, Some(ProducerNote::NoteToCome)),
            (not_asked, 9_780, None),
        ]
    );
    let first = &rows.data[0];
    assert_eq!(first.gross_value, 2_000_000);
    assert_eq!(first.purchased_on, date("2026-11-05"));
    assert_eq!(first.tax_name, "Funrural");
    assert_eq!(first.rate.as_decimal(), "1.63");
    assert_eq!(
        rows.labels.partner(first.producer_id),
        Some("João da Silva")
    );
    assert_eq!(
        rows.labels
            .product(first.product_id)
            .map(|product| product.name.as_str()),
        Some("Soja")
    );
}

#[tokio::test]
async fn only_taxes_in_force_of_live_purchases_wait_for_a_note() {
    let kit = Kit::new();
    let funrural = kit.withholding_tax("Funrural", 163, true);
    let taxes = std::slice::from_ref(&funrural);
    let bought = |note| draft(&kit, "2026-11-05", 100, Some(note), taxes);
    let on_the_payroll = draft(&kit, "2026-11-05", 100, Some(ProducerNote::WithNote), &[]);
    let without_note = draft(
        &kit,
        "2026-11-05",
        100,
        Some(ProducerNote::WithoutNote),
        &[],
    );
    let mut undone = priced(bought(ProducerNote::NoteToCome));
    undone.undo(false, None);
    undone.cancel_withholdings(&[]);
    let mut undone_with_its_bill = priced(bought(ProducerNote::NoteToCome));
    undone_with_its_bill.undo(true, None);
    let mut reverted = priced(bought(ProducerNote::NoteToCome));
    let left = reverted.withholdings()[0].clone();
    reverted.withhold(&[]).unwrap();
    reverted.keep_reverted(&left);
    for purchase in [
        priced(on_the_payroll),
        priced(without_note),
        bought(ProducerNote::WithNote),
        undone,
        undone_with_its_bill,
        reverted,
    ] {
        store(&kit, purchase);
    }
    let title = guide(&kit, &funrural, "2026-11-01", 32_600);

    let list = guides(&kit, &kit.owner(), None, None).await.unwrap();
    let rows = purchases(&kit, &kit.owner(), title.id(), None, None)
        .await
        .unwrap();

    assert!(list.data.is_empty() && rows.data.is_empty());
    assert_eq!((list.purchases_count, list.amount), (0, 0));
    assert_eq!(list.months, months(&[]));
}

#[tokio::test]
async fn the_waiting_list_starts_with_the_guides_still_to_pay_by_due_date() {
    let kit = Kit::new();
    let senar = kit.withholding_tax("Senar", 20, true);
    let funrural = kit.withholding_tax("Funrural", 163, true);
    let buy = |day, taxes: &[WithholdingTax]| {
        store(
            &kit,
            priced(draft(&kit, day, 100, Some(ProducerNote::NoteToCome), taxes)),
        )
    };
    buy("2026-11-05", &[funrural.clone(), senar.clone()]);
    buy("2026-10-05", std::slice::from_ref(&funrural));
    buy("2026-09-05", &[funrural.clone(), senar.clone()]);
    guide(&kit, &senar, "2026-11-01", 2_000);
    guide(&kit, &funrural, "2026-11-01", 16_300);
    guide(&kit, &funrural, "2026-10-01", 16_300);
    for (tax, amount) in [(&funrural, 16_300), (&senar, 2_000)] {
        kit.pay(&guide(&kit, tax, "2026-09-01", amount), amount);
    }

    let open = guides(&kit, &kit.owner(), None, None).await.unwrap();
    let paid = guides(&kit, &kit.owner(), Some("paid"), None)
        .await
        .unwrap();
    let november = guides(&kit, &kit.owner(), Some("open"), Some("2026-11-15"))
        .await
        .unwrap();

    assert_eq!(
        names(&open),
        [
            "Funrural retido em 10/2026",
            "Funrural retido em 11/2026",
            "Senar retido em 11/2026"
        ]
    );
    assert!(open.data.iter().all(|guide| !guide.paid));
    assert_eq!((open.purchases_count, open.amount), (2, 34_600));
    assert_eq!(open.months, months(&["2026-11-01", "2026-10-01"]));
    assert_eq!(open.paid_purchases_count, 1);
    assert_eq!(
        names(&paid),
        ["Funrural retido em 09/2026", "Senar retido em 09/2026"]
    );
    assert!(paid.data.iter().all(|guide| guide.paid));
    assert_eq!(paid.data[0].due_on, date("2026-10-20"));
    assert_eq!((paid.purchases_count, paid.amount), (1, 18_300));
    assert_eq!(paid.months, months(&["2026-09-01"]));
    assert_eq!(names(&november), names(&open)[1..]);
    assert_eq!((november.purchases_count, november.amount), (1, 18_300));
    assert_eq!(november.months, open.months);
    assert_eq!(november.paid_purchases_count, 1);
}

#[tokio::test]
async fn the_bill_of_a_guide_says_how_many_purchases_wait_for_a_note() {
    let kit = Kit::new();
    let funrural = kit.withholding_tax("Funrural", 163, true);
    let taxes = std::slice::from_ref(&funrural);
    let mut ids = Vec::new();
    for day in ["2026-11-05", "2026-11-10", "2026-12-05"] {
        let note = Some(ProducerNote::NoteToCome);
        ids.push(store(&kit, priced(draft(&kit, day, 100, note, taxes))));
    }
    let november = guide(&kit, &funrural, "2026-11-01", 32_600);
    let empty = guide(&kit, &funrural, "2026-10-01", 16_300);
    let manual = kit.manual_title(TitleKind::Payable, "2026-12-18", 1_000);
    let reader = kit.member(&["title:read"]);
    let waiting = async |title: &Title| {
        GetTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&reader, GetTitleRequest { id: title.id() })
            .await
            .unwrap()
            .waiting_for_note
    };

    let told = waiting(&november).await.unwrap();

    assert_eq!(
        (told.purchase_ids.as_slice(), told.amount),
        (&ids[..2], 32_600)
    );
    assert!(waiting(&empty).await.is_none());
    assert!(waiting(&manual).await.is_none());
}

#[tokio::test]
async fn the_purchases_of_a_guide_come_the_oldest_first_and_by_page() {
    let kit = Kit::new();
    let funrural = kit.withholding_tax("Funrural", 163, true);
    let taxes = std::slice::from_ref(&funrural);
    let buy = |day| {
        let note = Some(ProducerNote::NoteToCome);
        store(&kit, priced(draft(&kit, day, 100, note, taxes)))
    };
    let (last, first, second) = (buy("2026-11-20"), buy("2026-11-05"), buy("2026-11-05"));
    buy("2026-12-05");
    let title = guide(&kit, &funrural, "2026-11-01", 48_900);
    let owner = kit.owner();

    let all = purchases(&kit, &owner, title.id(), None, None)
        .await
        .unwrap();
    let page = purchases(&kit, &owner, title.id(), Some(2), Some(1))
        .await
        .unwrap();
    let no_page = purchases(&kit, &owner, title.id(), Some(0), None).await;

    let ids: Vec<Uuid> = all.data.iter().map(|row| row.purchase_id).collect();
    assert_eq!(ids, [first, second, last]);
    assert_eq!(page.data.len(), 1);
    assert_eq!(page.data[0].purchase_id, second);
    assert_eq!(
        (page.meta.page, page.meta.per_page, page.meta.total),
        (2, 1, 3)
    );
    assert!(matches!(
        no_page,
        Err(UseCaseError::Domain(DomainError::Invalid {
            field: "page",
            ..
        }))
    ));
}

#[tokio::test]
async fn the_waiting_list_needs_only_to_read_purchases() {
    let kit = Kit::new();
    let funrural = kit.withholding_tax("Funrural", 163, true);
    let note = Some(ProducerNote::WithNote);
    let taxes = std::slice::from_ref(&funrural);
    store(&kit, priced(draft(&kit, "2026-11-05", 100, note, taxes)));
    let title = guide(&kit, &funrural, "2026-11-01", 16_300);
    let clerk = kit.member(&["purchase:read"]);
    let stranger = owner(Uuid::now_v7());

    assert_eq!(
        guides(&kit, &clerk, None, None).await.unwrap().data.len(),
        1
    );
    let rows = purchases(&kit, &clerk, title.id(), None, None)
        .await
        .unwrap();
    assert_eq!(rows.data.len(), 1);

    let cashier = kit.member(&["title:read"]);
    let refused = [
        guides(&kit, &cashier, None, None).await.err(),
        purchases(&kit, &cashier, title.id(), None, None)
            .await
            .err(),
    ];
    for error in refused {
        assert!(matches!(error, Some(UseCaseError::Forbidden(name)) if name == "purchase:read"));
    }
    let foreign = guides(&kit, &stranger, None, None).await.unwrap();
    assert!(foreign.data.is_empty() && foreign.months.is_empty());
    let foreign = purchases(&kit, &stranger, title.id(), None, None)
        .await
        .unwrap();
    assert_eq!((foreign.data.len(), foreign.meta.total), (0, 0));
    assert!(matches!(
        guides(&kit, &clerk, Some("late"), None).await,
        Err(UseCaseError::Domain(DomainError::Invalid {
            field: "guides",
            ..
        }))
    ));
}
