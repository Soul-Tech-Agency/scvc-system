use std::collections::BTreeSet;

use chrono::{Duration, TimeDelta, Utc};
use shared_kernel::{Actor, DomainError, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::preview::{NotChargedPreview, PreviewNotChargedUseCase};
use super::register::{RegisterNotChargedRequest, RegisterNotChargedUseCase};
use super::reverse::{ReverseOffsetRequest, ReverseOffsetUseCase};
use super::token::{PreviewKey, SESSION_CHANNEL, TitleBinding};
use super::{NotChargedInput, PREVIEW_STALE, READ_PERMISSION};
use crate::application::usecases::fixtures::{Kit, assert_typed_text_sits_on_personal_paths};
use crate::application::usecases::settlement::remove::{
    RemoveSettlementRequest, RemoveSettlementUseCase,
};
use crate::enterprise::entities::commission::{Commission, CommissionRecord};
use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::commission_origin::CommissionOrigin;
use crate::enterprise::value_objects::commission_rate::CommissionRate;
use crate::enterprise::value_objects::commission_status::CommissionStatus;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::offset_purpose::OffsetPurpose;
use crate::enterprise::value_objects::offset_reason::REVERSAL_REASON;
use crate::enterprise::value_objects::payment_modality::PaymentModality;
use crate::enterprise::value_objects::pricing::Pricing;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

const REASON: &str = "Combinado com o dono: este serviço não será cobrado.";

fn key() -> PreviewKey {
    PreviewKey::new(&[42u8; 32]).unwrap()
}

fn input(title: &Title, amount: i64) -> NotChargedInput {
    NotChargedInput {
        title_id: title.id(),
        amount,
        settled_on: today(),
        reason: REASON.to_string(),
        version: title.version(),
    }
}

fn title_with(kit: &Kit, kind: TitleKind, origin: TitleOrigin, installments: &[i64]) -> Title {
    let (partner_id, category) = match kind {
        TitleKind::Payable => (Some(kit.supplier), kit.expense()),
        TitleKind::Receivable => (Some(kit.buyer), kit.income()),
    };
    let partner_id = if origin.is_intercompany() {
        None
    } else {
        partner_id
    };
    let title = Title::new(TitleDraft {
        company_id: kit.company_id,
        kind,
        partner_id,
        description: "Manutenção L200",
        category_id: category.id(),
        origin,
        installments: installments
            .iter()
            .enumerate()
            .map(|(index, amount)| InstallmentDraft {
                due_on: today() + Duration::days(30 * (index as i64 + 1)),
                amount: *amount,
            })
            .collect(),
    })
    .unwrap();
    kit.store_title(&title);
    title
}

fn receivable(kit: &Kit, amount: i64) -> Title {
    title_with(kit, TitleKind::Receivable, TitleOrigin::Manual, &[amount])
}

async fn preview(
    kit: &Kit,
    actor: &Actor,
    input: NotChargedInput,
) -> Result<NotChargedPreview, UseCaseError> {
    PreviewNotChargedUseCase::new(kit.repositories.clone(), kit.ports.clone(), key())
        .handle(actor, input)
        .await
        .map(|response| response.data)
}

async fn register(
    kit: &Kit,
    actor: &Actor,
    input: NotChargedInput,
    preview_token: String,
) -> Result<Title, UseCaseError> {
    RegisterNotChargedUseCase::new(kit.repositories.clone(), kit.ports.clone(), key())
        .handle(
            actor,
            RegisterNotChargedRequest {
                input,
                preview_token,
                retry: None,
            },
        )
        .await
        .map(|response| response.data.title)
}

async fn preview_and_register(kit: &Kit, actor: &Actor, title: &Title, amount: i64) -> Title {
    let token = preview(kit, actor, input(title, amount))
        .await
        .unwrap()
        .preview_token
        .unwrap();
    register(kit, actor, input(title, amount), token)
        .await
        .unwrap()
}

async fn reverse(
    kit: &Kit,
    actor: &Actor,
    offset_id: Uuid,
    reason: &str,
    version: i64,
) -> Result<Title, UseCaseError> {
    ReverseOffsetUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            actor,
            ReverseOffsetRequest {
                id: offset_id,
                reason: reason.to_string(),
                version,
            },
        )
        .await
        .map(|response| response.data.title)
}

fn offsets(kit: &Kit) -> Vec<crate::enterprise::entities::offset::Offset> {
    kit.store.state().offsets.clone()
}

fn integration(kit: &Kit) -> Actor {
    Actor::integration(
        Some(Uuid::now_v7()),
        Uuid::now_v7(),
        kit.company_id,
        BTreeSet::from(["title:create".to_string(), "settlement:create".to_string()]),
    )
}

fn assistant(actor: &Actor) -> Actor {
    actor.clone().with_assistant_connection(Uuid::now_v7())
}

fn assert_code(result: Result<impl std::fmt::Debug, UseCaseError>, expected: &str) {
    match result {
        Err(UseCaseError::Domain(DomainError::Rule { code, .. })) => assert_eq!(code, expected),
        other => panic!("expected {expected}, got {other:?}"),
    }
}

fn assert_invalid(result: Result<impl std::fmt::Debug, UseCaseError>, expected: &str) {
    match result {
        Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) => {
            assert_eq!(field, expected)
        }
        Err(UseCaseError::FieldRule { field, .. }) => assert_eq!(field, expected),
        other => panic!("expected invalid {expected}, got {other:?}"),
    }
}

fn assert_forbidden(result: Result<impl std::fmt::Debug, UseCaseError>) {
    assert!(
        matches!(
            result,
            Err(UseCaseError::Forbidden(_) | UseCaseError::ForbiddenBecause { .. })
        ),
        "{result:?}"
    );
}

fn assert_stale(result: Result<impl std::fmt::Debug, UseCaseError>) {
    match result {
        Err(UseCaseError::Conflict { code, message }) => {
            assert_eq!(code, "preview_stale");
            assert_eq!(message, PREVIEW_STALE);
        }
        other => panic!("expected preview_stale, got {other:?}"),
    }
}

#[tokio::test]
async fn the_preview_shows_the_figures_and_writes_nothing() {
    let kit = Kit::new();
    let owner = kit.owner();
    let title = title_with(
        &kit,
        TitleKind::Receivable,
        TitleOrigin::Manual,
        &[100_000, 24_000],
    );

    let preview = preview(&kit, &owner, input(&title, 120_000)).await.unwrap();

    assert_eq!(preview.title.id(), title.id());
    assert_eq!(preview.title.open_amount(), 124_000);
    assert_eq!(
        preview.partner_name.as_deref(),
        Some("Cerealista Boa Safra")
    );
    assert_eq!(preview.issued_on, today());
    assert_eq!(preview.purpose, OffsetPurpose::NotCharged);
    assert_eq!(preview.amount, 120_000);
    assert_eq!(preview.open_after, 4_000);
    let closes: Vec<(i16, i64, i64)> = preview
        .installments
        .iter()
        .map(|closed| (closed.number, closed.open_amount, closed.closes))
        .collect();
    assert_eq!(closes, [(1, 100_000, 100_000), (2, 24_000, 20_000)]);
    assert_eq!(preview.reason, REASON);
    assert!(preview.preview_token.is_some());
    assert_eq!(kit.store.commits(), 0);
}

#[tokio::test]
async fn registers_one_offset_closing_the_receivable_with_no_account() {
    let kit = Kit::new();
    let owner = kit.owner();
    let title = receivable(&kit, 124_000);

    let saved = preview_and_register(&kit, &owner, &title, 124_000).await;

    assert_eq!(saved.open_amount(), 0);
    assert_eq!(saved.version(), title.version() + 1);
    let offsets = offsets(&kit);
    assert_eq!(offsets.len(), 1);
    assert_eq!(offsets[0].purpose(), OffsetPurpose::NotCharged);
    assert_eq!(offsets[0].amount(), 124_000);
    assert_eq!(offsets[0].reason(), Some(REASON));
    assert_eq!(offsets[0].created_by(), owner.user_id());
    let settlements = kit.store.state().settlements.clone();
    assert_eq!(settlements.len(), 1);
    assert!(settlements[0].account_id().is_none());
    assert_eq!(settlements[0].offset_id(), Some(offsets[0].id()));
    assert_eq!(kit.store.action_names(), ["finance.title.not_charged"]);
}

