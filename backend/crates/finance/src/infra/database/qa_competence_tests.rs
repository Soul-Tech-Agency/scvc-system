//! QA (agent/qa-whf1): spec `withholding-competence-by-nf.md` AC-2, AC-2a, AC-2b, AC-9, AC-18
//! against Postgres, through the real documents write and the recompute.
use shared_kernel::storage::OriginalName;

use super::*;
use crate::application::usecases::document::create::CreateForm;

impl Case {
    async fn attach_nota(
        &self,
        purchase: &Purchase,
        pairs: &[(&str, &str)],
        original_name: Option<&str>,
        marker: &str,
    ) -> Uuid {
        let payable = self.payable_of(purchase).await;
        self.docs
            .attach(
                CreateForm {
                    fields: fields(pairs),
                    original_name: original_name.and_then(OriginalName::new),
                    ..form(DocType::NotaFiscal, &[LinkTarget::Title(payable)])
                },
                pdf(marker),
            )
            .await
            .view
            .document
            .id()
    }

    async fn dry(
        &self,
        force: bool,
    ) -> crate::application::repositories::traits::competence_mover::Planned {
        match self
            .mover()
            .dry_run(&self.plan_request(force))
            .await
            .unwrap()
        {
            Recomputed::Planned(planned) => planned,
            other => panic!("expected a plan, got {other:?}"),
        }
    }
}

#[sqlx::test(migrations = false)]
async fn ac_2b_a_keyless_nota_with_a_typed_october_date_moves_with_source_document(pool: PgPool) {
    let case = Case::new(&pool).await;
    let purchase = case.purchase("2026-09-28").await;

    case.attach_nota(
        &purchase,
        &[("issued_on", "2026-10-02")],
        Some("nota-produtor.pdf"),
        "typed",
    )
    .await;

    let stored = case.stored(&purchase).await;
    assert_eq!(stored.competence().month(), month("2026-10-01"));
    assert_eq!(stored.competence().source().as_str(), "document");
    assert_eq!(case.amount("2026-09-01").await, 0);
    assert_eq!(case.amount("2026-10-01").await, FUNRURAL);
}

#[sqlx::test(migrations = false)]
async fn ac_2a_the_key_month_wins_over_a_typed_september_date(pool: PgPool) {
    let case = Case::new(&pool).await;
    let purchase = case.purchase("2026-09-28").await;
    let key = nfe_key("2610", "55");

    case.attach_nota(
        &purchase,
        &[("access_key", &key), ("issued_on", "2026-09-28")],
        None,
        &key,
    )
    .await;

    let stored = case.stored(&purchase).await;
    assert_eq!(stored.competence().month(), month("2026-10-01"));
    assert_eq!(stored.competence().source().as_str(), "access_key");
    assert_eq!(case.amount("2026-10-01").await, FUNRURAL);
}

#[sqlx::test(migrations = false)]
async fn ac_2_a_key_found_only_in_the_original_file_name_moves_the_purchase(pool: PgPool) {
    let case = Case::new(&pool).await;
    let purchase = case.purchase("2026-09-28").await;
    let key = nfe_key("2610", "55");

    case.attach_nota(
        &purchase,
        &[],
        Some(&format!("NFe{key}-procNFe.pdf")),
        "named",
    )
    .await;

    let stored = case.stored(&purchase).await;
    assert_eq!(stored.competence().month(), month("2026-10-01"));
    assert_eq!(stored.competence().source().as_str(), "access_key");
    assert_eq!(case.amount("2026-10-01").await, FUNRURAL);
}

#[sqlx::test(migrations = false)]
async fn q7_default_a_broken_key_never_lets_its_typed_date_count(pool: PgPool) {
    let case = Case::new(&pool).await;
    let purchase = case.purchase("2026-09-28").await;
    let mut broken = nfe_key("2610", "55");
    let last = broken.pop().unwrap();
    broken.push(if last == '0' { '1' } else { '0' });

    case.attach_nota(
        &purchase,
        &[("issued_on", "2026-10-02")],
        Some(&format!("{broken}.pdf")),
        "broken",
    )
    .await;

    let stored = case.stored(&purchase).await;
    assert_eq!(stored.competence().month(), month("2026-09-01"));
    assert_eq!(stored.competence().source().as_str(), "purchased_on");
    assert_eq!(case.amount("2026-09-01").await, FUNRURAL);
    let planned = case.dry(false).await;
    assert!(
        planned
            .ignored
            .iter()
            .any(|(id, note)| *id == purchase.id() && note.reason.as_str() == "check_digit"),
        "{:?}",
        planned.ignored
    );
}

#[sqlx::test(migrations = false)]
async fn ac_9_a_link_into_a_paid_october_is_held_entering_and_moves_nothing(pool: PgPool) {
    let case = Case::new(&pool).await;
    let _october = case.purchase("2026-10-05").await;
    case.settle_month("2026-10-01", 1_000).await;
    let september = case.purchase("2026-09-28").await;

    case.note(&september, Some("2026-10-02"), 1, false).await;

    let stored = case.stored(&september).await;
    assert_eq!(stored.competence().month(), month("2026-09-01"));
    let pending = stored.competence().pending().unwrap();
    assert_eq!(pending.month(), month("2026-10-01"));
    assert_eq!(pending.reason().as_str(), "held_entering_settled");
    assert_eq!(case.amount("2026-09-01").await, FUNRURAL);
    assert_eq!(case.amount("2026-10-01").await, FUNRURAL);
}

#[sqlx::test(migrations = false)]
async fn ac_18_a_forced_apply_never_empties_a_paid_month_and_applies_the_rest(pool: PgPool) {
    let case = Case::new(&pool).await;
    let alone = case.purchase("2026-08-20").await;
    case.settle_month("2026-08-01", FUNRURAL).await;
    let free = case.purchase("2026-09-28").await;
    case.note(&alone, Some("2026-10-02"), 1, true).await;
    case.note(&free, Some("2026-10-03"), 1, true).await;

    let dry = case.dry(true).await;
    let outcome = |id: Uuid| {
        dry.plan
            .items
            .iter()
            .find(|item| item.purchase_id == id)
            .and_then(|item| item.outcome)
            .map(|outcome| outcome.as_str())
    };
    assert_eq!(outcome(alone.id()), Some("emptying_settled_month"));
    assert_eq!(outcome(free.id()), Some("move"));

    let Recomputed::Planned(_) = case.apply(true, &dry.digest).await else {
        panic!("expected the apply");
    };

    assert_eq!(case.amount("2026-08-01").await, FUNRURAL);
    assert_eq!(case.amount("2026-09-01").await, 0);
    assert_eq!(case.amount("2026-10-01").await, FUNRURAL);
    let held = case.stored(&alone).await;
    assert_eq!(held.competence().month(), month("2026-08-01"));
    assert_eq!(
        held.competence().pending().unwrap().reason().as_str(),
        "emptying_settled_month"
    );
    assert_eq!(
        case.stored(&free).await.competence().month(),
        month("2026-10-01")
    );
}
