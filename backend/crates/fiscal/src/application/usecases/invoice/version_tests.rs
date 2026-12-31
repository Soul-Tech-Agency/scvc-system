use std::sync::Arc;

use chrono::{NaiveDate, TimeDelta, Utc};
use shared_kernel::{DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::gateways::fakes::nfe_gateway::{FakeNfeGateway, authorized, reply};
use crate::application::repositories::fakes::invoice_repository::FakeInvoiceRepository;
use crate::application::repositories::fakes::tax_rule_repository::FakeTaxRuleRepository;
use crate::application::repositories::traits::tax_rule_repository::TaxRuleRepository;
use crate::application::usecases::fixtures::{member, system, tax_rule};
use crate::application::usecases::invoice::check_processing::{
    CheckProcessingInvoicesRequest, CheckProcessingInvoicesUseCase,
};
use crate::application::usecases::invoice::issue::tests::{Options, World, ids, world};
use crate::application::usecases::invoice::issue::{IssueInvoiceRequest, IssueInvoiceUseCase};
use crate::application::usecases::invoice::issuing::IssuingDeps;
use crate::application::usecases::invoice::retry::{RetryInvoiceRequest, RetryInvoiceUseCase};
use crate::application::usecases::invoice::today_brasilia;
use crate::enterprise::entities::invoice::Invoice;
use crate::enterprise::entities::tax_rule::{TaxRule, TaxRuleVersion, VersionData};
use crate::enterprise::value_objects::cfop::Cfop;
use crate::enterprise::value_objects::destination::Destination;
use crate::enterprise::value_objects::invoice::IssueStatus;

struct Scene {
    world: World,
    rules: Arc<FakeTaxRuleRepository>,
    rule: TaxRule,
}

fn day(offset: i64) -> NaiveDate {
    today_brasilia() + TimeDelta::days(offset)
}

fn version(rule: &TaxRule, valid_from: Option<NaiveDate>, cfop: &str) -> TaxRuleVersion {
    let base = rule.version().unwrap();
    TaxRuleVersion::new(
        rule.company_id(),
        rule.id(),
        VersionData {
            valid_from,
            nature: base.nature().to_string(),
            cfop: Cfop::new(cfop).unwrap(),
            taxes: base.taxes().clone(),
            additional_info: None,
        },
    )
    .unwrap()
}

fn scene(gateway: FakeNfeGateway, invoices: FakeInvoiceRepository, later: &[(i64, &str)]) -> Scene {
    let ids = ids();
    let company_id = ids.0;
    let mut built = None;
    let world = world(ids, |producer| {
        let rule = tax_rule(
            company_id,
            producer.id(),
            Destination::InState,
            None,
            "5101",
        );
        built = Some(rule.clone());
        Options {
            rules: vec![rule],
            gateway,
            invoices,
            ..Options::default()
        }
    });
    let rule = built.unwrap();
    let extra = later
        .iter()
        .map(|(offset, cfop)| version(&rule, Some(day(*offset)), cfop))
        .collect();
    let rules = Arc::new(FakeTaxRuleRepository::with(vec![rule.clone()]).with_versions(extra));
    world.invoices.checking_rules(rules.clone());
    let deps = &world.deps;
    let deps = Arc::new(IssuingDeps {
        profiles: deps.profiles.clone(),
        invoices: deps.invoices.clone(),
        product_taxes: deps.product_taxes.clone(),
        tax_profiles: deps.tax_profiles.clone(),
        partner_tax_profiles: deps.partner_tax_profiles.clone(),
        tax_rules: rules.clone(),
        finance: deps.finance.clone(),
        partners: deps.partners.clone(),
        catalog: deps.catalog.clone(),
        tickets: deps.tickets.clone(),
        companies: deps.companies.clone(),
        gateway: deps.gateway.clone(),
        cipher: deps.cipher.clone(),
    });
    Scene {
        world: World { deps, ..world },
        rules,
        rule,
    }
}

async fn issue(scene: &Scene) -> Result<Invoice, UseCaseError> {
    IssueInvoiceUseCase::new(scene.world.deps.clone())
        .handle(
            &member(scene.world.company_id, &["invoice:create"]),
            IssueInvoiceRequest {
                sale_id: scene.world.sale_id,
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

fn version_of(invoice: &Invoice) -> Uuid {
    invoice.issue().unwrap().tax_rule_version_id
}

fn version_with(scene: &Scene, cfop: &str) -> Uuid {
    scene
        .rules
        .stored_versions(scene.rule.id())
        .into_iter()
        .find(|version| version.cfop().as_str() == cfop)
        .unwrap()
        .id()
}

#[tokio::test]
async fn the_note_takes_the_version_in_force_on_its_day_and_not_a_later_one() {
    let scene = scene(
        FakeNfeGateway::authorizing(),
        FakeInvoiceRepository::default(),
        &[(0, "5102"), (1, "5103")],
    );

    let invoice = issue(&scene).await.unwrap();

    assert_eq!(version_of(&invoice), version_with(&scene, "5102"));
    assert_eq!(invoice.issue().unwrap().tax_rule_id, scene.rule.id());
    assert_eq!(invoice.rule_revision(), Some(scene.rule.revision()));
    assert_eq!(
        scene.world.gateway.signed_documents()[0].items[0].cfop,
        "5102"
    );
}

#[tokio::test]
async fn the_note_takes_the_oldest_version_while_the_newer_ones_are_still_ahead() {
    let scene = scene(
        FakeNfeGateway::authorizing(),
        FakeInvoiceRepository::default(),
        &[(1, "5103"), (7, "5104")],
    );

    let invoice = issue(&scene).await.unwrap();

    assert_eq!(version_of(&invoice), scene.rule.id());
    assert_eq!(
        scene.world.gateway.signed_documents()[0].items[0].cfop,
        "5101"
    );
}

#[tokio::test]
async fn a_rule_with_only_future_versions_is_not_chosen() {
    let ids = ids();
    let company_id = ids.0;
    let mut future_only = None;
    let world = world(ids, |producer| {
        let base = tax_rule(
            company_id,
            producer.id(),
            Destination::InState,
            None,
            "5101",
        );
        let later = version(&base, Some(day(3)), "5101");
        future_only = Some((base, later));
        Options::default()
    });
    let (base, later) = future_only.unwrap();
    let rules = Arc::new(FakeTaxRuleRepository::default());
    rules
        .register(
            &TaxRule::restore(crate::enterprise::entities::tax_rule::TaxRuleRecord {
                id: base.id(),
                company_id,
                name: base.name().to_string(),
                scope: base.scope().clone(),
                revision: 0,
                version: Some(later.clone()),
                next_change_on: None,
                created_at: base.created_at(),
                deleted_at: None,
            })
            .unwrap(),
            &shared_kernel::events::ActionPerformed::new(
                &member(company_id, &[]),
                "fiscal.tax_rule.register",
                "tax_rule",
                base.id(),
            ),
        )
        .await
        .unwrap();
    let deps = &world.deps;
    let deps = Arc::new(IssuingDeps {
        profiles: deps.profiles.clone(),
        invoices: deps.invoices.clone(),
        product_taxes: deps.product_taxes.clone(),
        tax_profiles: deps.tax_profiles.clone(),
        partner_tax_profiles: deps.partner_tax_profiles.clone(),
        tax_rules: rules,
        finance: deps.finance.clone(),
        partners: deps.partners.clone(),
        catalog: deps.catalog.clone(),
        tickets: deps.tickets.clone(),
        companies: deps.companies.clone(),
        gateway: deps.gateway.clone(),
        cipher: deps.cipher.clone(),
    });

    let error = IssueInvoiceUseCase::new(deps)
        .handle(
            &member(company_id, &["invoice:create"]),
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
        .err()
        .unwrap();

    assert!(matches!(
        error,
        UseCaseError::Domain(DomainError::Rule {
            code: "tax_rule_missing",
            ..
        })
    ));
    assert!(world.invoices.all().is_empty());
    assert_eq!(
        world.profiles.stored(company_id).unwrap().next_number(),
        Some(1)
    );
}

#[tokio::test]
async fn a_rule_edited_while_the_note_is_issued_answers_conflict_numbers_nothing_and_is_not_retried()
 {
    let scene = scene(
        FakeNfeGateway::authorizing(),
        FakeInvoiceRepository::default(),
        &[],
    );
    scene
        .world
        .invoices
        .rule_edited_during_the_issue(scene.rule.id());

    let error = issue(&scene).await.err().unwrap();

    assert!(matches!(
        error,
        UseCaseError::Conflict {
            code: "conflict",
            ..
        }
    ));
    assert_eq!(scene.world.invoices.register_attempts(), 1);
    assert!(scene.world.invoices.all().is_empty());
    assert!(scene.world.invoices.actions().is_empty());
    assert_eq!(
        scene
            .world
            .profiles
            .stored(scene.world.company_id)
            .unwrap()
            .next_number(),
        Some(1)
    );
}

#[tokio::test]
async fn a_retry_chooses_the_version_again_by_its_own_day() {
    let scene = scene(
        FakeNfeGateway::default()
            .transmitting(reply(IssueStatus::Rejected, "539", None))
            .transmitting(authorized()),
        FakeInvoiceRepository::default(),
        &[],
    );
    let rejected = issue(&scene).await.unwrap();
    assert_eq!(version_of(&rejected), scene.rule.id());
    let newer = version(&scene.rule, Some(day(0)), "5102");
    scene
        .rules
        .change_version(
            crate::application::repositories::traits::tax_rule_repository::VersionChange::Register(
                &newer,
            ),
            &shared_kernel::events::ActionPerformed::new(
                &member(scene.world.company_id, &[]),
                "fiscal.tax_rule.version_register",
                "tax_rule",
                scene.rule.id(),
            ),
        )
        .await
        .unwrap();

    let retried = RetryInvoiceUseCase::new(scene.world.deps.clone())
        .handle(
            &member(scene.world.company_id, &["invoice:create"]),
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

    assert_eq!(version_of(&retried), newer.id());
    assert_eq!(
        scene.world.gateway.signed_documents().last().unwrap().items[0].cfop,
        "5102"
    );
}

#[tokio::test]
async fn a_never_signed_note_is_signed_again_with_the_version_it_stored() {
    let scene = scene(
        FakeNfeGateway::authorizing().failing_signature(),
        FakeInvoiceRepository::default(),
        &[],
    );
    assert!(issue(&scene).await.is_err());
    let stored = scene.world.invoices.all().pop().unwrap();
    assert_eq!(version_of(&stored), scene.rule.id());
    let newer = version(&scene.rule, Some(day(0)), "5102");
    scene
        .rules
        .change_version(
            crate::application::repositories::traits::tax_rule_repository::VersionChange::Register(
                &newer,
            ),
            &shared_kernel::events::ActionPerformed::new(
                &member(scene.world.company_id, &[]),
                "fiscal.tax_rule.version_register",
                "tax_rule",
                scene.rule.id(),
            ),
        )
        .await
        .unwrap();

    CheckProcessingInvoicesUseCase::new(scene.world.deps.clone())
        .handle(
            &system(scene.world.company_id),
            CheckProcessingInvoicesRequest {
                now: Utc::now() + TimeDelta::minutes(4),
                until: None,
                after: None,
            },
        )
        .await
        .unwrap();

    let signed = scene.world.gateway.signed_documents();
    assert_eq!(signed.last().unwrap().items[0].cfop, "5101");
    assert_eq!(version_of(&scene.world.invoices.all()[0]), scene.rule.id());
}