#[tokio::test]
async fn a_part_is_not_charged_and_the_rest_stays_open() {
    let kit = Kit::new();
    let owner = kit.owner();
    let title = receivable(&kit, 11_800);

    let saved = preview_and_register(&kit, &owner, &title, 1_800).await;

    assert_eq!(saved.open_amount(), 10_000);
}

#[tokio::test]
async fn the_creditor_forgives_a_payable() {
    let kit = Kit::new();
    let owner = kit.owner();
    let title = title_with(&kit, TitleKind::Payable, TitleOrigin::Manual, &[5_000]);

    let saved = preview_and_register(&kit, &owner, &title, 5_000).await;

    assert_eq!(saved.open_amount(), 0);
    assert_eq!(offsets(&kit)[0].purpose(), OffsetPurpose::CreditorForgave);
}

#[tokio::test]
async fn no_account_or_transaction_changes_on_register_or_reverse() {
    let kit = Kit::new();
    let owner = kit.owner();
    let account = kit.account("Caixa", 50_000);
    let title = receivable(&kit, 9_000);
    let fingerprint = |kit: &Kit| {
        let state = kit.store.state();
        (state.accounts.clone(), state.transactions.clone())
    };
    let before = fingerprint(&kit);

    let saved = preview_and_register(&kit, &owner, &title, 9_000).await;
    reverse(
        &kit,
        &owner,
        offsets(&kit)[0].id(),
        "Lançado por engano.",
        saved.version(),
    )
    .await
    .unwrap();

    assert_eq!(fingerprint(&kit), before);
    assert_eq!(kit.store.state().accounts[0].id(), account.id());
}

#[tokio::test]
async fn no_amount_is_refused_for_its_size() {
    let kit = Kit::new();
    let owner = kit.owner();
    let title = receivable(&kit, 9_000_000_000_000);

    let saved = preview_and_register(&kit, &owner, &title, 9_000_000_000_000).await;

    assert_eq!(saved.open_amount(), 0);
}

#[tokio::test]
async fn a_non_owner_gets_403_on_every_route_and_nothing_is_written() {
    let kit = Kit::new();
    let owner = kit.owner();
    let member = kit.member(&[
        "title:read",
        "title:update",
        "settlement:create",
        "settlement:delete",
    ]);
    let title = receivable(&kit, 9_000);
    let token = preview(&kit, &owner, input(&title, 9_000))
        .await
        .unwrap()
        .preview_token
        .unwrap();

    assert_forbidden(preview(&kit, &member, input(&title, 9_000)).await);
    assert_forbidden(register(&kit, &member, input(&title, 9_000), token).await);
    let saved = preview_and_register(&kit, &owner, &title, 9_000).await;
    let commits = kit.store.commits();
    assert_forbidden(
        reverse(
            &kit,
            &member,
            offsets(&kit)[0].id(),
            "Lançado por engano.",
            saved.version(),
        )
        .await,
    );
    assert_eq!(kit.store.commits(), commits);
}

#[tokio::test]
async fn an_integration_key_gets_403() {
    let kit = Kit::new();
    let title = receivable(&kit, 9_000);
    let key_actor = integration(&kit);

    assert_forbidden(preview(&kit, &key_actor, input(&title, 9_000)).await);
    assert_forbidden(register(&kit, &key_actor, input(&title, 9_000), "x".to_string()).await);
    assert_forbidden(reverse(&kit, &key_actor, Uuid::now_v7(), "Lançado por engano.", 1).await);
    assert_eq!(kit.store.commits(), 0);
}

#[tokio::test]
async fn the_assistant_gets_the_preview_without_a_token() {
    let kit = Kit::new();
    let owner = kit.owner();
    let title = receivable(&kit, 9_000);

    let preview = preview(&kit, &assistant(&owner), input(&title, 9_000))
        .await
        .unwrap();

    assert_eq!(preview.preview_token, None);
    assert_eq!(preview.open_after, 0);
}

#[tokio::test]
async fn a_non_owner_member_on_the_assistant_gets_403_on_the_preview() {
    let kit = Kit::new();
    let member = kit.member(&["title:read"]);
    let title = receivable(&kit, 9_000);

    assert_forbidden(preview(&kit, &assistant(&member), input(&title, 9_000)).await);
}

#[tokio::test]
async fn a_session_token_replayed_on_the_assistant_gets_403() {
    let kit = Kit::new();
    let owner = kit.owner();
    let title = receivable(&kit, 9_000);
    let token = preview(&kit, &owner, input(&title, 9_000))
        .await
        .unwrap()
        .preview_token
        .unwrap();

    assert_forbidden(register(&kit, &assistant(&owner), input(&title, 9_000), token).await);
    let saved = preview_and_register(&kit, &owner, &title, 9_000).await;
    let commits = kit.store.commits();
    assert_forbidden(
        reverse(
            &kit,
            &assistant(&owner),
            offsets(&kit)[0].id(),
            "Lançado por engano.",
            saved.version(),
        )
        .await,
    );
    assert_eq!(kit.store.commits(), commits);
}

#[tokio::test]
async fn rejects_a_reason_under_ten_characters_over_200_or_with_a_control_character() {
    let kit = Kit::new();
    let owner = kit.owner();
    let title = receivable(&kit, 9_000);

    for reason in [
        "curto",
        "\u{00a0}\u{2003}abcdefg\u{2003}\u{00a0}",
        &"a".repeat(201),
        "Combinado\ncom o dono.",
    ] {
        let mut request = input(&title, 9_000);
        request.reason = reason.to_string();
        assert_invalid(preview(&kit, &owner, request).await, "reason");
    }
    assert_eq!(kit.store.commits(), 0);
}

#[tokio::test]
async fn the_reason_is_stored_trimmed() {
    let kit = Kit::new();
    let owner = kit.owner();
    let title = receivable(&kit, 9_000);
    let mut request = input(&title, 9_000);
    request.reason = format!("\u{3000} {REASON} \u{2003}");
    let token = preview(&kit, &owner, request)
        .await
        .unwrap()
        .preview_token
        .unwrap();
    let mut request = input(&title, 9_000);
    request.reason = format!("\u{3000} {REASON} \u{2003}");

    register(&kit, &owner, request, token).await.unwrap();

    assert_eq!(offsets(&kit)[0].reason(), Some(REASON));
}

#[tokio::test]
async fn rejects_a_date_after_today() {
    let kit = Kit::new();
    let title = receivable(&kit, 9_000);
    let mut request = input(&title, 9_000);
    request.settled_on = today() + Duration::days(1);

    assert_invalid(preview(&kit, &kit.owner(), request).await, "settled_on");
}

#[tokio::test]
async fn rejects_a_date_before_the_title_was_issued() {
    let kit = Kit::new();
    let title = receivable(&kit, 9_000);
    let mut request = input(&title, 9_000);
    request.settled_on = today() - Duration::days(1);

    assert_invalid(preview(&kit, &kit.owner(), request).await, "settled_on");
}

#[tokio::test]
async fn rejects_an_amount_not_above_zero() {
    let kit = Kit::new();
    let title = receivable(&kit, 9_000);

    assert_invalid(
        preview(&kit, &kit.owner(), input(&title, 0)).await,
        "amount",
    );
}

