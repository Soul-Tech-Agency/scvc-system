use std::sync::Arc;

use chrono::Utc;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::issuing::{
    Fingerprinted, IssuingDeps, PREVIEW_CHANGED, PrepareInput, PrepareMode, PreviewOperation,
    ReadSale, RecipientSource, VehicleInput, VehicleSource, already_invoiced, check_plates,
    note_vehicles, prepare, preview_document, priced_sale, read_fingerprint, ready_profile,
    registered_action, sale_conflict, sale_unchanged, same_as_preview, second_note_confirmed,
    sign_and_send_detached, today, typed_vehicles,
};
use crate::application::repositories::traits::invoice_repository::{
    ACTIVE_SALE_CONFLICT, RULE_CHANGED_CONFLICT,
};
use crate::enterprise::entities::invoice::{Invoice, IssuedDraft};
use crate::enterprise::value_objects::text::ADDITIONAL_INFO;

const ATTEMPTS: usize = 3;

pub struct IssueInvoiceRequest {
    pub sale_id: Uuid,
    /// Which of the buyer's documents the note goes to, only needed when he has several.
    pub recipient_document_id: Option<Uuid>,
    pub additional_info: Option<String>,
    pub document_sha256: Option<String>,
    pub vehicles: Vec<VehicleInput>,
    /// The sale already has a note issued outside the system, and another is wanted.
    pub confirm_second_note: bool,
}

pub struct IssueInvoiceResponse {
    pub data: Invoice,
}

pub struct IssueInvoiceUseCase {
    deps: Arc<IssuingDeps>,
}

