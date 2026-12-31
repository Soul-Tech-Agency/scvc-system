use shared_kernel::{DomainError, UseCaseError};

use super::*;
use crate::application::usecases::card::get_bill::{GetCardBillRequest, GetCardBillUseCase};
use crate::application::usecases::document::link::{
    LinkDocumentUseCase, UnlinkDocumentUseCase, UnlinkOutcome,
};
use crate::application::usecases::document::read::{ListDocumentsRequest, ListDocumentsUseCase};
use crate::enterprise::entities::document::LinkTarget;
use crate::enterprise::value_objects::doc_type::DocType;
use crate::infra::database::document_tests::{Docs, form, pdf};
use crate::infra::database::queries::find_payroll_record_ids;

const VIEWS_DOWN: &str =
    include_str!("../../../migrations/20261226100200_read_card_bill_payment_documents.down.sql");

/// The documents of the API's company.
async fn docs_of(api: &Api) -> Docs {
    let mut docs = Docs::new(&api.pool).await;
    docs.kit.company_id = api.company_id;
    docs
}

fn target(payment: &Value) -> LinkTarget {
    LinkTarget::CardBillPayment(id(payment).parse().unwrap())
}

fn rule_code(error: &UseCaseError) -> &str {
    match error {
        UseCaseError::Domain(DomainError::Rule { code, .. }) => code,
        other => panic!("not a rule: {other:?}"),
    }
}

async fn paid_bill(api: &Api) -> (Value, Value, Value) {
    let bank = api.paying_bank().await;
    let card = api.credit_card(&bank, NewCard::default()).await;
    let bought = api.bought(&card, 1_000, "2026-01-20", 1).await;
    let bill = api.bill_due(&card, "2026-02-05").await;
    let paid = api
        .pay(&bill, payment(&bank, 1_000, 1_000, "2026-02-05"))
        .await;
    (bought, bill, paid)
}

async fn listed(docs: &Docs, actor: Actor, paid: &Value) -> usize {
    ListDocumentsUseCase::new(docs.documents())
        .handle(
            &actor,
            ListDocumentsRequest {
                card_bill_payment_id: Some(id(paid).parse().unwrap()),
                ..ListDocumentsRequest::default()
            },
        )
        .await
        .unwrap()
        .data
        .len()
}

#[sqlx::test(migrations = false)]
async fn a_bills_payment_keeps_its_receipt_also_after_it_is_undone(pool: PgPool) {
    let api = api(&pool).await;
    let docs = docs_of(&api).await;
    let (_, bill, paid) = paid_bill(&api).await;
    let missing = async || {
        api.ok(Method::GET, &at("card-bills", &bill), None).await["data"]["payments"][0]
            ["missing_receipt"]
            .clone()
    };
    assert_eq!(missing().await, true);

    let receipt = docs
        .attach(form(DocType::Comprovante, &[target(&paid)]), pdf("fatura"))
        .await;

    assert_eq!(missing().await, false);
    assert_eq!(listed(&docs, docs.clerk(), &paid).await, 1);
    let shown =
        serde_json::to_value(crate::infra::http::document::DocumentData::of(&receipt)).unwrap();
    assert_eq!(shown["links"], json!([]));
    assert_eq!(
        shown["card_bill_payments"][0]["card_bill_payment_id"],
        paid["id"]
    );
    assert_eq!(
        shown["card_bill_payments"][0]["label"],
        "Pagamento da fatura Cartão Exemplo, vencimento 05/02/2026"
    );

    let (status, _) = api
        .owner(Method::DELETE, &at("card-bill-payments", &paid), None)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(listed(&docs, docs.clerk(), &paid).await, 1);
    assert_eq!(missing().await, false);
    let refused = docs
        .create(
            &docs.owner(),
            form(DocType::Comprovante, &[target(&paid)]),
            pdf("outro"),
        )
        .await
        .err()
        .unwrap();
    assert_eq!(rule_code(&refused), "card_bill_payment_reversed");

    let answer = UnlinkDocumentUseCase::new(docs.documents())
        .handle(
            &docs.owner(),
            receipt.view.document.id(),
            receipt.view.links[0].link.id,
        )
        .await
        .unwrap();
    assert!(answer.last_link);
    assert_eq!(answer.outcome, UnlinkOutcome::Retained);
    assert_eq!(listed(&docs, docs.owner(), &paid).await, 0);
}