#[tokio::test]
async fn rejects_an_amount_above_the_open_amount() {
    let kit = Kit::new();
    let title = receivable(&kit, 9_000);

    assert_code(
        preview(&kit, &kit.owner(), input(&title, 9_001)).await,
        "settlement_exceeds_installment",
    );
}

#[tokio::test]
async fn a_title_of_another_company_is_not_found() {
    let kit = Kit::new();
    let other = Kit::new();
    let title = receivable(&other, 9_000);

    assert!(matches!(
        preview(&kit, &kit.owner(), input(&title, 9_000)).await,
        Err(UseCaseError::NotFound("title"))
    ));
}

#[tokio::test]
async fn rejects_employee_payment_and_monthly_withholding_titles() {
    let kit = Kit::new();
    for origin in [
        TitleOrigin::EmployeePayment(Uuid::now_v7()),
        TitleOrigin::MonthlyWithholding(Uuid::now_v7()),
    ] {
        let title = title_with(&kit, TitleKind::Payable, origin, &[9_000]);
        assert_code(
            preview(&kit, &kit.owner(), input(&title, 9_000)).await,
            "not_charged_origin_excluded",
        );
    }
}

#[tokio::test]
async fn rejects_a_title_of_a_payroll_category() {
    let kit = Kit::new();
    let title = title_with(&kit, TitleKind::Payable, TitleOrigin::Manual, &[9_000]);
    kit.store.seed(|state| {
        for category in &mut state.categories {
            if category.id() == title.category_id() {
                category.mark_payroll(true).unwrap();
            }
        }
    });

    assert_code(
        preview(&kit, &kit.owner(), input(&title, 9_000)).await,
        "not_charged_origin_excluded",
    );
}

#[tokio::test]
async fn rejects_an_intercompany_title() {
    let kit = Kit::new();
    for (kind, origin) in [
        (
            TitleKind::Receivable,
            TitleOrigin::IntercompanyReceivable(Uuid::now_v7()),
        ),
        (
            TitleKind::Payable,
            TitleOrigin::IntercompanyPayable(Uuid::now_v7()),
        ),
    ] {
        let title = title_with(&kit, kind, origin, &[9_000]);
        assert_code(
            preview(&kit, &kit.owner(), input(&title, 9_000)).await,
            "offset_title_intercompany",
        );
    }
    assert_eq!(kit.store.commits(), 0);
}

fn delivery_commission(kit: &Kit, origin: CommissionOrigin) -> Commission {
    let commission = Commission::restore(CommissionRecord {
        id: Uuid::now_v7(),
        company_id: kit.company_id,
        brokerage_id: Uuid::now_v7(),
        origin,
        earned_on: today(),
        rate: CommissionRate::PerSack(10),
        value: Some(5_000),
        status: CommissionStatus::Earned,
        created_at: Utc::now(),
    })
    .unwrap();
    kit.store
        .seed(|state| state.commissions.push(commission.clone()));
    commission
}

#[tokio::test]
async fn rejects_a_sale_receivable_with_a_live_commission() {
    let kit = Kit::new();
    let sale_id = Uuid::now_v7();
    delivery_commission(&kit, CommissionOrigin::Sale(sale_id));
    let title = title_with(
        &kit,
        TitleKind::Receivable,
        TitleOrigin::Sale(sale_id),
        &[9_000],
    );

    assert_code(
        preview(&kit, &kit.owner(), input(&title, 9_000)).await,
        "not_charged_commission_pending",
    );
}

#[tokio::test]
async fn rejects_a_purchase_payable_with_a_live_commission() {
    let kit = Kit::new();
    let purchase_id = Uuid::now_v7();
    delivery_commission(&kit, CommissionOrigin::Purchase(purchase_id));
    let title = title_with(
        &kit,
        TitleKind::Payable,
        TitleOrigin::Purchase(purchase_id),
        &[9_000],
    );

    assert_code(
        preview(&kit, &kit.owner(), input(&title, 9_000)).await,
        "not_charged_commission_pending",
    );
}

#[tokio::test]
async fn rejects_a_fixation_receivable_whose_contract_has_a_live_commission() {
    let kit = Kit::new();
    let contract = kit.contract(
        ContractKind::Sale,
        1_000,
        Pricing::ToBeFixed,
        PaymentModality::OnFixation,
        None,
        None,
    );
    let fixation = kit.fixation(&contract, 100, 13_000, "2026-03-10");
    kit.brokerage(&contract, CommissionRate::Fixed(50_000), None);
    let title = title_with(
        &kit,
        TitleKind::Receivable,
        TitleOrigin::Fixation(fixation.id()),
        &[9_000],
    );

    assert_code(
        preview(&kit, &kit.owner(), input(&title, 9_000)).await,
        "not_charged_commission_pending",
    );
}

