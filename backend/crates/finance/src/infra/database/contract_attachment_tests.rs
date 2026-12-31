use std::sync::Arc;

use bytes::Bytes;
use futures_util::StreamExt;
use shared_kernel::events::ActionPerformed;
use shared_kernel::export::ExportContent;
use shared_kernel::{Actor, Caller, DomainError, PageRequest, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::period_lock_tests::wait_for_a_lock;
use super::repositories as pg_repositories;
use super::testing::migrate;
use crate::application::repositories::traits::company_data_repository::CompanyDataRepository;
use crate::application::repositories::traits::contract_repository::ContractFilter;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::Repositories;
use crate::application::usecases::brokerage::{
    BrokerageInput, BrokeragePatch, RateInput, RateValueInput,
};
use crate::application::usecases::company::purge::{
    PurgeCompanyFinanceRequest, PurgeCompanyFinanceUseCase,
};
use crate::application::usecases::contract::figures::ContractView;
use crate::application::usecases::contract::notices::ContractNoticesUseCase;
use crate::application::usecases::contract::remove::{
    RemoveContractRequest, RemoveContractUseCase,
};
use crate::application::usecases::contract::restore::{
    RestoreContractRequest, RestoreContractUseCase,
};
use crate::application::usecases::contract::update::{
    UpdateContractRequest, UpdateContractUseCase,
};
use crate::application::usecases::contract_attachment::remove::{
    RemoveContractAttachmentRequest, RemoveContractAttachmentUseCase,
};
use crate::application::usecases::contract_attachment::send::{
    SendContractAttachmentRequest, SendContractAttachmentResponse, SendContractAttachmentUseCase,
};
use crate::application::usecases::fixtures::{Kit, date, inbox, sacks};
use crate::application::usecases::forget_encontro_reasons::ForgetEncontroReasonsUseCase;
use crate::enterprise::entities::contract::{Contract, ContractTerms};
use crate::enterprise::entities::contract_attachment::ContractAttachment;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::contract_number::ContractNumber;
use crate::enterprise::value_objects::payment_modality::PaymentModality;
use crate::enterprise::value_objects::pricing::Pricing;
use crate::infra::database::company_data_repository::PgCompanyDataRepository;
use crate::infra::database::export::{export_company, export_company_page};

const PDF: &[u8] = b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n";

struct Pg {
    pool: PgPool,
    kit: Kit,
    repositories: Repositories,
}

fn pdf(marker: &str) -> Vec<u8> {
    let mut bytes = PDF.to_vec();
    bytes.extend_from_slice(marker.as_bytes());
    bytes
}

impl Pg {
    async fn new(pool: &PgPool) -> Self {
        migrate(pool).await;
        Self {
            pool: pool.clone(),
            kit: Kit::new(),
            repositories: pg_repositories(pool),
        }
    }

    async fn contract(&self, kind: ContractKind, number: Option<&str>) -> Contract {
        let mut contract = Contract::new(
            self.kit.company_id,
            ContractTerms {
                kind,
                partner_id: self.kit.producer,
                product_id: self.kit.soybean.id,
                harvest_id: self.kit.harvest.id,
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
            self.repositories
                .unit_of_work
                .commit(changes)
                .await
                .unwrap()
        );
        contract
    }

    fn sender(&self) -> SendContractAttachmentUseCase {
        SendContractAttachmentUseCase::new(
            self.repositories.clone(),
            self.kit.ports.clone(),
            self.kit.storage.clone(),
        )
    }

    async fn send(
        &self,
        actor: &Actor,
        contract_id: Uuid,
        bytes: Vec<u8>,
    ) -> Result<SendContractAttachmentResponse, UseCaseError> {
        let usecase = self.sender();
        let permit = usecase.authorize(actor, contract_id).await?;
        usecase
            .handle(
                actor,
                SendContractAttachmentRequest {
                    permit,
                    original_name: Default::default(),
                    body: futures_util::stream::once(async move { Ok(Bytes::from(bytes)) }).boxed(),
                },
            )
            .await
    }

    async fn sent(&self, contract_id: Uuid, bytes: Vec<u8>) -> ContractAttachment {
        self.send(&self.kit.owner(), contract_id, bytes)
            .await
            .unwrap()
            .data
            .attachment
    }

    async fn audits(&self, action: &str) -> i64 {
        sqlx::query_scalar(
            "SELECT count(*) FROM outbox.events WHERE event_type = 'ActionPerformed'
               AND payload->'payload'->>'action' = $1",
        )
        .bind(action)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }
}

#[sqlx::test(migrations = false)]
async fn stores_and_reads_back_an_attachment_with_its_audit(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract(ContractKind::Purchase, Some("004/2026")).await;

    let attachment = pg.sent(contract.id(), pdf("a")).await;

    let found = pg
        .repositories
        .contract_attachments
        .of_contracts(pg.kit.company_id, &[contract.id()])
        .await
        .unwrap();
    assert_eq!(found.len(), 1);
    let found = &found[0];
    assert_eq!(found.id(), attachment.id());
    assert_eq!(found.sha256(), attachment.sha256());
    assert_eq!(found.content_type(), "application/pdf");
    assert!(
        pg.repositories
            .contract_attachments
            .of_contracts(Uuid::now_v7(), &[contract.id()])
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(pg.audits("finance.contract_attachment.create").await, 1);
}

#[sqlx::test(migrations = false)]
async fn twelve_sends_at_once_save_ten_and_leave_no_stray_object(pool: PgPool) {
    let pg = Arc::new(Pg::new(&pool).await);
    let contract = pg.contract(ContractKind::Sale, None).await;
    let owner = pg.kit.owner();
    let mut permits = Vec::new();
    for _ in 0..12 {
        permits.push(pg.sender().authorize(&owner, contract.id()).await.unwrap());
    }

    let sends = permits.into_iter().enumerate().map(|(index, permit)| {
        let pg = pg.clone();
        let owner = owner.clone();
        tokio::spawn(async move {
            pg.sender()
                .handle(
                    &owner,
                    SendContractAttachmentRequest {
                        permit,
                        original_name: Default::default(),
                        body: futures_util::stream::once(async move {
                            Ok(Bytes::from(pdf(&index.to_string())))
                        })
                        .boxed(),
                    },
                )
                .await
        })
    });
    let results = futures_util::future::join_all(sends).await;

    let saved = results
        .iter()
        .filter(|result| matches!(result, Ok(Ok(_))))
        .count();
    let refused = results
        .iter()
        .filter(|result| {
            matches!(
                result,
                Ok(Err(UseCaseError::Domain(DomainError::Rule {
                    code: "attachment_limit",
                    ..
                })))
            )
        })
        .count();
    assert_eq!((saved, refused), (10, 2));
    let rows = pg
        .repositories
        .contract_attachments
        .of_contracts(pg.kit.company_id, &[contract.id()])
        .await
        .unwrap();
    let mut keys: Vec<String> = rows.iter().map(ContractAttachment::key).collect();
    keys.sort();
    let mut stored = pg.kit.storage.keys();
    stored.sort();
    assert_eq!(stored, keys);
}

#[sqlx::test(migrations = false)]
async fn the_same_bytes_at_once_make_one_attachment(pool: PgPool) {
    let pg = Arc::new(Pg::new(&pool).await);
    let contract = pg.contract(ContractKind::Sale, None).await;

    let sends = (0..4).map(|_| {
        let pg = pg.clone();
        let contract_id = contract.id();
        tokio::spawn(async move { pg.send(&pg.kit.owner(), contract_id, pdf("same")).await })
    });
    let results: Vec<SendContractAttachmentResponse> = futures_util::future::join_all(sends)
        .await
        .into_iter()
        .map(|result| result.unwrap().unwrap())
        .collect();

    let ids: std::collections::HashSet<Uuid> = results
        .iter()
        .map(|result| result.data.attachment.id())
        .collect();
    assert_eq!(ids.len(), 1);
    assert_eq!(results.iter().filter(|result| result.created).count(), 1);
    assert_eq!(pg.kit.storage.keys().len(), 1);
}

#[sqlx::test(migrations = false)]
async fn the_list_filters_by_signed_and_counts_it(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let signed = pg.contract(ContractKind::Purchase, None).await;
    let unsigned = pg.contract(ContractKind::Sale, None).await;
    let only_removed = pg.contract(ContractKind::Sale, None).await;
    pg.sent(signed.id(), pdf("a")).await;
    let gone = pg.sent(only_removed.id(), pdf("b")).await;
    RemoveContractAttachmentUseCase::new(pg.repositories.clone(), pg.kit.storage.clone())
        .handle(
            &pg.kit.owner(),
            RemoveContractAttachmentRequest {
                contract_id: only_removed.id(),
                attachment_id: gone.id(),
            },
        )
        .await
        .unwrap();
    let list = |signed: Option<bool>| ContractFilter {
        signed,
        ..ContractFilter::default()
    };
    let page = PageRequest::new(None, Some(1)).unwrap();

    let with = pg
        .repositories
        .contracts
        .list(pg.kit.company_id, &list(Some(true)), &page)
        .await
        .unwrap();
    let without = pg
        .repositories
        .contracts
        .list(pg.kit.company_id, &list(Some(false)), &page)
        .await
        .unwrap();

    assert_eq!(with.total, 1);
    assert_eq!(with.items[0].id(), signed.id());
    assert_eq!(without.total, 2);
    let _ = unsigned;
}

/// The person read an open contract, and somebody closed it before the removal reached the
/// database.
#[sqlx::test(migrations = false)]
async fn a_contract_closed_while_a_member_removes_its_copy_keeps_it(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract(ContractKind::Purchase, None).await;
    let copy = pg.sent(contract.id(), pdf("a")).await;
    let remover = Arc::new(RemoveContractAttachmentUseCase::new(
        pg.repositories.clone(),
        pg.kit.storage.clone(),
    ));
    let (contract_id, attachment_id) = (contract.id(), copy.id());
    let request = move || RemoveContractAttachmentRequest {
        contract_id,
        attachment_id,
    };
    let member = pg.kit.member(&["contract:update"]);
    let mut closing = pool.begin().await.unwrap();
    sqlx::query("UPDATE finance.contracts SET closed_at = now() WHERE id = $1")
        .bind(contract_id)
        .execute(&mut *closing)
        .await
        .unwrap();
    let racing = remover.clone();
    let removal = tokio::spawn(async move { racing.handle(&member, request()).await });

    let removal = wait_for_a_lock(&pool, removal).await;
    closing.commit().await.unwrap();
    let refused = removal.await.unwrap();
    let kept = pg.kit.storage.keys();
    let audited = pg.audits("finance.contract_attachment.remove").await;
    remover.handle(&pg.kit.owner(), request()).await.unwrap();

    assert!(matches!(
        refused,
        Err(UseCaseError::ForbiddenBecause {
            permission: "owner",
            ..
        })
    ));
    assert_eq!(kept, [copy.key()]);
    assert_eq!(audited, 0);
    assert!(pg.kit.storage.keys().is_empty());
    assert_eq!(pg.audits("finance.contract_attachment.remove").await, 1);
}

async fn remove_contract(pg: &Pg, actor: &Actor, contract: &Contract) -> ContractView {
    RemoveContractUseCase::new(pg.repositories.clone(), pg.kit.ports.clone())
        .handle(
            actor,
            RemoveContractRequest {
                id: contract.id(),
                reason: Some("Digitado duas vezes".to_string()),
            },
        )
        .await
        .unwrap()
        .data
}

fn removing_key(company_id: Uuid) -> Actor {
    let granted = ["contract:delete".to_string()].into();
    Actor::integration(None, Uuid::now_v7(), company_id, granted)
}

/// Who, why, and whether the notice was seen, as stored.
async fn removal_of(pg: &Pg, contract: &Contract) -> (Option<Uuid>, Option<String>, bool) {
    sqlx::query_as(
        "SELECT removed_by, removal_reason, removal_seen_at IS NOT NULL
         FROM finance.contracts WHERE id = $1",
    )
    .bind(contract.id())
    .fetch_one(&pg.pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn a_removed_contract_keeps_its_copies_who_and_why_until_it_comes_back(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let owner = pg.kit.owner();
    let contract = pg.contract(ContractKind::Purchase, Some("004/2026")).await;
    let copy = pg.sent(contract.id(), pdf("a")).await;
    let why = Some("Digitado duas vezes".to_string());
    let notices = ContractNoticesUseCase::new(pg.repositories.clone(), pg.kit.ports.clone());

    let by_key = remove_contract(&pg, &removing_key(pg.kit.company_id), &contract).await;
    let late = pg.send(&owner, contract.id(), pdf("late")).await;
    let noticed = notices.list(&owner).await.unwrap().data;
    notices
        .seen(&owner, contract.id(), "removed", None)
        .await
        .unwrap();
    let seen = removal_of(&pg, &contract).await;
    let restored = RestoreContractUseCase::new(pg.repositories.clone(), pg.kit.ports.clone())
        .handle(
            &owner,
            RestoreContractRequest {
                id: contract.id(),
                version: by_key.contract.version(),
            },
        )
        .await
        .unwrap()
        .data;
    let cleared = removal_of(&pg, &contract).await;
    let by_person = remove_contract(&pg, &owner, &contract).await;

    assert!(by_key.signed());
    assert!(by_key.removal.unwrap().by_integration());
    assert!(matches!(late, Err(UseCaseError::NotFound("contract"))));
    assert_eq!(noticed.len(), 1);
    assert_eq!(noticed[0].removal.as_ref().unwrap().reason, why);
    assert_eq!(seen, (None, why.clone(), true));
    assert!(!restored.contract.is_removed());
    assert!(restored.signed());
    assert_eq!(cleared, (None, None, false));
    assert_eq!(by_person.removal.unwrap().by, owner.user_id());
    assert_eq!(
        removal_of(&pg, &contract).await,
        (owner.user_id(), why, false)
    );
    assert_eq!(pg.kit.storage.keys(), [copy.key()]);
    assert_eq!(pg.audits("finance.contract_attachment.remove").await, 0);
    assert_eq!(pg.audits("finance.contract.restore").await, 1);
}

/// The broker's row stays when a commission of his was taken back before the contract was removed.
#[sqlx::test(migrations = false)]
async fn whoever_is_forgotten_takes_why_the_contract_was_removed_and_reopened_with_him(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let alone = pg.contract(ContractKind::Purchase, None).await;
    let shared = pg.contract(ContractKind::Sale, None).await;
    let brokered = pg.contract(ContractKind::Sale, None).await;
    for contract in [&alone, &shared, &brokered] {
        remove_contract(&pg, &pg.kit.owner(), contract).await;
    }
    for (sql, contract, partner_id) in [
        (
            "INSERT INTO finance.contract_buyers (contract_id, partner_id, company_id, added_at)
             VALUES ($1, $2, $3, now())",
            &shared,
            pg.kit.supplier,
        ),
        (
            "INSERT INTO finance.brokerages
               (id, contract_id, broker_id, company_id, rate_kind, rate_value, ended_at, created_at)
             VALUES (gen_random_uuid(), $1, $2, $3, 'per_sack', 10, now(), now())",
            &brokered,
            pg.kit.broker,
        ),
    ] {
        sqlx::query(sql)
            .bind(contract.id())
            .bind(partner_id)
            .bind(pg.kit.company_id)
            .execute(&pool)
            .await
            .unwrap();
    }
    sqlx::query(
        "UPDATE finance.contracts SET reopened_at = now(), reopened_by = gen_random_uuid(),
           reopen_reason = 'Pediu mais prazo'",
    )
    .execute(&pool)
    .await
    .unwrap();
    let reasons_without = async |partner_id| {
        ForgetEncontroReasonsUseCase::new(pg.repositories.clone())
            .handle(&pg.kit.system(), partner_id, inbox("finance.PartnerPurged"))
            .await
            .unwrap();
        let mut left = Vec::new();
        for contract in [&alone, &shared, &brokered] {
            let reasons: (String, String) = sqlx::query_as(
                "SELECT removal_reason, reopen_reason FROM finance.contracts WHERE id = $1",
            )
            .bind(contract.id())
            .fetch_one(&pool)
            .await
            .unwrap();
            left.push([reasons.0, reasons.1]);
        }
        left
    };
    let typed = ["Digitado duas vezes", "Pediu mais prazo"];
    let forgotten = ["Removido a pedido do titular"; 2];

    assert_eq!(reasons_without(Uuid::now_v7()).await, [typed; 3]);
    assert_eq!(
        reasons_without(pg.kit.supplier).await,
        [typed, forgotten, typed]
    );
    assert_eq!(
        reasons_without(pg.kit.broker).await,
        [typed, forgotten, forgotten]
    );
    assert_eq!(reasons_without(pg.kit.producer).await, [forgotten; 3]);
}

/// An edit takes a buyer's row off and puts another broker on the same row, and the removal takes the
/// row of a broker who earned nothing.
#[sqlx::test(migrations = false)]
async fn whoever_left_a_contract_is_still_of_it_and_takes_its_texts_with_him(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let kit = &pg.kit;
    let contract = pg.contract(ContractKind::Sale, None).await;
    let edit = async |buyers: Vec<Uuid>, broker_id: Uuid| {
        UpdateContractUseCase::new(pg.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateContractRequest {
                    id: contract.id(),
                    number: None,
                    notes: None,
                    delivery_from: None,
                    delivery_until: None,
                    payment_term_days: None,
                    payment_due_on: None,
                    quantity: None,
                    agreed_value: None,
                    pricing: None,
                    price_per_sack: None,
                    premium: None,
                    payment_modality: None,
                    harvest_id: None,
                    quality_items: None,
                    brokerage: Some(BrokeragePatch::Set(BrokerageInput {
                        broker_id: Some(broker_id),
                        rate: Some(RateInput {
                            kind: "per_sack".to_string(),
                            value: Some(RateValueInput::Cents(10)),
                        }),
                        ..BrokerageInput::default()
                    })),
                    barter_purchase_ids: None,
                    additional_buyer_ids: Some(buyers),
                },
            )
            .await
            .unwrap();
    };
    let people = async |company_id: Uuid| {
        let contracts = &pg.repositories.contracts;
        let mut people = contracts
            .people(company_id, &[contract.id()])
            .await
            .unwrap();
        people.sort();
        people
    };
    let sorted = |mut ids: Vec<Uuid>| {
        ids.sort();
        ids
    };

    edit(vec![kit.supplier], kit.broker).await;
    assert_eq!(
        people(kit.company_id).await,
        sorted(vec![kit.producer, kit.supplier, kit.broker])
    );
    edit(Vec::new(), kit.carrier).await;
    remove_contract(&pg, &kit.owner(), &contract).await;

    let rows: i64 = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM finance.contract_buyers)
              + (SELECT count(*) FROM finance.brokerages)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(rows, 0);
    assert_eq!(
        people(kit.company_id).await,
        sorted(vec![kit.producer, kit.supplier, kit.broker, kit.carrier])
    );
    assert!(people(Uuid::now_v7()).await.is_empty());
    for partner_id in [kit.supplier, kit.broker, kit.carrier] {
        sqlx::query("UPDATE finance.contracts SET removal_reason = 'Digitado duas vezes'")
            .execute(&pool)
            .await
            .unwrap();
        ForgetEncontroReasonsUseCase::new(pg.repositories.clone())
            .handle(&kit.system(), partner_id, inbox("finance.PartnerPurged"))
            .await
            .unwrap();
        let (_, reason, _) = removal_of(&pg, &contract).await;
        assert_eq!(reason.as_deref(), Some("Removido a pedido do titular"));
    }
}

/// What is typed after he is forgotten is not about him, also when the event comes again.
#[sqlx::test(migrations = false)]
async fn a_forgotten_partner_who_had_left_is_no_longer_of_the_contract(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let kit = &pg.kit;
    let contract = pg.contract(ContractKind::Sale, None).await;
    let foreign = pg.contract(ContractKind::Sale, None).await;
    remove_contract(&pg, &kit.owner(), &contract).await;
    sqlx::query(
        "UPDATE finance.contracts
         SET former_partner_ids = ARRAY[$1, $2, $1]::uuid[],
             company_id = CASE WHEN id = $3 THEN gen_random_uuid() ELSE company_id END",
    )
    .bind(kit.supplier)
    .bind(kit.broker)
    .bind(foreign.id())
    .execute(&pool)
    .await
    .unwrap();
    let forget = async |partner_id: Uuid| {
        ForgetEncontroReasonsUseCase::new(pg.repositories.clone())
            .handle(&kit.system(), partner_id, inbox("finance.PartnerPurged"))
            .await
            .unwrap();
    };
    let left = async |id: Uuid| {
        let ids: Option<Vec<Uuid>> =
            sqlx::query_scalar("SELECT former_partner_ids FROM finance.contracts WHERE id = $1")
                .bind(id)
                .fetch_one(&pool)
                .await
                .unwrap();
        ids
    };

    forget(kit.supplier).await;
    assert_eq!(left(contract.id()).await, Some(vec![kit.broker]));
    assert_eq!(left(foreign.id()).await.unwrap().len(), 3);

    sqlx::query("UPDATE finance.contracts SET removal_reason = 'Digitado depois' WHERE id = $1")
        .bind(contract.id())
        .execute(&pool)
        .await
        .unwrap();
    forget(kit.supplier).await;
    let (_, reason, _) = removal_of(&pg, &contract).await;
    assert_eq!(reason.as_deref(), Some("Digitado depois"));

    forget(kit.broker).await;
    assert_eq!(left(contract.id()).await, None);
}

#[sqlx::test(migrations = false)]
async fn the_removed_contracts_are_listed_alone_the_latest_removal_first(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let live = pg.contract(ContractKind::Sale, None).await;
    let older = pg.contract(ContractKind::Sale, None).await;
    let newer = pg.contract(ContractKind::Purchase, None).await;
    for contract in [&newer, &older] {
        remove_contract(&pg, &pg.kit.owner(), contract).await;
    }
    let list = async |removed: bool, per_page: u32| {
        let filter = ContractFilter {
            removed,
            ..ContractFilter::default()
        };
        let page = PageRequest::new(None, Some(per_page)).unwrap();
        let contracts = &pg.repositories.contracts;
        let found = contracts
            .list(pg.kit.company_id, &filter, &page)
            .await
            .unwrap();
        let ids: Vec<Uuid> = found.items.iter().map(Contract::id).collect();
        (ids, found.total)
    };

    assert_eq!(list(true, 1).await, (vec![older.id()], 2));
    assert_eq!(list(true, 10).await, (vec![older.id(), newer.id()], 2));
    assert_eq!(list(false, 10).await, (vec![live.id()], 1));
}

const REASON_UP: &str =
    include_str!("../../../migrations/20270310100000_add_contracts_removal_reason.up.sql");
const REASON_DOWN: &str =
    include_str!("../../../migrations/20270310100000_add_contracts_removal_reason.down.sql");

#[sqlx::test(migrations = false)]
async fn why_a_contract_was_removed_is_never_lost_on_the_way_back(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract(ContractKind::Purchase, None).await;
    let run = async |sql: &'static str| sqlx::raw_sql(sql).execute(&pool).await;

    remove_contract(&pg, &pg.kit.owner(), &contract).await;
    assert!(run(REASON_DOWN).await.is_err());
    assert!(
        run("UPDATE finance.contracts SET removal_reason = 'nove cars'")
            .await
            .is_err()
    );
    run("UPDATE finance.contracts SET removal_reason = NULL")
        .await
        .unwrap();

    run(REASON_DOWN).await.unwrap();
    run(REASON_UP).await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn the_table_refuses_a_type_outside_its_kind_and_a_half_removal(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract(ContractKind::Purchase, None).await;
    let insert = |kind: &'static str, content_type: &'static str, removed: bool| {
        let pool = pool.clone();
        let company_id = pg.kit.company_id;
        let contract_id = contract.id();
        async move {
            sqlx::query(
                "INSERT INTO finance.contract_attachments
                   (id, company_id, contract_id, kind, content_type, size_bytes, sha256,
                    uploaded_by, uploaded_at, removed_by)
                 VALUES ($1, $2, $3, $4, $5, 1, $6, $7, now(), $8)",
            )
            .bind(Uuid::now_v7())
            .bind(company_id)
            .bind(contract_id)
            .bind(kind)
            .bind(content_type)
            .bind(format!("{:064x}", Uuid::now_v7().as_u128()))
            .bind(Uuid::now_v7())
            .bind(removed.then(Uuid::now_v7))
            .execute(&pool)
            .await
        }
    };

    assert!(insert("document", "application/pdf", false).await.is_ok());
    assert!(insert("photo", "image/webp", false).await.is_ok());
    assert!(insert("photo", "application/pdf", false).await.is_err());
    assert!(insert("document", "image/jpeg", false).await.is_err());
    assert!(insert("video", "video/mp4", false).await.is_err());
    assert!(insert("document", "application/pdf", true).await.is_err());
}

#[sqlx::test(migrations = false)]
async fn the_export_lists_every_attachment_and_hands_the_kept_files_with_it(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let purchase = pg.contract(ContractKind::Purchase, Some("004/2026")).await;
    let sale = pg.contract(ContractKind::Sale, Some("004/2026")).await;
    let first = pg.sent(purchase.id(), pdf("a")).await;
    let removed = pg.sent(purchase.id(), pdf("b")).await;
    let third = pg.sent(purchase.id(), pdf("c")).await;
    let on_sale = pg.sent(sale.id(), pdf("d")).await;
    RemoveContractAttachmentUseCase::new(pg.repositories.clone(), pg.kit.storage.clone())
        .handle(
            &pg.kit.owner(),
            RemoveContractAttachmentRequest {
                contract_id: purchase.id(),
                attachment_id: removed.id(),
            },
        )
        .await
        .unwrap();
    remove_contract(&pg, &removing_key(pg.kit.company_id), &sale).await;

    let (entries, more) = export_company_page(&pool, pg.kit.company_id, None, 1)
        .await
        .unwrap();
    RemoveContractAttachmentUseCase::new(pg.repositories.clone(), pg.kit.storage.clone())
        .handle(
            &pg.kit.owner(),
            RemoveContractAttachmentRequest {
                contract_id: purchase.id(),
                attachment_id: first.id(),
            },
        )
        .await
        .unwrap();
    let (after, _) = export_company_page(&pool, pg.kit.company_id, None, 2)
        .await
        .unwrap();
    let other = export_company(&pool, Uuid::now_v7()).await.unwrap();

    let csv = entries
        .iter()
        .find(|entry| entry.path() == "financeiro/anexos_dos_contratos.csv")
        .unwrap();
    let text = String::from_utf8(csv.bytes().to_vec()).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 5);
    let line_of = |id: Uuid| {
        lines
            .iter()
            .find(|line| line.contains(&id.to_string()))
            .unwrap()
            .to_string()
    };
    assert!(line_of(first.id()).contains(
        ";Compra;004/2026;financeiro/contratos-assinados/compra/contrato-004-2026-1.pdf;PDF;application/pdf;"
    ));
    assert!(line_of(removed.id()).contains(";Compra;004/2026;;PDF;"));
    assert!(line_of(third.id()).contains("contrato-004-2026-3.pdf"));
    assert!(
        line_of(on_sale.id())
            .contains("financeiro/contratos-assinados/venda/contrato-004-2026-1.pdf")
    );
    assert!(line_of(first.id()).contains(first.sha256()));
    let contracts = entries
        .iter()
        .find(|entry| entry.path() == "financeiro/contratos.csv")
        .unwrap();
    let contracts = String::from_utf8(contracts.bytes().to_vec()).unwrap();
    assert!(
        contracts
            .lines()
            .find(|line| line.contains(&sale.id().to_string()))
            .unwrap()
            .ends_with(";Integração;Digitado duas vezes")
    );
    let stored: Vec<(String, String)> = entries
        .into_iter()
        .filter_map(|entry| match entry.into_content() {
            (path, ExportContent::Stored { key }) => Some((path, key)),
            _ => None,
        })
        .collect();
    assert_eq!(
        stored,
        [
            (
                "financeiro/contratos-assinados/compra/contrato-004-2026-1.pdf".to_string(),
                first.key()
            ),
            (
                "financeiro/contratos-assinados/compra/contrato-004-2026-3.pdf".to_string(),
                third.key()
            ),
            (
                "financeiro/contratos-assinados/venda/contrato-004-2026-1.pdf".to_string(),
                on_sale.key()
            ),
        ]
    );
    assert!(!more);
    assert!(after.is_empty());
    let other_csv = other
        .iter()
        .find(|entry| entry.path() == "financeiro/anexos_dos_contratos.csv")
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(other_csv.bytes()).lines().count(),
        1
    );
}

#[sqlx::test(migrations = false)]
async fn two_numbers_that_read_the_same_in_a_path_are_told_apart(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let slash = pg.contract(ContractKind::Purchase, Some("CT/7")).await;
    let space = pg.contract(ContractKind::Purchase, Some("CT 7")).await;
    pg.sent(slash.id(), pdf("a")).await;
    pg.sent(space.id(), pdf("b")).await;

    let (files, _) = export_company_page(&pool, pg.kit.company_id, None, 1)
        .await
        .unwrap();

    let mut paths: Vec<String> = files
        .iter()
        .map(|entry| entry.path().to_string())
        .filter(|path| path.starts_with("financeiro/contratos-assinados/"))
        .collect();
    paths.sort();
    let mut expected = vec![
        format!(
            "financeiro/contratos-assinados/compra/contrato-CT-7-1-{}.pdf",
            slash.id()
        ),
        format!(
            "financeiro/contratos-assinados/compra/contrato-CT-7-1-{}.pdf",
            space.id()
        ),
    ];
    expected.sort();
    assert_eq!(paths, expected);
    assert_ne!(
        paths[0], paths[1],
        "contracts created together still get distinct paths"
    );
}

#[sqlx::test(migrations = false)]
async fn the_purge_deletes_the_folder_and_the_rows_and_counts_them(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract(ContractKind::Purchase, None).await;
    pg.sent(contract.id(), pdf("a")).await;
    let data = PgCompanyDataRepository::new(pool.clone());
    assert_eq!(
        data.count(pg.kit.company_id)
            .await
            .unwrap()
            .contract_attachments,
        1
    );

    let purged = PurgeCompanyFinanceUseCase::new(
        Arc::new(PgCompanyDataRepository::new(pool.clone())),
        pg.repositories.unit_of_work.clone(),
        pg.kit.storage.clone(),
    )
    .handle(
        &pg.kit.system(),
        PurgeCompanyFinanceRequest {
            inbox: inbox("finance.CompanyPurged"),
        },
    )
    .await
    .unwrap();

    assert_eq!(purged.data.unwrap().contract_attachments, 1);
    assert!(pg.kit.storage.keys().is_empty());
    assert!(data.count(pg.kit.company_id).await.unwrap().is_empty());
}
