//! The guides of a month read by themselves, whatever withheld what (#155, AC-34, AC-35, AC-37 and
//! AC-38). No version writes a second guide or a guide's reversal yet, so both are made by hand.
use shared_kernel::{Actor, DomainError, PageRequest, UseCaseError};
use uuid::Uuid;

use super::guides::{ListGuidesRequest, ListGuidesResponse, ListGuidesUseCase};
use super::list::{
    ListPurchaseWithholdingsRequest, ListPurchaseWithholdingsResponse,
    ListPurchaseWithholdingsUseCase,
};
use super::waiting_tests::{draft, guide, priced, store};
use crate::application::repositories::traits::purchase_withholding_repository::Guide;
use crate::application::repositories::traits::title_repository::{TitleFilter, TitleStatusFilter};
use crate::application::repositories::traits::unit_of_work::Changes;
use crate::application::usecases::fixtures::{Kit, date, owner};
use crate::application::usecases::reversal::asked_by;
use crate::application::usecases::title::get::{
    GetTitleRequest, GetTitleUseCase, ReversedPurchase,
};
use crate::application::usecases::withholding::{cancel, changed};
use crate::enterprise::entities::offset::{Offset, OffsetRecord};
use crate::enterprise::entities::purchase::Purchase;
use crate::enterprise::entities::settlement::Settlement;
use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft, title_status};
use crate::enterprise::entities::withholding_tax::WithholdingTax;
use crate::enterprise::value_objects::offset_purpose::OffsetPurpose;
use crate::enterprise::value_objects::reversal_reason::ReversalReason;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOriginKind;
use crate::enterprise::value_objects::withholding_status::WithholdingStatus;

/// The next guide of the month `first` is of.
fn next_guide(kit: &Kit, first: &Title, last: i16, amount: i64) -> Title {
    let mut title = Title::new(TitleDraft {
        company_id: kit.company_id,
        kind: TitleKind::Payable,
        partner_id: Some(kit.government),
        description: &format!("{} (guia {})", first.description(), last + 1),
        category_id: first.category_id(),
        origin: first.origin(),
        installments: vec![InstallmentDraft {
            due_on: first.installments()[0].due_on(),
            amount,
        }],
    })
    .unwrap();
    title.number_after(last).unwrap();
    kit.store_title(&title);
    title
}

fn reversal(kit: &Kit, amount: i64) -> OffsetRecord {
    OffsetRecord {
        id: Uuid::now_v7(),
        company_id: kit.company_id,
        purpose: OffsetPurpose::Reversal,
        contract_id: None,
        sale_id: None,
        amount,
        settled_on: date("2026-12-10"),
        created_at: shared_kernel::now(),
        deleted_at: None,
        reason: Some(ReversalReason::WithholdingLeftMonth.reason(None)),
        created_by: None,
        reversed_by: None,
        reversal_reason: None,
        intercompany_settlement_id: None,
        reason_code: Some(ReversalReason::WithholdingLeftMonth),
        purchase_id: None,
    }
}

fn reverse(kit: &Kit, title: &Title, record: OffsetRecord) -> Title {
    let offset = Offset::restore(record).unwrap();
    let taken = Settlement::offset(
        kit.company_id,
        offset.id(),
        title.id(),
        1,
        offset.amount(),
        offset.settled_on(),
    )
    .unwrap();
    let reduced = kit.pay(title, offset.amount());
    kit.store.seed(|state| {
        state.offsets.push(offset);
        state.settlements.push(taken);
    });
    reduced
}

fn undone(mut purchase: Purchase, reverted: &[Uuid]) -> Purchase {
    purchase.undo(true, None);
    purchase.cancel_withholdings(reverted);
    purchase
}

/// The example of the spec: guide 1 paid with A and B, then B undone; guide 2 emptied when E was
/// undone; guide 3 with C, undone too, and D.
struct November {
    kit: Kit,
    funrural: WithholdingTax,
    guides: [Title; 3],
    a: Uuid,
    b: Uuid,
    d: Uuid,
}