#[tokio::test]
async fn a_sale_receivable_whose_commission_was_canceled_may_be_not_charged() {
    let kit = Kit::new();
    let sale_id = Uuid::now_v7();
    let commission = Commission::restore(CommissionRecord {
        id: Uuid::now_v7(),
        company_id: kit.company_id,
        brokerage_id: Uuid::now_v7(),
        origin: CommissionOrigin::Sale(sale_id),
        earned_on: today(),
        rate: CommissionRate::PerSack(10),
        value: None,
        status: CommissionStatus::Canceled,
        created_at: Utc::now(),
    })
    .unwrap();
    kit.store.seed(|state| state.commissions.push(commission));
    let title = title_with(
        &kit,
        TitleKind::Receivable,
        TitleOrigin::Sale(sale_id),
        &[9_000],
    );

    assert!(
        preview(&kit, &kit.owner(), input(&title, 9_000))
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn a_stale_version_answers_conflict() {
    let kit = Kit::new();
    let title = receivable(&kit, 9_000);
    let mut request = input(&title, 9_000);
    request.version += 1;

    assert!(matches!(
        preview(&kit, &kit.owner(), request).await,
        Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
    ));
}

#[tokio::test]
async fn a_changed_body_after_the_preview_is_stale() {
    let kit = Kit::new();
    let owner = kit.owner();
    let title = receivable(&kit, 9_000);
    let token = preview(&kit, &owner, input(&title, 8_000))
        .await
        .unwrap()
        .preview_token
        .unwrap();

    assert_stale(register(&kit, &owner, input(&title, 9_000), token.clone()).await);
    let mut request = input(&title, 8_000);
    request.reason = format!("{REASON} Outro.");
    assert_stale(register(&kit, &owner, request, token).await);
    assert_eq!(kit.store.commits(), 0);
}

#[tokio::test]
async fn a_title_changed_after_the_preview_is_stale() {
    let kit = Kit::new();
    let owner = kit.owner();
    let title = receivable(&kit, 9_000);
    let token = preview(&kit, &owner, input(&title, 4_000))
        .await
        .unwrap()
        .preview_token
        .unwrap();
    preview_and_register(&kit, &owner, &title, 1_000).await;
    let changed = kit
        .store
        .live_titles()
        .into_iter()
        .find(|t| t.id() == title.id())
        .unwrap();

    assert_stale(register(&kit, &owner, input(&changed, 4_000), token).await);
    assert_eq!(offsets(&kit).len(), 1);
}

#[tokio::test]
async fn a_token_of_another_actor_is_stale() {
    let kit = Kit::new();
    let title = receivable(&kit, 9_000);
    let token = preview(&kit, &kit.owner(), input(&title, 9_000))
        .await
        .unwrap()
        .preview_token
        .unwrap();

    assert_stale(register(&kit, &kit.owner(), input(&title, 9_000), token).await);
}

#[tokio::test]
async fn an_expired_or_forged_token_is_stale() {
    let kit = Kit::new();
    let owner = kit.owner();
    let title = receivable(&kit, 9_000);
    let claims = super::token::PreviewClaims {
        company_id: kit.company_id,
        actor_id: owner.user_id().unwrap(),
        channel: SESSION_CHANNEL,
        titles: vec![TitleBinding {
            id: title.id(),
            version: title.version(),
            open_amount: 9_000,
        }],
        amount: 9_000,
        settled_on: today(),
        reason: REASON.to_string(),
        reverse_commission: false,
        commission_present: false,
    };
    let expired = key().sign(&claims, Utc::now() - TimeDelta::minutes(1));
    let forged = PreviewKey::new(&[1u8; 32])
        .unwrap()
        .sign_now(&claims, Utc::now());
    let mut amount_changed = claims.clone();
    amount_changed.amount = 1_000;
    let other_amount = key().sign_now(&amount_changed, Utc::now());

    assert_stale(register(&kit, &owner, input(&title, 9_000), expired).await);
    assert_stale(register(&kit, &owner, input(&title, 9_000), forged).await);
    assert_stale(register(&kit, &owner, input(&title, 9_000), other_amount).await);
    let valid = key().sign_now(&claims, Utc::now());
    assert!(
        register(&kit, &owner, input(&title, 9_000), valid)
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn two_registers_of_the_last_open_amount_write_once() {
    let kit = Kit::new();
    let owner = kit.owner();
    let title = receivable(&kit, 9_000);
    let token = preview(&kit, &owner, input(&title, 9_000))
        .await
        .unwrap()
        .preview_token
        .unwrap();

    register(&kit, &owner, input(&title, 9_000), token.clone())
        .await
        .unwrap();
    let second = register(&kit, &owner, input(&title, 9_000), token).await;

    assert!(matches!(
        second,
        Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
    ));
    assert_eq!(offsets(&kit).len(), 1);
}

#[tokio::test]
async fn the_audit_record_marks_the_reason_personal_and_readable_with_title_read() {
    let kit = Kit::new();
    let owner = kit.owner();
    let title = receivable(&kit, 9_000);

    preview_and_register(&kit, &owner, &title, 9_000).await;

    let actions = kit.store.actions();
    assert_eq!(actions.len(), 1);
    let action = &actions[0];
    assert_eq!(action.read_permission.as_deref(), Some(READ_PERMISSION));
    assert_eq!(action.subject_ids, vec![kit.buyer]);
    assert_eq!(action.after.as_ref().unwrap()["reason"], REASON);
    assert_eq!(action.after.as_ref().unwrap()["offset"]["amount"], 9_000);
    assert_typed_text_sits_on_personal_paths(action, &[REASON, "Manutenção L200"]);
}

#[tokio::test]
async fn the_reverse_reopens_the_amount_and_keeps_every_row() {
    let kit = Kit::new();
    let owner = kit.owner();
    let title = receivable(&kit, 9_000);
    let saved = preview_and_register(&kit, &owner, &title, 6_000).await;
    let offset_id = offsets(&kit)[0].id();

    let reopened = reverse(
        &kit,
        &owner,
        offset_id,
        "  Lançado por engano.  ",
        saved.version(),
    )
    .await
    .unwrap();

    assert_eq!(reopened.open_amount(), 9_000);
    let offsets = offsets(&kit);
    assert_eq!(offsets.len(), 1);
    assert!(offsets[0].deleted_at().is_some());
    assert_eq!(offsets[0].reversed_by(), owner.user_id());
    assert_eq!(offsets[0].reversal_reason(), Some("Lançado por engano."));
    let settlements = kit.store.state().settlements.clone();
    assert_eq!(settlements.len(), 1);
    assert!(settlements[0].deleted_at().is_some());
    let actions = kit.store.actions();
    let action = actions.last().unwrap();
    assert_eq!(action.action, "finance.title.not_charged_reverse");
    assert_eq!(action.read_permission.as_deref(), Some(READ_PERMISSION));
    assert_typed_text_sits_on_personal_paths(action, &[REASON, "Lançado por engano."]);
}

#[tokio::test]
async fn a_second_reverse_is_not_found() {
    let kit = Kit::new();
    let owner = kit.owner();
    let title = receivable(&kit, 9_000);
    let saved = preview_and_register(&kit, &owner, &title, 9_000).await;
    let offset_id = offsets(&kit)[0].id();
    let reopened = reverse(
        &kit,
        &owner,
        offset_id,
        "Lançado por engano.",
        saved.version(),
    )
    .await
    .unwrap();

    assert!(matches!(
        reverse(
            &kit,
            &owner,
            offset_id,
            "Lançado por engano.",
            reopened.version()
        )
        .await,
        Err(UseCaseError::NotFound("offset"))
    ));
}

#[tokio::test]
async fn the_reverse_needs_a_reason_of_ten_characters() {
    let kit = Kit::new();
    let owner = kit.owner();
    let title = receivable(&kit, 9_000);
    let saved = preview_and_register(&kit, &owner, &title, 9_000).await;
    let commits = kit.store.commits();

    match reverse(
        &kit,
        &owner,
        offsets(&kit)[0].id(),
        "engano",
        saved.version(),
    )
    .await
    {
        Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => {
            assert_eq!(field, "reason");
            assert_eq!(message, REVERSAL_REASON.short);
        }
        other => panic!("expected invalid reason, got {other:?}"),
    }
    assert_eq!(kit.store.commits(), commits);
}

#[tokio::test]
async fn the_reverse_with_a_stale_version_answers_conflict() {
    let kit = Kit::new();
    let owner = kit.owner();
    let title = receivable(&kit, 9_000);
    let saved = preview_and_register(&kit, &owner, &title, 9_000).await;

    assert!(matches!(
        reverse(
            &kit,
            &owner,
            offsets(&kit)[0].id(),
            "Lançado por engano.",
            saved.version() - 1
        )
        .await,
        Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
    ));
}

#[tokio::test]
async fn the_reverse_of_another_company_is_not_found() {
    let kit = Kit::new();
    let other = Kit::new();
    let other_owner = other.owner();
    let title = receivable(&other, 9_000);
    let saved = preview_and_register(&other, &other_owner, &title, 9_000).await;
    let offset_id = offsets(&other)[0].id();

    assert!(matches!(
        reverse(
            &kit,
            &kit.owner(),
            offset_id,
            "Lançado por engano.",
            saved.version()
        )
        .await,
        Err(UseCaseError::NotFound(_))
    ));
}

#[tokio::test]
async fn deleting_a_not_charged_settlement_is_refused() {
    let kit = Kit::new();
    let owner = kit.owner();
    let title = receivable(&kit, 9_000);
    preview_and_register(&kit, &owner, &title, 9_000).await;
    let settlement_id = kit.store.state().settlements[0].id();
    let commits = kit.store.commits();

    assert_code(
        RemoveSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &owner,
                RemoveSettlementRequest {
                    id: settlement_id,
                    reason: "Lançada em duplicidade.".to_string(),
                },
            )
            .await
            .map(|_| ()),
        "offset_reason_required",
    );
    assert_eq!(kit.store.commits(), commits);
}

fn rust_files(dir: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, found);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            found.push(path);
        }
    }
}

#[test]
fn only_the_not_charged_use_cases_plan_a_not_charged_offset() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_files(&root, &mut files);
    let writers: Vec<String> = files
        .iter()
        .filter(|path| {
            std::fs::read_to_string(path)
                .unwrap()
                .contains(concat!("Offset::", "not_charge("))
        })
        .map(|path| {
            path.strip_prefix(&root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/")
        })
        .collect();
    let mut writers = writers;
    writers.sort();

    assert_eq!(
        writers,
        [
            "application/usecases/not_charged/mod.rs",
            "enterprise/entities/offset.rs",
        ]
    );
}

