use std::sync::Arc;

use chrono::Utc;
use serde_json::Value;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::issuing::{
    Fingerprinted, IssuingDeps, PrepareInput, PrepareMode, Prepared, PreviewOperation,
    RecipientSource, VehicleInput, VehicleSource, already_invoiced, check_plates, fingerprint,
    prepare, preview_document, priced_sale, ready_profile, second_note_confirmed, typed_vehicles,
};
use super::retry::{RejectedNote, rejected_note, stored_vehicles};
use crate::application::ports::partner_directory::PartnerDocument;
use crate::enterprise::value_objects::nfe_environment::NfeEnvironment;
use crate::enterprise::value_objects::text::ADDITIONAL_INFO;
use crate::enterprise::value_objects::vehicle::{VehicleRole, VehicleUf, plate_key};

pub const RULE_NOTE: &str = "O sistema escolhe a regra fiscal pelo tipo do cliente e pelo destino da venda. Você não precisa escolher.";
pub const BASES_NOTE: &str = "As bases de cálculo do PIS, da COFINS, do IBS e da CBS ainda precisam ser confirmadas pelo contador.";

pub enum PreviewInvoiceRequest {
    Issue {
        sale_id: Uuid,
        recipient_document_id: Option<Uuid>,
        additional_info: Option<String>,
        vehicles: Vec<VehicleInput>,
        confirm_second_note: bool,
    },
    Retry {
        id: Uuid,
        additional_info: Option<String>,
        confirm_second_note: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewVehicle {
    pub role: VehicleRole,
    pub plate: String,
    pub uf: Option<VehicleUf>,
    pub suggested_uf: Option<VehicleUf>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct InvoicePreview {
    pub operation: PreviewOperation,
    pub sale_id: Uuid,
    pub invoice_id: Option<Uuid>,
    pub environment: NfeEnvironment,
    pub series: i32,
    pub expected_number: i64,
    pub buyer_id: Uuid,
    pub buyer_name: String,
    pub recipient: PartnerDocument,
    pub tax_rule_id: Uuid,
    pub tax_rule_name: String,
    pub document: Value,
    pub notes: Vec<String>,
    pub vehicles: Vec<PreviewVehicle>,
    pub document_sha256: String,
}

pub struct PreviewInvoiceResponse {
    pub data: InvoicePreview,
}

pub struct PreviewInvoiceUseCase {
    deps: Arc<IssuingDeps>,
}

struct Previewed {
    operation: PreviewOperation,
    sale_id: Uuid,
    invoice_id: Option<Uuid>,
    expected_number: i64,
    prepared: Prepared,
}

impl PreviewInvoiceUseCase {
    pub fn new(deps: Arc<IssuingDeps>) -> Self {
        Self { deps }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PreviewInvoiceRequest,
    ) -> Result<PreviewInvoiceResponse, UseCaseError> {
        actor.require("invoice:create")?;
        let previewed = match request {
            PreviewInvoiceRequest::Issue {
                sale_id,
                recipient_document_id,
                additional_info,
                vehicles,
                confirm_second_note,
            } => {
                self.issue(
                    actor,
                    sale_id,
                    recipient_document_id,
                    additional_info,
                    vehicles,
                    confirm_second_note,
                )
                .await?
            }
            PreviewInvoiceRequest::Retry {
                id,
                additional_info,
                confirm_second_note,
            } => {
                self.retry(actor, id, additional_info, confirm_second_note)
                    .await?
            }
        };
        let Previewed {
            operation,
            sale_id,
            invoice_id,
            expected_number,
            prepared,
        } = previewed;
        let document = preview_document(&prepared.document);
        let document_sha256 = fingerprint(Fingerprinted {
            company_id: actor.company_id(),
            operation,
            sale_id,
            invoice_id,
            tax_rule_id: prepared.rule.id(),
            document: &document,
        });
        let notes = vec![RULE_NOTE.to_string(), BASES_NOTE.to_string()];
        let keys: Vec<String> = prepared
            .document
            .transport
            .vehicles
            .iter()
            .map(|vehicle| plate_key(&vehicle.plate))
            .collect();
        let suggested = if keys.is_empty() {
            Default::default()
        } else {
            self.deps
                .invoices
                .last_vehicle_ufs(actor.company_id(), &keys)
                .await?
        };
        let vehicles = prepared
            .document
            .transport
            .vehicles
            .iter()
            .map(|vehicle| PreviewVehicle {
                role: vehicle.role,
                plate: vehicle.plate.clone(),
                uf: vehicle.uf.clone(),
                suggested_uf: suggested.get(&plate_key(&vehicle.plate)).cloned(),
            })
            .collect();
        Ok(PreviewInvoiceResponse {
            data: InvoicePreview {
                operation,
                sale_id,
                invoice_id,
                environment: prepared.document.environment,
                series: prepared.document.series,
                expected_number,
                buyer_id: prepared.buyer_id,
                buyer_name: prepared.buyer_name,
                recipient: prepared.recipient,
                tax_rule_id: prepared.rule.id(),
                tax_rule_name: prepared.rule.name().to_string(),
                document,
                notes,
                vehicles,
                document_sha256,
            },
        })
    }

    async fn issue(
        &self,
        actor: &Actor,
        sale_id: Uuid,
        recipient_document_id: Option<Uuid>,
        additional_info: Option<String>,
        vehicles: Vec<VehicleInput>,
        confirm_second_note: bool,
    ) -> Result<Previewed, UseCaseError> {
        let user_info = ADDITIONAL_INFO.optional(additional_info.as_deref())?;
        let typed = typed_vehicles(vehicles)?;
        let deps = self.deps.as_ref();
        let company_id = actor.company_id();
        let now = Utc::now();

        let profile = ready_profile(deps, company_id, now).await?;
        let (series, number) = profile.numbering(profile.environment())?;
        let sale = priced_sale(deps, company_id, sale_id).await?;
        already_invoiced(deps, company_id, sale.id, None).await?;
        second_note_confirmed(deps, company_id, sale.id, confirm_second_note).await?;
        let prepared = prepare(
            deps,
            actor,
            PrepareInput {
                mode: PrepareMode::Preview,
                series,
                number,
                environment: profile.environment(),
                profile,
                sale,
                recipient: RecipientSource::Chosen(recipient_document_id),
                additional_info: user_info,
                stored_version: None,
                vehicles: VehicleSource::Typed(typed),
                now,
            },
        )
        .await?;
        check_plates(&prepared.document.transport.vehicles)?;
        deps.gateway.validate(&prepared.document).await?;
        let expected_number = prepared
            .profile
            .clone()
            .issued_number(prepared.document.environment)?;
        Ok(Previewed {
            operation: PreviewOperation::Issue,
            sale_id,
            invoice_id: None,
            expected_number,
            prepared,
        })
    }

    async fn retry(
        &self,
        actor: &Actor,
        id: Uuid,
        additional_info: Option<String>,
        confirm_second_note: bool,
    ) -> Result<Previewed, UseCaseError> {
        let user_info = ADDITIONAL_INFO.optional(additional_info.as_deref())?;
        let deps = self.deps.as_ref();
        let company_id = actor.company_id();

        let RejectedNote {
            invoice,
            sale_id,
            number,
            series,
            environment,
            stored_info,
        } = rejected_note(deps, company_id, id).await?;
        let additional_info = user_info.or(stored_info);

        let now = Utc::now();
        let profile = ready_profile(deps, company_id, now).await?;
        let sale = priced_sale(deps, company_id, sale_id).await?;
        already_invoiced(deps, company_id, sale_id, Some(invoice.id())).await?;
        second_note_confirmed(deps, company_id, sale_id, confirm_second_note).await?;
        let vehicles = VehicleSource::Stored(stored_vehicles(&invoice));
        let prepared = prepare(
            deps,
            actor,
            PrepareInput {
                mode: PrepareMode::Preview,
                profile,
                sale,
                recipient: RecipientSource::Retried(invoice.recipient_document().cloned()),
                series,
                number,
                environment,
                additional_info,
                stored_version: None,
                vehicles,
                now,
            },
        )
        .await?;
        check_plates(&prepared.document.transport.vehicles)?;
        deps.gateway.validate(&prepared.document).await?;
        Ok(Previewed {
            operation: PreviewOperation::Retry,
            sale_id,
            invoice_id: Some(invoice.id()),
            expected_number: number,
            prepared,
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use shared_kernel::DomainError;
    use shared_kernel::events::ActionPerformed;

    use super::*;
    use crate::application::gateways::fakes::nfe_gateway::{
        Call, FakeNfeGateway, authorized, reply,
    };
    use crate::application::gateways::nfe_gateway::NfeDocument;
    use crate::application::ports::finance_directory::SaleInfo;
    use crate::application::ports::partner_directory::PartnerInfo;
    use crate::application::repositories::fakes::invoice_repository::FakeInvoiceRepository;
    use crate::application::repositories::traits::fiscal_profile_repository::FiscalProfileRepository;
    use crate::application::usecases::fixtures::{
        FARMER_CPF, address, member, owner, partner, profile, sale, tax_rule, without_document,
    };
    use crate::application::usecases::invoice::issue::tests::{
        CARRIER_WITHOUT_DOCUMENT, Options, RECIPIENT_WITHOUT_DOCUMENT, World, buyer, calls_of,
        carrier, ids, outside_note, world, world_with_carrier,
    };
    use crate::application::usecases::invoice::issue::{IssueInvoiceRequest, IssueInvoiceUseCase};
    use crate::application::usecases::invoice::issuing::HOMOLOGATION_RECIPIENT;
    use crate::application::usecases::invoice::retry::{RetryInvoiceRequest, RetryInvoiceUseCase};
    use crate::enterprise::entities::invoice::Invoice;
    use crate::enterprise::value_objects::destination::Destination;
    use crate::enterprise::value_objects::invoice::IssueStatus;

    type Scenario = Box<dyn Fn(Uuid) -> Options>;
    type Change = Box<dyn Fn(&mut NfeDocument)>;

    fn actor(world: &World) -> Actor {
        member(world.company_id, &["invoice:create"])
    }

    async fn preview_issue(world: &World) -> Result<InvoicePreview, UseCaseError> {
        PreviewInvoiceUseCase::new(world.deps.clone())
            .handle(
                &actor(world),
                PreviewInvoiceRequest::Issue {
                    sale_id: world.sale_id,
                    recipient_document_id: None,
                    additional_info: Some("Pedido 123".to_string()),
                    vehicles: Vec::new(),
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

    async fn issue(world: &World, hash: Option<String>) -> Result<Invoice, UseCaseError> {
        IssueInvoiceUseCase::new(world.deps.clone())
            .handle(
                &actor(world),
                IssueInvoiceRequest {
                    sale_id: world.sale_id,
                    recipient_document_id: None,
                    additional_info: Some("Pedido 123".to_string()),
                    document_sha256: hash,
                    vehicles: Vec::new(),
                    confirm_second_note: false,
                },
            )
            .await
            .map(|response| response.data)
    }

    async fn retry(world: &World, id: Uuid, hash: Option<String>) -> Result<Invoice, UseCaseError> {
        RetryInvoiceUseCase::new(world.deps.clone())
            .handle(
                &actor(world),
                RetryInvoiceRequest {
                    id,
                    additional_info: None,
                    document_sha256: hash,
                    confirm_second_note: false,
                },
            )
            .await
            .map(|response| response.data)
    }

    fn failure<T>(result: Result<T, UseCaseError>) -> String {
        match result {
            Ok(_) => panic!("expected a failure"),
            Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                format!("{code}: {message}")
            }
            Err(UseCaseError::Conflict { code, message }) => format!("{code}: {message}"),
            Err(other) => format!("{other:?}"),
        }
    }

    fn next_number(world: &World) -> i64 {
        world
            .profiles
            .stored(world.company_id)
            .unwrap()
            .next_number()
            .unwrap()
    }

    fn signed(world: &World) -> usize {
        calls_of(world, |call| matches!(call, Call::Sign { .. }))
    }

    async fn switch_to(world: &World, environment: NfeEnvironment) {
        let mut stored = world.profiles.stored(world.company_id).unwrap();
        stored.set_environment(environment, Utc::now()).unwrap();
        FiscalProfileRepository::save(
            world.profiles.as_ref(),
            &stored,
            &ActionPerformed::new(
                &owner(world.company_id),
                "fiscal.profile.set_environment",
                "fiscal_profile",
                world.company_id,
            ),
        )
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn an_exhausted_counter_refuses_the_issue_preview_before_the_note_is_built() {
        let ids = ids();
        let mut exhausted = crate::application::usecases::fixtures::ready_profile(ids.0);
        exhausted
            .change(crate::enterprise::entities::fiscal_profile::ProfileData {
                next_number: Some(crate::enterprise::entities::fiscal_profile::EXHAUSTED),
                ..exhausted.data()
            })
            .unwrap();
        let world = world(ids, |_| Options {
            profile: Some(exhausted),
            gateway: FakeNfeGateway::authorizing().refusing("A nota não devia ser montada."),
            ..Options::default()
        });

        assert_eq!(
            failure(preview_issue(&world).await),
            "series_exhausted: A série chegou ao último número. Mude a série no perfil fiscal."
        );
        assert!(world.gateway.calls().is_empty());
    }

    #[tokio::test]
    async fn an_empty_series_refuses_the_issue_preview_but_never_a_retry_of_a_numbered_note() {
        let world = world(ids(), |_| rejecting());
        let rejected = issue(&world, None).await.unwrap();
        assert_eq!(rejected.status(), Some(IssueStatus::Rejected));
        let mut stored = world.profiles.stored(world.company_id).unwrap();
        stored
            .change(crate::enterprise::entities::fiscal_profile::ProfileData {
                series: None,
                ..stored.data()
            })
            .unwrap();
        FiscalProfileRepository::save(
            world.profiles.as_ref(),
            &stored,
            &ActionPerformed::new(
                &owner(world.company_id),
                "fiscal.profile.update",
                "fiscal_profile",
                world.company_id,
            ),
        )
        .await
        .unwrap();

        assert_eq!(
            failure(preview_issue(&world).await),
            "nfe_data_pending: Falta preencher a série da nota fiscal. Preencha no Perfil fiscal."
        );
        let preview = preview_retry(&world, rejected.id()).await.unwrap();
        assert_eq!((preview.series, preview.expected_number), (1, 1));
        assert!(retry(&world, rejected.id(), None).await.is_ok());
    }

    #[tokio::test]
    async fn the_preview_answers_the_note_and_only_asks_the_engine_whether_it_builds() {
        let world = world(ids(), |_| Options::default());

        let preview = preview_issue(&world).await.unwrap();

        assert_eq!(world.gateway.calls(), vec![Call::Validate]);
        assert!(world.invoices.all().is_empty());
        assert!(world.invoices.actions().is_empty());
        assert!(world.tax_profiles.actions().is_empty());
        assert_eq!(next_number(&world), 1);
        assert_eq!(preview.operation, PreviewOperation::Issue);
        assert_eq!(preview.invoice_id, None);
        assert_eq!(preview.environment, NfeEnvironment::Homologation);
        assert_eq!(preview.expected_number, 1);
        assert_eq!(preview.buyer_name, "João da Silva");
        assert_eq!(preview.notes, [RULE_NOTE, BASES_NOTE]);
        assert_eq!(preview.document_sha256.len(), 64);
        let document = &preview.document;
        assert!(document.get("number").is_none());
        assert!(document.get("issued_at").is_none());
        assert_eq!(document["recipient"]["name"], HOMOLOGATION_RECIPIENT);
        assert_eq!(document["recipient"]["document"], FARMER_CPF);
        assert_eq!(document["items"][0]["cfop"], "5101");
        assert_eq!(document["items"][0]["quantity_grams"], 30_000_000);
        assert_eq!(document["items"][0]["unit_price"], 217);
        assert_eq!(document["items"][0]["unit_price_decimal"], "2.1666666667");
        assert_eq!(document["payment_means"], "15");
        assert_eq!(document["items"][0]["value"], 6_500_000);
        assert_eq!(document["installments"][0]["amount"], 6_500_000);
        assert_eq!(document["installments"][0]["due_on"], "2026-11-10");
        assert_eq!(document["transport"]["mode"], "no_freight");
        assert_eq!(document["total"], 6_500_000);
        assert!(
            document["additional_info"]
                .as_str()
                .unwrap()
                .ends_with("Pedido 123")
        );
    }

    #[tokio::test]
    async fn the_rule_note_is_the_only_note_now_that_plates_go_on_the_note() {
        let (company_id, sale_id, buyer_id, product_id) = ids();
        let world = world((company_id, sale_id, buyer_id, product_id), |_| Options {
            sale: Some(SaleInfo {
                ticket_id: Some(Uuid::now_v7()),
                ..sale(sale_id, buyer_id, product_id)
            }),
            ..Options::default()
        });

        let preview = preview_issue(&world).await.unwrap();

        assert_eq!(preview.notes, [RULE_NOTE, BASES_NOTE]);
    }

    #[tokio::test]
    async fn without_the_system_profiles_the_preview_writes_none_and_answers_the_missing_rule() {
        let world = world(ids(), |_| Options {
            without_system_profiles: true,
            ..Options::default()
        });

        let previewed = failure(preview_issue(&world).await);

        assert!(world.tax_profiles.all().is_empty());
        assert!(world.tax_profiles.actions().is_empty());
        assert_eq!(world.gateway.calls(), vec![]);
        assert!(previewed.starts_with("tax_rule_missing: "), "{previewed}");
        assert_eq!(previewed, failure(issue(&world, None).await));
    }

    #[tokio::test]
    async fn each_failing_check_is_the_issue_s_own_code_and_message() {
        let (company_id, sale_id, buyer_id, product_id) = ids();
        let scenarios: Vec<(&str, Scenario)> = vec![
            (
                "fiscal_profile_incomplete",
                Box::new(move |_| Options {
                    profile: Some(profile(company_id)),
                    ..Options::default()
                }),
            ),
            (
                "sale_not_priced",
                Box::new(move |_| Options {
                    sale: Some(SaleInfo {
                        status: "pending".to_string(),
                        ..sale(sale_id, buyer_id, product_id)
                    }),
                    ..Options::default()
                }),
            ),
            (
                "recipient_incomplete",
                Box::new(move |_| Options {
                    buyer: Some(PartnerInfo {
                        address: None,
                        ..partner(buyer_id, "João da Silva", FARMER_CPF, None, "PR")
                    }),
                    ..Options::default()
                }),
            ),
            (
                "product_without_ncm",
                Box::new(|_| Options {
                    with_product_tax: false,
                    ..Options::default()
                }),
            ),
            (
                "tax_rule_missing",
                Box::new(move |producer| Options {
                    rules: vec![tax_rule(
                        company_id,
                        producer,
                        Destination::OutOfState,
                        None,
                        "6101",
                    )],
                    ..Options::default()
                }),
            ),
            (
                "nfe_data_pending",
                Box::new(|_| Options {
                    gateway: FakeNfeGateway::authorizing().refusing("Os impostos ainda não."),
                    ..Options::default()
                }),
            ),
        ];

        for (code, options) in scenarios {
            let world = world((company_id, sale_id, buyer_id, product_id), |producer| {
                options(producer.id())
            });

            let previewed = failure(preview_issue(&world).await);
            let issued = failure(issue(&world, None).await);

            assert!(previewed.starts_with(&format!("{code}: ")), "{previewed}");
            assert_eq!(previewed, issued, "{code}");
            assert!(world.invoices.all().is_empty(), "{code}");
            assert_eq!(next_number(&world), 1, "{code}");
        }
    }

    #[tokio::test]
    async fn a_recipient_or_carrier_without_a_document_is_refused_by_the_preview_like_by_the_issue()
    {
        let ids = ids();
        let recipient = world_with_carrier(
            ids,
            without_document(buyer(ids.2)),
            without_document(carrier(Uuid::now_v7())),
        );
        let carrier_only =
            world_with_carrier(ids, buyer(ids.2), without_document(carrier(Uuid::now_v7())));

        for (world, expected) in [
            (
                recipient,
                format!("recipient_incomplete: {RECIPIENT_WITHOUT_DOCUMENT}"),
            ),
            (
                carrier_only,
                format!("carrier_incomplete: {CARRIER_WITHOUT_DOCUMENT}"),
            ),
        ] {
            let previewed = failure(preview_issue(&world).await);

            assert_eq!(previewed, expected);
            assert_eq!(previewed, failure(issue(&world, None).await));
            assert_eq!(world.gateway.calls(), vec![]);
            assert!(world.invoices.all().is_empty());
            assert!(world.tax_profiles.actions().is_empty());
            assert_eq!(next_number(&world), 1);
        }
    }

    #[tokio::test]
    async fn the_retry_preview_of_a_rejected_note_is_refused_once_the_recipient_lost_his_document()
    {
        let ids = ids();
        let world = world(ids, |_| Options {
            gateway: FakeNfeGateway::default().transmitting(reply(
                IssueStatus::Rejected,
                "539",
                None,
            )),
            ..Options::default()
        });
        let rejected = issue(&world, None).await.unwrap();
        let calls = world.gateway.calls().len();
        world
            .partners
            .replace(world.company_id, without_document(buyer(ids.2)));

        let previewed = failure(preview_retry(&world, rejected.id()).await);

        assert_eq!(
            previewed,
            format!("recipient_incomplete: {RECIPIENT_WITHOUT_DOCUMENT}")
        );
        assert_eq!(world.gateway.calls().len(), calls);
        assert_eq!(
            world.invoices.stored(rejected.id()).unwrap().status(),
            Some(IssueStatus::Rejected)
        );
    }

    #[tokio::test]
    async fn a_sale_already_invoiced_is_refused_by_the_preview_like_by_the_issue() {
        let world = world(ids(), |_| Options::default());
        issue(&world, None).await.unwrap();

        let previewed = failure(preview_issue(&world).await);

        assert!(previewed.starts_with("sale_already_invoiced: "));
        assert_eq!(previewed, failure(issue(&world, None).await));
    }

    #[tokio::test]
    async fn a_second_note_not_confirmed_is_refused_by_the_preview_like_by_the_issue() {
        let ids = ids();
        let world = world(ids, |_| Options {
            invoices: FakeInvoiceRepository::with(vec![outside_note(ids.0, 1, "1203", ids.1)]),
            ..Options::default()
        });

        let previewed = failure(preview_issue(&world).await);

        assert!(previewed.starts_with("sale_has_outside_note: "));
        assert_eq!(previewed, failure(issue(&world, None).await));
    }

    #[tokio::test]
    async fn a_second_note_not_confirmed_is_refused_by_the_retry_s_preview_like_by_the_retry() {
        let world = world(ids(), |_| rejecting());
        let rejected = issue(&world, None).await.unwrap();
        world.link_outside_note("1203").await;

        let previewed = failure(preview_retry(&world, rejected.id()).await);

        assert!(previewed.starts_with("sale_has_outside_note: "));
        assert_eq!(previewed, failure(retry(&world, rejected.id(), None).await));
    }

    #[tokio::test]
    async fn the_issue_with_the_preview_s_hash_issues_the_previewed_note() {
        let world = world(ids(), |_| Options::default());
        let first = preview_issue(&world).await.unwrap();
        let second = preview_issue(&world).await.unwrap();
        assert_eq!(first.document_sha256, second.document_sha256);

        let note = issue(&world, Some(first.document_sha256)).await.unwrap();

        assert_eq!(note.status(), Some(IssueStatus::Authorized));
        assert_eq!(note.number(), "1");
        assert_eq!(signed(&world), 1);
    }

    #[tokio::test]
    async fn a_note_changed_after_its_preview_is_refused_with_no_number_taken_nor_sefaz_asked() {
        let world = world(ids(), |_| Options::default());
        let preview = preview_issue(&world).await.unwrap();
        switch_to(&world, NfeEnvironment::Production).await;

        let changed = issue(&world, Some(preview.document_sha256.clone())).await;
        let other = issue(&world, Some("0".repeat(64))).await;

        for result in [changed, other] {
            match result {
                Err(UseCaseError::Conflict { code, message }) => {
                    assert_eq!(code, "invoice_preview_changed");
                    assert_eq!(
                        message,
                        "A nota mudou depois da prévia. Gere uma nova prévia."
                    );
                }
                other => panic!("expected the conflict, got {:?}", other.map(|_| ())),
            }
        }
        assert_eq!(next_number(&world), 1);
        assert!(world.invoices.all().is_empty());
        assert_eq!(signed(&world), 0);
        let fresh = preview_issue(&world).await.unwrap();
        assert_ne!(fresh.document_sha256, preview.document_sha256);
        assert_eq!(fresh.environment, NfeEnvironment::Production);
        assert!(issue(&world, Some(fresh.document_sha256)).await.is_ok());
    }

    #[tokio::test]
    async fn a_hash_that_is_not_64_lowercase_hex_characters_is_invalid() {
        let world = world(ids(), |_| Options::default());
        for hash in [
            String::new(),
            "A".repeat(64),
            "0".repeat(63),
            "0".repeat(65),
            "g".repeat(64),
        ] {
            match issue(&world, Some(hash.clone())).await {
                Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) => {
                    assert_eq!(field, "document_sha256", "{hash}");
                }
                other => panic!("{hash}: {:?}", other.map(|_| ())),
            }
        }
        assert_eq!(world.gateway.calls(), vec![]);
    }

    fn rejecting() -> Options {
        Options {
            gateway: FakeNfeGateway::default()
                .transmitting(reply(IssueStatus::Rejected, "539", None))
                .transmitting(authorized()),
            ..Options::default()
        }
    }

    #[tokio::test]
    async fn the_retry_preview_keeps_the_note_s_number_series_environment_and_text() {
        let world = world(ids(), |_| rejecting());
        let rejected = issue(&world, None).await.unwrap();
        assert_eq!(rejected.status(), Some(IssueStatus::Rejected));
        switch_to(&world, NfeEnvironment::Production).await;
        let calls = world.gateway.calls().len();

        let preview = preview_retry(&world, rejected.id()).await.unwrap();

        assert_eq!(&world.gateway.calls()[calls..], &[Call::Validate]);
        assert_eq!(preview.operation, PreviewOperation::Retry);
        assert_eq!(preview.invoice_id, Some(rejected.id()));
        assert_eq!(preview.expected_number, 1);
        assert_eq!(preview.series, 1);
        assert_eq!(preview.environment, NfeEnvironment::Homologation);
        assert_eq!(
            preview.document["recipient"]["name"],
            HOMOLOGATION_RECIPIENT
        );
        assert!(
            preview.document["additional_info"]
                .as_str()
                .unwrap()
                .ends_with("Pedido 123")
        );
        assert_eq!(
            world.invoices.stored(rejected.id()).unwrap().status(),
            Some(IssueStatus::Rejected)
        );

        let sent = retry(&world, rejected.id(), Some(preview.document_sha256))
            .await
            .unwrap();
        assert_eq!(sent.status(), Some(IssueStatus::Authorized));
    }

    #[tokio::test]
    async fn a_retry_with_a_stale_hash_is_refused_before_the_note_changes() {
        let world = world(ids(), |_| rejecting());
        let rejected = issue(&world, None).await.unwrap();
        let signed_before = signed(&world);
        let actions = world.invoices.actions().len();

        let stale = retry(&world, rejected.id(), Some("f".repeat(64))).await;

        assert!(failure(stale).starts_with("invoice_preview_changed: "));
        assert_eq!(
            world.invoices.stored(rejected.id()).unwrap().status(),
            Some(IssueStatus::Rejected)
        );
        assert_eq!(world.invoices.actions().len(), actions);
        assert_eq!(signed(&world), signed_before);
    }

    #[tokio::test]
    async fn the_retry_preview_of_a_note_that_is_not_rejected_is_the_retry_s_refusal() {
        let world = world(ids(), |_| Options::default());
        let authorized = issue(&world, None).await.unwrap();

        let previewed = failure(preview_retry(&world, authorized.id()).await);

        assert!(previewed.starts_with("invoice_not_rejected: "));
        assert_eq!(
            previewed,
            failure(retry(&world, authorized.id(), None).await)
        );
        assert!(matches!(
            preview_retry(&world, Uuid::now_v7()).await,
            Err(UseCaseError::NotFound("invoice"))
        ));
    }

    #[tokio::test]
    async fn the_preview_needs_invoice_create() {
        let world = world(ids(), |_| Options::default());
        let result = PreviewInvoiceUseCase::new(world.deps.clone())
            .handle(
                &member(world.company_id, &["invoice:read", "invoice:update"]),
                PreviewInvoiceRequest::Issue {
                    sale_id: world.sale_id,
                    recipient_document_id: None,
                    additional_info: None,
                    vehicles: Vec::new(),
                    confirm_second_note: false,
                },
            )
            .await;
        assert!(matches!(result, Err(UseCaseError::Forbidden(_))));
        assert_eq!(world.gateway.calls(), vec![]);
    }

    fn hash_of(company_id: Uuid, rule: Uuid, document: &NfeDocument) -> String {
        fingerprint(Fingerprinted {
            company_id,
            operation: PreviewOperation::Issue,
            sale_id: Uuid::nil(),
            invoice_id: None,
            tax_rule_id: rule,
            document: &preview_document(document),
        })
    }

    #[tokio::test]
    async fn the_hash_ignores_the_number_and_the_time_and_follows_everything_sent_to_sefaz() {
        let world = world(ids(), |_| Options::default());
        preview_issue(&world).await.unwrap();
        let base = world.gateway.documents().remove(0);
        let (company, rule) = (world.company_id, Uuid::now_v7());
        let reference = hash_of(company, rule, &base);

        let mut renumbered = base.clone();
        renumbered.number = 99;
        renumbered.issued_at = Utc::now() + chrono::TimeDelta::hours(3);
        assert_eq!(hash_of(company, rule, &renumbered), reference);

        let changes: Vec<(&str, Change)> = vec![
            ("quantity", Box::new(|d| d.items[0].quantity_grams += 1_000)),
            ("price", Box::new(|d| d.items[0].unit_price += 1)),
            (
                "exact price",
                Box::new(|d| d.items[0].unit_price_decimal = "2.1666666668".to_string()),
            ),
            (
                "payment means",
                Box::new(|d| {
                    d.payment_means =
                        crate::enterprise::value_objects::payment_means::PaymentMeans::Cash;
                }),
            ),
            ("value", Box::new(|d| d.items[0].value += 1)),
            (
                "installment",
                Box::new(|d| {
                    d.installments
                        .push(crate::application::gateways::nfe_gateway::NfeInstallment {
                            number: "002".to_string(),
                            due_on: chrono::NaiveDate::from_ymd_opt(2026, 12, 10).unwrap(),
                            amount: 1,
                        })
                }),
            ),
            (
                "buyer address",
                Box::new(|d| d.recipient.party.address = address("SC")),
            ),
            ("cfop", Box::new(|d| d.items[0].cfop = "6101".to_string())),
            ("ncm", Box::new(|d| d.items[0].ncm = "12019000".to_string())),
            (
                "legal name",
                Box::new(|d| d.emitter.legal_name.push_str(" ME")),
            ),
            (
                "environment",
                Box::new(|d| d.environment = NfeEnvironment::Production),
            ),
            (
                "recipient name",
                Box::new(|d| d.recipient.party.name = "João da Silva".to_string()),
            ),
            (
                "additional info",
                Box::new(|d| d.additional_info = Some("Outro texto".to_string())),
            ),
        ];
        for (what, change) in changes {
            let mut changed = base.clone();
            change(&mut changed);
            assert_ne!(hash_of(company, rule, &changed), reference, "{what}");
        }
        assert_ne!(hash_of(Uuid::now_v7(), rule, &base), reference, "company");
        assert_ne!(hash_of(company, Uuid::now_v7(), &base), reference, "rule");
    }
}
