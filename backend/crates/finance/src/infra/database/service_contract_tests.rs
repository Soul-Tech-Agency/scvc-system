use bytes::Bytes;
use futures_util::StreamExt;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

use super::repositories as pg_repositories;
use super::testing::{migrate, outbox_types};
use crate::application::repositories::traits::company_data_repository::CompanyDataRepository;
use crate::application::usecases::Repositories;
use crate::application::usecases::company::purge::{
    PurgeCompanyFinanceRequest, PurgeCompanyFinanceUseCase,
};
use crate::application::usecases::fixtures::{Kit, date, inbox};
use crate::application::usecases::movement::apply::{ApplyMovementRequest, ApplyMovementUseCase};
use crate::application::usecases::service_contract::attachment::{
    RemoveServiceAttachmentRequest, RemoveServiceAttachmentUseCase, SendServiceAttachmentRequest,
    SendServiceAttachmentUseCase,
};
use crate::application::usecases::service_contract::fixtures::{request, ticket, year};
use crate::application::usecases::service_contract::get::{
    GetServiceContractRequest, GetServiceContractUseCase,
};
use crate::application::usecases::service_contract::link_register::{
    RegisterServiceTicketLinksRequest, RegisterServiceTicketLinksUseCase,
};
use crate::application::usecases::service_contract::list::{
    ListServiceContractsRequest, ListServiceContractsUseCase,
};
use crate::application::usecases::service_contract::register::{
    RegisterServiceContractRequest, RegisterServiceContractUseCase,
};
use crate::application::usecases::service_contract::update::{
    UpdateServiceContractRequest, UpdateServiceContractUseCase,
};
use crate::application::usecases::service_statement::preview::{
    PreviewServiceStatementRequest, PreviewServiceStatementUseCase,
};
use crate::application::usecases::service_statement::register::{
    RegisterServiceStatementRequest, RegisterServiceStatementUseCase,
};
use crate::application::usecases::service_statement::reverse::{
    ReverseServiceStatementRequest, ReverseServiceStatementUseCase,
};
use crate::enterprise::entities::service_contract::ServiceContract;
use crate::infra::database::company_data_repository::PgCompanyDataRepository;
use crate::infra::database::export::export_company;

struct Pg {
    pool: PgPool,
    kit: Kit,
    repositories: Repositories,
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

    async fn register(&self, request: RegisterServiceContractRequest) -> ServiceContract {
        RegisterServiceContractUseCase::new(self.repositories.clone(), self.kit.ports.clone())
            .handle(&self.kit.owner(), request)
            .await
            .unwrap()
            .data
            .contract
    }

    async fn link(&self, contract: &ServiceContract, ids: Vec<Uuid>) {
        RegisterServiceTicketLinksUseCase::new(self.repositories.clone(), self.kit.ports.clone())
            .handle(
                &self.kit.owner(),
                RegisterServiceTicketLinksRequest {
                    service_contract_id: contract.id(),
                    ticket_ids: ids,
                },
            )
            .await
            .unwrap();
    }

    async fn find(&self, id: Uuid) -> ServiceContract {
        self.repositories
            .service_contracts
            .find(self.kit.company_id, id)
            .await
            .unwrap()
            .unwrap()
    }

    async fn income(&self) -> Uuid {
        self.repositories
            .categories
            .by_name(self.kit.company_id, "Receita de limpeza")
            .await
            .unwrap()
            .unwrap()
            .id()
    }

    async fn confirm_request(
        &self,
        contract: &ServiceContract,
        ids: &[Uuid],
    ) -> RegisterServiceStatementRequest {
        let preview =
            PreviewServiceStatementUseCase::new(self.repositories.clone(), self.kit.ports.clone())
                .handle(
                    &self.kit.owner(),
                    PreviewServiceStatementRequest {
                        service_contract_id: contract.id(),
                        ticket_ids: Some(ids.to_vec()),
                        from: None,
                        until: None,
                    },
                )
                .await
                .unwrap()
                .data;
        RegisterServiceStatementRequest {
            service_contract_id: contract.id(),
            contract_version: preview.contract_version,
            ticket_ids: ids.to_vec(),
            issued_on: date("2026-11-20"),
            category_id: self.income().await,
            total: preview.total,
        }
    }