#[sqlx::test(migrations = false)]
async fn a_bills_payment_takes_only_a_receipt_of_its_company_from_who_may(pool: PgPool) {
    let api = api(&pool).await;
    let docs = docs_of(&api).await;
    let (_, _, paid) = paid_bill(&api).await;
    let receipt = |links: &[LinkTarget]| form(DocType::Comprovante, links);

    let forbidden = docs
        .create(
            &docs
                .kit
                .member(&["title:read", "settlement:read", "title:update"]),
            receipt(&[target(&paid)]),
            pdf("a"),
        )
        .await
        .err()
        .unwrap();
    assert!(matches!(
        forbidden,
        UseCaseError::Forbidden("settlement:create")
    ));
    let invoice = docs
        .create(
            &docs.owner(),
            form(DocType::NotaFiscal, &[target(&paid)]),
            pdf("b"),
        )
        .await;
    assert!(invoice.is_err());
    let other = Docs::new(&pool).await;
    let missing = other
        .create(&other.owner(), receipt(&[target(&paid)]), pdf("c"))
        .await
        .err()
        .unwrap();
    assert!(matches!(
        missing,
        UseCaseError::NotFound("card_bill_payment")
    ));

    docs.attach(receipt(&[target(&paid)]), pdf("d")).await;
    assert_eq!(
        listed(&docs, docs.kit.member(&["title:read"]), &paid).await,
        0
    );
    assert_eq!(listed(&docs, docs.clerk(), &paid).await, 1);
}