impl IssueInvoiceUseCase {
    pub fn new(deps: Arc<IssuingDeps>) -> Self {
        Self { deps }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: IssueInvoiceRequest,
    ) -> Result<IssueInvoiceResponse, UseCaseError> {
        actor.require("invoice:create")?;
        let user_info = ADDITIONAL_INFO.optional(request.additional_info.as_deref())?;
        let expected = read_fingerprint(request.document_sha256)?;
        let typed = typed_vehicles(request.vehicles)?;
        let deps = self.deps.as_ref();
        let company_id = actor.company_id();
        let now = Utc::now();

        let profile = ready_profile(deps, company_id, now).await?;
        let (series, number) = profile.numbering(profile.environment())?;
        let sale = priced_sale(deps, company_id, request.sale_id).await?;
        already_invoiced(deps, company_id, sale.id, None).await?;
        second_note_confirmed(deps, company_id, sale.id, request.confirm_second_note).await?;
        let total = sale.value;
        let sale_read = sale.clone();
        let mut prepared = prepare(
            deps,
            actor,
            PrepareInput {
                mode: PrepareMode::Issue,
                series,
                number,
                environment: profile.environment(),
                profile,
                sale,
                recipient: RecipientSource::Chosen(request.recipient_document_id),
                additional_info: user_info.clone(),
                stored_version: None,
                vehicles: VehicleSource::Typed(typed),
                now,
            },
        )
        .await?;
        check_plates(&prepared.document.transport.vehicles)?;
        deps.gateway.validate(&prepared.document).await?;
        let vehicles = note_vehicles(&prepared.document.transport.vehicles)?;
        same_as_preview(
            expected.as_deref(),
            Fingerprinted {
                company_id,
                operation: PreviewOperation::Issue,
                sale_id: request.sale_id,
                invoice_id: None,
                tax_rule_id: prepared.rule.id(),
                document: &preview_document(&prepared.document),
            },
        )?;

        let rule_version_id = prepared
            .rule
            .version()
            .map(|version| version.id())
            .ok_or(UseCaseError::NotFound("tax_rule_version"))?;
        let mut attempt = 1;
        loop {
            sale_unchanged(deps, company_id, &sale_read).await?;
            let number = prepared
                .profile
                .clone()
                .issued_number(prepared.document.environment)?;
            prepared.document.number = number;
            let invoice = Invoice::issued(IssuedDraft {
                company_id,
                number,
                series: prepared.document.series,
                issuer_document: prepared.issuer_document.clone(),
                issuer_name: prepared.profile.legal_name().to_string(),
                recipient_document: prepared.recipient.document.clone(),
                issued_on: today(now),
                total,
                sale_id: request.sale_id,
                environment: prepared.document.environment,
                tax_rule_id: prepared.rule.id(),
                additional_info: user_info.clone(),
            })?
            .with_vehicles(vehicles.clone())
            .with_rule_version(rule_version_id, prepared.rule.revision());
            let action = registered_action(actor, "fiscal.invoice.issue", &invoice);
            match deps
                .invoices
                .register_issued(&invoice, number, &action)
                .await
            {
                Ok(()) => {
                    let data = sign_and_send_detached(
                        &self.deps,
                        actor,
                        "fiscal.invoice.issue",
                        invoice,
                        ReadSale::from(&sale_read),
                        prepared.profile,
                        prepared.document,
                    )
                    .await?;
                    return Ok(IssueInvoiceResponse { data });
                }
                Err(RepositoryError::Conflict(name))
                    if name != ACTIVE_SALE_CONFLICT && name != RULE_CHANGED_CONFLICT =>
                {
                    prepared.profile = ready_profile(deps, company_id, now).await?;
                    if prepared.profile.series() != Some(prepared.document.series) {
                        return Err(UseCaseError::Conflict {
                            code: "invoice_preview_changed",
                            message: PREVIEW_CHANGED.to_string(),
                        });
                    }
                    if attempt >= ATTEMPTS {
                        return Err(RepositoryError::Conflict(name).into());
                    }
                    attempt += 1;
                }
                Err(error) => return Err(sale_conflict(error)),
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use serde_json::json;
    use shared_kernel::DomainError;
    use shared_kernel::events::ActionPerformed;
    use shared_kernel::value_objects::Address;

    use super::*;
    use crate::application::gateways::fakes::certificate_cipher::FakeCertificateCipher;
    use crate::application::gateways::fakes::nfe_gateway::{Call, FakeNfeGateway, reply};
    use crate::application::gateways::nfe_gateway::FreightMode;
    use crate::application::ports::fakes::company_directory::FakeCompanyDirectory;
    use crate::application::ports::fakes::finance_directory::FakeFinanceDirectory;
    use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
    use crate::application::ports::fakes::product_catalog::FakeProductCatalog;
    use crate::application::ports::fakes::ticket_directory::FakeTicketDirectory;
    use crate::application::ports::finance_directory::{FreightInfo, FreightTerms, SaleInfo};
    use crate::application::ports::partner_directory::PartnerInfo;
    use crate::application::repositories::fakes::customer_tax_profile_repository::FakeCustomerTaxProfileRepository;
    use crate::application::repositories::fakes::fiscal_profile_repository::FakeFiscalProfileRepository;
    use crate::application::repositories::fakes::invoice_repository::FakeInvoiceRepository;
    use crate::application::repositories::fakes::partner_tax_profile_repository::FakePartnerTaxProfileRepository;
    use crate::application::repositories::fakes::product_tax_repository::FakeProductTaxRepository;
    use crate::application::repositories::fakes::tax_rule_repository::FakeTaxRuleRepository;
    use crate::application::repositories::traits::invoice_repository::InvoiceRepository;
    use crate::application::usecases::fixtures::{
        BUYER_CNPJ, COMPANY_CNPJ, FARMER_CPF, certificate, member, partner, product_tax, profile,
        ready_profile, received_data, sale, tax_profile, tax_rule, taxes, without_document,
    };
    use crate::application::usecases::invoice::issuing::HOMOLOGATION_RECIPIENT;
    use crate::application::usecases::invoice::retry::{RetryInvoiceRequest, RetryInvoiceUseCase};
    use crate::enterprise::entities::customer_tax_profile::CustomerTaxProfile;
    use crate::enterprise::entities::fiscal_profile::FiscalProfile;
    use crate::enterprise::entities::invoice::ReceivedData;
    use crate::enterprise::entities::partner_tax_profile::PartnerTaxProfile;
    use crate::enterprise::entities::tax_rule::{
        TaxRule, TaxRuleRecord, TaxRuleVersion, TaxRuleVersionRecord, VersionData,
    };
    use crate::enterprise::value_objects::destination::Destination;
    use crate::enterprise::value_objects::invoice::{FileKind, InvoiceOperation, IssueStatus};
    use crate::enterprise::value_objects::nfe_environment::NfeEnvironment;
    use crate::enterprise::value_objects::payment_means::PaymentMeans;
    use crate::enterprise::value_objects::system_tax_profile::SystemTaxProfile;

    pub struct World {
        pub company_id: Uuid,
        pub sale_id: Uuid,
        pub profiles: Arc<FakeFiscalProfileRepository>,
        pub invoices: Arc<FakeInvoiceRepository>,
        pub gateway: Arc<FakeNfeGateway>,
        pub tax_profiles: Arc<FakeCustomerTaxProfileRepository>,
        pub partners: Arc<FakePartnerDirectory>,
        pub finance: Arc<FakeFinanceDirectory>,
        pub deps: Arc<IssuingDeps>,
    }

    pub struct Options {
        pub profile: Option<FiscalProfile>,
        pub sale: Option<SaleInfo>,
        pub buyer: Option<PartnerInfo>,
        pub partners: Vec<PartnerInfo>,
        pub rules: Vec<TaxRule>,
        pub set: Vec<PartnerTaxProfile>,
        pub extra_profiles: Vec<CustomerTaxProfile>,
        pub with_product_tax: bool,
        pub without_system_profiles: bool,
        pub invoices: FakeInvoiceRepository,
        pub gateway: FakeNfeGateway,
        pub company_document: &'static str,
        pub tickets: FakeTicketDirectory,
    }

    impl Default for Options {
        fn default() -> Self {
            Self {
                profile: None,
                sale: None,
                buyer: None,
                partners: Vec::new(),
                rules: Vec::new(),
                set: Vec::new(),
                extra_profiles: Vec::new(),
                with_product_tax: true,
                without_system_profiles: false,
                invoices: FakeInvoiceRepository::default(),
                gateway: FakeNfeGateway::authorizing(),
                company_document: COMPANY_CNPJ,
                tickets: FakeTicketDirectory::default(),
            }
        }
    }

    pub fn ids() -> (Uuid, Uuid, Uuid, Uuid) {
        (
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
        )
    }

    pub fn world(
        (company_id, sale_id, buyer_id, product_id): (Uuid, Uuid, Uuid, Uuid),
        options: impl FnOnce(&CustomerTaxProfile) -> Options,
    ) -> World {
        let producer = CustomerTaxProfile::system(company_id, SystemTaxProfile::RuralProducer);
        let options = options(&producer);
        let mut tax_profiles = if options.without_system_profiles {
            Vec::new()
        } else {
            vec![
                producer.clone(),
                CustomerTaxProfile::system(company_id, SystemTaxProfile::Taxpayer),
                CustomerTaxProfile::system(company_id, SystemTaxProfile::NonTaxpayer),
            ]
        };
        tax_profiles.extend(options.extra_profiles);
        let tax_profiles = Arc::new(FakeCustomerTaxProfileRepository::with(tax_profiles));
        let rules = if options.rules.is_empty() {
            vec![tax_rule(
                company_id,
                producer.id(),
                Destination::InState,
                None,
                "5101",
            )]
        } else {
            options.rules
        };
        let profiles = Arc::new(FakeFiscalProfileRepository::with(vec![
            options.profile.unwrap_or_else(|| ready_profile(company_id)),
        ]));
        let invoices = Arc::new(options.invoices);
        invoices.numbering(profiles.clone());
        let gateway = Arc::new(options.gateway);
        let product_taxes = if options.with_product_tax {
            vec![product_tax(company_id, product_id)]
        } else {
            vec![]
        };
        let partners = Arc::new(options.partners.into_iter().fold(
            FakePartnerDirectory::default().with(
                company_id,
                options.buyer.unwrap_or_else(|| {
                    partner(
                        buyer_id,
                        "João da Silva",
                        FARMER_CPF,
                        Some("9012345678"),
                        "PR",
                    )
                }),
            ),
            |directory, extra| directory.with(company_id, extra),
        ));
        let finance = Arc::new(
            FakeFinanceDirectory::default().with_sale(
                company_id,
                options
                    .sale
                    .unwrap_or_else(|| sale(sale_id, buyer_id, product_id)),
            ),
        );
        let deps = Arc::new(IssuingDeps {
            profiles: profiles.clone(),
            invoices: invoices.clone(),
            product_taxes: Arc::new(FakeProductTaxRepository::with(product_taxes)),
            tax_profiles: tax_profiles.clone(),
            partner_tax_profiles: Arc::new(FakePartnerTaxProfileRepository::with(options.set)),
            tax_rules: Arc::new(FakeTaxRuleRepository::with(rules)),
            finance: finance.clone(),
            partners: partners.clone(),
            catalog: Arc::new(FakeProductCatalog::default().with(
                company_id,
                product_id,
                "Milho em grão",
            )),
            tickets: Arc::new(options.tickets),
            companies: Arc::new(
                FakeCompanyDirectory::default().with(company_id, options.company_document),
            ),
            gateway: gateway.clone(),
            cipher: Arc::new(FakeCertificateCipher),
        });
        World {
            company_id,
            sale_id,
            profiles,
            invoices,
            gateway,
            tax_profiles,
            partners,
            finance,
            deps,
        }
    }

    fn actor(company_id: Uuid) -> Actor {
        member(company_id, &["invoice:create"])
    }

    pub fn outside_note(company_id: Uuid, seed: u64, number: &str, sale_id: Uuid) -> Invoice {
        let data = ReceivedData {
            number: number.to_string(),
            ..received_data(seed)
        };
        Invoice::received(company_id, data, Some(InvoiceOperation::Sale(sale_id))).unwrap()
    }

    impl World {
        pub async fn link_outside_note(&self, number: &str) {
            let note = outside_note(self.company_id, 1, number, self.sale_id);
            let action = ActionPerformed::new(
                &actor(self.company_id),
                "fiscal.invoice.attach",
                "invoice",
                note.id(),
            );
            self.invoices
                .register_received(&note, &[], &action, None)
                .await
                .unwrap();
        }

        async fn issue(&self) -> Result<Invoice, UseCaseError> {
            self.issue_confirming(false).await
        }

        async fn issue_confirming(
            &self,
            confirm_second_note: bool,
        ) -> Result<Invoice, UseCaseError> {
            IssueInvoiceUseCase::new(self.deps.clone())
                .handle(
                    &actor(self.company_id),
                    IssueInvoiceRequest {
                        sale_id: self.sale_id,
                        recipient_document_id: None,
                        additional_info: Some("Pedido 123".to_string()),
                        document_sha256: None,
                        vehicles: Vec::new(),
                        confirm_second_note,
                    },
                )
                .await
                .map(|response| response.data)
        }
    }

    pub async fn settled(world: &World, id: Uuid, status: IssueStatus) -> Invoice {
        for _ in 0..1_000 {
            match world.invoices.stored(id) {
                Some(stored) if stored.status() == Some(status) => return stored,
                _ => tokio::task::yield_now().await,
            }
        }
        panic!("the note never reached {status:?}")
    }

    pub async fn dropped_after<F, T>(steps: usize, work: F)
    where
        F: std::future::Future<Output = T>,
    {
        let mut work = std::pin::pin!(work);
        let mut context = std::task::Context::from_waker(std::task::Waker::noop());
        for _ in 0..steps {
            if work.as_mut().poll(&mut context).is_ready() {
                return;
            }
            tokio::task::yield_now().await;
        }
    }

    pub fn calls_of(world: &World, wanted: impl Fn(&Call) -> bool) -> usize {
        world
            .gateway
            .calls()
            .iter()
            .filter(|call| wanted(call))
            .count()
    }

    pub async fn quiesce() {
        for _ in 0..100 {
            tokio::task::yield_now().await;
        }
    }

    #[tokio::test]
    async fn an_issue_whose_caller_went_away_still_saves_what_sefaz_answered() {
        let world = world(ids(), |_| Options::default());
        let hold = world.gateway.hold_next_transmission();

        tokio::select! {
            _ = world.issue() => panic!("the issue ended before SEFAZ answered"),
            () = hold.asked() => {}
        }
        hold.answer();

        let id = world.invoices.all()[0].id();
        settled(&world, id, IssueStatus::Authorized).await;
        let kinds = world.invoices.file_kinds(id);
        assert!(kinds.contains(&FileKind::AuthorizedXml));
        assert!(kinds.contains(&FileKind::Danfe));
        let actions = world.invoices.actions();
        let action = actions.last().unwrap();
        assert_eq!(action.action, "fiscal.invoice.issue");
        assert_eq!(
            action.after.as_ref().unwrap()["issue"]["status"],
            "authorized"
        );
    }

    #[tokio::test]
    async fn an_issue_dropped_at_any_step_leaves_nothing_or_a_whole_authorized_note() {
        let mut registered = 0;
        for steps in 1..=10 {
            let world = world(ids(), |_| Options {
                gateway: FakeNfeGateway::authorizing().yielding(),
                ..Options::default()
            });

            dropped_after(steps, world.issue()).await;
            quiesce().await;

            let next_number = world
                .profiles
                .stored(world.company_id)
                .unwrap()
                .next_number();
            match world.invoices.all().first() {
                None => {
                    assert_eq!(next_number, Some(1), "dropped after {steps} steps");
                    assert!(world.invoices.actions().is_empty());
                    assert_eq!(
                        calls_of(&world, |call| matches!(call, Call::Sign { .. })),
                        0
                    );
                }
                Some(note) => {
                    registered += 1;
                    assert_eq!(
                        note.status(),
                        Some(IssueStatus::Authorized),
                        "dropped after {steps} steps"
                    );
                    assert_eq!(next_number, Some(2));
                    assert_eq!(
                        world.invoices.file_kinds(note.id()),
                        [
                            FileKind::AuthorizedXml,
                            FileKind::Danfe,
                            FileKind::SignedXml
                        ]
                    );
                    assert_eq!(world.invoices.actions().len(), 3);
                    assert_eq!(
                        calls_of(&world, |call| matches!(call, Call::Sign { .. })),
                        1
                    );
                    assert_eq!(calls_of(&world, |call| matches!(call, Call::Transmit)), 1);
                }
            }
        }
        assert!(registered > 0);
    }

    #[tokio::test]
    async fn while_a_dropped_issue_is_still_with_sefaz_the_sale_is_not_issued_again() {
        let world = world(ids(), |_| Options::default());
        let hold = world.gateway.hold_next_transmission();
        tokio::select! {
            _ = world.issue() => panic!("the issue ended before SEFAZ answered"),
            () = hold.asked() => {}
        }
        let taken = world
            .profiles
            .stored(world.company_id)
            .unwrap()
            .next_number();

        let again = world.issue().await;

        assert_eq!(rule_code(again), "sale_already_invoiced");
        assert_eq!(taken, Some(2));
        hold.answer();
        let id = world.invoices.all()[0].id();
        settled(&world, id, IssueStatus::Authorized).await;
        assert_eq!(world.invoices.all().len(), 1);
        assert_eq!(
            world
                .profiles
                .stored(world.company_id)
                .unwrap()
                .next_number(),
            Some(2)
        );
        assert_eq!(
            calls_of(&world, |call| matches!(call, Call::Sign { .. })),
            1
        );
        assert_eq!(calls_of(&world, |call| matches!(call, Call::Transmit)), 1);
    }

    #[tokio::test]
    async fn a_dropped_issue_whose_sefaz_answer_is_a_rejection_saves_the_rejection() {
        let world = world(ids(), |_| Options {
            gateway: FakeNfeGateway::default().transmitting(reply(
                IssueStatus::Rejected,
                "539",
                None,
            )),
            ..Options::default()
        });
        let hold = world.gateway.hold_next_transmission();
        tokio::select! {
            _ = world.issue() => panic!("the issue ended before SEFAZ answered"),
            () = hold.asked() => {}
        }
        hold.answer();

        let id = world.invoices.all()[0].id();
        let rejected = settled(&world, id, IssueStatus::Rejected).await;

        let answers = &rejected.issue().unwrap().answers;
        assert_eq!(answers.len(), 1);
        assert_eq!(answers[0].code, "539");
        assert_eq!(world.invoices.file_kinds(id), [FileKind::SignedXml]);
        let actions = world.invoices.actions();
        assert_eq!(
            actions.last().unwrap().after.as_ref().unwrap()["issue"]["status"],
            "rejected"
        );
    }

    fn rule_code(result: Result<Invoice, UseCaseError>) -> &'static str {
        match result {
            Err(UseCaseError::Domain(DomainError::Rule { code, .. })) => code,
            other => panic!(
                "expected a rule, got {:?}",
                other.map(|invoice| invoice.id())
            ),
        }
    }

    #[tokio::test]
    async fn issues_the_note_of_a_sale_to_a_rural_producer_with_the_rule_of_its_scope() {
        let world = world(ids(), |_| Options::default());

        let invoice = world.issue().await.unwrap();

        assert_eq!(invoice.status(), Some(IssueStatus::Authorized));
        assert_eq!(invoice.number(), "1");
        assert!(invoice.access_key().is_some());
        assert_eq!(
            world
                .profiles
                .stored(world.company_id)
                .unwrap()
                .next_number(),
            Some(2)
        );
        let document = &world.gateway.documents()[0];
        assert_eq!(document.items[0].cfop, "5101");
        assert_eq!(document.items[0].taxes, taxes());
        assert_eq!(document.destination, Destination::InState);
        assert_eq!(
            world.invoices.file_kinds(invoice.id()),
            [
                FileKind::AuthorizedXml,
                FileKind::Danfe,
                FileKind::SignedXml
            ]
        );
        let actions: Vec<String> = world
            .invoices
            .actions()
            .iter()
            .map(|action| action.action.clone())
            .collect();
        assert_eq!(actions, ["fiscal.invoice.issue"; 3]);
    }

    #[tokio::test]
    async fn the_rule_with_the_products_ncm_wins() {
        let (company_id, sale_id, buyer_id, product_id) = ids();
        let world = world((company_id, sale_id, buyer_id, product_id), |producer| {
            Options {
                rules: vec![
                    tax_rule(
                        company_id,
                        producer.id(),
                        Destination::InState,
                        None,
                        "5101",
                    ),
                    tax_rule(
                        company_id,
                        producer.id(),
                        Destination::InState,
                        Some("10059010"),
                        "5102",
                    ),
                ],
                ..Options::default()
            }
        });

        world.issue().await.unwrap();

        assert_eq!(world.gateway.documents()[0].items[0].cfop, "5102");
    }

    #[tokio::test]
    async fn without_a_rule_for_the_scope_no_number_is_taken() {
        let (company_id, sale_id, buyer_id, product_id) = ids();
        let world = world((company_id, sale_id, buyer_id, product_id), |producer| {
            Options {
                rules: vec![tax_rule(
                    company_id,
                    producer.id(),
                    Destination::OutOfState,
                    None,
                    "6101",
                )],
                ..Options::default()
            }
        });

        match world.issue().await {
            Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                assert_eq!(code, "tax_rule_missing");
                assert_eq!(
                    message,
                    "Não há regra fiscal para venda a Produtor rural dentro do estado. Cadastre-a com o seu contador."
                );
            }
            other => panic!("expected tax_rule_missing, got {:?}", other.map(|i| i.id())),
        }
        assert!(world.invoices.all().is_empty());
        assert!(world.gateway.calls().is_empty());
    }

    #[tokio::test]
    async fn a_cooperative_set_on_the_partner_uses_the_cooperatives_rules() {
        let (company_id, sale_id, buyer_id, product_id) = ids();
        let cooperative = tax_profile(company_id, "Cooperativa");
        let world = world((company_id, sale_id, buyer_id, product_id), |producer| {
            Options {
                rules: vec![
                    tax_rule(
                        company_id,
                        producer.id(),
                        Destination::InState,
                        None,
                        "5101",
                    ),
                    tax_rule(
                        company_id,
                        cooperative.id(),
                        Destination::InState,
                        None,
                        "5949",
                    ),
                ],
                set: vec![PartnerTaxProfile::new(
                    company_id,
                    buyer_id,
                    cooperative.id(),
                )],
                extra_profiles: vec![cooperative.clone()],
                ..Options::default()
            }
        });

        world.issue().await.unwrap();

        assert_eq!(world.gateway.documents()[0].items[0].cfop, "5949");
    }

    #[tokio::test]
    async fn a_buyer_in_another_state_takes_the_out_of_state_rule() {
        let (company_id, sale_id, buyer_id, product_id) = ids();
        let world = world((company_id, sale_id, buyer_id, product_id), |producer| {
            Options {
                rules: vec![
                    tax_rule(
                        company_id,
                        producer.id(),
                        Destination::InState,
                        None,
                        "5101",
                    ),
                    tax_rule(
                        company_id,
                        producer.id(),
                        Destination::OutOfState,
                        None,
                        "6101",
                    ),
                ],
                buyer: Some(partner(
                    buyer_id,
                    "João",
                    FARMER_CPF,
                    Some("9012345678"),
                    "SC",
                )),
                ..Options::default()
            }
        });

        world.issue().await.unwrap();

        let document = &world.gateway.documents()[0];
        assert_eq!(document.destination, Destination::OutOfState);
        assert_eq!(document.items[0].cfop, "6101");
    }

    #[tokio::test]
    async fn the_recipient_indicator_comes_from_the_registration_whatever_the_profile() {
        for (ie, expected) in [(Some("9012345678"), 1), (Some("ISENTO"), 2), (None, 9)] {
            let (company_id, sale_id, buyer_id, product_id) = ids();
            let cooperative = tax_profile(company_id, "Cooperativa");
            let world = world((company_id, sale_id, buyer_id, product_id), |_| Options {
                rules: vec![tax_rule(
                    company_id,
                    cooperative.id(),
                    Destination::InState,
                    None,
                    "5949",
                )],
                set: vec![PartnerTaxProfile::new(
                    company_id,
                    buyer_id,
                    cooperative.id(),
                )],
                extra_profiles: vec![cooperative.clone()],
                buyer: Some(partner(buyer_id, "Trading", BUYER_CNPJ, ie, "PR")),
                ..Options::default()
            });

            world.issue().await.unwrap();

            assert_eq!(
                world.gateway.documents()[0]
                    .recipient
                    .registration_indicator,
                expected
            );
        }
    }

    #[tokio::test]
    async fn in_homologation_the_recipient_name_is_the_one_sefaz_requires() {
        let world = world(ids(), |_| Options::default());

        world.issue().await.unwrap();

        let document = &world.gateway.documents()[0];
        assert_eq!(document.environment, NfeEnvironment::Homologation);
        assert_eq!(document.recipient.party.name, HOMOLOGATION_RECIPIENT);
    }

    #[tokio::test]
    async fn a_farm_with_a_cpf_issues_with_the_cpf() {
        let world = world(ids(), |_| Options {
            company_document: FARMER_CPF,
            ..Options::default()
        });

        let invoice = world.issue().await.unwrap();

        assert_eq!(invoice.issuer_document().as_str(), FARMER_CPF);
        assert_eq!(
            world.gateway.documents()[0].emitter.document.as_str(),
            FARMER_CPF
        );
    }

    #[tokio::test]
    async fn the_items_carry_kilograms_and_the_price_per_saca_divided_by_sixty() {
        let world = world(ids(), |_| Options::default());

        world.issue().await.unwrap();

        let document = &world.gateway.documents()[0];
        let item = &document.items[0];
        assert_eq!(item.quantity_grams, 30_000_000);
        assert_eq!(item.unit_price, 217);
        assert_eq!(item.unit_price_decimal, "2.1666666667");
        assert_eq!(document.payment_means, PaymentMeans::BankSlip);
        assert_eq!(item.value, 6_500_000);
        assert_eq!(item.unit, "KG");
        assert_eq!(item.description, "Milho em grão");
        assert_eq!(document.installments[0].number, "001");
        assert_eq!(document.total, 6_500_000);
        assert_eq!(
            document.additional_info.as_deref(),
            Some("Texto legal 5101 Pedido 123")
        );
        assert_eq!(document.transport.mode, FreightMode::NoFreight);
    }

    #[tokio::test]
    async fn the_note_keeps_the_users_text_and_the_environment_it_was_built_for() {
        let world = world(ids(), |_| Options::default());

        let invoice = world.issue().await.unwrap();

        let issue = invoice.issue().unwrap();
        assert_eq!(issue.additional_info.as_deref(), Some("Pedido 123"));
        assert_eq!(issue.environment, NfeEnvironment::Homologation);
        assert_eq!(
            world
                .invoices
                .stored(invoice.id())
                .unwrap()
                .issue()
                .unwrap()
                .additional_info,
            Some("Pedido 123".to_string())
        );
    }

    #[tokio::test]
    async fn a_sale_with_freight_carries_its_terms_carrier_and_plates() {
        let (company_id, sale_id, buyer_id, product_id) = ids();
        let ticket_id = Uuid::now_v7();
        let mut with_freight = sale(sale_id, buyer_id, product_id);
        with_freight.ticket_id = Some(ticket_id);
        with_freight.freight = Some(FreightInfo {
            terms: FreightTerms::Fob,
            carrier_id: buyer_id,
        });
        let world = world((company_id, sale_id, buyer_id, product_id), |_| Options {
            sale: Some(with_freight),
            ..Options::default()
        });
        let deps = IssuingDeps {
            tickets: Arc::new(FakeTicketDirectory::default().with(
                company_id,
                ticket_id,
                &["ABC1D23", "XYZ9K87"],
            )),
            profiles: world.deps.profiles.clone(),
            invoices: world.deps.invoices.clone(),
            product_taxes: world.deps.product_taxes.clone(),
            tax_profiles: world.deps.tax_profiles.clone(),
            partner_tax_profiles: world.deps.partner_tax_profiles.clone(),
            tax_rules: world.deps.tax_rules.clone(),
            finance: world.deps.finance.clone(),
            partners: world.deps.partners.clone(),
            catalog: world.deps.catalog.clone(),
            companies: world.deps.companies.clone(),
            gateway: world.deps.gateway.clone(),
            cipher: world.deps.cipher.clone(),
        };

        IssueInvoiceUseCase::new(Arc::new(deps))
            .handle(
                &actor(company_id),
                IssueInvoiceRequest {
                    sale_id,
                    recipient_document_id: None,
                    additional_info: None,
                    document_sha256: None,
                    vehicles: vec![
                        VehicleInput {
                            plate: "ABC1D23".to_string(),
                            uf: "SP".to_string(),
                        },
                        VehicleInput {
                            plate: "XYZ9K87".to_string(),
                            uf: "PR".to_string(),
                        },
                    ],
                    confirm_second_note: false,
                },
            )
            .await
            .unwrap();

        let transport = &world.gateway.documents()[0].transport;
        assert_eq!(transport.mode, FreightMode::ByRecipient);
        assert_eq!(transport.carrier.as_ref().unwrap().name, "João da Silva");
        let plates: Vec<&str> = transport
            .vehicles
            .iter()
            .map(|vehicle| vehicle.plate.as_str())
            .collect();
        assert_eq!(plates, ["ABC1D23", "XYZ9K87"]);
    }

    #[tokio::test]
    async fn refuses_without_a_complete_profile_or_a_valid_certificate() {
        let (company_id, sale_id, buyer_id, product_id) = ids();
        let mut expired = profile(company_id);
        expired.set_certificate(certificate(-1));
        for stored in [profile(company_id), expired] {
            let world = world((company_id, sale_id, buyer_id, product_id), |_| Options {
                profile: Some(stored),
                ..Options::default()
            });

            assert_eq!(rule_code(world.issue().await), "fiscal_profile_incomplete");
        }
    }

    fn pending_message(result: Result<Invoice, UseCaseError>) -> String {
        match result {
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "nfe_data_pending",
                message,
            })) => message,
            other => panic!(
                "expected nfe_data_pending, got {:?}",
                other.map(|invoice| invoice.id())
            ),
        }
    }

    #[tokio::test]
    async fn refuses_a_profile_without_series_or_counter_before_a_number_is_taken() {
        let ids = ids();
        let mut empty = ready_profile(ids.0);
        empty
            .change(crate::enterprise::entities::fiscal_profile::ProfileData {
                series: None,
                next_number: None,
                ..empty.data()
            })
            .unwrap();
        let world = world(ids, |_| Options {
            profile: Some(empty),
            ..Options::default()
        });

        assert_eq!(
            pending_message(world.issue().await),
            "Falta preencher a série da nota fiscal. Preencha no Perfil fiscal.\nFalta preencher o número da última nota emitida em homologação. Preencha no Perfil fiscal."
        );
        assert!(world.invoices.all().is_empty());
        assert!(world.gateway.calls().is_empty());
        assert_eq!(
            world
                .profiles
                .stored(world.company_id)
                .unwrap()
                .next_number(),
            None
        );
    }

    fn without_taxes(rule: &TaxRule) -> TaxRule {
        let version = rule.version().unwrap();
        TaxRule::restore(TaxRuleRecord {
            id: rule.id(),
            company_id: rule.company_id(),
            name: rule.name().to_string(),
            scope: rule.scope().clone(),
            revision: rule.revision(),
            version: Some(
                TaxRuleVersion::restore(TaxRuleVersionRecord {
                    id: version.id(),
                    company_id: version.company_id(),
                    rule_id: version.rule_id(),
                    data: VersionData {
                        taxes: json!({}),
                        ..version.data()
                    },
                    created_at: version.created_at(),
                    deleted_at: None,
                })
                .unwrap(),
            ),
            next_change_on: None,
            created_at: rule.created_at(),
            deleted_at: None,
        })
        .unwrap()
    }

    #[tokio::test]
    async fn each_setting_not_filled_has_its_sentence_and_no_number_is_taken() {
        const TAXES: &str = "Falta preencher os impostos na regra fiscal Venda 5101 in_state todos. Preencha em Fiscal > Regras fiscais.";
        const MEANS: &str =
            "Falta preencher o meio de pagamento das parcelas. Preencha no Perfil fiscal.";
        for (empty_taxes, empty_means, expected) in [
            (true, false, TAXES.to_string()),
            (false, true, MEANS.to_string()),
            (true, true, format!("{TAXES}\n{MEANS}")),
        ] {
            let ids = ids();
            let mut profile = ready_profile(ids.0);
            if empty_means {
                profile
                    .change(crate::enterprise::entities::fiscal_profile::ProfileData {
                        payment_means: None,
                        ..profile.data()
                    })
                    .unwrap();
            }
            let world = world(ids, |producer| {
                let rule = tax_rule(ids.0, producer.id(), Destination::InState, None, "5101");
                Options {
                    profile: Some(profile),
                    rules: vec![if empty_taxes {
                        without_taxes(&rule)
                    } else {
                        rule
                    }],
                    ..Options::default()
                }
            });

            assert_eq!(pending_message(world.issue().await), expected);
            assert!(world.invoices.all().is_empty());
            assert!(world.gateway.calls().is_empty());
            assert_eq!(
                world
                    .profiles
                    .stored(world.company_id)
                    .unwrap()
                    .next_number(),
                Some(1)
            );
        }
    }

    #[tokio::test]
    async fn an_empty_production_counter_does_not_block_a_homologation_note() {
        let ids = ids();
        let mut profile = ready_profile(ids.0);
        profile
            .change(crate::enterprise::entities::fiscal_profile::ProfileData {
                next_production_number: None,
                ..profile.data()
            })
            .unwrap();
        let world = world(ids, |_| Options {
            profile: Some(profile),
            ..Options::default()
        });

        assert!(world.issue().await.is_ok());
    }

    #[tokio::test]
    async fn refuses_a_sale_that_is_not_fully_priced() {
        for (status, fully_priced, label) in [
            ("pending", false, "sem preço"),
            ("canceled", true, "cancelada"),
            ("reverted", true, "estornada"),
            ("priced", false, "com preço parcial"),
        ] {
            let (company_id, sale_id, buyer_id, product_id) = ids();
            let mut not_priced = sale(sale_id, buyer_id, product_id);
            not_priced.status = status.to_string();
            not_priced.fully_priced = fully_priced;
            let world = world((company_id, sale_id, buyer_id, product_id), |_| Options {
                sale: Some(not_priced),
                ..Options::default()
            });

            match world.issue().await {
                Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                    assert_eq!(code, "sale_not_priced");
                    assert!(message.ends_with(&format!("Esta venda está {label}.")));
                }
                other => panic!("expected sale_not_priced, got {:?}", other.map(|i| i.id())),
            }
            assert!(world.invoices.all().is_empty());
        }
    }

    #[tokio::test]
    async fn refuses_a_sale_already_invoiced() {
        let world = world(ids(), |_| Options::default());
        world.issue().await.unwrap();
        assert_eq!(rule_code(world.issue().await), "sale_already_invoiced");
    }

    #[tokio::test]
    async fn a_sale_with_outside_notes_takes_another_only_when_confirmed() {
        for (numbers, which) in [
            (&["1203"][..], "a nota 1203, emitida"),
            (
                &["1205", "1204", "1203"][..],
                "as notas 1203, 1204 e 1205, emitidas",
            ),
        ] {
            let ids = ids();
            let (company_id, sale_id, ..) = ids;
            let notes = numbers
                .iter()
                .zip(1..)
                .map(|(number, seed)| outside_note(company_id, seed, number, sale_id))
                .collect();
            let world = world(ids, |_| Options {
                invoices: FakeInvoiceRepository::with(notes),
                ..Options::default()
            });

            let refused = world.issue().await;

            let Err(UseCaseError::Domain(DomainError::Rule { code, message })) = refused else {
                panic!("a second note was issued without being confirmed");
            };
            assert_eq!(code, "sale_has_outside_note");
            assert_eq!(
                message,
                format!("Esta venda já tem {which} fora do sistema. Confirme para emitir outra.")
            );
            assert_eq!(world.invoices.all().len(), numbers.len());
            assert!(world.gateway.calls().is_empty());

            let issued = world.issue_confirming(true).await.unwrap();
            assert_eq!(issued.status(), Some(IssueStatus::Authorized));
        }
    }

    #[tokio::test]
    async fn an_outside_note_removed_or_of_another_sale_or_company_asks_nothing() {
        let ids = ids();
        let (company_id, sale_id, ..) = ids;
        let mut removed = outside_note(company_id, 1, "1203", sale_id);
        removed.remove().unwrap();
        let world = world(ids, |_| Options {
            invoices: FakeInvoiceRepository::with(vec![
                removed,
                outside_note(company_id, 2, "1204", Uuid::now_v7()),
                outside_note(Uuid::now_v7(), 3, "1205", sale_id),
            ]),
            ..Options::default()
        });

        let issued = world.issue().await.unwrap();

        assert_eq!(issued.status(), Some(IssueStatus::Authorized));
    }

    #[tokio::test]
    async fn a_sale_changed_while_its_note_was_built_is_refused() {
        let (company_id, sale_id, buyer_id, product_id) = ids();
        let world = world((company_id, sale_id, buyer_id, product_id), |_| {
            Options::default()
        });
        let read = sale(sale_id, buyer_id, product_id);
        let mut before_the_split = read.clone();
        before_the_split.value += 1;

        assert!(sale_unchanged(&world.deps, company_id, &read).await.is_ok());
        assert!(matches!(
            sale_unchanged(&world.deps, company_id, &before_the_split).await,
            Err(UseCaseError::Conflict {
                code: "sale_changed",
                ..
            })
        ));
    }

    #[tokio::test]
    async fn a_second_issue_that_read_the_sale_before_the_first_was_sent_finds_its_note() {
        let world = world(ids(), |_| Options {
            gateway: FakeNfeGateway::authorizing().yielding(),
            ..Options::default()
        });
        let mut second = Box::pin(world.issue());
        let mut context = std::task::Context::from_waker(std::task::Waker::noop());
        assert!(second.as_mut().poll(&mut context).is_pending());

        let first = world.issue().await.unwrap();
        assert_eq!(first.status(), Some(IssueStatus::Authorized));
        assert_eq!(world.finance.sale_version(world.sale_id), 1);

        assert_eq!(rule_code(second.await), "sale_already_invoiced");
        assert_eq!(world.invoices.all().len(), 1);
        assert_eq!(calls_of(&world, |call| matches!(call, Call::Transmit)), 1);
    }

    #[tokio::test]
    async fn an_issue_whose_sale_changed_before_the_numbering_takes_no_number() {
        let world = world(ids(), |_| Options::default());
        world.finance.change_sales_after(1, 6_500_000);

        let result = world.issue().await;

        assert!(matches!(
            result,
            Err(UseCaseError::Conflict {
                code: "sale_changed",
                ..
            })
        ));
        assert!(world.invoices.all().is_empty());
        assert_eq!(calls_of(&world, |call| matches!(call, Call::Transmit)), 0);
    }

    #[tokio::test]
    async fn a_sale_changed_after_the_numbering_leaves_the_note_unsent_to_be_sent_again() {
        let world = world(ids(), |_| Options::default());
        world.finance.change_sales_after(2, 6_600_000);

        let unsent = world.issue().await.unwrap();

        assert_eq!(unsent.status(), Some(IssueStatus::Rejected));
        assert!(unsent.access_key().is_none());
        assert_eq!(unsent.issue().unwrap().answers[0].code, "sale_changed");
        assert_eq!(calls_of(&world, |call| matches!(call, Call::Transmit)), 0);

        let sent = RetryInvoiceUseCase::new(world.deps.clone())
            .handle(
                &actor(world.company_id),
                RetryInvoiceRequest {
                    id: unsent.id(),
                    additional_info: None,
                    document_sha256: None,
                    confirm_second_note: false,
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(sent.status(), Some(IssueStatus::Authorized));
        assert_eq!(sent.number(), unsent.number());
        assert_eq!(sent.total(), 6_600_000);
        assert_eq!(world.invoices.all().len(), 1);
    }

    #[tokio::test]
    async fn sending_a_note_claims_the_sale_at_the_version_it_was_built_from() {
        let world = world(ids(), |_| Options::default());

        world.issue().await.unwrap();

        assert_eq!(world.finance.sale_version(world.sale_id), 1);
    }

    #[tokio::test]
    async fn a_rejected_note_does_not_block_a_new_one_for_the_sale() {
        let world = world(ids(), |_| Options {
            gateway: FakeNfeGateway::default().transmitting(reply(
                IssueStatus::Rejected,
                "539",
                None,
            )),
            ..Options::default()
        });

        let rejected = world.issue().await.unwrap();

        assert_eq!(rejected.status(), Some(IssueStatus::Rejected));
        assert!(world.issue().await.is_ok());
    }

    #[tokio::test]
    async fn refuses_an_incomplete_recipient_and_a_product_without_ncm() {
        let (company_id, sale_id, buyer_id, product_id) = ids();
        let mut without_address = partner(buyer_id, "João", FARMER_CPF, None, "PR");
        without_address.address = None::<Address>;
        let world_buyer = world((company_id, sale_id, buyer_id, product_id), |_| Options {
            buyer: Some(without_address),
            ..Options::default()
        });
        assert_eq!(rule_code(world_buyer.issue().await), "recipient_incomplete");

        let world_ncm = world(ids(), |_| Options {
            with_product_tax: false,
            ..Options::default()
        });
        assert_eq!(rule_code(world_ncm.issue().await), "product_without_ncm");
    }

    pub const RECIPIENT_WITHOUT_DOCUMENT: &str =
        "Não é possível emitir NF-e: o destinatário João da Silva está sem CPF/CNPJ.";
    pub const CARRIER_WITHOUT_DOCUMENT: &str =
        "Não é possível emitir NF-e: o transportador Transportes Rápido está sem CPF/CNPJ.";

    pub fn refusal<T>(result: Result<T, UseCaseError>) -> (&'static str, String) {
        match result {
            Err(UseCaseError::Domain(DomainError::Rule { code, message })) => (code, message),
            Err(other) => panic!("expected a rule, got {other:?}"),
            Ok(_) => panic!("expected a rule, got a success"),
        }
    }

    /// A sale whose freight is carried by `carrier`, and a world that knows him.
    pub fn world_with_carrier(
        (company_id, sale_id, buyer_id, product_id): (Uuid, Uuid, Uuid, Uuid),
        buyer: PartnerInfo,
        carrier: PartnerInfo,
    ) -> World {
        let mut with_freight = sale(sale_id, buyer_id, product_id);
        with_freight.freight = Some(FreightInfo {
            terms: FreightTerms::Cif,
            carrier_id: carrier.id,
        });
        world((company_id, sale_id, buyer_id, product_id), |_| Options {
            sale: Some(with_freight),
            buyer: Some(buyer),
            partners: vec![carrier],
            ..Options::default()
        })
    }

    pub fn buyer(id: Uuid) -> PartnerInfo {
        partner(id, "João da Silva", FARMER_CPF, Some("9012345678"), "PR")
    }

    pub fn carrier(id: Uuid) -> PartnerInfo {
        partner(
            id,
            "Transportes Rápido",
            BUYER_CNPJ,
            Some("1234567890"),
            "PR",
        )
    }

    fn assert_nothing_issued(world: &World) {
        assert!(world.invoices.all().is_empty());
        assert!(world.invoices.actions().is_empty());
        assert!(world.gateway.calls().is_empty());
        assert!(world.gateway.documents().is_empty());
        assert!(world.tax_profiles.actions().is_empty());
        assert_eq!(
            world
                .profiles
                .stored(world.company_id)
                .unwrap()
                .next_number(),
            Some(1)
        );
    }

    #[tokio::test]
    async fn a_recipient_without_a_document_is_refused_before_a_number_is_taken() {
        let ids = ids();
        let world = world(ids, |_| Options {
            buyer: Some(without_document(buyer(ids.2))),
            ..Options::default()
        });

        let (code, message) = refusal(world.issue().await);

        assert_eq!(code, "recipient_incomplete");
        assert_eq!(message, RECIPIENT_WITHOUT_DOCUMENT);
        assert_nothing_issued(&world);
    }

    #[tokio::test]
    async fn the_missing_document_is_named_before_the_missing_address_and_tax_profile() {
        let ids = ids();
        let mut incomplete = without_document(buyer(ids.2));
        incomplete.address = None;
        incomplete.state_registration = Some("P-0123".to_string());
        let world = world(ids, |_| Options {
            buyer: Some(incomplete),
            without_system_profiles: true,
            ..Options::default()
        });

        assert_eq!(
            refusal(world.issue().await),
            (
                "recipient_incomplete",
                RECIPIENT_WITHOUT_DOCUMENT.to_string()
            )
        );
        assert_nothing_issued(&world);
        assert!(world.tax_profiles.all().is_empty());
    }

    #[tokio::test]
    async fn a_carrier_without_a_document_is_refused_before_a_number_is_taken() {
        let ids = ids();
        let mut with_freight = sale(ids.1, ids.2, ids.3);
        let refused = without_document(carrier(Uuid::now_v7()));
        with_freight.freight = Some(FreightInfo {
            terms: FreightTerms::Cif,
            carrier_id: refused.id,
        });
        let world = world(ids, |_| Options {
            sale: Some(with_freight),
            buyer: Some(buyer(ids.2)),
            partners: vec![refused],
            without_system_profiles: true,
            ..Options::default()
        });

        let (code, message) = refusal(world.issue().await);

        assert_eq!(code, "carrier_incomplete");
        assert_eq!(message, CARRIER_WITHOUT_DOCUMENT);
        assert_nothing_issued(&world);
        assert!(world.tax_profiles.all().is_empty());
    }

    #[tokio::test]
    async fn without_both_documents_the_recipient_is_named_first() {
        let ids = ids();
        let world = world_with_carrier(
            ids,
            without_document(buyer(ids.2)),
            without_document(carrier(Uuid::now_v7())),
        );

        assert_eq!(
            refusal(world.issue().await),
            (
                "recipient_incomplete",
                RECIPIENT_WITHOUT_DOCUMENT.to_string()
            )
        );
        assert_nothing_issued(&world);
    }

    #[tokio::test]
    async fn a_carrier_with_a_document_is_on_the_note_and_an_unknown_one_is_left_out() {
        let ids = ids();
        let carrier_id = Uuid::now_v7();
        let known = world_with_carrier(ids, buyer(ids.2), carrier(carrier_id));

        known.issue().await.unwrap();

        let transport = &known.gateway.documents()[0].transport;
        let on_note = transport.carrier.as_ref().unwrap();
        assert_eq!(on_note.name, "Transportes Rápido");
        assert_eq!(on_note.document.as_str(), BUYER_CNPJ);

        let ids = self::ids();
        let mut unknown = sale(ids.1, ids.2, ids.3);
        unknown.freight = Some(FreightInfo {
            terms: FreightTerms::Cif,
            carrier_id: Uuid::now_v7(),
        });
        let left_out = world(ids, |_| Options {
            sale: Some(unknown),
            ..Options::default()
        });

        left_out.issue().await.unwrap();

        assert!(left_out.gateway.documents()[0].transport.carrier.is_none());
    }

    #[tokio::test]
    async fn once_the_documents_are_filled_the_same_sale_is_issued() {
        let ids = ids();
        let carrier_id = Uuid::now_v7();
        let world = world_with_carrier(
            ids,
            without_document(buyer(ids.2)),
            without_document(carrier(carrier_id)),
        );
        assert_eq!(refusal(world.issue().await).0, "recipient_incomplete");

        world.partners.replace(world.company_id, buyer(ids.2));
        assert_eq!(refusal(world.issue().await).0, "carrier_incomplete");
        assert_nothing_issued(&world);

        world
            .partners
            .replace(world.company_id, carrier(carrier_id));
        let invoice = world.issue().await.unwrap();

        assert_eq!(invoice.status(), Some(IssueStatus::Authorized));
        assert_eq!(invoice.number(), "1");
        assert_eq!(
            world.gateway.documents()[0]
                .recipient
                .party
                .document
                .as_str(),
            FARMER_CPF
        );
    }

    #[tokio::test]
    async fn data_the_engine_cannot_build_yet_takes_no_number() {
        let world = world(ids(), |_| Options {
            gateway: FakeNfeGateway::authorizing()
                .refusing("Os impostos da regra ainda não foram definidos."),
            ..Options::default()
        });

        assert_eq!(rule_code(world.issue().await), "nfe_data_pending");
        assert!(world.invoices.all().is_empty());
    }

    #[tokio::test]
    async fn a_number_taken_at_the_same_time_is_taken_again() {
        let world = world(ids(), |_| Options {
            invoices: FakeInvoiceRepository::default().losing_the_number(2),
            ..Options::default()
        });

        assert!(world.issue().await.is_ok());

        let world = world_failing_three_times();
        assert!(matches!(
            world.issue().await,
            Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
        ));
    }

    fn world_failing_three_times() -> World {
        world(ids(), |_| Options {
            invoices: FakeInvoiceRepository::default().losing_the_number(3),
            ..Options::default()
        })
    }

    #[tokio::test]
    async fn a_request_that_loses_the_number_to_another_note_of_the_same_sale_issues_nothing() {
        let (company_id, sale_id, buyer_id, product_id) = ids();
        let rival = Invoice::issued(IssuedDraft {
            company_id,
            number: 1,
            series: 1,
            issuer_document: crate::application::usecases::fixtures::document(COMPANY_CNPJ),
            issuer_name: "Cerealista Boa Safra Ltda".to_string(),
            recipient_document: crate::application::usecases::fixtures::document(FARMER_CPF),
            issued_on: crate::application::usecases::fixtures::date("2026-10-15"),
            total: 6_500_000,
            sale_id,
            environment: NfeEnvironment::Homologation,
            tax_rule_id: Uuid::now_v7(),
            additional_info: None,
        })
        .unwrap();
        let world = world((company_id, sale_id, buyer_id, product_id), |_| Options {
            invoices: FakeInvoiceRepository::default().losing_the_number_to(rival),
            ..Options::default()
        });

        assert_eq!(rule_code(world.issue().await), "sale_already_invoiced");

        assert_eq!(world.invoices.all().len(), 1);
        assert!(
            world
                .gateway
                .calls()
                .iter()
                .all(|call| !matches!(call, Call::Sign { .. }))
        );
    }

    #[tokio::test]
    async fn a_series_changed_during_the_issue_takes_no_number_of_either_series() {
        let world = world(ids(), |_| Options::default());
        world.invoices.series_changed_during_the_issue(2);

        match world.issue().await {
            Err(UseCaseError::Conflict { code, message }) => {
                assert_eq!(code, "invoice_preview_changed");
                assert_eq!(
                    message,
                    "A nota mudou depois da prévia. Gere uma nova prévia."
                );
            }
            other => panic!("expected a conflict, got {:?}", other.map(|i| i.id())),
        }
        assert!(world.invoices.all().is_empty());
        let stored = world.profiles.stored(world.company_id).unwrap();
        assert_eq!((stored.series(), stored.next_number()), (Some(2), None));
        assert!(
            world
                .gateway
                .calls()
                .iter()
                .all(|call| !matches!(call, Call::Sign { .. }))
        );
    }

    #[tokio::test]
    async fn a_series_changed_on_the_last_attempt_still_answers_that_the_preview_changed() {
        let world = world(ids(), |_| Options {
            invoices: FakeInvoiceRepository::default().losing_the_number(ATTEMPTS - 1),
            ..Options::default()
        });
        world.invoices.series_changed_during_the_issue(2);

        assert!(matches!(
            world.issue().await,
            Err(UseCaseError::Conflict {
                code: "invoice_preview_changed",
                ..
            })
        ));
        assert_eq!(world.invoices.register_attempts(), ATTEMPTS);
        assert!(world.invoices.all().is_empty());
    }

    #[tokio::test]
    async fn a_counter_emptied_by_a_series_change_refuses_the_note_of_its_environment() {
        let ids = ids();
        let mut changed = ready_profile(ids.0);
        changed
            .change(crate::enterprise::entities::fiscal_profile::ProfileData {
                series: Some(2),
                next_number: None,
                next_production_number: Some(5),
                ..changed.data()
            })
            .unwrap();
        let world = world(ids, |_| Options {
            profile: Some(changed),
            ..Options::default()
        });

        assert_eq!(
            pending_message(world.issue().await),
            "Falta preencher o número da última nota emitida em homologação. Preencha no Perfil fiscal."
        );
        assert!(world.invoices.all().is_empty());
        assert!(world.gateway.calls().is_empty());
    }

    #[tokio::test]
    async fn a_series_at_its_last_number_issues_nothing() {
        let (company_id, sale_id, buyer_id, product_id) = ids();
        let mut exhausted = FiscalProfile::new(
            company_id,
            crate::enterprise::entities::fiscal_profile::ProfileData {
                next_number: Some(crate::enterprise::entities::fiscal_profile::EXHAUSTED),
                ..crate::application::usecases::fixtures::profile_data()
            },
        )
        .unwrap();
        exhausted.set_certificate(certificate(200));
        let world = world((company_id, sale_id, buyer_id, product_id), |_| Options {
            profile: Some(exhausted),
            gateway: FakeNfeGateway::authorizing().refusing("A nota não devia ser montada."),
            ..Options::default()
        });

        match world.issue().await {
            Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                assert_eq!(code, "series_exhausted");
                assert_eq!(
                    message,
                    "A série chegou ao último número. Mude a série no perfil fiscal."
                );
            }
            other => panic!("expected series_exhausted, got {:?}", other.map(|i| i.id())),
        }
        assert!(world.invoices.all().is_empty());
        assert!(world.gateway.calls().is_empty());
        assert!(world.gateway.documents().is_empty());
    }

    #[tokio::test]
    async fn the_audit_of_an_issue_names_the_buyers_document_as_personal_and_never_the_certificate()
    {
        let world = world(ids(), |_| Options::default());

        world.issue().await.unwrap();

        let actions = world.invoices.actions();
        let issued = &actions[0];
        assert_eq!(issued.action, "fiscal.invoice.issue");
        assert!(issued.before.is_none());
        assert!(
            issued
                .personal_fields
                .contains(&"/recipient_document".to_string())
        );
        for action in &actions {
            let audited = format!("{:?}{:?}", action.before, action.after);
            assert!(!audited.contains("sealed"));
            assert!(!audited.contains("pfx"));
        }
        let signed = &actions[1];
        assert_eq!(signed.before.as_ref().unwrap()["access_key"], json!(null));
        assert!(signed.after.as_ref().unwrap()["access_key"].is_string());
    }

    #[tokio::test]
    async fn a_transmission_sefaz_does_not_answer_leaves_the_note_processing() {
        let world = world(ids(), |_| Options {
            gateway: FakeNfeGateway::default().failing_transmission(),
            ..Options::default()
        });

        let invoice = world.issue().await.unwrap();

        assert_eq!(invoice.status(), Some(IssueStatus::Processing));
        assert!(invoice.access_key().is_some());
        assert_eq!(
            world.invoices.file_kinds(invoice.id()),
            [FileKind::SignedXml]
        );
    }

    #[tokio::test]
    async fn an_authorization_is_kept_even_when_the_danfe_fails() {
        let world = world(ids(), |_| Options {
            gateway: FakeNfeGateway::authorizing().failing_danfe(),
            ..Options::default()
        });

        let invoice = world.issue().await.unwrap();

        assert_eq!(invoice.status(), Some(IssueStatus::Authorized));
        assert_eq!(
            world.invoices.file_kinds(invoice.id()),
            [FileKind::AuthorizedXml, FileKind::SignedXml]
        );
    }

    #[tokio::test]
    async fn requires_invoice_create() {
        let world = world(ids(), |_| Options::default());

        assert!(matches!(
            IssueInvoiceUseCase::new(world.deps.clone())
                .handle(
                    &member(world.company_id, &["invoice:read"]),
                    IssueInvoiceRequest {
                        sale_id: world.sale_id,
                        recipient_document_id: None,
                        additional_info: None,
                        document_sha256: None,
                        vehicles: Vec::new(),
                        confirm_second_note: false,
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("invoice:create"))
        ));
        assert!(matches!(
            IssueInvoiceUseCase::new(world.deps.clone())
                .handle(
                    &member(world.company_id, &["invoice_import:create"]),
                    IssueInvoiceRequest {
                        sale_id: world.sale_id,
                        recipient_document_id: None,
                        additional_info: None,
                        document_sha256: None,
                        vehicles: Vec::new(),
                        confirm_second_note: false,
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("invoice:create"))
        ));
        assert!(
            world
                .gateway
                .calls()
                .iter()
                .all(|call| !matches!(call, Call::Sign { .. }))
        );
    }

    #[tokio::test]
    async fn a_sale_of_another_company_is_not_found() {
        let world = world(ids(), |_| Options::default());

        assert!(matches!(
            IssueInvoiceUseCase::new(world.deps.clone())
                .handle(
                    &member(world.company_id, &["invoice:create"]),
                    IssueInvoiceRequest {
                        sale_id: Uuid::now_v7(),
                        recipient_document_id: None,
                        additional_info: None,
                        document_sha256: None,
                        vehicles: Vec::new(),
                        confirm_second_note: false,
                    }
                )
                .await,
            Err(UseCaseError::NotFound("sale"))
        ));
    }
}
