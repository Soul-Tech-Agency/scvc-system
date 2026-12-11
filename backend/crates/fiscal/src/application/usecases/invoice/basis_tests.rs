use chrono::NaiveDate;
use serde_json::json;
use sha2::{Digest, Sha256};
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::gateways::fakes::nfe_gateway::{FakeNfeGateway, authorized, reply};
use crate::application::ports::finance_directory::{InstallmentInfo, SaleInfo, SaleItemInfo};
use crate::application::repositories::traits::invoice_repository::SaleGuard;
use crate::application::usecases::fixtures::{member, sale};
use crate::application::usecases::invoice::issue::tests::{Options, World, ids, refusal, world};
use crate::application::usecases::invoice::issue::{IssueInvoiceRequest, IssueInvoiceUseCase};
use crate::application::usecases::invoice::issuing::{
    Fingerprinted, PreviewOperation, SaleVersion, fingerprint,
};
use crate::application::usecases::invoice::preview::{
    InvoicePreview, PreviewInvoiceRequest, PreviewInvoiceUseCase,
};
use crate::application::usecases::invoice::retry::{RetryInvoiceRequest, RetryInvoiceUseCase};
use crate::enterprise::entities::invoice::Invoice;
use crate::enterprise::value_objects::invoice::IssueStatus;
use crate::enterprise::value_objects::note_basis::{ALREADY_INVOICED, NoteBasis};

fn actor(world: &World) -> Actor {
    member(world.company_id, &["invoice:create"])
}

fn date(value: &str) -> NaiveDate {
    value.parse().unwrap()
}

fn part_of(whole: &SaleInfo, contract_buyer_ids: Vec<Uuid>, value: i64) -> SaleInfo {
    SaleInfo {
        status: "pending".to_string(),
        fully_priced: true,
        items: vec![SaleItemInfo {
            quantity: 12_000_000,
            price_per_sack: 13_000,
            value,
        }],
        value,
        installments: vec![InstallmentInfo {
            due_on: date("2026-12-20"),
            amount: value,
        }],
        contract_buyer_ids,
        ..whole.clone()
    }
}

struct Split {
    world: World,
    contract: Uuid,
    other_contract: Uuid,
}

fn split(change: impl FnOnce(&mut Options)) -> Split {
    let (company_id, sale_id, buyer_id, product_id) = ids();
    let contract = Uuid::now_v7();
    let other_contract = Uuid::now_v7();
    let whole = SaleInfo {
        status: "pending".to_string(),
        fully_priced: false,
        ..sale(sale_id, buyer_id, product_id)
    };
    let world = world((company_id, sale_id, buyer_id, product_id), |_| {
        let mut options = Options {
            sale: Some(whole.clone()),
            parts: vec![
                (Some(contract), part_of(&whole, vec![buyer_id], 2_600_000)),
                (
                    Some(other_contract),
                    part_of(&whole, vec![buyer_id], 1_300_000),
                ),
                (None, part_of(&whole, Vec::new(), 900_000)),
            ],
            ..Options::default()
        };
        change(&mut options);
        options
    });
    Split {
        world,
        contract,
        other_contract,
    }
}

fn sacas(contract_id: Option<Uuid>) -> (Option<String>, Option<Option<Uuid>>) {
    (Some("sacas".to_string()), Some(contract_id))
}

fn ticket() -> (Option<String>, Option<Option<Uuid>>) {
    (None, None)
}

async fn issue_on(
    world: &World,
    (basis, part): (Option<String>, Option<Option<Uuid>>),
) -> Result<Invoice, UseCaseError> {
    issue_with(world, (basis, part), None).await
}

async fn issue_with(
    world: &World,
    (basis, part): (Option<String>, Option<Option<Uuid>>),
    document_sha256: Option<String>,
) -> Result<Invoice, UseCaseError> {
    IssueInvoiceUseCase::new(world.deps.clone())
        .handle(
            &actor(world),
            IssueInvoiceRequest {
                sale_id: world.sale_id,
                basis,
                part,
                additional_info: None,
                document_sha256,
            },
        )
        .await
        .map(|response| response.data)
}

