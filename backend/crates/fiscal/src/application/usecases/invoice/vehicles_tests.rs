use chrono::Utc;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::gateways::fakes::nfe_gateway::{Call, FakeNfeGateway, reply};
use crate::application::ports::fakes::ticket_directory::FakeTicketDirectory;
use crate::application::ports::finance_directory::{FreightInfo, FreightTerms};
use crate::application::repositories::fakes::invoice_repository::FakeInvoiceRepository;
use crate::application::usecases::fixtures::{
    COMPANY_CNPJ, FARMER_CPF, date, document, member, sale,
};
use crate::application::usecases::invoice::issue::tests::{Options, World, ids, world};
use crate::application::usecases::invoice::issue::{IssueInvoiceRequest, IssueInvoiceUseCase};
use crate::application::usecases::invoice::issuing::VehicleInput;
use crate::application::usecases::invoice::preview::{
    InvoicePreview, PreviewInvoiceRequest, PreviewInvoiceUseCase,
};
use crate::application::usecases::invoice::retry::{RetryInvoiceRequest, RetryInvoiceUseCase};
use crate::enterprise::entities::invoice::{Invoice, IssuedDraft, SefazAnswer};
use crate::enterprise::value_objects::invoice::{IssueStatus, SefazStep};
use crate::enterprise::value_objects::nfe_environment::NfeEnvironment;
use crate::enterprise::value_objects::vehicle::{NoteVehicle, VehicleRole, VehicleUf};

const TRACTOR: &str = "ABC-1D23";
const TRAILER: &str = "XYZ9K87";

fn actor(world: &World) -> Actor {
    member(world.company_id, &["invoice:create"])
}

fn typed(plate: &str, uf: &str) -> VehicleInput {
    VehicleInput {
        plate: plate.to_string(),
        uf: uf.to_string(),
    }
}

fn uf(value: &str) -> VehicleUf {
    VehicleUf::new("ABC1D23", value).unwrap()
}

fn ticketed(gateway: FakeNfeGateway, invoices: FakeInvoiceRepository) -> World {
    let (company_id, sale_id, buyer_id, product_id) = ids();
    let ticket_id = Uuid::now_v7();
    let mut with_ticket = sale(sale_id, buyer_id, product_id);
    with_ticket.ticket_id = Some(ticket_id);
    with_ticket.freight = Some(FreightInfo {
        terms: FreightTerms::Cif,
        carrier_id: buyer_id,
    });
    world((company_id, sale_id, buyer_id, product_id), |_| Options {
        sale: Some(with_ticket),
        gateway,
        invoices,
        tickets: FakeTicketDirectory::default().with_vehicles(
            company_id,
            ticket_id,
            Some(TRACTOR),
            &[TRAILER],
        ),
        ..Options::default()
    })
}

async fn issue(world: &World, vehicles: Vec<VehicleInput>) -> Result<Invoice, UseCaseError> {
    IssueInvoiceUseCase::new(world.deps.clone())
        .handle(
            &actor(world),
            IssueInvoiceRequest {
                sale_id: world.sale_id,
                recipient_document_id: None,
                additional_info: None,
                document_sha256: None,
                vehicles,
                confirm_second_note: false,
            },
        )
        .await
        .map(|response| response.data)
}

async fn preview(
    world: &World,
    vehicles: Vec<VehicleInput>,
) -> Result<InvoicePreview, UseCaseError> {
    PreviewInvoiceUseCase::new(world.deps.clone())
        .handle(
            &actor(world),
            PreviewInvoiceRequest::Issue {
                sale_id: world.sale_id,
                recipient_document_id: None,
                additional_info: None,
                vehicles,
                confirm_second_note: false,
            },
        )
        .await
        .map(|response| response.data)
}

fn signs(world: &World) -> usize {
    world
        .gateway
        .calls()
        .iter()
        .filter(|call| matches!(call, Call::Sign { .. }))
        .count()
}

