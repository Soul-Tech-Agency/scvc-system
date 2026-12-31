use chrono::{TimeDelta, Utc};
use shared_kernel::{Actor, DetailedStatus, DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::gateways::fakes::nfe_gateway::{FakeNfeGateway, authorized, reply};
use crate::application::gateways::nfe_gateway::NfeDocument;
use crate::application::ports::finance_directory::SaleInfo;
use crate::application::ports::partner_directory::{PartnerDocument, PartnerInfo};
use crate::application::usecases::fixtures::{
    COMPANY_CNPJ, branch, document, member, received_data, sale, system, tax_rule, without_document,
};
use crate::application::usecases::invoice::check_processing::{
    CheckProcessingInvoicesRequest, CheckProcessingInvoicesUseCase,
};
use crate::application::usecases::invoice::issue::tests::{
    Options, World, buyer, carrier, ids, refusal, world, world_with_carrier,
};
use crate::application::usecases::invoice::issue::{IssueInvoiceRequest, IssueInvoiceUseCase};
use crate::application::usecases::invoice::preview::{
    InvoicePreview, PreviewInvoiceRequest, PreviewInvoiceUseCase,
};
use crate::application::usecases::invoice::recipients::{
    ListRecipientsRequest, ListRecipientsUseCase,
};
use crate::application::usecases::invoice::retry::{RetryInvoiceRequest, RetryInvoiceUseCase};
use crate::application::usecases::invoice::{LabelSources, load_labels};
use crate::enterprise::entities::customer_tax_profile::CustomerTaxProfile;
use crate::enterprise::entities::invoice::{Invoice, ReceivedData};
use crate::enterprise::entities::partner_tax_profile::PartnerTaxProfile;
use crate::enterprise::value_objects::destination::Destination;
use crate::enterprise::value_objects::invoice::{InvoiceOperation, IssueStatus};
use crate::enterprise::value_objects::system_tax_profile::SystemTaxProfile;

const NORTH: &str = "11222333000262";
const SOUTH: &str = "11222333000343";
const REQUIRED: &str = "Escolha o CNPJ do comprador para esta nota.";
const NOT_IN_USE: &str = "Este CNPJ não está mais no cadastro. Escolha outro.";
const REMOVED: &str =
    "O CNPJ desta nota mudou no cadastro do cliente. Emita uma nota nova e escolha o CNPJ.";

/// A buyer with two branches: "Filial Norte", a taxpayer in the company's state, and
/// "Filial Sul", in another state and without a state registration.
struct Scene {
    world: World,
    buyer_id: Uuid,
    north: PartnerDocument,
    south: PartnerDocument,
}

fn scene_with(gateway: FakeNfeGateway, profile_set_by_hand: bool) -> Scene {
    let ids = ids();
    let (company_id, _, buyer_id, _) = ids;
    let world = world(ids, |producer| {
        let taxpayer = CustomerTaxProfile::system(company_id, SystemTaxProfile::Taxpayer);
        let non_taxpayer = CustomerTaxProfile::system(company_id, SystemTaxProfile::NonTaxpayer);
        let rule = |profile: &CustomerTaxProfile, destination, cfop| {
            tax_rule(company_id, profile.id(), destination, None, cfop)
        };
        Options {
            buyer: Some(PartnerInfo {
                name: "Cooperativa Exemplo".to_string(),
                ..without_document(buyer(buyer_id))
            }),
            rules: vec![
                rule(&taxpayer, Destination::InState, "5102"),
                rule(&non_taxpayer, Destination::OutOfState, "6108"),
                rule(producer, Destination::InState, "5101"),
                rule(producer, Destination::OutOfState, "6101"),
            ],
            set: profile_set_by_hand
                .then(|| PartnerTaxProfile::new(company_id, buyer_id, producer.id()))
                .into_iter()
                .collect(),
            without_system_profiles: true,
            extra_profiles: vec![producer.clone(), taxpayer, non_taxpayer],
            gateway,
            ..Options::default()
        }
    });
    let north = branch(buyer_id, "Filial Norte", NORTH, "PR");
    let south = PartnerDocument {
        state_registration: None,
        ..branch(buyer_id, "Filial Sul", SOUTH, "SC")
    };
    world
        .partners
        .set_documents(buyer_id, vec![north.clone(), south.clone()]);
    Scene {
        world,
        buyer_id,
        north,
        south,
    }
}

fn scene(gateway: FakeNfeGateway) -> Scene {
    scene_with(gateway, false)
}

fn removed(document: &PartnerDocument) -> PartnerDocument {
    PartnerDocument {
        removed: true,
        ..document.clone()
    }
}

fn rejected_then_authorized() -> FakeNfeGateway {
    FakeNfeGateway::default()
        .transmitting(reply(IssueStatus::Rejected, "539", None))
        .transmitting(authorized())
}

fn actor(world: &World) -> Actor {
    member(world.company_id, &["invoice:create"])
}

async fn issue(
    world: &World,
    recipient_document_id: Option<Uuid>,
    document_sha256: Option<String>,
) -> Result<Invoice, UseCaseError> {
    IssueInvoiceUseCase::new(world.deps.clone())
        .handle(
            &actor(world),
            IssueInvoiceRequest {
                sale_id: world.sale_id,
                recipient_document_id,
                additional_info: None,
                document_sha256,
                vehicles: Vec::new(),
                confirm_second_note: false,
            },
        )
        .await
        .map(|response| response.data)
}

async fn preview(
    world: &World,
    recipient_document_id: Option<Uuid>,
) -> Result<InvoicePreview, UseCaseError> {
    PreviewInvoiceUseCase::new(world.deps.clone())
        .handle(
            &actor(world),
            PreviewInvoiceRequest::Issue {
                sale_id: world.sale_id,
                recipient_document_id,
                additional_info: None,
                vehicles: Vec::new(),
                confirm_second_note: false,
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
                confirm_second_note: false,
            },
        )
        .await
        .map(|response| response.data)
}

async fn preview_retry(world: &World, id: Uuid) -> Result<InvoicePreview, UseCaseError> {
    PreviewInvoiceUseCase::new(world.deps.clone())
        .handle(
            &actor(world),
            PreviewInvoiceRequest::Retry {
                id,
                additional_info: None,
                confirm_second_note: false,
            },
        )
        .await
        .map(|response| response.data)
}

/// The code, the field, and the sentence of a refusal.
fn refused<T>(result: Result<T, UseCaseError>) -> (&'static str, Option<String>, String) {
    match result {
        Err(UseCaseError::Domain(DomainError::Rule { code, message })) => (code, None, message),
        Err(UseCaseError::FieldRule {
            code,
            field,
            message,
        }) => (code, Some(field.to_string()), message),
        Err(UseCaseError::Detailed(detailed)) => {
            let detailed = *detailed;
            assert_eq!(detailed.status, DetailedStatus::NotFound);
            (detailed.code, detailed.field, detailed.message)
        }
        Err(other) => panic!("expected a refusal, got {other:?}"),
        Ok(_) => panic!("expected a refusal"),
    }
}

fn on_the_choice(code: &'static str, message: &str) -> (&'static str, Option<String>, String) {
    (
        code,
        Some("recipient_document_id".to_string()),
        message.to_string(),
    )
}

fn assert_nothing_issued(world: &World) {
    assert!(world.invoices.all().is_empty());
    assert!(world.gateway.signed_documents().is_empty());
    assert_eq!(
        world
            .profiles
            .stored(world.company_id)
            .unwrap()
            .next_number(),
        Some(1)
    );
}

fn last_signed(world: &World) -> NfeDocument {
    world.gateway.signed_documents().pop().unwrap()
}

#[tokio::test]
async fn a_buyer_with_several_documents_needs_the_choice_before_a_number_is_taken() {
    let scene = scene(FakeNfeGateway::authorizing());
    let expected = on_the_choice("recipient_document_required", REQUIRED);

    assert_eq!(refused(preview(&scene.world, None).await), expected);
    assert_eq!(refused(issue(&scene.world, None, None).await), expected);

    assert_nothing_issued(&scene.world);
}

#[tokio::test]
async fn the_note_has_the_document_the_address_and_the_rule_of_the_chosen_branch() {
    for (south, destination, state, cfop, registered) in [
        (false, Destination::InState, "PR", "5102", true),
        (true, Destination::OutOfState, "SC", "6108", false),
    ] {
        let scene = scene(FakeNfeGateway::authorizing());
        let chosen = if south { &scene.south } else { &scene.north };

        let previewed = preview(&scene.world, Some(chosen.id)).await.unwrap();
        let issued = issue(
            &scene.world,
            Some(chosen.id),
            Some(previewed.document_sha256.clone()),
        )
        .await
        .unwrap();

        assert_eq!(&previewed.recipient, chosen);
        assert_eq!(previewed.buyer_name, "Cooperativa Exemplo");
        assert_eq!(issued.recipient_document(), Some(&chosen.document));
        let signed = last_signed(&scene.world);
        assert_eq!(signed.recipient.party.document, chosen.document);
        assert_eq!(signed.recipient.party.address.state(), state);
        assert_eq!(
            signed.recipient.party.state_registration.is_some(),
            registered
        );
        assert_eq!(signed.destination, destination);
        assert_eq!(signed.items[0].cfop, cfop);
    }
}

#[tokio::test]
async fn a_tax_profile_set_by_hand_is_of_every_branch() {
    for (south, cfop) in [(false, "5101"), (true, "6101")] {
        let scene = scene_with(FakeNfeGateway::authorizing(), true);
        let chosen = if south { &scene.south } else { &scene.north };

        issue(&scene.world, Some(chosen.id), None).await.unwrap();

        assert_eq!(last_signed(&scene.world).items[0].cfop, cfop);
    }
}

#[tokio::test]
async fn a_document_the_buyer_does_not_use_is_not_found_and_takes_no_number() {
    let scene = scene(FakeNfeGateway::authorizing());
    let world = &scene.world;
    let closed = removed(&branch(scene.buyer_id, "Matriz", COMPANY_CNPJ, "PR"));
    world.partners.set_documents(
        scene.buyer_id,
        vec![scene.north.clone(), scene.south.clone(), closed.clone()],
    );
    let other = buyer(Uuid::now_v7());
    let of_another = branch(other.id, "Matriz", COMPANY_CNPJ, "PR");
    world.partners.replace(world.company_id, other);
    world
        .partners
        .set_documents(of_another.partner_id, vec![of_another.clone()]);

    for id in [closed.id, of_another.id, Uuid::now_v7()] {
        let expected = on_the_choice("not_found", NOT_IN_USE);
        assert_eq!(refused(preview(world, Some(id)).await), expected);
        assert_eq!(refused(issue(world, Some(id), None).await), expected);
    }

    assert_nothing_issued(world);
}

#[tokio::test]
async fn the_only_document_in_use_needs_no_choice() {
    for chosen in [false, true] {
        let scene = scene(FakeNfeGateway::authorizing());
        scene.world.partners.set_documents(
            scene.buyer_id,
            vec![removed(&scene.north), scene.south.clone()],
        );

        let issued = issue(&scene.world, chosen.then_some(scene.south.id), None)
            .await
            .unwrap();

        assert_eq!(issued.recipient_document(), Some(&scene.south.document));
    }
}

#[tokio::test]
async fn an_incomplete_branch_is_named_only_when_the_buyer_has_others() {
    let scene = scene(FakeNfeGateway::authorizing());
    let world = &scene.world;
    let named = PartnerDocument {
        address: None,
        ..scene.south.clone()
    };
    let unnamed = PartnerDocument {
        unit_name: None,
        ..named.clone()
    };

    for (documents, whose) in [
        (
            vec![scene.north.clone(), named.clone()],
            "da unidade Filial Sul",
        ),
        (
            vec![scene.north.clone(), unnamed],
            "do CNPJ 11.222.333/0003-43",
        ),
        (vec![removed(&scene.north), named], "do cliente"),
    ] {
        world.partners.set_documents(scene.buyer_id, documents);

        assert_eq!(
            refused(issue(world, Some(scene.south.id), None).await),
            (
                "recipient_incomplete",
                None,
                format!(
                    "O cadastro {whose} está incompleto: falta o endereço. Complete-o antes de emitir a nota."
                )
            )
        );
    }

    assert_nothing_issued(world);
}

#[tokio::test]
async fn another_branch_or_a_changed_one_needs_another_preview() {
    let scene = scene(FakeNfeGateway::authorizing());
    let world = &scene.world;
    let seen = preview(world, Some(scene.south.id))
        .await
        .unwrap()
        .document_sha256;
    let changed = |result: Result<Invoice, UseCaseError>| {
        matches!(
            result,
            Err(UseCaseError::Conflict {
                code: "invoice_preview_changed",
                ..
            })
        )
    };

    assert!(changed(
        issue(world, Some(scene.north.id), Some(seen.clone())).await
    ));
    world.partners.set_documents(
        scene.buyer_id,
        vec![
            scene.north.clone(),
            PartnerDocument {
                state_registration: Some("ISENTO".to_string()),
                ..scene.south.clone()
            },
        ],
    );
    assert!(changed(
        issue(world, Some(scene.south.id), Some(seen)).await
    ));

    assert_nothing_issued(world);
}

#[tokio::test]
async fn a_note_sent_again_goes_to_the_same_branch() {
    let scene = scene(rejected_then_authorized());
    let world = &scene.world;
    let rejected = issue(world, Some(scene.south.id), None).await.unwrap();
    assert_eq!(rejected.status(), Some(IssueStatus::Rejected));

    let previewed = preview_retry(world, rejected.id()).await.unwrap();
    let sent = retry(world, rejected.id()).await.unwrap();

    assert_eq!(previewed.recipient, scene.south);
    assert_eq!(sent.status(), Some(IssueStatus::Authorized));
    assert_eq!(sent.recipient_document(), Some(&scene.south.document));
    assert_eq!(
        last_signed(world).recipient.party.document,
        scene.south.document
    );
}

#[tokio::test]
async fn a_note_sent_again_goes_to_the_only_document_after_its_correction_and_keeps_it() {
    let scene = scene(rejected_then_authorized());
    let world = &scene.world;
    let only = |cnpj| {
        vec![PartnerDocument {
            document: document(cnpj),
            ..scene.north.clone()
        }]
    };
    world
        .partners
        .set_documents(scene.buyer_id, only(COMPANY_CNPJ));
    let rejected = issue(world, None, None).await.unwrap();

    world.partners.set_documents(scene.buyer_id, only(NORTH));
    let previewed = preview_retry(world, rejected.id()).await.unwrap();
    retry(world, rejected.id()).await.unwrap();

    assert_eq!(previewed.recipient.document.as_str(), NORTH);
    assert_eq!(last_signed(world).recipient.party.document.as_str(), NORTH);
    let stored = world.invoices.stored(rejected.id()).unwrap();
    assert_eq!(stored.recipient_document(), Some(&document(NORTH)));
}

#[tokio::test]
async fn a_note_sent_again_goes_to_the_corrected_number_of_its_branch() {
    let scene = scene(rejected_then_authorized());
    let world = &scene.world;
    let rejected = issue(world, Some(scene.south.id), None).await.unwrap();
    let corrected = PartnerDocument {
        document: document(COMPANY_CNPJ),
        ..scene.south.clone()
    };
    world.partners.set_documents(
        scene.buyer_id,
        vec![
            scene.north.clone(),
            corrected.clone(),
            removed(&scene.south),
        ],
    );

    let previewed = preview_retry(world, rejected.id()).await.unwrap();
    let sent = retry(world, rejected.id()).await.unwrap();

    assert_eq!(previewed.recipient, corrected);
    assert_eq!(sent.recipient_document(), Some(&corrected.document));
    assert_eq!(
        last_signed(world).recipient.party.document,
        corrected.document
    );
}

/// The note rejected in Filial Sul isn't sent again once the buyer has these documents.
async fn refuses_to_send_again(documents: impl FnOnce(&Scene) -> Vec<PartnerDocument>) {
    let scene = scene(rejected_then_authorized());
    let world = &scene.world;
    let rejected = issue(world, Some(scene.south.id), None).await.unwrap();
    world
        .partners
        .set_documents(scene.buyer_id, documents(&scene));
    let expected = ("recipient_document_removed", None, REMOVED.to_string());

    assert_eq!(refused(preview_retry(world, rejected.id()).await), expected);
    assert_eq!(refused(retry(world, rejected.id()).await), expected);

    assert_eq!(world.gateway.signed_documents().len(), 1);
    let stored = world.invoices.stored(rejected.id()).unwrap();
    assert_eq!(stored.status(), Some(IssueStatus::Rejected));
}

#[tokio::test]
async fn a_note_of_a_removed_branch_is_not_sent_again_while_the_buyer_has_several() {
    refuses_to_send_again(|scene| {
        vec![
            scene.north.clone(),
            branch(scene.buyer_id, "Matriz", COMPANY_CNPJ, "PR"),
            removed(&scene.south),
        ]
    })
    .await;
}

#[tokio::test]
async fn a_note_is_not_sent_again_to_the_branch_that_took_the_number_of_a_corrected_one() {
    refuses_to_send_again(|scene| {
        vec![
            PartnerDocument {
                document: document(SOUTH),
                ..scene.north.clone()
            },
            PartnerDocument {
                document: document(COMPANY_CNPJ),
                ..scene.south.clone()
            },
            removed(&scene.south),
        ]
    })
    .await;
}

#[tokio::test]
async fn a_note_to_a_number_corrected_on_two_branches_is_not_sent_again() {
    refuses_to_send_again(|scene| {
        let mistyped = PartnerDocument {
            document: document(SOUTH),
            ..scene.north.clone()
        };
        vec![
            scene.north.clone(),
            PartnerDocument {
                document: document(COMPANY_CNPJ),
                ..scene.south.clone()
            },
            removed(&mistyped),
            removed(&scene.south),
        ]
    })
    .await;
}

/// Runs the processing check and answers the recipient of every note signed so far.
async fn check(world: &World) -> Vec<String> {
    CheckProcessingInvoicesUseCase::new(world.deps.clone())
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
    world
        .gateway
        .signed_documents()
        .iter()
        .map(|signed| signed.recipient.party.document.as_str().to_string())
        .collect()
}

#[tokio::test]
async fn a_note_whose_answer_was_lost_goes_to_its_branch_even_after_its_removal() {
    let scene = scene(FakeNfeGateway::authorizing().failing_signature());
    let world = &scene.world;
    assert!(issue(world, Some(scene.south.id), None).await.is_err());
    world.partners.set_documents(
        scene.buyer_id,
        vec![scene.north.clone(), removed(&scene.south)],
    );

    assert_eq!(check(world).await, [SOUTH, SOUTH]);
}

#[tokio::test]
async fn a_note_whose_answer_was_lost_waits_for_the_only_document_and_goes_to_its_correction() {
    let scene = scene(FakeNfeGateway::authorizing().failing_signature());
    let world = &scene.world;
    let only = |cnpj| PartnerDocument {
        id: Uuid::now_v7(),
        unit_name: None,
        document: document(cnpj),
        ..scene.north.clone()
    };
    let wrong = only(COMPANY_CNPJ);
    let documents = |documents| world.partners.set_documents(scene.buyer_id, documents);
    documents(vec![wrong.clone()]);
    assert!(issue(world, None, None).await.is_err());

    documents(vec![removed(&wrong)]);
    assert_eq!(check(world).await, [COMPANY_CNPJ]);

    documents(vec![removed(&wrong), only(NORTH)]);
    assert_eq!(check(world).await, [COMPANY_CNPJ, NORTH]);
}

#[tokio::test]
async fn a_note_whose_answer_was_lost_follows_the_corrected_number_beside_other_branches() {
    let scene = scene(FakeNfeGateway::authorizing().failing_signature());
    let world = &scene.world;
    let wrong = PartnerDocument {
        unit_name: None,
        document: document(COMPANY_CNPJ),
        ..scene.north.clone()
    };
    let corrected = PartnerDocument {
        document: document(NORTH),
        ..wrong.clone()
    };
    world
        .partners
        .set_documents(scene.buyer_id, vec![wrong.clone()]);
    assert!(issue(world, None, None).await.is_err());

    world.partners.set_documents(
        scene.buyer_id,
        vec![
            removed(&branch(scene.buyer_id, "Filial antiga", COMPANY_CNPJ, "PR")),
            corrected,
            scene.south.clone(),
            removed(&wrong),
        ],
    );

    assert_eq!(check(world).await, [COMPANY_CNPJ, NORTH]);
}

#[tokio::test]
async fn a_carrier_with_several_documents_is_refused_by_name() {
    let ids = ids();
    let carrier_id = Uuid::now_v7();
    let world = world_with_carrier(ids, buyer(ids.2), without_document(carrier(carrier_id)));
    world.partners.set_documents(
        carrier_id,
        vec![
            branch(carrier_id, "Filial Norte", NORTH, "PR"),
            branch(carrier_id, "Filial Sul", SOUTH, "SC"),
        ],
    );

    assert_eq!(
        refusal(issue(&world, None, None).await),
        (
            "carrier_incomplete",
            "O transportador Transportes Rápido tem mais de um CNPJ, e a nota leva um só."
                .to_string()
        )
    );
    assert_nothing_issued(&world);
}

async fn recipients(world: &World, sale_id: Uuid) -> Result<Vec<PartnerDocument>, UseCaseError> {
    ListRecipientsUseCase::new(world.deps.clone())
        .handle(&actor(world), ListRecipientsRequest { sale_id })
        .await
        .map(|response| response.data)
}

#[tokio::test]
async fn who_issues_reads_the_documents_in_use_of_the_sales_buyer() {
    let scene = scene(FakeNfeGateway::authorizing());
    let world = &scene.world;
    world.partners.set_documents(
        scene.buyer_id,
        vec![
            scene.north.clone(),
            scene.south.clone(),
            removed(&branch(scene.buyer_id, "Matriz", COMPANY_CNPJ, "PR")),
        ],
    );

    assert_eq!(
        recipients(world, world.sale_id).await.unwrap(),
        [scene.north.clone(), scene.south.clone()]
    );
    assert!(matches!(
        recipients(world, Uuid::now_v7()).await,
        Err(UseCaseError::NotFound("sale"))
    ));
    for granted in ["invoice:read", "partner:read"] {
        assert!(matches!(
            ListRecipientsUseCase::new(world.deps.clone())
                .handle(
                    &member(world.company_id, &[granted]),
                    ListRecipientsRequest {
                        sale_id: world.sale_id
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("invoice:create"))
        ));
    }
    assert!(matches!(
        ListRecipientsUseCase::new(world.deps.clone())
            .handle(
                &member(Uuid::now_v7(), &["invoice:create"]),
                ListRecipientsRequest {
                    sale_id: world.sale_id
                }
            )
            .await,
        Err(UseCaseError::NotFound("sale"))
    ));
}

#[tokio::test]
async fn a_sale_without_a_buyer_has_no_recipient_to_choose() {
    let ids = ids();
    let world = world(ids, |_| Options {
        sale: Some(SaleInfo {
            buyer_id: None,
            ..sale(ids.1, ids.2, ids.3)
        }),
        ..Options::default()
    });

    assert!(recipients(&world, world.sale_id).await.unwrap().is_empty());
}

async fn unit_of(world: &World, granted: &[&str], note: &Invoice) -> Option<String> {
    let deps = world.deps.as_ref();
    load_labels(
        LabelSources {
            invoices: deps.invoices.as_ref(),
            tax_rules: deps.tax_rules.as_ref(),
            finance: deps.finance.as_ref(),
            partners: deps.partners.as_ref(),
        },
        &member(world.company_id, granted),
        std::slice::from_ref(note),
    )
    .await
    .unwrap()
    .recipient_unit(note)
    .map(str::to_string)
}

#[tokio::test]
async fn a_note_shows_its_branch_to_who_sees_the_customers() {
    let scene = scene(FakeNfeGateway::authorizing());
    let world = &scene.world;
    let issued = issue(world, Some(scene.south.id), None).await.unwrap();
    let imported = Invoice::received(
        world.company_id,
        ReceivedData {
            recipient_document: Some(document(NORTH)),
            ..received_data(1)
        },
        Some(InvoiceOperation::Sale(world.sale_id)),
    )
    .unwrap();
    let to_another = Invoice::received(
        world.company_id,
        received_data(2),
        Some(InvoiceOperation::Sale(world.sale_id)),
    )
    .unwrap();
    let sees = &["invoice:read", "partner:read"];

    assert_eq!(
        unit_of(world, sees, &issued).await.as_deref(),
        Some("Filial Sul")
    );
    assert_eq!(
        unit_of(world, sees, &imported).await.as_deref(),
        Some("Filial Norte")
    );
    assert_eq!(unit_of(world, sees, &to_another).await, None);
    assert_eq!(unit_of(world, &["invoice:read"], &issued).await, None);

    world.partners.set_documents(
        scene.buyer_id,
        vec![
            removed(&PartnerDocument {
                unit_name: Some("Filial antiga".to_string()),
                ..scene.north.clone()
            }),
            scene.north.clone(),
            removed(&scene.south),
        ],
    );
    assert_eq!(
        unit_of(world, sees, &issued).await.as_deref(),
        Some("Filial Sul")
    );
    assert_eq!(
        unit_of(world, sees, &imported).await.as_deref(),
        Some("Filial Norte")
    );
}