async fn preview_on(
    world: &World,
    (basis, part): (Option<String>, Option<Option<Uuid>>),
) -> Result<InvoicePreview, UseCaseError> {
    PreviewInvoiceUseCase::new(world.deps.clone())
        .handle(
            &actor(world),
            PreviewInvoiceRequest::Issue {
                sale_id: world.sale_id,
                basis,
                part,
                additional_info: None,
            },
        )
        .await
        .map(|response| response.data)
}

async fn retry(world: &World, id: Uuid) -> Result<Invoice, UseCaseError> {
    RetryInvoiceUseCase::new(world.deps.clone())
        .handle(
            &actor(world),
            RetryInvoiceRequest {
                id,
                additional_info: None,
                document_sha256: None,
            },
        )
        .await
        .map(|response| response.data)
}

fn next_number(world: &World) -> i64 {
    world
        .profiles
        .stored(world.company_id)
        .unwrap()
        .next_number()
}

fn conflict_code<T>(result: Result<T, UseCaseError>) -> &'static str {
    match result {
        Err(UseCaseError::Conflict { code, .. }) => code,
        Err(other) => panic!("expected a conflict, got {other:?}"),
        Ok(_) => panic!("expected a conflict, got a success"),
    }
}

#[tokio::test]
async fn a_note_without_a_basis_is_by_ticket_as_before() {
    let world = world(ids(), |_| Options::default());

    let invoice = issue_on(&world, ticket()).await.unwrap();

    assert_eq!(invoice.basis(), Some(NoteBasis::Ticket));
    assert_eq!(invoice.total(), 6_500_000);
}

#[tokio::test]
async fn a_sacas_note_carries_only_its_parts_value_and_keeps_its_part() {
    let Split {
        world, contract, ..
    } = split(|_| {});

    let invoice = issue_on(&world, sacas(Some(contract))).await.unwrap();

    assert_eq!(
        invoice.basis(),
        Some(NoteBasis::Sacas {
            contract_id: Some(contract)
        })
    );
    assert_eq!(invoice.total(), 2_600_000);
    assert_eq!(invoice.status(), Some(IssueStatus::Authorized));
}

#[tokio::test]
async fn the_preview_of_a_sacas_note_shows_the_parts_items_and_installments() {
    let Split {
        world, contract, ..
    } = split(|_| {});

    let preview = preview_on(&world, sacas(Some(contract))).await.unwrap();

    assert_eq!(
        preview.basis,
        NoteBasis::Sacas {
            contract_id: Some(contract)
        }
    );
    assert_eq!(preview.document["total"], json!(2_600_000));
    assert_eq!(preview.document["items"][0]["value"], json!(2_600_000));
    assert_eq!(
        preview.document["installments"][0]["due_on"],
        json!("2026-12-20")
    );
}

#[tokio::test]
async fn the_remainder_is_a_part_without_contract() {
    let Split { world, .. } = split(|_| {});

    let invoice = issue_on(&world, sacas(None)).await.unwrap();

    assert_eq!(
        invoice.basis(),
        Some(NoteBasis::Sacas { contract_id: None })
    );
    assert_eq!(invoice.total(), 900_000);
}

#[tokio::test]
async fn a_priced_part_is_invoiced_while_the_ticket_is_not_fully_priced() {
    let Split {
        world, contract, ..
    } = split(|_| {});

    let (code, _) = refusal(issue_on(&world, ticket()).await);
    assert_eq!(code, "sale_not_priced");

    assert!(issue_on(&world, sacas(Some(contract))).await.is_ok());
}

#[tokio::test]
async fn a_part_not_fully_priced_is_refused_and_takes_no_number() {
    let Split {
        world, contract, ..
    } = split(|_| {});
    world.finance.change_sale(world.sale_id, |part| {
        if part.contract_buyer_ids.is_empty() {
            return;
        }
        part.fully_priced = false;
    });
    let before = next_number(&world);

    let (code, _) = refusal(issue_on(&world, sacas(Some(contract))).await);

    assert_eq!(code, "sale_not_priced");
    assert_eq!(next_number(&world), before);
}