#[tokio::test]
async fn the_reverse_of_an_intercompany_not_charged_points_to_the_pair_route() {
    let kit = Kit::new();
    let offset = crate::enterprise::entities::offset::Offset::restore(
        crate::enterprise::entities::offset::OffsetRecord {
            id: Uuid::now_v7(),
            company_id: kit.company_id,
            purpose: OffsetPurpose::IntercompanyNotCharged,
            contract_id: None,
            sale_id: None,
            amount: 9_000,
            settled_on: today(),
            created_at: Utc::now(),
            deleted_at: None,
            reason: Some(REASON.to_string()),
            created_by: Some(Uuid::now_v7()),
            reversed_by: None,
            reversal_reason: None,
            intercompany_settlement_id: None,
            reason_code: None,
        },
    )
    .unwrap();
    kit.store.seed(|state| state.offsets.push(offset.clone()));

    assert_code(
        reverse(&kit, &kit.owner(), offset.id(), "Lançado por engano.", 1).await,
        "offset_is_intercompany",
    );
    assert_eq!(kit.store.commits(), 0);
}

fn open_by_installment(title: &Title) -> Vec<i64> {
    title.installments().iter().map(|i| i.open()).collect()
}

fn live_settlements(kit: &Kit) -> Vec<(i16, i64)> {
    kit.store
        .state()
        .settlements
        .iter()
        .filter(|settlement| settlement.deleted_at().is_none())
        .map(|settlement| (settlement.installment_number(), settlement.amount()))
        .collect()
}

#[tokio::test]
async fn closes_installments_oldest_due_first_after_a_partial_payment() {
    let kit = Kit::new();
    let owner = kit.owner();
    let mut title = title_with(
        &kit,
        TitleKind::Receivable,
        TitleOrigin::Manual,
        &[10_000, 20_000, 30_000],
    );
    title.settle(1, 4_000).unwrap();
    kit.store_title(&title);
    let title = kit
        .repositories
        .titles
        .find(kit.company_id, title.id())
        .await
        .unwrap()
        .unwrap();

    let preview = preview(&kit, &owner, input(&title, 30_000)).await.unwrap();
    let saved = preview_and_register(&kit, &owner, &title, 30_000).await;

    assert_eq!(
        preview
            .installments
            .iter()
            .map(|closed| (closed.number, closed.closes))
            .collect::<Vec<_>>(),
        [(1, 6_000), (2, 20_000), (3, 4_000)]
    );
    assert_eq!(
        live_settlements(&kit),
        [(1, 6_000), (2, 20_000), (3, 4_000)]
    );
    assert_eq!(open_by_installment(&saved), [0, 0, 26_000]);
}

#[tokio::test]
async fn a_second_not_charged_continues_and_the_reverse_reopens_only_its_own_amount() {
    let kit = Kit::new();
    let owner = kit.owner();
    let title = title_with(
        &kit,
        TitleKind::Receivable,
        TitleOrigin::Manual,
        &[10_000, 20_000],
    );
    let first = preview_and_register(&kit, &owner, &title, 15_000).await;
    let second = preview_and_register(&kit, &owner, &first, 10_000).await;
    assert_eq!(open_by_installment(&second), [0, 5_000]);
    let first_offset = offsets(&kit)[0].id();

    let reopened = reverse(
        &kit,
        &owner,
        first_offset,
        "Lançado por engano.",
        second.version(),
    )
    .await
    .unwrap();

    assert_eq!(open_by_installment(&reopened), [10_000, 10_000]);
    assert_eq!(live_settlements(&kit), [(2, 10_000)]);
}

#[tokio::test]
async fn the_forgiveness_of_a_payable_is_reversed_like_any_not_charged() {
    let kit = Kit::new();
    let owner = kit.owner();
    let title = title_with(&kit, TitleKind::Payable, TitleOrigin::Manual, &[5_000]);
    let saved = preview_and_register(&kit, &owner, &title, 5_000).await;

    let reopened = reverse(
        &kit,
        &owner,
        offsets(&kit)[0].id(),
        "Lançado por engano.",
        saved.version(),
    )
    .await
    .unwrap();

    assert_eq!(reopened.open_amount(), 5_000);
    assert_eq!(offsets(&kit)[0].purpose(), OffsetPurpose::CreditorForgave);
    assert!(offsets(&kit)[0].deleted_at().is_some());
}

#[tokio::test]
async fn the_reverse_route_does_not_reverse_a_barter_offset() {
    let kit = Kit::new();
    let offset = crate::enterprise::entities::offset::Offset::restore(
        crate::enterprise::entities::offset::OffsetRecord {
            id: Uuid::now_v7(),
            company_id: kit.company_id,
            purpose: OffsetPurpose::Barter,
            contract_id: Some(Uuid::now_v7()),
            sale_id: Some(Uuid::now_v7()),
            amount: 9_000,
            settled_on: today(),
            created_at: Utc::now(),
            deleted_at: None,
            reason: None,
            created_by: None,
            reversed_by: None,
            reversal_reason: None,
            intercompany_settlement_id: None,
            reason_code: None,
        },
    )
    .unwrap();
    kit.store.seed(|state| state.offsets.push(offset.clone()));

    assert!(matches!(
        reverse(&kit, &kit.owner(), offset.id(), "Lançado por engano.", 1).await,
        Err(UseCaseError::NotFound("offset"))
    ));
    assert_eq!(kit.store.commits(), 0);
}

#[tokio::test]
async fn a_non_owner_gets_403_before_the_body_is_read() {
    let kit = Kit::new();
    let member = kit.member(&["title:read", "title:update", "settlement:create"]);
    let title = receivable(&kit, 9_000);
    let mut bad = input(&title, -1);
    bad.reason = "curto".to_string();
    bad.settled_on = today() + Duration::days(3);

    assert_forbidden(preview(&kit, &member, bad).await);
    assert_forbidden(reverse(&kit, &member, Uuid::now_v7(), "curto", 1).await);
    assert_eq!(kit.store.commits(), 0);
}

#[tokio::test]
async fn the_assistant_cannot_register_or_reverse() {
    let kit = Kit::new();
    let owner = kit.owner();
    let title = receivable(&kit, 9_000);
    let token = preview(&kit, &owner, input(&title, 9_000))
        .await
        .unwrap()
        .preview_token
        .unwrap();
    let saved = preview_and_register(&kit, &owner, &title, 9_000).await;
    let commits = kit.store.commits();

    assert_forbidden(register(&kit, &assistant(&owner), input(&title, 9_000), token).await);
    assert_forbidden(
        reverse(
            &kit,
            &assistant(&owner),
            offsets(&kit)[0].id(),
            "Lançado por engano.",
            saved.version(),
        )
        .await,
    );
    assert_eq!(kit.store.commits(), commits);
    assert!(offsets(&kit)[0].deleted_at().is_none());
}

#[tokio::test]
async fn accepts_today_and_the_day_the_title_was_issued() {
    let kit = Kit::new();
    let owner = kit.owner();
    let title = receivable(&kit, 9_000);
    let mut on_issue = input(&title, 4_000);
    on_issue.settled_on = super::issued_on(&title);

    assert!(preview(&kit, &owner, on_issue).await.is_ok());
    assert!(preview(&kit, &owner, input(&title, 4_000)).await.is_ok());
}

#[tokio::test]
async fn rejects_an_amount_on_a_title_with_nothing_open() {
    let kit = Kit::new();
    let owner = kit.owner();
    let title = receivable(&kit, 9_000);
    let closed = preview_and_register(&kit, &owner, &title, 9_000).await;

    assert_code(
        preview(&kit, &owner, input(&closed, 1)).await,
        "settlement_exceeds_installment",
    );
}