#[sqlx::test(migrations = false)]
async fn the_receipt_of_a_bill_with_a_payroll_purchase_is_restricted(pool: PgPool) {
    let api = api(&pool).await;
    let docs = docs_of(&api).await;
    let (bought, _, paid) = paid_bill(&api).await;
    let receipt = docs
        .attach(form(DocType::Comprovante, &[target(&paid)]), pdf("fatura"))
        .await;
    assert_eq!(listed(&docs, docs.clerk(), &paid).await, 1);
    let link = receipt.view.links[0].link.id;
    let hidden = async || {
        find_payroll_record_ids(&pool, api.company_id)
            .await
            .unwrap()
            .contains(&link)
    };
    assert!(!hidden().await);

    sqlx::query(
        "UPDATE finance.categories SET is_payroll = true WHERE id =
           (SELECT t.category_id FROM finance.titles t WHERE t.id = $1)",
    )
    .bind(
        bought["title_id"]
            .as_str()
            .unwrap()
            .parse::<Uuid>()
            .unwrap(),
    )
    .execute(&pool)
    .await
    .unwrap();

    assert_eq!(listed(&docs, docs.clerk(), &paid).await, 0);
    assert_eq!(listed(&docs, docs.owner(), &paid).await, 1);
    assert!(hidden().await);
    let linking = LinkDocumentUseCase::new(docs.documents())
        .handle(
            &docs.clerk(),
            receipt.view.document.id(),
            vec![target(&paid)],
        )
        .await;
    assert!(linking.is_err());
    let (status, _) = api
        .owner(Method::DELETE, &at("card-bill-payments", &paid), None)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    api.ok(Method::DELETE, &at("settlements", &bought), reversal())
        .await;
    let attaching = docs
        .create(
            &docs.clerk(),
            form(DocType::Comprovante, &[target(&paid)]),
            pdf("outro"),
        )
        .await
        .err()
        .unwrap();
    assert!(matches!(attaching, UseCaseError::Forbidden(_)));

    let title = bought["title_id"].as_str().unwrap();
    let (status, answer) = api
        .owner(Method::DELETE, &format!("/titles/{title}"), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(
        api.error(Method::POST, &format!("/titles/{title}/purge"), None)
            .await,
        refused("title_has_card_history")
    );
    assert_eq!(listed(&docs, docs.clerk(), &paid).await, 0);
    assert_eq!(listed(&docs, docs.owner(), &paid).await, 1);
}

#[sqlx::test(migrations = false)]
async fn the_receipt_of_a_bill_stays_restricted_when_its_payroll_purchase_changes_category(
    pool: PgPool,
) {
    let api = api(&pool).await;
    let docs = docs_of(&api).await;
    let (bought, _, paid) = paid_bill(&api).await;
    let receipt = docs
        .attach(form(DocType::Comprovante, &[target(&paid)]), pdf("fatura"))
        .await;
    let title_id: Uuid = bought["title_id"].as_str().unwrap().parse().unwrap();
    let ordinary: Uuid = sqlx::query_scalar("SELECT category_id FROM finance.titles WHERE id = $1")
        .bind(title_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    sqlx::query(
        "WITH folha AS (
           INSERT INTO finance.categories (id, company_id, name, kind, is_payroll, created_at)
           VALUES ($1, $2, 'Folha exemplo', 'expense', true, now()) RETURNING id)
         UPDATE finance.titles SET category_id = folha.id FROM folha WHERE titles.id = $3",
    )
    .bind(Uuid::now_v7())
    .bind(api.company_id)
    .bind(title_id)
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(listed(&docs, docs.clerk(), &paid).await, 0);

    api.ok(
        Method::PATCH,
        &format!("/titles/{title_id}"),
        Some(json!({ "category_id": ordinary })),
    )
    .await;

    assert_eq!(listed(&docs, docs.clerk(), &paid).await, 0);
    assert_eq!(listed(&docs, docs.owner(), &paid).await, 1);
    assert!(
        find_payroll_record_ids(&pool, api.company_id)
            .await
            .unwrap()
            .contains(&receipt.view.links[0].link.id)
    );
}

#[sqlx::test(migrations = false)]
async fn a_payroll_title_once_bought_by_card_keeps_the_bill_restricted(pool: PgPool) {
    let api = api(&pool).await;
    let docs = docs_of(&api).await;
    let bank = api.paying_bank().await;
    let card = api.credit_card(&bank, NewCard::default()).await;
    let payroll = api.bought(&card, 1_000, "2026-01-20", 1).await;
    let ordinary = api.bought(&card, 700, "2026-01-20", 1).await;
    api.bought(&card, 500, "2026-01-20", 1).await;
    let title_id: Uuid = payroll["title_id"].as_str().unwrap().parse().unwrap();
    sqlx::query(
        "WITH folha AS (
           INSERT INTO finance.categories (id, company_id, name, kind, is_payroll, created_at)
           VALUES ($1, $2, 'Folha exemplo', 'expense', true, now()) RETURNING id)
         UPDATE finance.titles SET category_id = folha.id FROM folha WHERE titles.id = $3",
    )
    .bind(Uuid::now_v7())
    .bind(api.company_id)
    .bind(title_id)
    .execute(&pool)
    .await
    .unwrap();
    for bought in [&payroll, &ordinary] {
        api.ok(Method::DELETE, &at("settlements", bought), reversal())
            .await;
    }
    let purge = |bought: &Value| format!("/titles/{}/purge", bought["title_id"].as_str().unwrap());

    assert_eq!(
        api.error(Method::POST, &purge(&payroll), None).await,
        refused("title_has_card_history")
    );
    let (status, answer) = api.owner(Method::POST, &purge(&ordinary), None).await;
    assert_eq!(status, StatusCode::OK, "{answer}");

    let bill = api.bill_due(&card, "2026-02-05").await;
    let paid = api.pay(&bill, payment(&bank, 500, 500, "2026-02-05")).await;
    let receipt = docs
        .attach(form(DocType::Comprovante, &[target(&paid)]), pdf("depois"))
        .await;
    assert_eq!(listed(&docs, docs.clerk(), &paid).await, 0);
    assert_eq!(listed(&docs, docs.owner(), &paid).await, 1);
    let hidden = find_payroll_record_ids(&pool, api.company_id)
        .await
        .unwrap();
    assert!(hidden.contains(&receipt.view.links[0].link.id));
    assert!(hidden.contains(&id(&payroll).parse().unwrap()));
}