#[tokio::test]
async fn a_part_the_sale_does_not_have_is_not_found() {
    let Split { world, .. } = split(|_| {});

    let result = issue_on(&world, sacas(Some(Uuid::now_v7()))).await;

    assert!(matches!(result, Err(UseCaseError::NotFound("sale_part"))));
}

#[tokio::test]
async fn a_recipient_who_is_not_a_buyer_of_the_parts_contract_is_refused() {
    let Split {
        world, contract, ..
    } = split(|options| {
        for (_, part) in options.parts.iter_mut() {
            if !part.contract_buyer_ids.is_empty() {
                part.contract_buyer_ids = vec![Uuid::now_v7()];
            }
        }
    });

    let (code, _) = refusal(issue_on(&world, sacas(Some(contract))).await);

    assert_eq!(code, "recipient_not_contract_buyer");
    assert!(world.invoices.all().is_empty());
}

#[tokio::test]
async fn a_ticket_note_is_refused_while_the_sale_has_a_sacas_note() {
    let Split {
        world, contract, ..
    } = split(|options| {
        if let Some(whole) = options.sale.as_mut() {
            whole.status = "priced".to_string();
            whole.fully_priced = true;
        }
    });
    issue_on(&world, sacas(Some(contract))).await.unwrap();
    let before = next_number(&world);

    let (code, _) = refusal(issue_on(&world, ticket()).await);

    assert_eq!(code, "sale_note_basis_conflict");
    assert_eq!(next_number(&world), before);
}

#[tokio::test]
async fn a_sacas_note_is_refused_while_the_sale_has_a_ticket_note() {
    let Split {
        world, contract, ..
    } = split(|options| {
        if let Some(whole) = options.sale.as_mut() {
            whole.status = "priced".to_string();
            whole.fully_priced = true;
        }
    });
    issue_on(&world, ticket()).await.unwrap();

    let (code, _) = refusal(issue_on(&world, sacas(Some(contract))).await);

    assert_eq!(code, "sale_note_basis_conflict");
}

#[tokio::test]
async fn a_second_note_on_the_same_part_is_refused() {
    let Split {
        world, contract, ..
    } = split(|_| {});
    issue_on(&world, sacas(Some(contract))).await.unwrap();

    let (code, _) = refusal(issue_on(&world, sacas(Some(contract))).await);

    assert_eq!(code, "sale_part_already_invoiced");
}

#[tokio::test]
async fn until_the_index_swap_a_second_part_answers_sale_already_invoiced() {
    let Split {
        world,
        contract,
        other_contract,
    } = split(|_| {});
    issue_on(&world, sacas(Some(contract))).await.unwrap();
    let before = next_number(&world);

    let (code, message) = refusal(issue_on(&world, sacas(Some(other_contract))).await);

    assert_eq!(code, "sale_already_invoiced");
    assert_eq!(message, ALREADY_INVOICED);
    assert_eq!(next_number(&world), before);
    assert_eq!(world.invoices.all().len(), 1);
}

#[tokio::test]
async fn a_canceled_or_rejected_note_frees_the_basis() {
    let Split {
        world, contract, ..
    } = split(|options| {
        options.gateway = FakeNfeGateway::default()
            .transmitting(reply(IssueStatus::Rejected, "539", None))
            .transmitting(authorized());
        if let Some(whole) = options.sale.as_mut() {
            whole.status = "priced".to_string();
            whole.fully_priced = true;
        }
    });
    let rejected = issue_on(&world, sacas(Some(contract))).await.unwrap();
    assert_eq!(rejected.status(), Some(IssueStatus::Rejected));

    assert!(issue_on(&world, ticket()).await.is_ok());
}

