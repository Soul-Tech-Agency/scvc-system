//! QA [Backend] #79 B2: the NF-e CPF/CNPJ guardrail (ADR 0026 D5, Delta 3;
//! spec AC-20 to AC-23), for the gaps left by the slice's own tests.

use chrono::{TimeDelta, Utc};
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::gateways::fakes::nfe_gateway::{FakeNfeGateway, reply};
use crate::application::ports::finance_directory::{FreightInfo, FreightTerms, SaleInfo};
use crate::application::ports::partner_directory::PartnerInfo;
use crate::application::usecases::fixtures::{member, sale, system, without_document};
use crate::application::usecases::invoice::check_processing::{
    CheckProcessingInvoicesRequest, CheckProcessingInvoicesUseCase,
};
use crate::application::usecases::invoice::issue::tests::{
    CARRIER_WITHOUT_DOCUMENT, Options, RECIPIENT_WITHOUT_DOCUMENT, World, buyer, carrier, ids,
    world,
};
use crate::application::usecases::invoice::issue::{IssueInvoiceRequest, IssueInvoiceUseCase};
use crate::application::usecases::invoice::preview::{
    PreviewInvoiceRequest, PreviewInvoiceUseCase,
};
use crate::enterprise::entities::invoice::Invoice;
use crate::enterprise::value_objects::invoice::IssueStatus;

fn actor(world: &World) -> Actor {
    member(world.company_id, &["invoice:create"])
}

async fn issue(world: &World) -> Result<Invoice, UseCaseError> {
    IssueInvoiceUseCase::new(world.deps.clone())
        .handle(
            &actor(world),
            IssueInvoiceRequest {
                sale_id: world.sale_id,
                recipient_document_id: None,
                additional_info: None,
                document_sha256: None,
                vehicles: Vec::new(),
                confirm_second_note: false,
            },
        )
        .await
        .map(|response| response.data)
}

fn refusal<T>(result: Result<T, UseCaseError>) -> (&'static str, String) {
    match result {
        Err(UseCaseError::Domain(DomainError::Rule { code, message })) => (code, message),
        Err(other) => panic!("expected a rule, got {other:?}"),
        Ok(_) => panic!("expected a rule, got a success"),
    }
}

fn with_freight(ids: (Uuid, Uuid, Uuid, Uuid), carrier_id: Uuid) -> SaleInfo {
    let mut with_freight = sale(ids.1, ids.2, ids.3);
    with_freight.freight = Some(FreightInfo {
        terms: FreightTerms::Cif,
        carrier_id,
    });
    with_freight
}

fn next_number(world: &World) -> i64 {
    world
        .profiles
        .stored(world.company_id)
        .unwrap()
        .next_number()
        .unwrap()
}

/// Nothing at all was written or sent: no note, no audit, no number, no tax
/// profile, no gateway call.
fn assert_untouched(world: &World) {
    assert!(world.invoices.all().is_empty());
    assert!(world.invoices.actions().is_empty());
    assert!(world.profiles.actions().is_empty());
    assert!(world.tax_profiles.actions().is_empty());
    assert!(world.gateway.calls().is_empty());
    assert_eq!(next_number(world), 1);
}

// Delta 3: the carrier refusal happens before `ensure_defaults`, which writes
// the system tax profiles and their audit. The control proves the same world
// does write them when the carrier is complete, so the test is sensitive.
#[tokio::test]
async fn a_carrier_without_a_document_is_refused_before_the_system_tax_profiles_are_written() {
    let ids = ids();
    let carrier_id = Uuid::now_v7();
    let refused = world(ids, |_| Options {
        sale: Some(with_freight(ids, carrier_id)),
        partners: vec![without_document(carrier(carrier_id))],
        without_system_profiles: true,
        ..Options::default()
    });

    assert_eq!(
        refusal(issue(&refused).await),
        ("carrier_incomplete", CARRIER_WITHOUT_DOCUMENT.to_string())
    );
    assert!(refused.tax_profiles.all().is_empty());
    assert_untouched(&refused);

    let control = world(ids, |_| Options {
        sale: Some(with_freight(ids, carrier_id)),
        partners: vec![carrier(carrier_id)],
        without_system_profiles: true,
        ..Options::default()
    });
    let _ = issue(&control).await;
    assert!(!control.tax_profiles.actions().is_empty());
}

// Delta 3 order: (3) carrier without document before (4) the buyer's address
// and state registration.
#[tokio::test]
async fn the_carrier_document_is_named_before_the_buyer_address_and_state_registration() {
    for broken in [
        |mut buyer: PartnerInfo| {
            buyer.address = None;
            buyer
        },
        |mut buyer: PartnerInfo| {
            buyer.state_registration = Some("P-0123".to_string());
            buyer
        },
    ] {
        let ids = ids();
        let carrier_id = Uuid::now_v7();
        let world = world(ids, |_| Options {
            sale: Some(with_freight(ids, carrier_id)),
            buyer: Some(broken(buyer(ids.2))),
            partners: vec![without_document(carrier(carrier_id))],
            ..Options::default()
        });

        assert_eq!(
            refusal(issue(&world).await),
            ("carrier_incomplete", CARRIER_WITHOUT_DOCUMENT.to_string())
        );
        assert_untouched(&world);
    }
}