#[tokio::test]
async fn a_plate_without_its_uf_refuses_the_issue_before_a_number_is_taken() {
    let world = ticketed(
        FakeNfeGateway::authorizing(),
        FakeInvoiceRepository::default(),
    );
    let next = world
        .profiles
        .stored(world.company_id)
        .unwrap()
        .next_number();

    let refused = issue(&world, vec![typed(TRACTOR, "SP")]).await;

    match refused {
        Err(UseCaseError::FieldRule {
            code,
            field,
            message,
        }) => {
            assert_eq!(code, "vehicle_uf_missing");
            assert_eq!(field, "vehicles");
            assert_eq!(
                message,
                "A placa XYZ9K87 está sem UF. Informe a UF do veículo antes de emitir a nota."
            );
        }
        other => panic!("expected vehicle_uf_missing, got {:?}", other.err()),
    }
    assert!(world.invoices.all().is_empty());
    assert!(world.invoices.actions().is_empty());
    assert_eq!(signs(&world), 0);
    assert_eq!(
        world
            .profiles
            .stored(world.company_id)
            .unwrap()
            .next_number(),
        next
    );
}

#[tokio::test]
async fn a_uf_that_is_not_a_state_is_refused_on_the_vehicles_field() {
    let world = ticketed(
        FakeNfeGateway::authorizing(),
        FakeInvoiceRepository::default(),
    );

    let refused = issue(&world, vec![typed(TRACTOR, "SP"), typed(TRAILER, "XX")]).await;

    assert!(matches!(
        refused,
        Err(UseCaseError::Domain(DomainError::Invalid {
            field: "vehicles",
            ..
        }))
    ));
    assert!(world.invoices.all().is_empty());
}

#[tokio::test]
async fn each_plate_goes_with_its_uf_matched_without_format_and_stays_on_the_note() {
    let world = ticketed(
        FakeNfeGateway::authorizing(),
        FakeInvoiceRepository::default(),
    );

    let issued = issue(
        &world,
        vec![
            typed("xyz-9k87", "pr"),
            typed("abc1d23", "SP"),
            typed("ZZZ9Z99", "RJ"),
        ],
    )
    .await
    .unwrap();

    let expected = vec![
        NoteVehicle {
            role: VehicleRole::Tractor,
            plate: TRACTOR.to_string(),
            uf: uf("SP"),
        },
        NoteVehicle {
            role: VehicleRole::Trailer,
            plate: TRAILER.to_string(),
            uf: uf("PR"),
        },
    ];
    assert_eq!(issued.issue().unwrap().vehicles, expected);
    assert_eq!(
        world
            .invoices
            .stored(issued.id())
            .unwrap()
            .issue()
            .unwrap()
            .vehicles,
        expected
    );
    let sent: Vec<(VehicleRole, String, Option<VehicleUf>)> = world.gateway.signed_documents()[0]
        .transport
        .vehicles
        .iter()
        .map(|vehicle| (vehicle.role, vehicle.plate.clone(), vehicle.uf.clone()))
        .collect();
    assert_eq!(
        sent,
        [
            (VehicleRole::Tractor, TRACTOR.to_string(), Some(uf("SP"))),
            (VehicleRole::Trailer, TRAILER.to_string(), Some(uf("PR")))
        ]
    );
}

#[tokio::test]
async fn a_ticket_with_only_trailers_sends_them_as_trailers() {
    let (company_id, sale_id, buyer_id, product_id) = ids();
    let ticket_id = Uuid::now_v7();
    let mut with_ticket = sale(sale_id, buyer_id, product_id);
    with_ticket.ticket_id = Some(ticket_id);
    with_ticket.freight = Some(FreightInfo {
        terms: FreightTerms::Fob,
        carrier_id: buyer_id,
    });
    let world = world((company_id, sale_id, buyer_id, product_id), |_| Options {
        sale: Some(with_ticket),
        tickets: FakeTicketDirectory::default().with_vehicles(
            company_id,
            ticket_id,
            None,
            &[TRAILER],
        ),
        ..Options::default()
    });

    let issued = issue(&world, vec![typed(TRAILER, "MS")]).await.unwrap();

    assert_eq!(
        issued.issue().unwrap().vehicles,
        [NoteVehicle {
            role: VehicleRole::Trailer,
            plate: TRAILER.to_string(),
            uf: uf("MS"),
        }]
    );
}

#[tokio::test]
async fn a_sale_without_a_ticket_carries_no_plates_and_needs_no_uf() {
    let (company_id, sale_id, buyer_id, product_id) = ids();
    let mut without_ticket = sale(sale_id, buyer_id, product_id);
    without_ticket.freight = Some(FreightInfo {
        terms: FreightTerms::Cif,
        carrier_id: buyer_id,
    });
    let world = world((company_id, sale_id, buyer_id, product_id), |_| Options {
        sale: Some(without_ticket),
        ..Options::default()
    });

    assert!(
        preview(&world, Vec::new())
            .await
            .unwrap()
            .vehicles
            .is_empty()
    );
    let issued = issue(&world, Vec::new()).await.unwrap();

    assert!(issued.issue().unwrap().vehicles.is_empty());
    assert!(
        world.gateway.signed_documents()[0]
            .transport
            .vehicles
            .is_empty()
    );
}