#[tokio::test]
async fn a_sale_changed_while_the_note_was_built_is_refused_and_takes_no_number() {
    let (company_id, sale_id, buyer_id, product_id) = ids();
    let world = world((company_id, sale_id, buyer_id, product_id), |_| {
        Options::default()
    });
    let changing = std::sync::Arc::new(
        crate::application::ports::fakes::finance_directory::FakeFinanceDirectory::default()
            .with_sale(company_id, sale(sale_id, buyer_id, product_id))
            .version_after_reads(1, 2),
    );
    let deps = std::sync::Arc::new(
        crate::application::usecases::invoice::issuing::IssuingDeps {
            finance: changing,
            ..clone_deps(&world)
        },
    );
    let before = next_number(&world);

    let result = IssueInvoiceUseCase::new(deps)
        .handle(
            &actor(&world),
            IssueInvoiceRequest {
                sale_id,
                basis: None,
                part: None,
                additional_info: None,
                document_sha256: None,
            },
        )
        .await;

    assert_eq!(conflict_code(result), "sale_changed");
    assert_eq!(next_number(&world), before);
    assert!(world.invoices.all().is_empty());
}

fn clone_deps(world: &World) -> crate::application::usecases::invoice::issuing::IssuingDeps {
    let deps = world.deps.as_ref();
    crate::application::usecases::invoice::issuing::IssuingDeps {
        profiles: deps.profiles.clone(),
        invoices: deps.invoices.clone(),
        product_taxes: deps.product_taxes.clone(),
        tax_profiles: deps.tax_profiles.clone(),
        partner_tax_profiles: deps.partner_tax_profiles.clone(),
        tax_rules: deps.tax_rules.clone(),
        finance: deps.finance.clone(),
        partners: deps.partners.clone(),
        catalog: deps.catalog.clone(),
        tickets: deps.tickets.clone(),
        companies: deps.companies.clone(),
        gateway: deps.gateway.clone(),
        cipher: deps.cipher.clone(),
    }
}

#[tokio::test]
async fn the_sale_guard_passes_while_the_version_is_the_one_read() {
    let (company_id, sale_id, buyer_id, product_id) = ids();
    let world = world((company_id, sale_id, buyer_id, product_id), |_| {
        Options::default()
    });
    let read = sale(sale_id, buyer_id, product_id);
    let guard = SaleVersion::of(world.deps.as_ref(), company_id, &read);

    assert!(guard.unchanged().await.is_ok());

    world.finance.change_sale(sale_id, |sale| sale.version = 7);
    assert_eq!(conflict_code(guard.unchanged().await), "sale_changed");
}

#[tokio::test]
async fn a_rejected_sacas_note_is_sent_again_on_its_own_part() {
    let Split {
        world, contract, ..
    } = split(|options| {
        options.gateway = FakeNfeGateway::default()
            .transmitting(reply(IssueStatus::Rejected, "539", None))
            .transmitting(authorized());
    });
    let rejected = issue_on(&world, sacas(Some(contract))).await.unwrap();

    let retried = retry(&world, rejected.id()).await.unwrap();

    assert_eq!(retried.status(), Some(IssueStatus::Authorized));
    assert_eq!(
        retried.basis(),
        Some(NoteBasis::Sacas {
            contract_id: Some(contract)
        })
    );
    assert_eq!(retried.total(), 2_600_000);
}

#[tokio::test]
async fn a_rejected_sacas_note_is_not_sent_again_once_its_part_has_another_note() {
    let Split {
        world, contract, ..
    } = split(|options| {
        options.gateway = FakeNfeGateway::default()
            .transmitting(reply(IssueStatus::Rejected, "539", None))
            .transmitting(authorized());
    });
    let rejected = issue_on(&world, sacas(Some(contract))).await.unwrap();
    issue_on(&world, sacas(Some(contract))).await.unwrap();

    let (code, _) = refusal(retry(&world, rejected.id()).await);

    assert_eq!(code, "sale_part_already_invoiced");
    assert_eq!(
        world.invoices.stored(rejected.id()).unwrap().status(),
        Some(IssueStatus::Rejected)
    );
}

