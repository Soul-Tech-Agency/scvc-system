use std::sync::Arc;

use bytes::Bytes;
use futures_util::StreamExt;
use shared_kernel::events::ActionPerformed;
use shared_kernel::export::ExportContent;
use shared_kernel::{Actor, Caller, DomainError, PageRequest, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::repositories as pg_repositories;
use super::testing::migrate;
use crate::application::repositories::traits::company_data_repository::CompanyDataRepository;
use crate::application::repositories::traits::contract_repository::ContractFilter;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::Repositories;
use crate::application::usecases::company::purge::{
    PurgeCompanyFinanceRequest, PurgeCompanyFinanceUseCase,
};
use crate::application::usecases::contract::remove::{
    RemoveContractRequest, RemoveContractUseCase,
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

#[sqlx::test(migrations = false)]
async fn a_removed_contract_keeps_its_copies_until_it_comes_back(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract(ContractKind::Purchase, None).await;
    let copy = pg.sent(contract.id(), pdf("a")).await;
    pg.sent(contract.id(), pdf("b")).await;

    RemoveContractUseCase::new(
        pg.repositories.clone(),
        pg.kit.ports.clone(),
        pg.kit.storage.clone(),
    )
    .handle(&pg.kit.owner(), RemoveContractRequest { id: contract.id() })
    .await
    .unwrap();

    let kept: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM finance.contract_attachments
         WHERE contract_id = $1 AND removed_at IS NULL",
    )
    .bind(contract.id())
    .fetch_one(&pool)
    .await
    .unwrap();
    let files = export_company(&pool, pg.kit.company_id)
        .await
        .unwrap()
        .into_iter()
        .filter(|entry| entry.path().starts_with("financeiro/contratos-assinados/"))
        .count();
    assert_eq!(kept, 2);
    assert_eq!(files, 2);
    assert_eq!(pg.kit.storage.keys().len(), 2);
    assert_eq!(pg.audits("finance.contract_attachment.remove").await, 0);
    assert!(matches!(
        pg.send(&pg.kit.owner(), contract.id(), pdf("late")).await,
        Err(UseCaseError::NotFound("contract"))
    ));

    sqlx::query("UPDATE finance.contracts SET deleted_at = NULL, removed_by = NULL")
        .execute(&pool)
        .await
        .unwrap();
    let again = pg
        .send(&pg.kit.owner(), contract.id(), pdf("a"))
        .await
        .unwrap();
    assert!(!again.created);
    assert_eq!(again.data.attachment.id(), copy.id());
}

#[sqlx::test(migrations = false)]
async fn whoever_is_forgotten_takes_why_the_contract_was_removed_and_reopened_with_him(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let alone = pg.contract(ContractKind::Purchase, None).await;
    let shared = pg.contract(ContractKind::Sale, None).await;
    let brokered = pg.contract(ContractKind::Sale, None).await;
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
        "UPDATE finance.contracts SET deleted_at = now(), removal_reason = 'Digitado duas vezes',
           reopened_at = now(), reopened_by = gen_random_uuid(), reopen_reason = 'Pediu mais prazo'",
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

    let (entries, more) = export_company_page(&pool, pg.kit.company_id, 1)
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
    let (after, _) = export_company_page(&pool, pg.kit.company_id, 2)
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

    let (files, _) = export_company_page(&pool, pg.kit.company_id, 1)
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