    async fn count(&self, table: &str) -> i64 {
        sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT count(*) FROM finance.{table} WHERE company_id = $1"
        )))
        .bind(self.kit.company_id)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }
}

#[sqlx::test(migrations = false)]
async fn registers_with_its_own_sequence_and_seeds_the_categories_once(pool: PgPool) {
    let pg = Pg::new(&pool).await;

    let first = pg.register(request(&pg.kit)).await;
    let second = pg.register(request(&pg.kit)).await;

    assert_eq!(first.number().as_str(), format!("001/{}", year()));
    assert_eq!(second.number().as_str(), format!("002/{}", year()));
    let stored = pg.find(first.id()).await;
    assert_eq!(stored.lines(), first.lines());
    assert_eq!(stored.payment(), first.payment());
    let names: Vec<String> = sqlx::query_scalar(
        "SELECT name FROM finance.categories WHERE company_id = $1 ORDER BY name",
    )
    .bind(pg.kit.company_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(names, ["Receita de limpeza", "Receita de secagem"]);
    let types = outbox_types(&pool).await;
    assert_eq!(
        types
            .iter()
            .filter(|kind| kind.as_str() == "ActionPerformed")
            .count(),
        4
    );
}

#[sqlx::test(migrations = false)]
async fn two_registers_at_once_get_consecutive_numbers(pool: PgPool) {
    let pg = Pg::new(&pool).await;

    let (first, second) =
        tokio::join!(pg.register(request(&pg.kit)), pg.register(request(&pg.kit)));

    let mut numbers = vec![
        first.number().as_str().to_string(),
        second.number().as_str().to_string(),
    ];
    numbers.sort();
    assert_eq!(
        numbers,
        [format!("001/{}", year()), format!("002/{}", year())]
    );
}

#[sqlx::test(migrations = false)]
async fn a_typed_number_in_use_is_refused_by_name(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let mut typed = request(&pg.kit);
    typed.number = Some("CT-1".to_string());
    pg.register(typed).await;
    let mut again = request(&pg.kit);
    again.number = Some("ct-1".to_string());

    let refused =
        RegisterServiceContractUseCase::new(pg.repositories.clone(), pg.kit.ports.clone())
            .handle(&pg.kit.owner(), again)
            .await;

    assert!(matches!(
        refused,
        Err(shared_kernel::UseCaseError::Conflict {
            code: "service_contract_number_in_use",
            ..
        })
    ));
}

#[sqlx::test(migrations = false)]
async fn links_bills_reverses_and_bills_again_with_the_receivable(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.register(request(&pg.kit)).await;
    let (first, second) = (ticket(&pg.kit), ticket(&pg.kit));
    pg.link(&contract, vec![first.id, second.id]).await;

    let confirm = pg
        .confirm_request(&pg.find(contract.id()).await, &[first.id, second.id])
        .await;
    let total = confirm.total;
    let statement =
        RegisterServiceStatementUseCase::new(pg.repositories.clone(), pg.kit.ports.clone())
            .handle(&pg.kit.owner(), confirm)
            .await
            .unwrap()
            .data;

    assert_eq!(statement.title.as_ref().unwrap().amount(), total);
    let origin: String = sqlx::query_scalar("SELECT origin FROM finance.titles WHERE id = $1")
        .bind(statement.title.as_ref().unwrap().id())
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(origin, "service_statement");
    let view = GetServiceContractUseCase::new(pg.repositories.clone(), pg.kit.ports.clone())
        .handle(
            &pg.kit.owner(),
            GetServiceContractRequest { id: contract.id() },
        )
        .await
        .unwrap()
        .data;
    assert_eq!(view.figures.billed_amount, total);
    assert_eq!(view.figures.billed_grams, 60_000_000);
    assert_eq!(pg.count("service_statement_items").await, 4);

    ReverseServiceStatementUseCase::new(pg.repositories.clone())
        .handle(
            &pg.kit.owner(),
            ReverseServiceStatementRequest {
                id: statement.statement.id(),
            },
        )
        .await
        .unwrap();
    let unbilled: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM finance.service_ticket_links
         WHERE company_id = $1 AND statement_id IS NULL",
    )
    .bind(pg.kit.company_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(unbilled, 2);
    let again = pg
        .confirm_request(&pg.find(contract.id()).await, &[first.id])
        .await;
    RegisterServiceStatementUseCase::new(pg.repositories.clone(), pg.kit.ports.clone())
        .handle(&pg.kit.owner(), again)
        .await
        .unwrap();
}

#[sqlx::test(migrations = false)]
async fn a_price_change_between_preview_and_confirm_bills_nothing(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.register(request(&pg.kit)).await;
    let ticket = ticket(&pg.kit);
    pg.link(&contract, vec![ticket.id]).await;
    let stale = pg
        .confirm_request(&pg.find(contract.id()).await, &[ticket.id])
        .await;
    let current = pg.find(contract.id()).await;
    let mut cheaper = crate::application::usecases::service_contract::fixtures::cleaning_line();
    cheaper.price = 100;
    UpdateServiceContractUseCase::new(pg.repositories.clone(), pg.kit.ports.clone())
        .handle(
            &pg.kit.owner(),
            UpdateServiceContractRequest {
                id: contract.id(),
                version: current.version(),
                lines: Some(vec![cheaper]),
                ..UpdateServiceContractRequest::default()
            },
        )
        .await
        .unwrap();

    let refused =
        RegisterServiceStatementUseCase::new(pg.repositories.clone(), pg.kit.ports.clone())
            .handle(&pg.kit.owner(), stale)
            .await;

    assert!(matches!(
        refused,
        Err(shared_kernel::UseCaseError::Conflict {
            code: "statement_changed",
            ..
        })
    ));
    assert_eq!(pg.count("service_statements").await, 0);
    assert_eq!(pg.count("titles").await, 0);
}

#[sqlx::test(migrations = false)]
async fn the_waiver_checks_hold_under_a_direct_insert_by_name(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let insert = |waives: bool, until: Option<&str>| {
        let pool = pool.clone();
        let company = pg.kit.company_id;
        let until = until.map(date);
        async move {
            sqlx::query(
                "INSERT INTO finance.service_contracts
                   (id, company_id, number, partner_id, product_id, harvest_id, billing_basis,
                    payment_modality, delivery_from, delivery_until, waives_withdrawal_fee,
                    waives_withdrawal_fee_until, created_at)
                 VALUES ($1, $2, $3, $4, $4, $4, 'net_before_discounts', 'on_delivery',
                         '2026-11-01', '2026-11-30', $5, $6, now())",
            )
            .bind(Uuid::now_v7())
            .bind(company)
            .bind(Uuid::now_v7().simple().to_string()[20..].to_string())
            .bind(Uuid::now_v7())
            .bind(waives)
            .bind(until)
            .execute(&pool)
            .await
            .map_err(|error| {
                error
                    .as_database_error()
                    .and_then(|database| database.constraint().map(str::to_string))
            })
        }
    };

    assert_eq!(
        insert(true, None).await.unwrap_err().as_deref(),
        Some("service_contracts_waiver_check")
    );
    assert_eq!(
        insert(false, Some("2026-12-20"))
            .await
            .unwrap_err()
            .as_deref(),
        Some("service_contracts_waiver_check")
    );
    assert_eq!(
        insert(true, Some("2026-10-31"))
            .await
            .unwrap_err()
            .as_deref(),
        Some("service_contracts_waiver_start_check")
    );
    assert_eq!(
        insert(true, Some("2027-12-01"))
            .await
            .unwrap_err()
            .as_deref(),
        Some("service_contracts_waiver_end_check")
    );
    assert!(insert(true, Some("2027-11-30")).await.is_ok());
    assert!(insert(true, Some("2026-12-20")).await.is_ok());
    assert!(insert(false, None).await.is_ok());
}

#[sqlx::test(migrations = false)]
async fn a_waived_withdrawal_is_stored_exported_and_purged_with_the_service_tables(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let waived = request(&pg.kit);
    let contract = pg.register(waived).await;
    let linked = ticket(&pg.kit);
    pg.link(&contract, vec![linked.id]).await;
    let exit = shared_kernel::events::MovementRegistered {
        origin: None,
        grain_debt_action_id: None,
        price_per_sack: None,
        due_on: None,
        residue_of_ticket_id: None,
        reverses_transfer_purpose: None,
        actor_user_id: None,
        covered_quantity: None,
        movement_id: Uuid::now_v7(),
        company_id: pg.kit.company_id,
        product_id: pg.kit.soybean.id,
        category: "grain".to_string(),
        kind: shared_kernel::value_objects::MovementKind::Exit,
        transfer_purpose: None,
        counterparty_id: None,
        source_ticket_id: None,
        input_purchase_id: None,
        purchase_id: None,
        reverses_id: None,
        occurred_at: "2026-12-15T15:00:00Z".parse().unwrap(),
        changes: vec![shared_kernel::events::BalanceChange {
            company_id: pg.kit.company_id,
            product_id: pg.kit.soybean.id,
            owner_id: Some(pg.kit.producer),
            harvest_id: Some(pg.kit.harvest.id),
            delta: -60_000_000,
        }],
    };
    ApplyMovementUseCase::new(pg.repositories.clone(), pg.kit.ports.clone())
        .handle(
            &pg.kit.system(),
            ApplyMovementRequest {
                movement: exit,
                inbox: inbox("finance.MovementRegistered"),
            },
        )
        .await
        .unwrap();

    let waived_by: Option<Uuid> = sqlx::query_scalar(
        "SELECT waived_by_service_contract_id FROM finance.withdrawals WHERE company_id = $1",
    )
    .bind(pg.kit.company_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(waived_by, Some(contract.id()));
    let files = export_company(&pool, pg.kit.company_id).await.unwrap();
    let names: Vec<&str> = files.iter().map(|file| file.path()).collect();
    for name in [
        "financeiro/contratos_de_servico.csv",
        "financeiro/linhas_dos_contratos_de_servico.csv",
        "financeiro/tickets_dos_contratos_de_servico.csv",
        "financeiro/medicoes.csv",
        "financeiro/itens_das_medicoes.csv",
        "financeiro/anexos_dos_contratos_de_servico.csv",
        "financeiro/alocacoes_de_isencao_das_retiradas.csv",
        "financeiro/cobrancas_de_isencao_excedida.csv",
        "financeiro/reducoes_das_cobrancas_de_isencao.csv",
    ] {
        assert!(names.contains(&name), "{name}");
    }
    let allocations = String::from_utf8_lossy(
        files
            .iter()
            .find(|file| file.path() == "financeiro/alocacoes_de_isencao_das_retiradas.csv")
            .unwrap()
            .bytes(),
    )
    .to_string();
    assert_eq!(allocations.lines().count(), 2);
    assert!(allocations.contains(&contract.id().to_string()));
    let withdrawals = String::from_utf8_lossy(
        files
            .iter()
            .find(|file| file.path() == "financeiro/retiradas.csv")
            .unwrap()
            .bytes(),
    )
    .to_string();
    let header = withdrawals.lines().next().unwrap();
    assert!(header.ends_with(
        "Isenta pelo contrato de serviço;Quantidade isenta (kg);Quantidade cobrada (kg);\
         Isenção da taxa;Quantidade coberta pelo saldo (kg)"
    ));
    assert!(withdrawals.contains(&contract.id().to_string()));

    let counts = PgCompanyDataRepository::new(pool.clone())
        .count(pg.kit.company_id)
        .await
        .unwrap();
    assert_eq!(counts.service_contracts, 1);
    assert_eq!(counts.service_lines, 2);
    assert_eq!(counts.service_ticket_links, 1);
    PurgeCompanyFinanceUseCase::new(
        std::sync::Arc::new(PgCompanyDataRepository::new(pool.clone())),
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
    for table in [
        "service_contracts",
        "service_lines",
        "service_ticket_links",
        "service_statements",
        "service_statement_items",
        "service_contract_attachments",
        "withdrawals",
    ] {
        assert_eq!(pg.count(table).await, 0, "{table}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_copy_leaves_a_closed_contract_only_by_the_owner_s_hand(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let owner = pg.kit.owner();
    let contract = pg.register(request(&pg.kit)).await;
    let sender = SendServiceAttachmentUseCase::new(
        pg.repositories.clone(),
        pg.kit.ports.clone(),
        pg.kit.storage.clone(),
    );
    let permit = sender.authorize(&owner, contract.id()).await.unwrap();
    let body = futures_util::stream::once(async {
        Ok(Bytes::from_static(
            b"%PDF-1.7\n1 0 obj\n<<>>\nendobj\ntrailer\n<<>>\n%%EOF\n",
        ))
    });
    let copy = sender
        .handle(
            &owner,
            SendServiceAttachmentRequest {
                permit,
                original_name: Default::default(),
                body: body.boxed(),
            },
        )
        .await
        .unwrap()
        .data
        .attachment;
    sqlx::query("UPDATE finance.service_contracts SET closed_at = now() WHERE id = $1")
        .bind(contract.id())
        .execute(&pool)
        .await
        .unwrap();
    let remover =
        RemoveServiceAttachmentUseCase::new(pg.repositories.clone(), pg.kit.storage.clone());
    let request = || RemoveServiceAttachmentRequest {
        contract_id: contract.id(),
        attachment_id: copy.id(),
    };

    let refused = remover
        .handle(&pg.kit.member(&["service_contract:update"]), request())
        .await;
    let kept = pg.kit.storage.keys();
    remover.handle(&owner, request()).await.unwrap();
    let again = remover.handle(&owner, request()).await;

    assert!(matches!(
        refused,
        Err(UseCaseError::ForbiddenBecause {
            permission: "owner",
            ..
        })
    ));
    assert_eq!(kept, [copy.key()]);
    assert!(pg.kit.storage.keys().is_empty());
    assert!(matches!(again, Err(UseCaseError::NotFound("attachment"))));
}

#[sqlx::test(migrations = false)]
async fn the_list_filters_in_sql_and_another_company_sees_nothing(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let mut typed = request(&pg.kit);
    typed.number = Some("CT-9".to_string());
    let numbered = pg.register(typed).await;
    pg.register(request(&pg.kit)).await;
    let other = Kit::new();

    let found = ListServiceContractsUseCase::new(pg.repositories.clone(), pg.kit.ports.clone())
        .handle(
            &pg.kit.owner(),
            ListServiceContractsRequest {
                page: None,
                per_page: None,
                partner_id: Some(pg.kit.producer),
                product_id: None,
                harvest_id: None,
                status: Some("open".to_string()),
                number: Some(" ct-9 ".to_string()),
                signed: Some(false),
            },
        )
        .await
        .unwrap();
    let foreign = pg
        .repositories
        .service_contracts
        .find(other.company_id, numbered.id())
        .await
        .unwrap();

    assert_eq!(found.meta.total, 1);
    assert_eq!(found.data[0].contract.id(), numbered.id());
    assert!(foreign.is_none());
}

#[sqlx::test(migrations = false)]
async fn the_open_client_products_leave_out_closed_removed_and_other_companies_contracts(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let other = Pg {
        pool: pool.clone(),
        kit: Kit::new(),
        repositories: pg_repositories(&pool),
    };
    let ana = Uuid::now_v7();
    pg.kit.partners.set(pg.kit.company_id, ana, "Ana");
    pg.register(request(&pg.kit)).await;
    pg.register(request(&pg.kit)).await;
    let closed = pg
        .register(RegisterServiceContractRequest {
            product_id: pg.kit.corn.id,
            harvest_id: pg.kit.corn_harvest.id,
            ..request(&pg.kit)
        })
        .await;
    let removed = pg
        .register(RegisterServiceContractRequest {
            partner_id: ana,
            ..request(&pg.kit)
        })
        .await;
    sqlx::query("UPDATE finance.service_contracts SET closed_at = now() WHERE id = $1")
        .bind(closed.id())
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE finance.service_contracts SET deleted_at = now() WHERE id = $1")
        .bind(removed.id())
        .execute(&pool)
        .await
        .unwrap();
    other.register(request(&other.kit)).await;

    let open = pg
        .repositories
        .service_contracts
        .open_client_products(pg.kit.company_id)
        .await
        .unwrap();
    let foreign = other
        .repositories
        .service_contracts
        .open_client_products(other.kit.company_id)
        .await
        .unwrap();

    assert_eq!(open, [(pg.kit.producer, pg.kit.soybean.id)]);
    assert_eq!(foreign, [(other.kit.producer, other.kit.soybean.id)]);
}