fn november() -> November {
    let kit = Kit::new();
    let funrural = kit.withholding_tax("Funrural", 163, true);
    let taxes = std::slice::from_ref(&funrural);
    let buy = |sacks_count| priced(draft(&kit, "2026-11-05", sacks_count, None, taxes));
    let first = guide(&kit, &funrural, "2026-11-01", 48_900);
    let second = next_guide(&kit, &first, 1, 16_300);
    let third = next_guide(&kit, &first, 2, 29_340);
    kit.pay(&first, 48_900);
    reverse(&kit, &second, reversal(&kit, 16_300));
    reverse(&kit, &third, reversal(&kit, 9_780));

    let a = store(&kit, buy(200));
    let b = store(&kit, undone(buy(100), &[funrural.id()]));
    let mut e = undone(buy(100), &[]);
    e.put_on_guide(second.id());
    store(&kit, e);
    let mut c = undone(buy(60), &[]);
    c.put_on_guide(third.id());
    store(&kit, c);
    let mut d = buy(120);
    d.put_on_guide(third.id());
    let d = store(&kit, d);
    November {
        kit,
        funrural,
        guides: [first, second, third],
        a,
        b,
        d,
    }
}

async fn guides(
    kit: &Kit,
    actor: &Actor,
    period: (&str, &str),
    tax_id: Option<Uuid>,
) -> Result<ListGuidesResponse, UseCaseError> {
    ListGuidesUseCase::new(kit.repositories.clone())
        .handle(
            actor,
            ListGuidesRequest {
                from: date(period.0),
                to: date(period.1),
                tax_id,
            },
        )
        .await
}

const NOVEMBER: (&str, &str) = ("2026-11-10", "2026-11-20");

async fn withheld(
    kit: &Kit,
    producer_id: Option<Uuid>,
    status: Option<&str>,
) -> ListPurchaseWithholdingsResponse {
    ListPurchaseWithholdingsUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.owner(),
            ListPurchaseWithholdingsRequest {
                page: None,
                per_page: None,
                from: date("2026-11-01"),
                to: date("2026-11-30"),
                tax_id: None,
                producer_id,
                status: status.map(str::to_string),
                period: None,
            },
        )
        .await
        .unwrap()
}

type Figures<'a> = (&'a str, i64, [i64; 5], &'static str);

/// Name, number, `[original, reversed, paid, open, difference]` and situation.
fn figures(guide: &Guide) -> Figures<'_> {
    (
        guide.description.as_str(),
        guide.number,
        [
            guide.amount,
            guide.reversed,
            guide.paid(),
            guide.open(),
            guide.difference,
        ],
        guide.status(),
    )
}

#[tokio::test]
async fn the_months_total_counts_only_the_guides_in_force() {
    let november = november();
    let kit = &november.kit;

    let listed = guides(kit, &kit.owner(), NOVEMBER, None).await.unwrap();

    assert_eq!(
        listed.data.iter().map(figures).collect::<Vec<_>>(),
        [
            (
                "Funrural retido em 11/2026",
                1,
                [48_900, 0, 48_900, 0, 16_300],
                "settled"
            ),
            (
                "Funrural retido em 11/2026 (guia 2)",
                2,
                [16_300, 16_300, 0, 0, 0],
                "reversed"
            ),
            (
                "Funrural retido em 11/2026 (guia 3)",
                3,
                [29_340, 9_780, 0, 19_560, 0],
                "open"
            ),
        ]
    );
    assert_eq!(
        (
            listed.in_force,
            listed.paid,
            listed.open,
            listed.reversed_count
        ),
        (68_460, 48_900, 19_560, 1)
    );
    let of_the_list = withheld(kit, None, None).await;
    assert_eq!(of_the_list.meta.total, 3);
    assert_eq!(of_the_list.totals[0].amount, listed.in_force);
    let [paid, emptied, open]: [Guide; 3] = listed.data.try_into().unwrap();
    assert_eq!(open.due_on, date("2026-12-18"));
    assert!(!open.is_overdue(date("2026-12-18")) && open.is_overdue(date("2026-12-19")));
    assert!(!paid.is_overdue(date("2026-12-19")) && !emptied.is_overdue(date("2026-12-19")));
}