fn earlier_note(company_id: Uuid, created_ufs: &[(&str, &str)], result: IssueStatus) -> Invoice {
    let mut note = Invoice::issued(IssuedDraft {
        company_id,
        number: 1,
        series: 1,
        issuer_document: document(COMPANY_CNPJ),
        issuer_name: "Cerealista Boa Safra Ltda".to_string(),
        recipient_document: document(FARMER_CPF),
        issued_on: date("2026-10-15"),
        total: 100,
        sale_id: Uuid::now_v7(),
        environment: NfeEnvironment::Homologation,
        tax_rule_id: Uuid::now_v7(),
        additional_info: None,
    })
    .unwrap()
    .with_vehicles(
        created_ufs
            .iter()
            .map(|(plate, state)| NoteVehicle {
                role: VehicleRole::Tractor,
                plate: plate.to_string(),
                uf: uf(state),
            })
            .collect(),
    );
    note.record_answer(SefazAnswer {
        step: SefazStep::Transmission,
        result,
        code: "100".to_string(),
        message: "Autorizado o uso da NF-e".to_string(),
        reference: Some("141260000000001".to_string()),
        answered_at: Utc::now(),
    })
    .unwrap();
    note
}

#[tokio::test]
async fn the_preview_lists_the_plates_with_the_last_uf_used_on_a_note_and_refuses_nothing() {
    let (company_id, sale_id, buyer_id, product_id) = ids();
    let ticket_id = Uuid::now_v7();
    let mut with_ticket = sale(sale_id, buyer_id, product_id);
    with_ticket.ticket_id = Some(ticket_id);
    with_ticket.freight = Some(FreightInfo {
        terms: FreightTerms::Cif,
        carrier_id: buyer_id,
    });
    let older = earlier_note(company_id, &[("ABC1D23", "PR")], IssueStatus::Authorized);
    std::thread::sleep(std::time::Duration::from_millis(2));
    let newer = earlier_note(company_id, &[("abc-1d23", "SP")], IssueStatus::Authorized);
    std::thread::sleep(std::time::Duration::from_millis(2));
    let rejected = earlier_note(company_id, &[("ABC1D23", "RS")], IssueStatus::Rejected);
    let denied = earlier_note(company_id, &[(TRAILER, "GO")], IssueStatus::Denied);
    let foreign = earlier_note(Uuid::now_v7(), &[(TRAILER, "RJ")], IssueStatus::Authorized);
    let world = world((company_id, sale_id, buyer_id, product_id), |_| Options {
        sale: Some(with_ticket),
        invoices: FakeInvoiceRepository::with(vec![older, newer, rejected, denied, foreign]),
        tickets: FakeTicketDirectory::default().with_vehicles(
            company_id,
            ticket_id,
            Some(TRACTOR),
            &[TRAILER],
        ),
        ..Options::default()
    });

    let previewed = preview(&world, Vec::new()).await.unwrap();

    let listed: Vec<(VehicleRole, String, Option<VehicleUf>, Option<VehicleUf>)> = previewed
        .vehicles
        .into_iter()
        .map(|vehicle| {
            (
                vehicle.role,
                vehicle.plate,
                vehicle.uf,
                vehicle.suggested_uf,
            )
        })
        .collect();
    assert_eq!(
        listed,
        [
            (
                VehicleRole::Tractor,
                TRACTOR.to_string(),
                None,
                Some(uf("SP"))
            ),
            (VehicleRole::Trailer, TRAILER.to_string(), None, None)
        ]
    );
    let typed_preview = preview(&world, vec![typed(TRAILER, "MS")]).await.unwrap();
    assert_eq!(typed_preview.vehicles[1].uf, Some(uf("MS")));
    assert_ne!(previewed.document_sha256, typed_preview.document_sha256);
}