// The control for the test above: with a complete carrier the buyer's own
// `recipient_incomplete` (older message) still comes out, so the guardrail
// did not swallow the later checks.
#[tokio::test]
async fn with_a_complete_carrier_the_buyer_address_check_still_refuses_with_the_older_message() {
    let ids = ids();
    let carrier_id = Uuid::now_v7();
    let mut no_address = buyer(ids.2);
    no_address.address = None;
    let world = world(ids, |_| Options {
        sale: Some(with_freight(ids, carrier_id)),
        buyer: Some(no_address),
        partners: vec![carrier(carrier_id)],
        ..Options::default()
    });

    let (code, message) = refusal(issue(&world).await);

    assert_eq!(code, "recipient_incomplete");
    assert!(message.starts_with("O cadastro do cliente está incompleto"));
    assert_untouched(&world);
}

#[tokio::test]
async fn a_buyer_who_is_also_the_carrier_is_refused_as_recipient_or_issued_as_both() {
    let ids = ids();
    let without = world(ids, |_| Options {
        sale: Some(with_freight(ids, ids.2)),
        buyer: Some(without_document(buyer(ids.2))),
        ..Options::default()
    });

    assert_eq!(
        refusal(issue(&without).await),
        (
            "recipient_incomplete",
            RECIPIENT_WITHOUT_DOCUMENT.to_string()
        )
    );
    assert_untouched(&without);

    let ids = self::ids();
    let with = world(ids, |_| Options {
        sale: Some(with_freight(ids, ids.2)),
        ..Options::default()
    });
    issue(&with).await.unwrap();
    let document = &with.gateway.documents()[0];
    let on_note = document.transport.carrier.as_ref().unwrap();
    assert_eq!(on_note.name, "João da Silva");
    assert_eq!(on_note.document, document.recipient.party.document);
}

// Company isolation: a partner of another company with the carrier's id and
// no document is not this company's carrier; the note is issued without a
// carrier identity, as for any carrier that is not found.
#[tokio::test]
async fn another_company_partner_without_a_document_does_not_block_this_company_note() {
    let ids = ids();
    let carrier_id = Uuid::now_v7();
    let world = world(ids, |_| Options {
        sale: Some(with_freight(ids, carrier_id)),
        ..Options::default()
    });
    world
        .partners
        .replace(Uuid::now_v7(), without_document(carrier(carrier_id)));

    let invoice = issue(&world).await.unwrap();

    assert_eq!(invoice.status(), Some(IssueStatus::Authorized));
    assert!(world.gateway.documents()[0].transport.carrier.is_none());
}

// The sale without freight never loads a carrier, so a partner without a
// document elsewhere in the directory changes nothing.
#[tokio::test]
async fn a_sale_without_freight_is_issued_whatever_other_partners_lack() {
    let ids = ids();
    let world = world(ids, |_| Options {
        partners: vec![without_document(carrier(Uuid::now_v7()))],
        ..Options::default()
    });

    issue(&world).await.unwrap();

    assert!(world.gateway.documents()[0].transport.carrier.is_none());
}

#[tokio::test]
async fn the_retry_preview_of_a_rejected_note_is_refused_once_the_carrier_lost_his_document() {
    let ids = ids();
    let carrier_id = Uuid::now_v7();
    let world = world(ids, |_| Options {
        sale: Some(with_freight(ids, carrier_id)),
        partners: vec![carrier(carrier_id)],
        gateway: FakeNfeGateway::default().transmitting(reply(IssueStatus::Rejected, "539", None)),
        ..Options::default()
    });
    let rejected = issue(&world).await.unwrap();
    assert_eq!(rejected.status(), Some(IssueStatus::Rejected));
    let calls = world.gateway.calls().len();
    let actions = world.invoices.actions().len();
    world
        .partners
        .replace(world.company_id, without_document(carrier(carrier_id)));

    let previewed = PreviewInvoiceUseCase::new(world.deps.clone())
        .handle(
            &actor(&world),
            PreviewInvoiceRequest::Retry {
                id: rejected.id(),
                additional_info: None,
                confirm_second_note: false,
            },
        )
        .await;

    assert_eq!(
        refusal(previewed),
        ("carrier_incomplete", CARRIER_WITHOUT_DOCUMENT.to_string())
    );
    assert_eq!(world.gateway.calls().len(), calls);
    assert_eq!(world.invoices.actions().len(), actions);
    assert_eq!(
        world.invoices.stored(rejected.id()).unwrap().status(),
        Some(IssueStatus::Rejected)
    );
}

#[tokio::test]
async fn a_never_signed_note_whose_carrier_lost_his_document_is_left_for_the_next_run() {
    let ids = ids();
    let carrier_id = Uuid::now_v7();
    let world = world(ids, |_| Options {
        sale: Some(with_freight(ids, carrier_id)),
        partners: vec![carrier(carrier_id)],
        gateway: FakeNfeGateway::authorizing().failing_signature(),
        ..Options::default()
    });
    assert!(issue(&world).await.is_err());
    let before = world.invoices.all();
    assert_eq!(before.len(), 1);
    assert_eq!(before[0].status(), Some(IssueStatus::Processing));
    let calls = world.gateway.calls().len();
    let actions = world.invoices.actions().len();
    world
        .partners
        .replace(world.company_id, without_document(carrier(carrier_id)));

    let response = CheckProcessingInvoicesUseCase::new(world.deps.clone())
        .handle(
            &system(world.company_id),
            CheckProcessingInvoicesRequest {
                now: Utc::now() + TimeDelta::minutes(4),
                until: None,
                after: None,
            },
        )
        .await
        .unwrap();

    assert!(response.data.is_empty());
    assert_eq!(response.failed, 1);
    assert_eq!(world.gateway.calls().len(), calls);
    assert_eq!(world.invoices.actions().len(), actions);
    let after = world.invoices.all();
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].status(), Some(IssueStatus::Processing));
    assert_eq!(after[0].number(), before[0].number());
    assert!(after[0].access_key().is_none());
}