#[tokio::test]
async fn the_three_states_of_a_guide_read_the_same_on_every_screen() {
    let november = november();
    let kit = &november.kit;
    let listed = guides(kit, &kit.owner(), NOVEMBER, None).await.unwrap();

    for guide in &listed.data {
        let bill = GetTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), GetTitleRequest { id: guide.title_id })
            .await
            .unwrap();
        let reversed = bill.labels.reversed_share(guide.title_id, None);
        assert_eq!(reversed, guide.reversed);
        assert_eq!(
            title_status(&bill.data.title, 0, reversed),
            guide.status(),
            "{}",
            guide.description
        );
        assert_eq!(bill.labels.guide(guide.title_id), Some(guide));
    }
    for (status, expected) in [
        (None, vec![1, 2, 3]),
        (Some(TitleStatusFilter::Open), vec![3]),
        (Some(TitleStatusFilter::Settled), vec![1]),
        (Some(TitleStatusFilter::Reversed), vec![2]),
    ] {
        let found = kit
            .repositories
            .titles
            .list(
                kit.company_id,
                &TitleFilter {
                    origin: Some(TitleOriginKind::MonthlyWithholding),
                    status,
                    ..TitleFilter::default()
                },
                date("2026-12-10"),
                &PageRequest::new(None, None).unwrap(),
            )
            .await
            .unwrap();
        let mut numbers: Vec<i16> = found.items.iter().map(Title::origin_seq).collect();
        numbers.sort();
        assert_eq!(numbers, expected, "{status:?}");
    }
}

#[tokio::test]
async fn a_reversal_is_never_listed_as_a_payment_of_the_bill() {
    let kit = Kit::new();
    let maria = Uuid::now_v7();
    kit.members.set(kit.company_id, maria, "Maria");
    let funrural = kit.withholding_tax("Funrural", 163, true);
    let left = store(&kit, draft(&kit, "2026-11-05", 100, None, &[]));
    let bill = guide(&kit, &funrural, "2026-11-01", 48_900);
    let reduced = reverse(
        &kit,
        &bill,
        OffsetRecord {
            settled_on: date("2026-12-12"),
            created_by: Some(maria),
            purchase_id: Some(left),
            ..reversal(&kit, 16_300)
        },
    );
    reverse(&kit, &reduced, reversal(&kit, 9_780));

    let shown = GetTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(&kit.owner(), GetTitleRequest { id: bill.id() })
        .await
        .unwrap();

    let lines: Vec<_> = shown
        .reversals
        .iter()
        .map(|line| {
            let by = line
                .offset
                .created_by()
                .and_then(|id| shown.labels.member(id));
            (
                line.offset.settled_on(),
                line.offset.amount(),
                line.offset.reason(),
                by,
                line.purchase.clone(),
            )
        })
        .collect();
    let reason = Some("Retenção saiu do mês");
    assert_eq!(
        lines,
        [
            (date("2026-12-10"), 9_780, reason, None, None),
            (
                date("2026-12-12"),
                16_300,
                reason,
                Some("Maria"),
                Some(ReversedPurchase {
                    id: left,
                    purchased_on: date("2026-11-05"),
                    product_name: Some("Soja".to_string()),
                })
            ),
        ]
    );
    assert!(shown.reversed_payments.is_empty());
    let read = shown.labels.guide(bill.id()).unwrap();
    assert_eq!((read.paid(), read.open()), (0, 22_820));
}

#[tokio::test]
async fn a_withheld_amount_is_listed_once_with_its_own_guide() {
    let november = november();
    let kit = &november.kit;
    let taxes = std::slice::from_ref(&november.funrural);
    let [first, _, third] = &november.guides;
    let october = store(kit, priced(draft(kit, "2026-10-05", 100, None, taxes)));

    let listed = withheld(kit, None, None).await;

    let mut rows: Vec<_> = listed
        .data
        .iter()
        .map(|entry| {
            let guide = entry.guide.as_ref().unwrap();
            (
                guide.number,
                guide.title_id,
                entry.amount,
                entry.status,
                entry.purchase_id,
            )
        })
        .collect();
    rows.sort_by_key(|(number, _, amount, ..)| (*number, *amount));
    assert_eq!(
        rows,
        [
            (
                1,
                first.id(),
                16_300,
                WithholdingStatus::Reverted,
                november.b
            ),
            (
                1,
                first.id(),
                32_600,
                WithholdingStatus::Withheld,
                november.a
            ),
            (
                3,
                third.id(),
                19_560,
                WithholdingStatus::Withheld,
                november.d
            ),
        ]
    );
    let without_guide =
        ListPurchaseWithholdingsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                ListPurchaseWithholdingsRequest {
                    page: None,
                    per_page: None,
                    from: date("2026-10-01"),
                    to: date("2026-10-31"),
                    tax_id: None,
                    producer_id: None,
                    status: None,
                    period: None,
                },
            )
            .await
            .unwrap();
    assert_eq!(without_guide.data[0].purchase_id, october);
    assert_eq!(without_guide.data[0].guide, None);
}

