use chrono::Utc;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::fakes::invoice_repository::FakeInvoiceRepository;
use crate::application::usecases::fixtures::{
    COMPANY_CNPJ, FARMER_CPF, date, document, member, ready_profile,
};
use crate::application::usecases::invoice::issue::tests::{Options, World, ids, world};
use crate::application::usecases::invoice::issue::{IssueInvoiceRequest, IssueInvoiceUseCase};
use crate::application::usecases::invoice::preview::{
    PreviewInvoiceRequest, PreviewInvoiceUseCase,
};
use crate::enterprise::entities::fiscal_profile::{
    EXHAUSTED, FiscalProfile, FiscalProfileRecord, MAX_NUMBER, ProfileData,
};
use crate::enterprise::entities::invoice::{Invoice, IssuedDraft};
use crate::enterprise::value_objects::nfe_environment::NfeEnvironment;

fn actor(world: &World) -> Actor {
    member(world.company_id, &["invoice:create"])
}

fn production_world() -> World {
    production_world_with(|_| Options::default())
}

fn production_profile(company_id: Uuid) -> FiscalProfile {
    let mut profile = ready_profile(company_id);
    profile
        .change(ProfileData {
            next_number: Some(41),
            ..profile.data()
        })
        .unwrap();
    profile
        .set_environment(NfeEnvironment::Production, Utc::now())
        .unwrap();
    profile
}

fn production_world_with(options: impl FnOnce(Uuid) -> Options) -> World {
    let ids = ids();
    let company_id = ids.0;
    world(ids, |_| Options {
        profile: Some(production_profile(company_id)),
        ..options(company_id)
    })
}

fn production_rival(company_id: Uuid) -> Invoice {
    Invoice::issued(IssuedDraft {
        company_id,
        number: 1,
        series: 1,
        issuer_document: document(COMPANY_CNPJ),
        issuer_name: "Cerealista Boa Safra Ltda".to_string(),
        recipient_document: document(FARMER_CPF),
        issued_on: date("2026-10-15"),
        total: 6_500_000,
        sale_id: Uuid::now_v7(),
        environment: NfeEnvironment::Production,
        tax_rule_id: Uuid::now_v7(),
        additional_info: None,
    })
    .unwrap()
}

fn request(world: &World) -> IssueInvoiceRequest {
    IssueInvoiceRequest {
        sale_id: world.sale_id,
        recipient_document_id: None,
        additional_info: None,
        document_sha256: None,
        vehicles: Vec::new(),
        confirm_second_note: false,
    }
}