#[tokio::test]
async fn the_audit_records_carry_the_open_amounts_before_and_after() {
    let kit = Kit::new();
    let owner = kit.owner();
    let title = receivable(&kit, 9_000);
    let saved = preview_and_register(&kit, &owner, &title, 6_000).await;
    reverse(
        &kit,
        &owner,
        offsets(&kit)[0].id(),
        "Lançado por engano.",
        saved.version(),
    )
    .await
    .unwrap();

    let actions = kit.store.actions();
    let registered = actions[0].after.as_ref().unwrap();
    assert_eq!(registered["open_before"], 9_000);
    assert_eq!(registered["open_after"], 3_000);
    assert_eq!(registered["offset"]["purpose"], "not_charged");
    assert_eq!(registered["offset"]["settled_on"], today().to_string());
    assert_eq!(actions[0].subject_ids, vec![kit.buyer]);
    let reversed = actions[1].after.as_ref().unwrap();
    assert_eq!(reversed["open_before"], 3_000);
    assert_eq!(reversed["open_after"], 9_000);
    assert_eq!(reversed["reversal_reason"], "Lançado por engano.");
    assert_eq!(actions[1].subject_ids, vec![kit.buyer]);
}

#[tokio::test]
async fn editing_a_not_charged_settlement_is_refused_with_its_own_text() {
    use crate::application::usecases::settlement::update::{
        NOT_CHARGED_NOT_EDITABLE, UpdateSettlementRequest, UpdateSettlementUseCase,
    };

    let kit = Kit::new();
    let owner = kit.owner();
    let title = title_with(&kit, TitleKind::Payable, TitleOrigin::Manual, &[9_000]);
    preview_and_register(&kit, &owner, &title, 9_000).await;
    let settlement_id = kit.store.state().settlements[0].id();
    let commits = kit.store.commits();

    let refused = UpdateSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &owner,
            UpdateSettlementRequest {
                card_id: None,
                id: settlement_id,
                version: None,
                account_id: None,
                amount: Some(1_000),
                interest: None,
                discount: None,
                settled_on: None,
            },
        )
        .await;

    match refused {
        Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
            assert_eq!(code, "settlement_is_offset");
            assert_eq!(message, NOT_CHARGED_NOT_EDITABLE);
        }
        other => panic!("expected settlement_is_offset, got {:?}", other.map(|_| ())),
    }
    assert_eq!(kit.store.commits(), commits);
}

#[tokio::test]
async fn the_reverse_refuses_an_offset_whose_settlements_span_two_titles() {
    let kit = Kit::new();
    let owner = kit.owner();
    let title = receivable(&kit, 9_000);
    let other = receivable(&kit, 5_000);
    let saved = preview_and_register(&kit, &owner, &title, 9_000).await;
    let offset_id = offsets(&kit)[0].id();
    let stray = crate::enterprise::entities::settlement::Settlement::offset(
        kit.company_id,
        offset_id,
        other.id(),
        1,
        1_000,
        today(),
    )
    .unwrap();
    kit.store.seed(|state| state.settlements.push(stray));
    let commits = kit.store.commits();

    assert!(matches!(
        reverse(
            &kit,
            &owner,
            offset_id,
            "Lançado por engano.",
            saved.version()
        )
        .await,
        Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
    ));
    assert_eq!(kit.store.commits(), commits);
}

mod captured_logs {
    use std::sync::{Arc, Mutex};

    use tracing::field::{Field, Visit};
    use tracing::span::{Attributes, Id, Record};
    use tracing::{Event, Metadata, Subscriber};

    #[derive(Clone, Default)]
    pub struct Capture(pub Arc<Mutex<String>>);

    struct Writer<'a>(&'a mut String);

    impl Visit for Writer<'_> {
        fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
            self.0.push_str(&format!("{}={value:?};", field.name()));
        }

        fn record_str(&mut self, field: &Field, value: &str) {
            self.0.push_str(&format!("{}={value};", field.name()));
        }
    }

    impl Subscriber for Capture {
        fn enabled(&self, _: &Metadata<'_>) -> bool {
            true
        }

        fn new_span(&self, attributes: &Attributes<'_>) -> Id {
            let mut text = self.0.lock().unwrap();
            text.push_str(attributes.metadata().name());
            attributes.record(&mut Writer(&mut text));
            Id::from_u64(1)
        }

        fn record(&self, _: &Id, values: &Record<'_>) {
            values.record(&mut Writer(&mut self.0.lock().unwrap()));
        }

        fn record_follows_from(&self, _: &Id, _: &Id) {}

        fn event(&self, event: &Event<'_>) {
            event.record(&mut Writer(&mut self.0.lock().unwrap()));
        }

        fn enter(&self, _: &Id) {}

        fn exit(&self, _: &Id) {}
    }
}

#[tokio::test]
async fn the_use_cases_never_write_the_reason_to_logs_or_traces() {
    let capture = captured_logs::Capture::default();
    let _guard = tracing::subscriber::set_default(capture.clone());
    tracing::info!(probe = "captured", "the capture works");
    let kit = Kit::new();
    let owner = kit.owner();
    let title = receivable(&kit, 9_000);
    let mut stale = input(&title, 9_000);
    stale.version += 1;

    let saved = preview_and_register(&kit, &owner, &title, 9_000).await;
    let _ = preview(&kit, &owner, stale).await;
    reverse(
        &kit,
        &owner,
        offsets(&kit)[0].id(),
        "Motivo secreto do estorno.",
        saved.version(),
    )
    .await
    .unwrap();

    let logged = capture.0.lock().unwrap().clone();
    assert!(logged.contains("probe=captured"));
    assert!(!logged.contains(REASON));
    assert!(!logged.contains("Motivo secreto"));
}

#[tokio::test]
async fn a_removed_title_is_not_found() {
    let kit = Kit::new();
    let owner = kit.owner();
    let title = receivable(&kit, 9_000);
    let token = preview(&kit, &owner, input(&title, 9_000))
        .await
        .unwrap()
        .preview_token
        .unwrap();
    kit.store.seed(|state| {
        for stored in &mut state.titles {
            if stored.id() == title.id() {
                stored.remove();
            }
        }
    });

    assert!(matches!(
        preview(&kit, &owner, input(&title, 9_000)).await,
        Err(UseCaseError::NotFound("title"))
    ));
    assert!(matches!(
        register(&kit, &owner, input(&title, 9_000), token).await,
        Err(UseCaseError::NotFound("title"))
    ));
    assert!(offsets(&kit).is_empty());
}

#[tokio::test]
async fn every_other_origin_may_be_not_charged_with_the_purpose_of_its_kind() {
    let kit = Kit::new();
    let owner = kit.owner();
    for (kind, origin) in [
        (
            TitleKind::Receivable,
            TitleOrigin::Withdrawal(Uuid::now_v7()),
        ),
        (
            TitleKind::Receivable,
            TitleOrigin::ServiceStatement(Uuid::now_v7()),
        ),
        (
            TitleKind::Receivable,
            TitleOrigin::WaiverShortfallCharge(Uuid::now_v7()),
        ),
        (
            TitleKind::Receivable,
            TitleOrigin::ContractShortfall(Uuid::now_v7()),
        ),
        (TitleKind::Receivable, TitleOrigin::Sale(Uuid::now_v7())),
        (TitleKind::Receivable, TitleOrigin::Fixation(Uuid::now_v7())),
        (TitleKind::Payable, TitleOrigin::Purchase(Uuid::now_v7())),
        (TitleKind::Payable, TitleOrigin::Freight(Uuid::now_v7())),
        (
            TitleKind::Payable,
            TitleOrigin::InputPurchase(Uuid::now_v7()),
        ),
        (TitleKind::Payable, TitleOrigin::Brokerage(Uuid::now_v7())),
        (
            TitleKind::Payable,
            TitleOrigin::ContractShortfall(Uuid::now_v7()),
        ),
    ] {
        let title = title_with(&kit, kind, origin, &[9_000]);

        let previewed = preview(&kit, &owner, input(&title, 9_000)).await.unwrap();

        let expected = match kind {
            TitleKind::Receivable => OffsetPurpose::NotCharged,
            TitleKind::Payable => OffsetPurpose::CreditorForgave,
        };
        assert_eq!(previewed.purpose, expected, "{origin:?}");
        assert_eq!(previewed.open_after, 0, "{origin:?}");
    }
    assert_eq!(kit.store.commits(), 0);
}