#[tokio::test]
async fn the_guides_block_shows_whole_guides_whatever_the_filter() {
    let november = november();
    let kit = &november.kit;
    let senar = kit.withholding_tax("Senar", 20, true);
    guide(kit, &senar, "2026-10-01", 2_000);
    guide(kit, &senar, "2026-11-01", 3_000);
    let of = async |period, tax_id| {
        guides(kit, &kit.owner(), period, tax_id)
            .await
            .unwrap()
            .data
            .into_iter()
            .map(|guide| (guide.tax_name, guide.month, guide.number))
            .collect::<Vec<_>>()
    };
    let funrural = |number: i64| ("Funrural".to_string(), date("2026-11-01"), number);
    let senar_of = |month| ("Senar".to_string(), date(month), 1_i64);

    assert_eq!(
        of(("2026-10-31", "2026-11-01"), None).await,
        [
            senar_of("2026-10-01"),
            funrural(1),
            funrural(2),
            funrural(3),
            senar_of("2026-11-01"),
        ]
    );
    assert_eq!(
        of(NOVEMBER, Some(senar.id())).await,
        [senar_of("2026-11-01")]
    );
    assert!(of(("2026-12-01", "2026-12-31"), None).await.is_empty());

    let only_reverted = withheld(kit, Some(kit.producer), Some("reverted")).await;
    assert_eq!(only_reverted.data.len(), 1);
    let whole = only_reverted.data[0].guide.as_ref().unwrap();
    assert_eq!(
        (whole.amount, whole.paid(), whole.difference),
        (48_900, 48_900, 16_300)
    );
}

#[tokio::test]
async fn the_guides_of_a_period_need_both_permissions_and_a_valid_period() {
    let november = november();
    let kit = &november.kit;

    for held in ["purchase:read", "title:read"] {
        let refused = guides(kit, &kit.member(&[held]), NOVEMBER, None).await;
        assert!(matches!(refused, Err(UseCaseError::Forbidden(_))), "{held}");
    }
    let clerk = kit.member(&["purchase:read", "title:read"]);
    let read = guides(kit, &clerk, NOVEMBER, None).await.unwrap();
    assert_eq!(read.data.len(), 3);

    let backwards = guides(kit, &clerk, ("2026-11-20", "2026-11-10"), None).await;
    assert!(matches!(
        backwards,
        Err(UseCaseError::Domain(DomainError::Invalid {
            field: "to",
            ..
        }))
    ));

    let foreign = guides(kit, &owner(Uuid::now_v7()), NOVEMBER, None)
        .await
        .unwrap();
    assert!(foreign.data.is_empty());
    assert_eq!((foreign.in_force, foreign.reversed_count), (0, 0));
}

#[tokio::test]
async fn an_amount_leaves_only_its_own_guide_and_a_reversal_there_is_no_payment() {
    let november = november();
    let repositories = &november.kit.repositories;
    let funrural = november.funrural.id();
    for (id, amount, paid) in [(november.a, 32_600, true), (november.d, 19_560, false)] {
        let stored = repositories
            .purchases
            .find(november.kit.company_id, id)
            .await
            .unwrap()
            .unwrap();

        let mut without_tax = stored.clone();
        without_tax.withhold(&[]).unwrap();
        let deltas = changed(repositories, &stored, &mut without_tax, false, false)
            .await
            .map(|(deltas, _)| deltas);
        let mut undone = stored.clone();
        let months = cancel(
            repositories,
            &november.kit.system(),
            &mut undone,
            asked_by(&november.kit.system(), ReversalReason::WithholdingLeftMonth),
            false,
            &mut Changes::default(),
        )
        .await
        .unwrap();

        let status = undone.withholdings()[0].status();
        if paid {
            assert!(matches!(
                deltas,
                Err(UseCaseError::Domain(DomainError::Rule {
                    code: "withholding_month_settled",
                    ..
                }))
            ));
            assert_eq!((status, months.len()), (WithholdingStatus::Reverted, 0));
        } else {
            assert_eq!(deltas.unwrap(), [(funrural, -amount)]);
            assert!(without_tax.withholdings().is_empty());
            assert_eq!(status, WithholdingStatus::Canceled);
            let left: Vec<_> = months
                .iter()
                .map(|change| (change.purchase_id, change.delta))
                .collect();
            assert_eq!(left, [(id, -amount)]);
        }
    }
}