#[sqlx::test(migrations = false)]
async fn a_payment_says_to_who_has_no_folha_that_its_documents_are_restricted(pool: PgPool) {
    let api = api(&pool).await;
    let docs = docs_of(&api).await;
    let (bought, bill, paid) = paid_bill(&api).await;
    const READS: &[&str] = &["title:read", "settlement:read"];
    let restricted = async |granted: Option<&'static [&'static str]>| {
        let (status, answer) = api
            .call(granted, Method::GET, &at("card-bills", &bill), None)
            .await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        answer["data"]["payments"][0]["documents_restricted"].clone()
    };
    let described = async |granted: Option<&'static [&'static str]>| {
        let (_, answer) = api
            .call(granted, Method::GET, &at("card-bills", &bill), None)
            .await;
        answer["data"]["lines"][0]["description"].clone()
    };
    assert_eq!(restricted(Some(READS)).await, false);
    assert_eq!(described(Some(READS)).await, "Energia");

    let title_id: Uuid = bought["title_id"].as_str().unwrap().parse().unwrap();
    sqlx::query(
        "UPDATE finance.categories SET is_payroll = true WHERE id =
           (SELECT t.category_id FROM finance.titles t WHERE t.id = $1)",
    )
    .bind(title_id)
    .execute(&pool)
    .await
    .unwrap();

    assert_eq!(restricted(Some(READS)).await, true);
    assert_eq!(restricted(None).await, false);
    assert_eq!(described(Some(READS)).await, "Pagamento de pessoal");
    assert_eq!(
        described(Some(&["title:read", "payroll:read"])).await,
        "Energia"
    );
    assert_eq!(described(None).await, "Energia");
    docs.attach(form(DocType::Comprovante, &[target(&paid)]), pdf("fatura"))
        .await;
    assert_eq!(restricted(Some(READS)).await, true);
    assert_eq!(restricted(None).await, false);
}

#[sqlx::test(migrations = false)]
async fn the_assistant_is_told_of_a_receipt_also_on_the_title_of_an_employee(pool: PgPool) {
    let api = api(&pool).await;
    let docs = docs_of(&api).await;
    let (_, bill, paid) = paid_bill(&api).await;
    let title = api
        .created(
            "/titles",
            json!({
                "kind": "payable", "description": "Outra conta", "partner_id": api.producer,
                "category_id": api.category("Impostos").await,
                "installments": [{ "due_on": "2026-04-10", "amount": 100 }]
            }),
        )
        .await;
    docs.kit
        .partners
        .set(api.company_id, api.producer, "Pessoa Exemplo");
    let on_title = LinkTarget::Title(id(&title).parse().unwrap());
    docs.attach(
        form(DocType::Outro, &[target(&paid), on_title]),
        pdf("fatura"),
    )
    .await;
    let restricted = async |actor: Actor| {
        GetCardBillUseCase::new(repositories(&pool), docs.kit.ports.clone())
            .handle(
                &actor,
                GetCardBillRequest {
                    id: id(&bill).parse().unwrap(),
                },
            )
            .await
            .unwrap()
            .data
            .payments[0]
            .documents_restricted
    };
    let assistant = || {
        Actor::assistant(
            None,
            api.user_id,
            api.company_id,
            true,
            BTreeSet::new(),
            shared_kernel::AssistantReach::Member,
            Uuid::now_v7(),
        )
    };
    assert!(!restricted(assistant()).await);

    docs.kit.partners.set_types(
        api.company_id,
        api.producer,
        &[shared_kernel::value_objects::PartnerType::Employee],
    );

    assert!(restricted(assistant()).await);
    assert!(!restricted(docs.clerk()).await);
}

#[sqlx::test(migrations = false)]
async fn the_views_stay_while_a_bills_payment_has_a_document(pool: PgPool) {
    let api = api(&pool).await;
    let docs = docs_of(&api).await;
    let (_, _, paid) = paid_bill(&api).await;
    docs.attach(form(DocType::Comprovante, &[target(&paid)]), pdf("fatura"))
        .await;

    let refused = sqlx::raw_sql(VIEWS_DOWN).execute(&pool).await.unwrap_err();

    assert!(refused.to_string().contains("roll forward"), "{refused}");
    assert_eq!(listed(&docs, docs.owner(), &paid).await, 1);
}