#[tokio::test]
async fn a_retry_sends_the_plates_with_the_ufs_of_the_first_issue() {
    let world = ticketed(
        FakeNfeGateway::default()
            .transmitting(reply(IssueStatus::Rejected, "539", None))
            .transmitting(reply(IssueStatus::Rejected, "539", None)),
        FakeInvoiceRepository::default(),
    );
    let rejected = issue(&world, vec![typed(TRACTOR, "SP"), typed(TRAILER, "PR")])
        .await
        .unwrap();
    assert_eq!(rejected.status(), Some(IssueStatus::Rejected));

    let retried = RetryInvoiceUseCase::new(world.deps.clone())
        .handle(
            &actor(&world),
            RetryInvoiceRequest {
                id: rejected.id(),
                additional_info: None,
                document_sha256: None,
                confirm_second_note: false,
            },
        )
        .await
        .unwrap()
        .data;

    assert_eq!(
        retried.issue().unwrap().vehicles,
        rejected.issue().unwrap().vehicles
    );
    let signed = world.gateway.signed_documents();
    assert_eq!(signed.len(), 2);
    assert_eq!(signed[0].transport.vehicles, signed[1].transport.vehicles);
    let preview_retry = PreviewInvoiceUseCase::new(world.deps.clone())
        .handle(
            &actor(&world),
            PreviewInvoiceRequest::Retry {
                id: retried.id(),
                additional_info: None,
                confirm_second_note: false,
            },
        )
        .await
        .unwrap()
        .data;
    let previewed: Vec<Option<VehicleUf>> = preview_retry
        .vehicles
        .into_iter()
        .map(|vehicle| vehicle.uf)
        .collect();
    assert_eq!(previewed, [Some(uf("SP")), Some(uf("PR"))]);
}

#[tokio::test]
async fn a_uf_typed_for_a_plate_not_on_the_ticket_is_ignored_even_when_invalid() {
    let world = ticketed(
        FakeNfeGateway::authorizing(),
        FakeInvoiceRepository::default(),
    );

    let issued = issue(
        &world,
        vec![
            typed(TRACTOR, "SP"),
            typed(TRAILER, "PR"),
            typed("NOP0Q00", "XX"),
        ],
    )
    .await
    .unwrap();

    assert_eq!(issued.issue().unwrap().vehicles.len(), 2);
}

#[tokio::test]
async fn more_than_twenty_vehicles_or_a_plate_over_twenty_characters_is_refused_without_echoing_it()
{
    let world = ticketed(
        FakeNfeGateway::authorizing(),
        FakeInvoiceRepository::default(),
    );
    let long_plate = "A".repeat(21);
    let cases = [
        (0..21)
            .map(|index| typed(&format!("ABC{index:04}"), "SP"))
            .collect::<Vec<_>>(),
        vec![typed(&long_plate, "SP")],
    ];

    for vehicles in cases {
        match issue(&world, vehicles).await {
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "vehicles",
                message,
            })) => assert!(!message.contains(&long_plate), "{message}"),
            other => panic!("expected invalid vehicles, got {:?}", other.err()),
        }
    }
    assert!(world.invoices.all().is_empty());
    assert_eq!(signs(&world), 0);
}

#[tokio::test]
async fn a_plate_not_in_the_note_format_is_refused_on_its_own_before_a_number_is_taken() {
    let (company_id, sale_id, buyer_id, product_id) = ids();
    let ticket_id = Uuid::now_v7();
    let mut with_ticket = sale(sale_id, buyer_id, product_id);
    with_ticket.ticket_id = Some(ticket_id);
    with_ticket.freight = Some(FreightInfo {
        terms: FreightTerms::Cif,
        carrier_id: buyer_id,
    });
    let world = world((company_id, sale_id, buyer_id, product_id), |_| Options {
        sale: Some(with_ticket),
        tickets: FakeTicketDirectory::default().with_vehicles(
            company_id,
            ticket_id,
            Some("AB-123"),
            &[],
        ),
        ..Options::default()
    });
    let next = world
        .profiles
        .stored(world.company_id)
        .unwrap()
        .next_number();

    for refused in [
        issue(&world, vec![typed("AB-123", "SP")]).await.err(),
        preview(&world, Vec::new()).await.err(),
    ] {
        match refused {
            Some(UseCaseError::FieldRule {
                code,
                field,
                message,
            }) => {
                assert_eq!(code, "vehicle_plate_invalid");
                assert_eq!(field, "vehicles");
                assert_eq!(
                    message,
                    "A placa AB-123 não está no formato da nota (7 letras e números)."
                );
            }
            other => panic!("expected vehicle_plate_invalid, got {other:?}"),
        }
    }
    assert!(world.invoices.all().is_empty());
    assert_eq!(signs(&world), 0);
    assert_eq!(
        world
            .profiles
            .stored(world.company_id)
            .unwrap()
            .next_number(),
        next
    );
}