#[tokio::test]
async fn a_retry_whose_sale_changed_is_refused_and_sends_nothing() {
    let Split {
        world, contract, ..
    } = split(|options| {
        options.gateway = FakeNfeGateway::default()
            .transmitting(reply(IssueStatus::Rejected, "539", None))
            .transmitting(authorized());
    });
    let rejected = issue_on(&world, sacas(Some(contract))).await.unwrap();
    let sent = world.gateway.calls().len();
    world.finance.change_sale(world.sale_id, |sale| {
        if sale.contract_buyer_ids.is_empty() && sale.value == 6_500_000 {
            sale.version = 9;
        }
    });

    let result = retry(&world, rejected.id()).await;

    assert_eq!(conflict_code(result), "sale_changed");
    assert_eq!(world.gateway.calls().len(), sent + 1);
    assert_eq!(
        world.invoices.stored(rejected.id()).unwrap().status(),
        Some(IssueStatus::Rejected)
    );
}

#[tokio::test]
async fn a_sacas_issue_matches_its_own_preview_only() {
    let Split {
        world, contract, ..
    } = split(|_| {});
    let sacas_preview = preview_on(&world, sacas(Some(contract))).await.unwrap();

    let other_part = issue_with(
        &world,
        sacas(None),
        Some(sacas_preview.document_sha256.clone()),
    )
    .await;
    assert_eq!(conflict_code(other_part), "invoice_preview_changed");

    assert!(
        issue_with(
            &world,
            sacas(Some(contract)),
            Some(sacas_preview.document_sha256)
        )
        .await
        .is_ok()
    );
}

#[test]
fn a_ticket_fingerprint_is_the_one_computed_before_the_basis_existed() {
    let document = json!({ "total": 1 });
    let company_id = Uuid::now_v7();
    let sale_id = Uuid::now_v7();
    let tax_rule_id = Uuid::now_v7();
    let before = format!(
        "{{\"company_id\":\"{company_id}\",\"document\":{{\"total\":1}},\"invoice_id\":null,\"operation\":\"issue\",\"sale_id\":\"{sale_id}\",\"tax_rule_id\":\"{tax_rule_id}\"}}"
    );
    let expected: String = Sha256::digest(before.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();

    let now = fingerprint(Fingerprinted {
        company_id,
        operation: PreviewOperation::Issue,
        basis: NoteBasis::Ticket,
        sale_id,
        invoice_id: None,
        tax_rule_id,
        document: &document,
    });

    assert_eq!(now, expected);
}

#[tokio::test]
async fn rejects_an_unknown_basis_and_a_part_by_ticket() {
    let world = world(ids(), |_| Options::default());

    let unknown = issue_on(&world, (Some("contrato".to_string()), None)).await;
    assert!(matches!(
        unknown,
        Err(UseCaseError::Domain(DomainError::Invalid {
            field: "basis",
            ..
        }))
    ));
    let part_by_ticket = issue_on(&world, (None, Some(None))).await;
    assert!(matches!(
        part_by_ticket,
        Err(UseCaseError::Domain(DomainError::Invalid {
            field: "part",
            ..
        }))
    ));
}

#[tokio::test]
async fn the_processing_check_signs_a_sacas_note_again_from_its_own_part() {
    use crate::application::usecases::fixtures::system;
    use crate::application::usecases::invoice::check_processing::{
        CheckProcessingInvoicesRequest, CheckProcessingInvoicesUseCase,
    };
    let Split {
        world, contract, ..
    } = split(|options| {
        options.gateway = FakeNfeGateway::authorizing().failing_signature();
    });
    assert!(issue_on(&world, sacas(Some(contract))).await.is_err());
    let stored = world.invoices.all();
    assert_eq!(stored[0].status(), Some(IssueStatus::Processing));
    assert_eq!(
        stored[0].basis(),
        Some(NoteBasis::Sacas {
            contract_id: Some(contract)
        })
    );

    let checked = CheckProcessingInvoicesUseCase::new(world.deps.clone())
        .handle(
            &system(world.company_id),
            CheckProcessingInvoicesRequest {
                now: chrono::Utc::now() + chrono::TimeDelta::minutes(4),
            },
        )
        .await
        .unwrap();

    assert_eq!(checked.failed, 1);
    let signed = world.gateway.documents();
    let last = signed.last().unwrap();
    assert_eq!(last.total, 2_600_000);
    assert_eq!(last.installments.len(), 1);
    assert_eq!(last.installments[0].amount, 2_600_000);
}
