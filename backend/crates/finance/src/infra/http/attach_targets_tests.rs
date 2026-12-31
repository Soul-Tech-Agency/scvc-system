//! `GET /attach-targets` over HTTP against PostgreSQL (ADR 0023 Decision 3).
use std::time::Duration;

use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode};
use serde_json::Value;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, Caller, CallerKind};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use super::attach_targets_router;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::document::link::LinkDocumentUseCase;
use crate::application::usecases::fixtures::{date, sacks};
use crate::enterprise::entities::contract::{Contract, ContractTerms};
use crate::enterprise::entities::document::LinkTarget;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::contract_number::ContractNumber;
use crate::enterprise::value_objects::doc_type::DocType;
use crate::enterprise::value_objects::payment_modality::PaymentModality;
use crate::enterprise::value_objects::pricing::Pricing;
use crate::infra::database::document_tests::{Docs, form, pdf};

const APP_URL: &str = "https://app.example.com";

fn router(docs: &Docs) -> axum::Router {
    attach_targets_router(
        docs.pool.clone(),
        docs.kit.ports.partners.clone(),
        Some(format!("{APP_URL}/")),
    )
}

async fn ask(docs: &Docs, actor: &Actor, query: &str) -> (StatusCode, Value) {
    let mut request = Request::builder()
        .method(Method::GET)
        .uri(format!("/attach-targets?{query}"))
        .body(Body::empty())
        .unwrap();
    request
        .extensions_mut()
        .insert(Caller::new(None, CallerKind::User(Uuid::now_v7())));
    request.extensions_mut().insert(actor.clone());
    let response = router(docs).oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

fn member(docs: &Docs, granted: &[&str]) -> Actor {
    docs.kit.member(granted)
}

fn data(body: &Value) -> &Value {
    &body["data"]
}

async fn contract(docs: &Docs, number: Option<&str>) -> Contract {
    let mut contract = Contract::new(
        docs.company_id(),
        ContractTerms {
            kind: ContractKind::Sale,
            partner_id: docs.kit.producer,
            product_id: docs.kit.soybean.id,
            harvest_id: docs.kit.harvest.id,
            quantity: Some(sacks(100)),
            agreed_value: None,
            pricing: Pricing::Fixed(6_000),
            premium: None,
            payment_modality: PaymentModality::OnDelivery,
            payment_term_days: None,
            payment_due_on: None,
            delivery_from: date("2026-01-01"),
            delivery_until: date("2026-06-30"),
            notes: None,
        },
    )
    .unwrap();
    if let Some(number) = number {
        contract.set_number(ContractNumber::new(number).unwrap());
    }
    let mut changes = Changes::audited(ActionPerformed::new(
        &Caller::system(None),
        "finance.test",
        "contract",
        contract.id(),
    ));
    changes.contracts.push(Stored::New(contract.clone()));
    assert!(
        docs.repositories
            .unit_of_work
            .commit(changes)
            .await
            .unwrap()
    );
    contract
}

async fn add_attachments(docs: &Docs, contract_id: Uuid, live: usize, removed: usize) {
    for index in 0..live + removed {
        sqlx::query(
            "INSERT INTO finance.contract_attachments
               (id, company_id, contract_id, kind, content_type, size_bytes, sha256,
                uploaded_by, uploaded_at, removed_by, removed_at)
             VALUES ($1, $2, $3, 'document', 'application/pdf', 1, $4, $5, now(), $6,
                     CASE WHEN $6::uuid IS NULL THEN NULL ELSE now() END)",
        )
        .bind(Uuid::now_v7())
        .bind(docs.company_id())
        .bind(contract_id)
        .bind(format!("{:064x}", Uuid::now_v7().as_u128()))
        .bind(Uuid::now_v7())
        .bind((index >= live).then(Uuid::now_v7))
        .execute(&docs.pool)
        .await
        .unwrap();
    }
}

#[sqlx::test(migrations = false)]
async fn a_title_answers_ok_with_its_words_and_the_link(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;
    let names = docs
        .kit
        .ports
        .partners
        .names(docs.company_id(), &[docs.kit.supplier])
        .await
        .unwrap();

    let (status, body) = ask(
        &docs,
        &docs.clerk(),
        &format!("target=title&ids={}&type=boleto", title.id()),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    let target = &data(&body)["targets"][0];
    assert_eq!(target["id"], title.id().to_string());
    assert_eq!(target["state"], "ok");
    assert_eq!(target["message"], Value::Null);
    assert_eq!(target["offset"], Value::Null);
    assert_eq!(target["documents_count"], 0);
    assert_eq!(target["limit"], 10);
    assert_eq!(target["partner_ids"][0], docs.kit.supplier.to_string());
    assert_eq!(target["label"]["kind"], "payable");
    assert_eq!(target["label"]["description"], "Conta");
    assert_eq!(target["label"]["partner_id"], docs.kit.supplier.to_string());
    assert_eq!(
        target["label"]["partner_name"],
        names[&docs.kit.supplier].as_str()
    );
    assert_eq!(
        data(&body)["types"],
        serde_json::json!([
            "nota_fiscal",
            "boleto",
            "cupom",
            "contrato",
            "pedido",
            "outro"
        ])
    );
    assert_eq!(
        data(&body)["attach_url"],
        format!(
            "{APP_URL}/anexar?empresa={}&alvo=conta&ids={}&tipo=boleto",
            docs.company_id(),
            title.id()
        )
    );
}

#[sqlx::test(migrations = false)]
async fn the_suggested_type_goes_into_the_link_only_when_it_is_accepted(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;

    let (_, body) = ask(
        &docs,
        &docs.owner(),
        &format!("target=title&ids={}&type=comprovante", title.id()),
    )
    .await;

    assert_eq!(
        data(&body)["attach_url"],
        format!(
            "{APP_URL}/anexar?empresa={}&alvo=conta&ids={}",
            docs.company_id(),
            title.id()
        )
    );
}

#[sqlx::test(migrations = false)]
async fn a_settlement_answers_its_figures_and_a_reversed_one_blocks_the_link(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;
    let live = docs.settle(&title, 60_000, 5_000, 1_000).await;
    let title_two = docs.title().await;
    let reversed = docs.settle(&title_two, 40_000, 0, 0).await;
    docs.receipt(&[&reversed], 40_000, "reversed").await;
    docs.reverse(&reversed).await;

    let (status, ok) = ask(
        &docs,
        &docs.clerk(),
        &format!("target=settlement&ids={}", live.id()),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let target = &data(&ok)["targets"][0];
    assert_eq!(target["state"], "ok");
    assert_eq!(target["offset"], false);
    assert_eq!(target["label"]["net"], 64_000);
    assert_eq!(target["label"]["settled_on"], "2026-10-12");
    assert_eq!(target["label"]["installment_number"], 1);
    assert_eq!(target["label"]["title_id"], title.id().to_string());
    assert_eq!(target["label"]["partner_id"], docs.kit.supplier.to_string());
    assert_eq!(target["label"]["title_kind"], "payable");
    assert_eq!(
        data(&ok)["types"],
        serde_json::json!(["comprovante", "recibo", "outro"])
    );
    assert!(
        data(&ok)["attach_url"]
            .as_str()
            .unwrap()
            .contains("alvo=baixa")
    );

    let (_, mixed) = ask(
        &docs,
        &docs.clerk(),
        &format!("target=settlement&ids={},{}", live.id(), reversed.id()),
    )
    .await;
    let second = &data(&mixed)["targets"][1];
    assert_eq!(second["state"], "reversed");
    assert_eq!(
        second["message"],
        "Esta baixa foi estornada: não recebe novos documentos."
    );
    assert_eq!(second["label"]["net"], 40_000);
    assert_eq!(second["documents_count"], 1);
    assert_eq!(data(&mixed)["attach_url"], Value::Null);
}

#[sqlx::test(migrations = false)]
async fn a_target_with_ten_documents_is_full(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;
    for index in 0..10 {
        docs.attach(
            form(DocType::Outro, &[LinkTarget::Title(title.id())]),
            pdf(&index.to_string()),
        )
        .await;
    }

    let (_, body) = ask(
        &docs,
        &docs.clerk(),
        &format!("target=title&ids={}", title.id()),
    )
    .await;

    let target = &data(&body)["targets"][0];
    assert_eq!(target["state"], "full");
    assert_eq!(
        target["message"],
        "Este destino já tem 10 documentos. Desvincule um antes de anexar outro."
    );
    assert_eq!(target["documents_count"], 10);
    assert_eq!(data(&body)["attach_url"], Value::Null);
}

#[sqlx::test(migrations = false)]
async fn missing_and_other_companys_targets_are_not_found_and_duplicates_are_dropped(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let other = Docs::new(&pool).await;
    let mine = docs.title().await;
    let theirs = other.title().await;
    let their_settlement = other.settle(&theirs, 10_000, 0, 0).await;
    let unknown = Uuid::now_v7();

    let (status, body) = ask(
        &docs,
        &docs.owner(),
        &format!(
            "target=title&ids={},{},{},{},{}",
            theirs.id(),
            mine.id(),
            unknown,
            theirs.id(),
            mine.id()
        ),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    let targets = data(&body)["targets"].as_array().unwrap();
    assert_eq!(targets.len(), 3);
    assert_eq!(targets[0]["id"], theirs.id().to_string());
    assert_eq!(targets[1]["id"], mine.id().to_string());
    assert_eq!(targets[2]["id"], unknown.to_string());
    for index in [0, 2] {
        assert_eq!(targets[index]["state"], "not_found");
        assert_eq!(targets[index]["label"], Value::Null);
        assert_eq!(targets[index]["documents_count"], Value::Null);
        assert_eq!(targets[index]["partner_ids"], serde_json::json!([]));
        assert_eq!(targets[index]["limit"], 10);
    }
    assert_eq!(data(&body)["attach_url"], Value::Null);

    let (_, settlement) = ask(
        &docs,
        &docs.owner(),
        &format!("target=settlement&ids={}", their_settlement.id()),
    )
    .await;
    assert_eq!(data(&settlement)["targets"][0]["state"], "not_found");
}

#[sqlx::test(migrations = false)]
async fn a_payroll_title_and_its_settlement_are_not_found_without_folha(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let payroll = docs.payroll_title().await;
    let settlement = docs.settle(&payroll, 10_000, 0, 0).await;

    let (_, title) = ask(
        &docs,
        &docs.clerk(),
        &format!("target=title&ids={}", payroll.id()),
    )
    .await;
    let (_, baixa) = ask(
        &docs,
        &docs.clerk(),
        &format!("target=settlement&ids={}", settlement.id()),
    )
    .await;
    assert_eq!(data(&title)["targets"][0]["state"], "not_found");
    assert_eq!(data(&title)["targets"][0]["label"], Value::Null);
    assert_eq!(data(&baixa)["targets"][0]["state"], "not_found");

    let (_, with_folha) = ask(
        &docs,
        &docs.owner(),
        &format!("target=title&ids={}", payroll.id()),
    )
    .await;
    assert_eq!(data(&with_folha)["targets"][0]["state"], "ok");
}

#[sqlx::test(migrations = false)]
async fn the_count_is_withheld_when_the_title_holds_a_restricted_document(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let payroll = docs.payroll_title().await;
    let normal = docs.title().await;
    docs.attach(
        form(
            DocType::Outro,
            &[
                LinkTarget::Title(payroll.id()),
                LinkTarget::Title(normal.id()),
            ],
        ),
        pdf("shared"),
    )
    .await;

    let (_, clerk) = ask(
        &docs,
        &docs.clerk(),
        &format!("target=title&ids={}", normal.id()),
    )
    .await;
    let (_, owner) = ask(
        &docs,
        &docs.owner(),
        &format!("target=title&ids={}", normal.id()),
    )
    .await;

    assert_eq!(data(&clerk)["targets"][0]["state"], "ok");
    assert_eq!(data(&clerk)["targets"][0]["documents_count"], Value::Null);
    assert_eq!(data(&owner)["targets"][0]["documents_count"], 1);
}

#[sqlx::test(migrations = false)]
async fn a_settlement_count_is_withheld_when_its_title_holds_a_restricted_document(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let payroll = docs.payroll_title().await;
    let title = docs.title().await;
    let settlement = docs.settle(&title, 60_000, 0, 0).await;
    docs.attach(
        form(
            DocType::Outro,
            &[
                LinkTarget::Title(payroll.id()),
                LinkTarget::Title(title.id()),
            ],
        ),
        pdf("shared-settlement"),
    )
    .await;
    let query = format!("target=settlement&ids={}", settlement.id());

    let (_, clerk) = ask(&docs, &docs.clerk(), &query).await;
    let (_, owner) = ask(&docs, &docs.owner(), &query).await;

    assert_eq!(data(&clerk)["targets"][0]["state"], "ok");
    assert_eq!(data(&clerk)["targets"][0]["documents_count"], Value::Null);
    assert_ne!(data(&owner)["targets"][0]["documents_count"], Value::Null);
}

#[sqlx::test(migrations = false)]
async fn without_the_attach_right_of_the_kind_the_answer_is_403_and_probes_nothing(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;
    let reader = member(&docs, &["title:read", "settlement:read", "contract:read"]);
    let only_title_update = member(&docs, &["title:update"]);
    let only_settle = member(&docs, &["settlement:create"]);
    let unknown = Uuid::now_v7();

    for (target, id) in [("title", title.id()), ("title", unknown)] {
        let (status, body) = ask(&docs, &reader, &format!("target={target}&ids={id}")).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(body["error"]["code"], "forbidden");
        assert_eq!(
            body["error"]["message"],
            "Você não tem permissão para anexar arquivos nesta conta."
        );
        assert!(body.get("data").is_none());
    }
    let (existing, first) = ask(
        &docs,
        &reader,
        &format!("target=settlement&ids={}", title.id()),
    )
    .await;
    let (missing, second) = ask(&docs, &reader, &format!("target=settlement&ids={unknown}")).await;
    assert_eq!(
        (existing, missing),
        (StatusCode::FORBIDDEN, StatusCode::FORBIDDEN)
    );
    assert_eq!(first, second);
    let (status, _) = ask(&docs, &reader, &format!("target=contract&ids={unknown}")).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, _) = ask(
        &docs,
        &only_title_update,
        &format!("target=title&ids={}", title.id()),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = ask(
        &docs,
        &only_title_update,
        &format!("target=settlement&ids={unknown}"),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = ask(
        &docs,
        &only_settle,
        &format!("target=settlement&ids={unknown}"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
}

#[sqlx::test(migrations = false)]
async fn malformed_queries_are_422_before_the_right_is_checked(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let nobody = member(&docs, &[]);
    let id = Uuid::now_v7();
    let fifty_one: Vec<String> = (0..51).map(|_| Uuid::now_v7().to_string()).collect();
    let fifty: Vec<String> = (0..50).map(|_| Uuid::now_v7().to_string()).collect();

    let invalid = [
        String::new(),
        format!("ids={id}"),
        format!("target=other&ids={id}"),
        "target=title".to_string(),
        "target=title&ids=".to_string(),
        "target=title&ids=not-a-uuid".to_string(),
        format!("target=title&ids={id},,{id}"),
        format!("target=title&ids={}", fifty_one.join(",")),
        format!("target=contract&ids={id},{}", Uuid::now_v7()),
        format!("target=title&ids={id}&type=photo"),
        format!("target=contract&ids={id}&type=outro"),
    ];
    for query in &invalid {
        let (status, body) = ask(&docs, &nobody, query).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{query}");
        assert_eq!(body["error"]["code"], "invalid", "{query}");
    }

    let (status, _) = ask(
        &docs,
        &docs.owner(),
        &format!("target=title&ids={}", fifty.join(",")),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
}

#[sqlx::test(migrations = false)]
async fn a_contract_answers_ok_full_or_not_found_and_removed_files_do_not_count(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let other = Docs::new(&pool).await;
    let updater = member(&docs, &["contract:update"]);
    let open = contract(&docs, Some("004/2026")).await;
    add_attachments(&docs, open.id(), 9, 3).await;
    let theirs = contract(&other, None).await;

    let (status, ok) = ask(
        &docs,
        &updater,
        &format!("target=contract&ids={}", open.id()),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let target = &data(&ok)["targets"][0];
    assert_eq!(target["state"], "ok");
    assert_eq!(target["documents_count"], 9);
    assert_eq!(target["offset"], Value::Null);
    assert_eq!(target["label"]["kind"], "sale");
    assert_eq!(target["label"]["number"], "004/2026");
    assert_eq!(target["label"]["partner_id"], docs.kit.producer.to_string());
    assert!(target["label"]["partner_name"].is_string());
    assert_eq!(target["label"]["status"], "open");
    assert_eq!(target["partner_ids"][0], docs.kit.producer.to_string());
    assert_eq!(data(&ok)["types"], serde_json::json!([]));
    assert_eq!(
        data(&ok)["attach_url"],
        format!(
            "{APP_URL}/anexar?empresa={}&alvo=contrato&ids={}",
            docs.company_id(),
            open.id()
        )
    );

    add_attachments(&docs, open.id(), 1, 0).await;
    let (_, full) = ask(
        &docs,
        &updater,
        &format!("target=contract&ids={}", open.id()),
    )
    .await;
    let target = &data(&full)["targets"][0];
    assert_eq!(target["state"], "full");
    assert_eq!(
        target["message"],
        "Este contrato já tem 10 arquivos. Remova um antes de enviar outro."
    );
    assert_eq!(data(&full)["attach_url"], Value::Null);

    let (_, missing) = ask(
        &docs,
        &docs.owner(),
        &format!("target=contract&ids={}", theirs.id()),
    )
    .await;
    assert_eq!(data(&missing)["targets"][0]["state"], "not_found");
    assert_eq!(data(&missing)["targets"][0]["label"], Value::Null);
}

#[sqlx::test(migrations = false)]
async fn linking_locks_the_titles_in_ascending_id_order(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let first = docs.title().await;
    let second = docs.title().await;
    let holder = docs.title().await;
    let (low, high) = if first.id() < second.id() {
        (first.id(), second.id())
    } else {
        (second.id(), first.id())
    };
    let document = docs
        .attach(
            form(DocType::Outro, &[LinkTarget::Title(holder.id())]),
            pdf("order"),
        )
        .await;
    let document_id = document.view.document.id();

    let mut blocker = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM finance.titles WHERE id = $1 FOR UPDATE")
        .bind(high)
        .execute(&mut *blocker)
        .await
        .unwrap();
    let documents = docs.documents();
    let actor = docs.owner();
    let task = tokio::spawn(async move {
        LinkDocumentUseCase::new(documents)
            .handle(
                &actor,
                document_id,
                vec![LinkTarget::Title(high), LinkTarget::Title(low)],
            )
            .await
            .map(|_| ())
    });
    let mut waited = 0;
    loop {
        let waiting: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_stat_activity \
             WHERE datname = current_database() AND wait_event_type = 'Lock'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        if waiting > 0 || waited >= 100 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
        waited += 1;
    }

    let mut probe = pool.begin().await.unwrap();
    let low_is_held = sqlx::query("SELECT id FROM finance.titles WHERE id = $1 FOR UPDATE NOWAIT")
        .bind(low)
        .execute(&mut *probe)
        .await
        .is_err();
    drop(probe);
    blocker.rollback().await.unwrap();

    assert!(
        low_is_held,
        "the lower id must be locked before waiting for the higher one"
    );
    assert!(task.await.unwrap().is_ok());
}

// --- QA [Backend]: order of checks, probing and removed targets (ADR 0023 Decision 3) ---

async fn ask_anonymous(docs: &Docs, query: &str) -> (StatusCode, Value) {
    let mut request = Request::builder()
        .method(Method::GET)
        .uri(format!("/attach-targets?{query}"))
        .body(Body::empty())
        .unwrap();
    request
        .extensions_mut()
        .insert(Caller::new(None, CallerKind::Anonymous));
    let response = router(docs).oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

#[sqlx::test(migrations = false)]
async fn qa_without_a_session_the_answer_is_401_even_for_a_malformed_query(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;

    for query in [
        format!("target=title&ids={}", title.id()),
        "target=other&ids=x".to_string(),
        String::new(),
    ] {
        let (status, body) = ask_anonymous(&docs, &query).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{query}");
        assert_eq!(body["error"]["code"], "unauthenticated", "{query}");
    }
}

#[sqlx::test(migrations = false)]
async fn qa_a_403_body_is_the_same_for_existing_missing_and_foreign_targets(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let other = Docs::new(&pool).await;
    let nobody = member(&docs, &["title:read", "settlement:read", "contract:read"]);
    let title = docs.title().await;
    let settlement = docs.settle(&title, 10_000, 0, 0).await;
    let mine = contract(&docs, Some("001/2026")).await;
    let theirs = contract(&other, None).await;
    let their_title = other.title().await;
    let unknown = Uuid::now_v7();

    for (target, ids) in [
        ("title", vec![title.id(), their_title.id(), unknown]),
        ("settlement", vec![settlement.id(), unknown]),
        ("contract", vec![mine.id(), theirs.id(), unknown]),
    ] {
        let mut bodies = Vec::new();
        for id in ids {
            let (status, body) = ask(&docs, &nobody, &format!("target={target}&ids={id}")).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{target} {id}");
            assert_eq!(body["error"]["code"], "forbidden");
            assert_eq!(
                body["error"]["message"],
                match target {
                    "title" => "Você não tem permissão para anexar arquivos nesta conta.",
                    "settlement" => "Você não tem permissão para anexar arquivos nesta baixa.",
                    _ => "Você não tem permissão para anexar arquivos neste contrato.",
                },
                "{target}"
            );
            bodies.push(body);
        }
        assert!(bodies.windows(2).all(|pair| pair[0] == pair[1]), "{target}");
    }
}

#[sqlx::test(migrations = false)]
async fn qa_only_the_owner_or_contract_update_reads_contract_targets(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let open = contract(&docs, Some("002/2026")).await;
    let query = format!("target=contract&ids={}", open.id());

    let (status, _) = ask(&docs, &docs.clerk(), &query).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, body) = ask(&docs, &docs.owner(), &query).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(data(&body)["targets"][0]["state"], "ok");
    let contract_only = member(&docs, &["contract:update"]);
    let (status, _) = ask(
        &docs,
        &contract_only,
        &format!("target=title&ids={}", Uuid::now_v7()),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[sqlx::test(migrations = false)]
async fn qa_removed_targets_are_not_found_and_a_closed_contract_is_ok(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let removed_title = docs.title().await;
    let settled = docs.title().await;
    let settlement = docs.settle(&settled, 10_000, 0, 0).await;
    sqlx::query("UPDATE finance.titles SET deleted_at = now() WHERE id = ANY($1)")
        .bind(vec![removed_title.id(), settled.id()])
        .execute(&docs.pool)
        .await
        .unwrap();
    let (_, titles) = ask(
        &docs,
        &docs.owner(),
        &format!("target=title&ids={}", removed_title.id()),
    )
    .await;
    assert_eq!(data(&titles)["targets"][0]["state"], "not_found");
    assert_eq!(data(&titles)["targets"][0]["label"], Value::Null);
    let (_, settlements) = ask(
        &docs,
        &docs.owner(),
        &format!("target=settlement&ids={}", settlement.id()),
    )
    .await;
    assert_eq!(data(&settlements)["targets"][0]["state"], "not_found");

    let removed = contract(&docs, Some("003/2026")).await;
    sqlx::query("UPDATE finance.contracts SET deleted_at = now() WHERE id = $1")
        .bind(removed.id())
        .execute(&docs.pool)
        .await
        .unwrap();
    let (_, gone) = ask(
        &docs,
        &docs.owner(),
        &format!("target=contract&ids={}", removed.id()),
    )
    .await;
    assert_eq!(data(&gone)["targets"][0]["state"], "not_found");
    assert_eq!(data(&gone)["attach_url"], Value::Null);

    let closed = contract(&docs, None).await;
    sqlx::query("UPDATE finance.contracts SET closed_at = now() WHERE id = $1")
        .bind(closed.id())
        .execute(&docs.pool)
        .await
        .unwrap();
    let (_, body) = ask(
        &docs,
        &docs.owner(),
        &format!("target=contract&ids={}", closed.id()),
    )
    .await;
    let target = &data(&body)["targets"][0];
    assert_eq!(target["state"], "ok");
    assert_eq!(target["label"]["status"], "closed");
    assert_eq!(target["label"]["number"], Value::Null);
    assert!(data(&body)["attach_url"].is_string());
}

#[sqlx::test(migrations = false)]
async fn qa_the_read_writes_no_event_and_no_audit_record(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;
    let before: i64 = sqlx::query_scalar("SELECT count(*) FROM outbox.events")
        .fetch_one(&docs.pool)
        .await
        .unwrap();
    let (status, _) = ask(
        &docs,
        &docs.owner(),
        &format!("target=title&ids={}", title.id()),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let after: i64 = sqlx::query_scalar("SELECT count(*) FROM outbox.events")
        .fetch_one(&docs.pool)
        .await
        .unwrap();
    assert_eq!(before, after);
}