#[tokio::test]
async fn a_production_note_takes_its_number_from_the_production_counter_only() {
    let world = production_world();

    let previewed = PreviewInvoiceUseCase::new(world.deps.clone())
        .handle(
            &actor(&world),
            PreviewInvoiceRequest::Issue {
                sale_id: world.sale_id,
                recipient_document_id: None,
                additional_info: None,
                vehicles: Vec::new(),
                confirm_second_note: false,
            },
        )
        .await
        .unwrap()
        .data;
    assert_eq!(previewed.expected_number, 1);

    let issued = IssueInvoiceUseCase::new(world.deps.clone())
        .handle(
            &actor(&world),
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
        .unwrap()
        .data;

    assert_eq!(issued.number(), "1");
    assert_eq!(
        issued.issue().unwrap().environment,
        NfeEnvironment::Production
    );
    let profile = world.profiles.stored(world.company_id).unwrap();
    assert_eq!(profile.next_production_number(), Some(2));
    assert_eq!(profile.next_number(), Some(41));
    assert_eq!(world.gateway.signed_documents()[0].number, 1);
}

#[tokio::test]
async fn a_homologation_note_leaves_the_production_counter_alone() {
    let world = world(ids(), |_| Options::default());

    IssueInvoiceUseCase::new(world.deps.clone())
        .handle(
            &actor(&world),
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
        .unwrap();

    let profile = world.profiles.stored(world.company_id).unwrap();
    assert_eq!(profile.next_number(), Some(2));
    assert_eq!(profile.next_production_number(), Some(1));
}

#[tokio::test]
async fn a_production_note_that_loses_the_number_is_retried_on_the_production_counter() {
    let world = production_world_with(|company_id| Options {
        invoices: FakeInvoiceRepository::default()
            .losing_the_number_to(production_rival(company_id)),
        ..Options::default()
    });

    let issued = IssueInvoiceUseCase::new(world.deps.clone())
        .handle(&actor(&world), request(&world))
        .await;

    let issued = issued.unwrap().data;
    assert_eq!(issued.number(), "2");
    let profile = world.profiles.stored(world.company_id).unwrap();
    assert_eq!(profile.next_production_number(), Some(3));
    assert_eq!(profile.next_number(), Some(41));
}

#[tokio::test]
async fn a_production_note_gives_up_after_three_lost_numbers_and_names_the_production_counter() {
    let world = production_world_with(|_| Options {
        invoices: FakeInvoiceRepository::default().losing_the_number(3),
        ..Options::default()
    });

    let refused = IssueInvoiceUseCase::new(world.deps.clone())
        .handle(&actor(&world), request(&world))
        .await;

    assert!(matches!(
        refused,
        Err(UseCaseError::Repository(RepositoryError::Conflict(name)))
            if name == "fiscal.profiles.next_production_number"
    ));
    assert!(world.invoices.all().is_empty());
    let profile = world.profiles.stored(world.company_id).unwrap();
    assert_eq!(profile.next_production_number(), Some(1));
}

#[tokio::test]
async fn a_homologation_note_that_loses_the_number_names_the_homologation_counter() {
    let world = world(ids(), |_| Options {
        invoices: FakeInvoiceRepository::default().losing_the_number(3),
        ..Options::default()
    });

    let refused = IssueInvoiceUseCase::new(world.deps.clone())
        .handle(&actor(&world), request(&world))
        .await;

    assert!(matches!(
        refused,
        Err(UseCaseError::Repository(RepositoryError::Conflict(name)))
            if name == "fiscal.profiles.next_number"
    ));
}

#[tokio::test]
async fn an_exhausted_homologation_series_does_not_stop_production() {
    let ids = ids();
    let mut profile = ready_profile(ids.0);
    profile
        .change(ProfileData {
            next_number: Some(EXHAUSTED),
            ..profile.data()
        })
        .unwrap();
    profile
        .set_environment(NfeEnvironment::Production, Utc::now())
        .unwrap();
    let world = world(ids, |_| Options {
        profile: Some(profile),
        ..Options::default()
    });

    let issued = IssueInvoiceUseCase::new(world.deps.clone())
        .handle(&actor(&world), request(&world))
        .await
        .unwrap()
        .data;

    assert_eq!(issued.number(), "1");
}

#[tokio::test]
async fn an_exhausted_production_counter_issues_nothing_and_stays() {
    let ids = ids();
    let stored = production_profile(ids.0);
    let profile = FiscalProfile::restore(FiscalProfileRecord {
        company_id: ids.0,
        data: ProfileData {
            next_production_number: Some(EXHAUSTED),
            ..stored.data()
        },
        environment: stored.environment(),
        certificate: stored.certificate().cloned(),
        updated_at: Utc::now(),
    })
    .unwrap();
    let world = world(ids, |_| Options {
        profile: Some(profile),
        ..Options::default()
    });

    let refused = IssueInvoiceUseCase::new(world.deps.clone())
        .handle(&actor(&world), request(&world))
        .await;

    assert!(matches!(
        refused,
        Err(UseCaseError::Domain(shared_kernel::DomainError::Rule { code, .. }))
            if code == "series_exhausted"
    ));
    assert!(world.invoices.all().is_empty());
}

fn production_profile_without_counter(company_id: Uuid) -> FiscalProfile {
    let stored = production_profile(company_id);
    FiscalProfile::restore(FiscalProfileRecord {
        company_id,
        data: ProfileData {
            next_production_number: None,
            ..stored.data()
        },
        environment: NfeEnvironment::Production,
        certificate: stored.certificate().cloned(),
        updated_at: Utc::now(),
    })
    .unwrap()
}

#[tokio::test]
async fn an_empty_production_counter_refuses_a_production_issue_and_preview_before_a_number_is_taken()
 {
    let ids = ids();
    let world = world(ids, |_| Options {
        profile: Some(production_profile_without_counter(ids.0)),
        ..Options::default()
    });
    let expected =
        "Falta preencher o número da última nota emitida em produção. Preencha no Perfil fiscal.";

    let issued = IssueInvoiceUseCase::new(world.deps.clone())
        .handle(&actor(&world), request(&world))
        .await;
    let previewed = PreviewInvoiceUseCase::new(world.deps.clone())
        .handle(
            &actor(&world),
            PreviewInvoiceRequest::Issue {
                sale_id: world.sale_id,
                recipient_document_id: None,
                additional_info: None,
                vehicles: Vec::new(),
                confirm_second_note: false,
            },
        )
        .await;

    for result in [issued.map(|_| ()), previewed.map(|_| ())] {
        assert!(matches!(
            result,
            Err(UseCaseError::Domain(shared_kernel::DomainError::Rule { code: "nfe_data_pending", ref message }))
                if message == expected
        ));
    }
    assert!(world.invoices.all().is_empty());
    assert!(world.gateway.calls().is_empty());
    let profile = world.profiles.stored(world.company_id).unwrap();
    assert_eq!(profile.next_production_number(), None);
    assert_eq!(profile.next_number(), Some(41));
}

#[tokio::test]
async fn the_production_counter_issues_its_last_number_999_999_999() {
    let ids = ids();
    let stored = production_profile(ids.0);
    let profile = FiscalProfile::restore(FiscalProfileRecord {
        company_id: ids.0,
        data: ProfileData {
            next_production_number: Some(MAX_NUMBER),
            ..stored.data()
        },
        environment: stored.environment(),
        certificate: stored.certificate().cloned(),
        updated_at: Utc::now(),
    })
    .unwrap();
    let world = world(ids, |_| Options {
        profile: Some(profile),
        ..Options::default()
    });

    let issued = IssueInvoiceUseCase::new(world.deps.clone())
        .handle(&actor(&world), request(&world))
        .await
        .unwrap()
        .data;

    assert_eq!(issued.number(), "999999999");
    assert_eq!(
        world
            .profiles
            .stored(ids.0)
            .unwrap()
            .next_production_number(),
        Some(EXHAUSTED)
    );
}