#[tokio::test]
async fn a_tax_that_grows_is_saved_whatever_its_guide_has_paid() {
    for paid in [16_300, 1, 0] {
        let kit = Kit::new();
        let funrural = kit.withholding_tax("Funrural", 163, true);
        let taxes = std::slice::from_ref(&funrural);
        let first = guide(&kit, &funrural, "2026-11-01", 16_300);
        if paid > 0 {
            kit.pay(&first, paid);
        }
        let before = priced(draft(&kit, "2026-11-05", 100, None, taxes));
        let mut after = priced(draft(&kit, "2026-11-05", 120, None, taxes));

        let (deltas, left) = changed(&kit.repositories, &before, &mut after, false)
            .await
            .unwrap();

        assert_eq!(deltas, [(funrural.id(), 3_260)]);
        assert!(left.is_empty());
    }
}

/// R$ 163,00 on guide 1, with `paid` there, and R$ 32,60 on guide 2, with nothing paid.
fn split(kit: &Kit, paid: i64) -> (Purchase, [Title; 2]) {
    let funrural = kit.withholding_tax("Funrural", 163, true);
    let first = guide(kit, &funrural, "2026-11-01", 32_600);
    let second = next_guide(kit, &first, 1, 3_260);
    if paid > 0 {
        kit.pay(&first, paid);
    }
    let mut split = priced(draft(
        kit,
        "2026-11-05",
        120,
        None,
        std::slice::from_ref(&funrural),
    ));
    split.put_part_on_guide(second.id(), 3_260);
    store(kit, split.clone());
    (split, [first, second])
}

#[tokio::test]
async fn a_tax_taken_off_leaves_the_unpaid_guide_and_stays_on_the_paid_one() {
    let kit = Kit::new();
    let (split, [_, second]) = split(&kit, 1);
    let tax_id = split.withholdings()[0].tax_id();
    assert_eq!(withheld(&kit, None, None).await.data.len(), 2);
    let mut without_tax = split.clone();
    without_tax.withhold(&[]).unwrap();

    let (deltas, left) = changed(&kit.repositories, &split, &mut without_tax, true)
        .await
        .unwrap();

    assert_eq!(deltas, [(tax_id, -3_260)]);
    assert_eq!(left[&tax_id], [(second.id(), 3_260)]);
    let kept = &without_tax.withholdings()[0];
    assert_eq!(kept.status(), WithholdingStatus::Reverted);
    assert_eq!(kept.by_guide(), [(None, 16_300)]);
}

#[tokio::test]
async fn a_tax_is_not_taken_off_when_one_of_its_guides_is_paid_in_full() {
    let kit = Kit::new();
    let (split, _) = split(&kit, 32_600);
    let mut without_tax = split.clone();
    without_tax.withhold(&[]).unwrap();

    let refused = changed(&kit.repositories, &split, &mut without_tax, true).await;

    assert!(matches!(
        refused,
        Err(UseCaseError::Domain(DomainError::Rule {
            code: "withholding_month_settled",
            ..
        }))
    ));
    assert!(without_tax.withholdings().is_empty());
}

#[tokio::test]
async fn an_undone_purchase_leaves_each_of_its_guides_by_the_rule_of_that_guide() {
    for (paid, status, pieces) in [
        (32_600, WithholdingStatus::Reverted, vec![(None, 16_300)]),
        (0, WithholdingStatus::Canceled, vec![(None, 19_560)]),
    ] {
        let kit = Kit::new();
        let (split, [first, second]) = split(&kit, paid);
        let mut undone = split.clone();
        undone.undo(false, None);
        let mut changes = Changes::default();

        let months = cancel(
            &kit.repositories,
            &kit.system(),
            &mut undone,
            asked_by(&kit.system(), ReversalReason::PurchaseUndone),
            true,
            &mut changes,
        )
        .await
        .unwrap();

        let left: Vec<_> = months
            .iter()
            .map(|change| (change.exit.as_ref().unwrap().guide_id, change.delta))
            .collect();
        if paid > 0 {
            assert_eq!(left, [(second.id(), -3_260)]);
        } else {
            assert_eq!(left, [(first.id(), -16_300), (second.id(), -3_260)]);
        }
        assert_eq!(undone.withholdings()[0].status(), status);
        assert_eq!(undone.withholdings()[0].by_guide(), pieces);
        assert_eq!(undone.competence().pending(), None);
    }
}