#[tokio::test]
async fn the_difference_of_a_contract_is_not_charged_or_forgiven_and_reopened_by_the_reverse() {
    for (kind, purpose) in [
        (TitleKind::Receivable, OffsetPurpose::NotCharged),
        (TitleKind::Payable, OffsetPurpose::CreditorForgave),
    ] {
        let kit = Kit::new();
        let owner = kit.owner();
        let origin = TitleOrigin::ContractShortfall(Uuid::now_v7());
        let title = title_with(&kit, kind, origin, &[450_000]);

        let saved = preview_and_register(&kit, &owner, &title, 450_000).await;
        let offset = offsets(&kit).remove(0);
        let reopened = reverse(
            &kit,
            &owner,
            offset.id(),
            "Lançado por engano.",
            saved.version(),
        )
        .await
        .unwrap();

        assert_eq!(offset.purpose(), purpose);
        assert_eq!(saved.open_amount(), 0);
        assert_eq!(saved.origin(), origin);
        assert_eq!(reopened.open_amount(), 450_000);
        assert!(kit.store.state().transactions.is_empty());
    }
}

#[tokio::test]
async fn a_member_with_every_finance_permission_still_gets_403() {
    let kit = Kit::new();
    let owner = kit.owner();
    let member = kit.member(crate::PERMISSIONS);
    let title = receivable(&kit, 9_000);
    let token = preview(&kit, &owner, input(&title, 9_000))
        .await
        .unwrap()
        .preview_token
        .unwrap();

    assert_forbidden(preview(&kit, &member, input(&title, 9_000)).await);
    assert_forbidden(register(&kit, &member, input(&title, 9_000), token).await);
    let saved = preview_and_register(&kit, &owner, &title, 9_000).await;
    let commits = kit.store.commits();
    assert_forbidden(
        reverse(
            &kit,
            &member,
            offsets(&kit)[0].id(),
            "Lançado por engano.",
            saved.version(),
        )
        .await,
    );
    assert_eq!(kit.store.commits(), commits);
}

#[tokio::test]
async fn rejects_an_amount_above_the_money_cap() {
    let kit = Kit::new();
    let title = receivable(&kit, 9_000);

    assert_invalid(
        preview(
            &kit,
            &kit.owner(),
            input(&title, shared_kernel::value_objects::MONEY_CAP_CENTS + 1),
        )
        .await,
        "amount",
    );
}

#[tokio::test]
async fn the_reverse_audit_marks_both_reasons_personal_and_readable_with_title_read() {
    let kit = Kit::new();
    let owner = kit.owner();
    let title = receivable(&kit, 9_000);
    let saved = preview_and_register(&kit, &owner, &title, 9_000).await;
    let offset_id = offsets(&kit)[0].id();

    reverse(
        &kit,
        &owner,
        offset_id,
        "Estorno combinado com o cliente.",
        saved.version(),
    )
    .await
    .unwrap();

    let actions = kit.store.actions();
    let action = &actions[1];
    assert_eq!(action.action, "finance.title.not_charged_reverse");
    assert_eq!(action.read_permission.as_deref(), Some(READ_PERMISSION));
    let after = action.after.as_ref().unwrap();
    assert_eq!(after["offset"]["id"], offset_id.to_string());
    assert_eq!(after["reason"], REASON);
    assert_eq!(after["reversed_by"], owner.user_id().unwrap().to_string());
    assert_typed_text_sits_on_personal_paths(
        action,
        &[
            REASON,
            "Estorno combinado com o cliente.",
            "Manutenção L200",
        ],
    );
}

#[tokio::test]
async fn the_store_refuses_to_reverse_an_offset_already_reversed() {
    use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
    use shared_kernel::events::ActionPerformed;

    let audited = || {
        Changes::audited(ActionPerformed::new(
            &shared_kernel::Caller::system(None),
            "finance.test",
            "test",
            Uuid::now_v7(),
        ))
    };
    let kit = Kit::new();
    let owner = kit.owner();
    let title = receivable(&kit, 9_000);
    preview_and_register(&kit, &owner, &title, 9_000).await;
    let mut offset = offsets(&kit)[0].clone();
    offset.remove();
    let mut first = audited();
    first.offsets.push(Stored::Changed(offset.clone()));
    kit.repositories.unit_of_work.commit(first).await.unwrap();

    let mut second = audited();
    second.offsets.push(Stored::Changed(offset));

    assert!(matches!(
        kit.repositories.unit_of_work.commit(second).await,
        Err(RepositoryError::Conflict(_))
    ));
}

#[tokio::test]
async fn purging_a_title_whose_not_charged_was_reversed_is_refused_and_nothing_is_written() {
    use crate::application::usecases::title::purge::{PurgeTitleRequest, PurgeTitleUseCase};

    let kit = Kit::new();
    let owner = kit.owner();
    let title = receivable(&kit, 9_000);
    let saved = preview_and_register(&kit, &owner, &title, 9_000).await;
    reverse(
        &kit,
        &owner,
        offsets(&kit)[0].id(),
        "Lançado por engano.",
        saved.version(),
    )
    .await
    .unwrap();
    let snapshot = |kit: &Kit| {
        let actions = kit.store.actions().len();
        let state = kit.store.state();
        (
            state.titles.len(),
            state.settlements.len(),
            state.offsets.len(),
            actions,
        )
    };
    let before = snapshot(&kit);

    let result = PurgeTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(&owner, PurgeTitleRequest { id: title.id() })
        .await;

    match result {
        Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
            assert_eq!(code, "title_has_offset_history");
            assert_eq!(
                message,
                "Esta conta tem compensações no histórico e não pode ser excluída definitivamente."
            );
        }
        other => panic!(
            "expected title_has_offset_history, got {:?}",
            other.map(|_| ())
        ),
    }
    assert_eq!(snapshot(&kit), before);
}

#[tokio::test]
async fn purging_a_title_whose_creditor_forgiveness_was_reversed_is_refused() {
    use crate::application::usecases::title::purge::{PurgeTitleRequest, PurgeTitleUseCase};

    let kit = Kit::new();
    let owner = kit.owner();
    let title = title_with(&kit, TitleKind::Payable, TitleOrigin::Manual, &[4_000]);
    let saved = preview_and_register(&kit, &owner, &title, 1_000).await;
    reverse(
        &kit,
        &owner,
        offsets(&kit)[0].id(),
        "Lançado por engano.",
        saved.version(),
    )
    .await
    .unwrap();

    let result = PurgeTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(&owner, PurgeTitleRequest { id: title.id() })
        .await;

    assert_code(result.map(|_| ()), "title_has_offset_history");
    assert_eq!(kit.store.state().settlements.len(), 1);
}

#[tokio::test]
async fn a_title_whose_not_charged_was_reversed_can_still_be_removed() {
    use crate::application::usecases::title::remove::{RemoveTitleRequest, RemoveTitleUseCase};

    let kit = Kit::new();
    let owner = kit.owner();
    let title = receivable(&kit, 9_000);
    let saved = preview_and_register(&kit, &owner, &title, 9_000).await;
    reverse(
        &kit,
        &owner,
        offsets(&kit)[0].id(),
        "Lançado por engano.",
        saved.version(),
    )
    .await
    .unwrap();

    RemoveTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(&owner, RemoveTitleRequest { id: title.id() })
        .await
        .unwrap();

    assert!(kit.store.state().titles[0].is_removed());
}

