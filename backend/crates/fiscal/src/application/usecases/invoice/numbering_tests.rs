use chrono::Utc;
use shared_kernel::Actor;

use crate::application::usecases::fixtures::{member, ready_profile};
use crate::application::usecases::invoice::issue::tests::{Options, World, ids, world};
use crate::application::usecases::invoice::issue::{IssueInvoiceRequest, IssueInvoiceUseCase};
use crate::application::usecases::invoice::preview::{
    PreviewInvoiceRequest, PreviewInvoiceUseCase,
};
use crate::enterprise::entities::fiscal_profile::ProfileData;
use crate::enterprise::value_objects::nfe_environment::NfeEnvironment;

fn actor(world: &World) -> Actor {
    member(world.company_id, &["invoice:create"])
}

fn production_world() -> World {
    let ids = ids();
    let mut profile = ready_profile(ids.0);
    profile
        .change(ProfileData {
            next_number: 41,
            ..profile.data()
        })
        .unwrap();
    profile
        .set_environment(NfeEnvironment::Production, Utc::now())
        .unwrap();
    world(ids, |_| Options {
        profile: Some(profile),
        ..Options::default()
    })
}

#[tokio::test]
async fn a_production_note_takes_its_number_from_the_production_counter_only() {
    let world = production_world();

    let previewed = PreviewInvoiceUseCase::new(world.deps.clone())
        .handle(
            &actor(&world),
            PreviewInvoiceRequest::Issue {
                sale_id: world.sale_id,
                additional_info: None,
                vehicles: Vec::new(),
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
                additional_info: None,
                document_sha256: None,
                vehicles: Vec::new(),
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
    assert_eq!(profile.next_production_number(), 2);
    assert_eq!(profile.next_number(), 41);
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
                additional_info: None,
                document_sha256: None,
                vehicles: Vec::new(),
            },
        )
        .await
        .unwrap();

    let profile = world.profiles.stored(world.company_id).unwrap();
    assert_eq!(profile.next_number(), 2);
    assert_eq!(profile.next_production_number(), 1);
}