#[tokio::test]
async fn removing_a_fixation_whose_receivable_not_charged_was_reversed_is_refused() {
    use crate::application::usecases::fixation::remove::{
        RemoveFixationRequest, RemoveFixationUseCase,
    };

    let kit = Kit::new();
    let owner = kit.owner();
    let contract = kit.contract(
        ContractKind::Sale,
        1_000,
        Pricing::ToBeFixed,
        PaymentModality::OnFixation,
        None,
        None,
    );
    let fixation = kit.fixation(&contract, 100, 13_000, "2026-03-10");
    let title = title_with(
        &kit,
        TitleKind::Receivable,
        TitleOrigin::Fixation(fixation.id()),
        &[9_000],
    );
    let saved = preview_and_register(&kit, &owner, &title, 9_000).await;
    reverse(
        &kit,
        &owner,
        offsets(&kit)[0].id(),
        "Lançado por engano.",
        saved.version(),
    )
    .await
    .unwrap();
    let commits = kit.store.commits();

    let removed = RemoveFixationUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &owner,
            RemoveFixationRequest {
                id: fixation.id(),
                reason: None,
            },
        )
        .await
        .map(|_| ());

    assert_code(removed, "title_has_offset_history");
    assert_eq!(kit.store.commits(), commits);
    assert!(
        kit.store
            .live_titles()
            .iter()
            .any(|stored| stored.id() == title.id())
    );
    assert_eq!(kit.store.state().settlements.len(), 1);
}

#[tokio::test]
async fn a_title_whose_only_offset_history_is_a_reversed_barter_can_still_be_purged() {
    use crate::application::usecases::title::purge::{PurgeTitleRequest, PurgeTitleUseCase};
    use crate::enterprise::entities::offset::{Offset, OffsetRecord};
    use crate::enterprise::entities::settlement::{Settlement, SettlementRecord};

    let kit = Kit::new();
    let title = title_with(&kit, TitleKind::Payable, TitleOrigin::Manual, &[4_000]);
    let removed_at = Some(Utc::now());
    let barter = Offset::restore(OffsetRecord {
        id: Uuid::now_v7(),
        company_id: kit.company_id,
        purpose: OffsetPurpose::Barter,
        contract_id: Some(Uuid::now_v7()),
        sale_id: Some(Uuid::now_v7()),
        amount: 1_000,
        settled_on: today(),
        created_at: Utc::now(),
        deleted_at: removed_at,
        reason: None,
        created_by: None,
        reversed_by: None,
        reversal_reason: None,
        intercompany_settlement_id: None,
        reason_code: None,
    })
    .unwrap();
    let settlement = Settlement::restore(SettlementRecord {
        id: Uuid::now_v7(),
        company_id: kit.company_id,
        title_id: title.id(),
        installment_number: 1,
        account_id: None,
        offset_id: Some(barter.id()),
        intercompany_payment_id: None,
        amount: 1_000,
        interest: 0,
        discount: 0,
        settled_on: today(),
        created_at: Utc::now(),
        deleted_at: removed_at,
        reversal_reason: None,
        adjustment_reason: None,
    })
    .unwrap();
    kit.store.seed(|state| {
        state.offsets.push(barter.clone());
        state.settlements.push(settlement.clone());
    });

    PurgeTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(&kit.owner(), PurgeTitleRequest { id: title.id() })
        .await
        .unwrap();

    assert!(
        kit.store
            .state()
            .titles
            .iter()
            .all(|stored| stored.id() != title.id())
    );
}

#[tokio::test]
async fn what_was_not_charged_before_a_reimbursement_mark_is_not_reversed() {
    let kit = Kit::new();
    let owner = kit.owner();
    let title = title_with(&kit, TitleKind::Payable, TitleOrigin::Manual, &[5_000]);
    let mut saved = preview_and_register(&kit, &owner, &title, 2_000).await;
    saved
        .reimburse(1, kit.buyer, "2026-01-10".parse().unwrap())
        .unwrap();
    kit.store_title(&saved);

    let refused = reverse(
        &kit,
        &owner,
        offsets(&kit)[0].id(),
        "Lançado por engano.",
        saved.version(),
    )
    .await;

    assert!(matches!(
        refused,
        Err(UseCaseError::Domain(DomainError::Rule {
            code: "installment_marked_for_reimbursement",
            ..
        }))
    ));
    assert!(offsets(&kit)[0].deleted_at().is_none());
}

#[tokio::test]
async fn rejects_a_sale_allocation_receivable_with_a_live_commission() {
    let kit = Kit::new();
    let allocation_id = Uuid::now_v7();
    delivery_commission(&kit, CommissionOrigin::SaleAllocation(allocation_id));
    let title = title_with(
        &kit,
        TitleKind::Receivable,
        TitleOrigin::SaleAllocation(allocation_id),
        &[9_000],
    );

    assert_code(
        preview(&kit, &kit.owner(), input(&title, 9_000)).await,
        "not_charged_commission_pending",
    );
    assert_eq!(kit.store.commits(), 0);
}

#[tokio::test]
async fn a_sale_allocation_receivable_whose_commission_was_canceled_may_be_not_charged() {
    let kit = Kit::new();
    let allocation_id = Uuid::now_v7();
    let commission = Commission::restore(CommissionRecord {
        id: Uuid::now_v7(),
        company_id: kit.company_id,
        brokerage_id: Uuid::now_v7(),
        origin: CommissionOrigin::SaleAllocation(allocation_id),
        earned_on: today(),
        rate: CommissionRate::PerSack(10),
        value: None,
        status: CommissionStatus::Canceled,
        created_at: Utc::now(),
    })
    .unwrap();
    kit.store.seed(|state| state.commissions.push(commission));
    let title = title_with(
        &kit,
        TitleKind::Receivable,
        TitleOrigin::SaleAllocation(allocation_id),
        &[9_000],
    );

    assert!(
        preview(&kit, &kit.owner(), input(&title, 9_000))
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn a_sale_allocation_receivable_is_not_blocked_by_the_commission_of_another_allocation() {
    let kit = Kit::new();
    delivery_commission(&kit, CommissionOrigin::SaleAllocation(Uuid::now_v7()));
    let title = title_with(
        &kit,
        TitleKind::Receivable,
        TitleOrigin::SaleAllocation(Uuid::now_v7()),
        &[9_000],
    );

    assert!(
        preview(&kit, &kit.owner(), input(&title, 9_000))
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn a_company_never_sees_the_live_commission_of_another_sale_allocation() {
    let kit = Kit::new();
    let allocation_id = Uuid::now_v7();
    let other = Commission::restore(CommissionRecord {
        id: Uuid::now_v7(),
        company_id: Uuid::now_v7(),
        brokerage_id: Uuid::now_v7(),
        origin: CommissionOrigin::SaleAllocation(allocation_id),
        earned_on: today(),
        rate: CommissionRate::PerSack(10),
        value: Some(5_000),
        status: CommissionStatus::Earned,
        created_at: Utc::now(),
    })
    .unwrap();
    kit.store.seed(|state| state.commissions.push(other));
    let title = title_with(
        &kit,
        TitleKind::Receivable,
        TitleOrigin::SaleAllocation(allocation_id),
        &[9_000],
    );

    assert!(
        preview(&kit, &kit.owner(), input(&title, 9_000))
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn a_sale_receivable_and_its_commission_may_be_under_different_origins() {
    for receivable_under_the_sale in [true, false] {
        let kit = Kit::new();
        let mut sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        sale.price_by_fixed_contract(Uuid::now_v7(), 6_500, None)
            .unwrap();
        kit.store_sale(&sale);
        let allocation_id = sale.whole_allocation_id().unwrap();
        let (title_origin, commission_origin) = if receivable_under_the_sale {
            (
                TitleOrigin::Sale(sale.id()),
                CommissionOrigin::SaleAllocation(allocation_id),
            )
        } else {
            (
                TitleOrigin::SaleAllocation(allocation_id),
                CommissionOrigin::Sale(sale.id()),
            )
        };
        delivery_commission(&kit, commission_origin);
        let title = title_with(&kit, TitleKind::Receivable, title_origin, &[9_000]);

        assert_code(
            preview(&kit, &kit.owner(), input(&title, 9_000)).await,
            "not_charged_commission_pending",
        );
    }
}
