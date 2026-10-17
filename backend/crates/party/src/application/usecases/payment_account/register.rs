use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    BankAccountInput, HolderInput, PixInput, account_json, already_registered, audit, changed,
    details, holder, not_primary, unmark_previous_primary,
};
use crate::application::repositories::traits::company_repository::CompanyRepository;
use crate::application::repositories::traits::partner_repository::PartnerRepository;
use crate::application::repositories::traits::payment_account_repository::PaymentAccountRepository;
use crate::enterprise::entities::partner_payment_account::PartnerPaymentAccount;
use crate::enterprise::value_objects::payment_account::method::PaymentMethod;

pub struct RegisterPaymentAccountRequest {
    pub partner_id: Uuid,
    pub method: PaymentMethod,
    pub pix: Option<PixInput>,
    pub bank_account: Option<BankAccountInput>,
    pub holder: Option<HolderInput>,
    pub notes: Option<String>,
    pub primary: Option<bool>,
}

pub struct RegisterPaymentAccountResponse {
    pub data: PartnerPaymentAccount,
}

pub struct RegisterPaymentAccountUseCase {
    payment_account_repository: Arc<dyn PaymentAccountRepository>,
    partner_repository: Arc<dyn PartnerRepository>,
    company_repository: Arc<dyn CompanyRepository>,
}

impl RegisterPaymentAccountUseCase {
    pub fn new(
        payment_account_repository: Arc<dyn PaymentAccountRepository>,
        partner_repository: Arc<dyn PartnerRepository>,
        company_repository: Arc<dyn CompanyRepository>,
    ) -> Self {
        Self {
            payment_account_repository,
            partner_repository,
            company_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterPaymentAccountRequest,
    ) -> Result<RegisterPaymentAccountResponse, UseCaseError> {
        actor.require("partner_payment_account:create")?;

        let partner = self
            .partner_repository
            .find_by_id(actor.company_id(), request.partner_id)
            .await?
            .ok_or(UseCaseError::NotFound("partner"))?;
        if request.primary == Some(false) {
            return Err(not_primary().into());
        }
        let details = details(request.method, request.pix, request.bank_account)?;
        let holder = request.holder.map(holder).transpose()?;

        let others = self
            .payment_account_repository
            .list_all(actor.company_id(), partner.id())
            .await?;
        let primary = others.is_empty() || request.primary == Some(true);
        let account = PartnerPaymentAccount::new(
            actor.company_id(),
            partner.id(),
            details,
            holder,
            request.notes.as_deref(),
            primary,
        )?;
        if others.iter().any(|other| other.same_destination(&account)) {
            return Err(already_registered());
        }

        let company = self
            .company_repository
            .find_by_id(actor.company_id())
            .await?
            .ok_or(UseCaseError::NotFound("company"))?;
        let mut actions = vec![audit(
            actor,
            "party.partner_payment_account.register",
            &account,
            None,
            Some(account_json(&account)),
        )];
        let unmark = if primary {
            unmark_previous_primary(actor, &others, &mut actions)
        } else {
            None
        };
        let event = changed(actor, &company, &partner, &account, "added");
        self.payment_account_repository
            .register(&account, unmark, &actions, &[event])
            .await?;

        Ok(RegisterPaymentAccountResponse { data: account })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;
    use shared_kernel::events::PartnerPaymentAccountChanged;

    use super::*;
    use crate::application::repositories::fakes::company_repository::FakeCompanyRepository;
    use crate::application::repositories::fakes::partner_repository::FakePartnerRepository;
    use crate::application::repositories::fakes::payment_account_repository::FakePaymentAccountRepository;
    use crate::application::usecases::fixtures::{
        company_owned_by, decode, owner_of, partner, payment_account, pix, restricted_in,
    };
    use crate::application::usecases::payment_account::PERSONAL_FIELDS;
    use crate::enterprise::entities::company::Company;
    use crate::enterprise::entities::partner::Partner;
    use crate::enterprise::value_objects::payment_account::bank_account::BankAccountKind;
    use crate::enterprise::value_objects::payment_account::method::PaymentDetails;
    use crate::enterprise::value_objects::payment_account::pix_key::PixKeyType;

    struct Setup {
        company: Company,
        joao: Partner,
        accounts: Arc<FakePaymentAccountRepository>,
        usecase: RegisterPaymentAccountUseCase,
    }

    fn people() -> (Company, Partner) {
        let company = company_owned_by(Uuid::now_v7());
        let joao = partner(company.id(), "João", "52998224725");
        (company, joao)
    }

    fn build(company: Company, joao: Partner, stored: Vec<PartnerPaymentAccount>) -> Setup {
        let accounts = Arc::new(FakePaymentAccountRepository::with(stored));
        let usecase = RegisterPaymentAccountUseCase::new(
            accounts.clone(),
            Arc::new(FakePartnerRepository::with(vec![joao.clone()])),
            Arc::new(FakeCompanyRepository::with(vec![company.clone()])),
        );
        Setup {
            company,
            joao,
            accounts,
            usecase,
        }
    }

    fn setup() -> Setup {
        let (company, joao) = people();
        build(company, joao, vec![])
    }

    fn setup_with_a_primary_pix() -> (Setup, PartnerPaymentAccount) {
        let (company, joao) = people();
        let primary = payment_account(&joao, pix(PixKeyType::Document, "52998224725"), true);
        (build(company, joao, vec![primary.clone()]), primary)
    }

    fn clerk(company: &Company) -> Actor {
        restricted_in(company, Uuid::now_v7(), &["partner_payment_account:create"])
    }

    fn request(partner_id: Uuid, method: PaymentMethod) -> RegisterPaymentAccountRequest {
        RegisterPaymentAccountRequest {
            partner_id,
            method,
            pix: None,
            bank_account: None,
            holder: None,
            notes: None,
            primary: None,
        }
    }

    fn pix_request(
        partner_id: Uuid,
        key_type: PixKeyType,
        key: &str,
    ) -> RegisterPaymentAccountRequest {
        RegisterPaymentAccountRequest {
            pix: Some(PixInput {
                key_type: Some(key_type),
                key: Some(key.to_string()),
            }),
            ..request(partner_id, PaymentMethod::Pix)
        }
    }

    fn bank_input() -> BankAccountInput {
        BankAccountInput {
            bank_code: Some("001".to_string()),
            branch: Some("1234-5".to_string()),
            number: Some("12345-6".to_string()),
            kind: Some(BankAccountKind::Checking),
        }
    }

    fn bank_request(partner_id: Uuid, input: BankAccountInput) -> RegisterPaymentAccountRequest {
        RegisterPaymentAccountRequest {
            bank_account: Some(input),
            ..request(partner_id, PaymentMethod::BankAccount)
        }
    }

    async fn invalid_field(
        setup: &Setup,
        request: RegisterPaymentAccountRequest,
    ) -> (&'static str, String) {
        match setup.usecase.handle(&clerk(&setup.company), request).await {
            Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => {
                assert!(setup.accounts.actions().is_empty());
                (field, message)
            }
            other => panic!("expected invalid, got {:?}", other.err()),
        }
    }

    async fn conflict_code(setup: &Setup, request: RegisterPaymentAccountRequest) -> &'static str {
        match setup.usecase.handle(&clerk(&setup.company), request).await {
            Err(UseCaseError::Conflict { code, message }) => {
                assert_eq!(message, "Esta conta já está cadastrada para este parceiro.");
                code
            }
            other => panic!("expected conflict, got {:?}", other.err()),
        }
    }

    #[tokio::test]
    async fn ac1_the_first_pix_key_of_type_cpf_is_saved_without_punctuation_and_is_the_primary() {
        let setup = setup();

        let account = setup
            .usecase
            .handle(
                &clerk(&setup.company),
                pix_request(setup.joao.id(), PixKeyType::Document, "529.982.247-25"),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(account.details().pix_key().unwrap().as_str(), "52998224725");
        assert!(account.is_primary());
        assert_eq!(account.company_id(), setup.company.id());
        assert_eq!(account.partner_id(), setup.joao.id());
        assert_eq!(setup.accounts.stored(account.id()), Some(account));
    }

    #[tokio::test]
    async fn ac2_a_second_account_is_not_the_primary() {
        let (setup, _) = setup_with_a_primary_pix();

        let account = setup
            .usecase
            .handle(
                &clerk(&setup.company),
                bank_request(setup.joao.id(), bank_input()),
            )
            .await
            .unwrap()
            .data;

        assert!(!account.is_primary());
        assert_eq!(setup.accounts.actions().len(), 1);
    }

    #[tokio::test]
    async fn ac2_registering_as_primary_unmarks_the_previous_one_and_audits_both() {
        let (setup, previous) = setup_with_a_primary_pix();
        let mut request = bank_request(setup.joao.id(), bank_input());
        request.primary = Some(true);

        let account = setup
            .usecase
            .handle(&clerk(&setup.company), request)
            .await
            .unwrap()
            .data;

        assert!(account.is_primary());
        assert!(!setup.accounts.stored(previous.id()).unwrap().is_primary());
        let actions = setup.accounts.actions();
        assert_eq!(actions.len(), 2);
        assert_eq!(actions[0].action, "party.partner_payment_account.register");
        assert_eq!(actions[1].action, "party.partner_payment_account.update");
        assert_eq!(actions[1].entity_id, previous.id());
        assert_eq!(actions[1].before.as_ref().unwrap()["primary"], true);
        assert_eq!(actions[1].after.as_ref().unwrap()["primary"], false);
        assert_eq!(actions[1].personal_fields, PERSONAL_FIELDS);
        assert_eq!(actions[1].subject_ids, [setup.joao.id()]);
        assert_eq!(setup.accounts.events().len(), 1);
    }

    #[tokio::test]
    async fn ac2_primary_true_on_the_first_account_changes_nobody_else() {
        let setup = setup();
        let mut request = pix_request(setup.joao.id(), PixKeyType::Document, "52998224725");
        request.primary = Some(true);

        let account = setup
            .usecase
            .handle(&clerk(&setup.company), request)
            .await
            .unwrap()
            .data;

        assert!(account.is_primary());
        assert_eq!(setup.accounts.actions().len(), 1);
        assert_eq!(setup.accounts.events().len(), 1);
    }

    #[tokio::test]
    async fn ac10_a_second_account_is_told_as_added_and_not_primary() {
        let (setup, _) = setup_with_a_primary_pix();

        let account = setup
            .usecase
            .handle(
                &clerk(&setup.company),
                bank_request(setup.joao.id(), bank_input()),
            )
            .await
            .unwrap()
            .data;

        let events = setup.accounts.events();
        assert_eq!(events.len(), 1);
        let told = decode::<PartnerPaymentAccountChanged>(&events[0]);
        assert_eq!(told.change, "added");
        assert!(!told.primary);
        assert_eq!(told.account_id, account.id());
        assert_eq!(told.method, "bank_account");
        let payload = events[0].payload.to_string();
        for private in ["12345-6", "1234-5"] {
            assert!(!payload.contains(private), "{private}");
        }
    }

    #[tokio::test]
    async fn ac10_a_refused_registration_tells_nobody_and_audits_nothing() {
        let (setup, _) = setup_with_a_primary_pix();

        conflict_code(
            &setup,
            pix_request(setup.joao.id(), PixKeyType::Document, "529.982.247-25"),
        )
        .await;

        assert!(setup.accounts.events().is_empty());
        assert!(setup.accounts.actions().is_empty());
    }

    #[tokio::test]
    async fn ac2_primary_false_is_invalid() {
        let setup = setup();
        let mut request = pix_request(setup.joao.id(), PixKeyType::Document, "52998224725");
        request.primary = Some(false);

        let (field, message) = invalid_field(&setup, request).await;

        assert_eq!(field, "primary");
        assert_eq!(message, "Escolha outra conta como principal.");
    }

    #[tokio::test]
    async fn ac3_a_key_that_does_not_match_its_type_is_invalid_on_pix_key() {
        let setup = setup();

        let (field, message) = invalid_field(
            &setup,
            pix_request(setup.joao.id(), PixKeyType::Random, "not-a-uuid"),
        )
        .await;

        assert_eq!(field, "pix_key");
        assert_eq!(message, "A chave PIX não é válida para o tipo escolhido.");
    }

    #[tokio::test]
    async fn ac3_phone_email_and_random_keys_are_normalized() {
        let setup = setup();
        let actor = clerk(&setup.company);
        let mut keys = Vec::new();
        for (key_type, key) in [
            (PixKeyType::Phone, "(14) 99999-1111"),
            (PixKeyType::Email, "Joao@Example.com"),
            (PixKeyType::Random, "7D9F0C3A-1B2C-4D5E-8F90-A1B2C3D4E5F6"),
        ] {
            let account = setup
                .usecase
                .handle(&actor, pix_request(setup.joao.id(), key_type, key))
                .await
                .unwrap()
                .data;
            keys.push(account.details().pix_key().unwrap().as_str().to_string());
        }

        assert_eq!(
            keys,
            [
                "+5514999991111",
                "joao@example.com",
                "7d9f0c3a-1b2c-4d5e-8f90-a1b2c3d4e5f6"
            ]
        );
    }

    #[tokio::test]
    async fn a_pix_without_a_key_type_or_a_key_is_invalid_on_that_field() {
        let setup = setup();
        let mut no_type = request(setup.joao.id(), PaymentMethod::Pix);
        no_type.pix = Some(PixInput {
            key_type: None,
            key: Some("52998224725".to_string()),
        });
        let mut no_key = request(setup.joao.id(), PaymentMethod::Pix);
        no_key.pix = Some(PixInput {
            key_type: Some(PixKeyType::Document),
            key: None,
        });

        assert_eq!(invalid_field(&setup, no_type).await.0, "pix_key_type");
        assert_eq!(invalid_field(&setup, no_key).await.0, "pix_key");
    }

    #[tokio::test]
    async fn ac4_a_bank_account_without_one_of_its_fields_is_invalid_on_that_field() {
        let setup = setup();
        let cases = [
            (
                "bank_code",
                BankAccountInput {
                    bank_code: None,
                    ..bank_input()
                },
            ),
            (
                "branch",
                BankAccountInput {
                    branch: Some("  ".to_string()),
                    ..bank_input()
                },
            ),
            (
                "number",
                BankAccountInput {
                    number: None,
                    ..bank_input()
                },
            ),
            (
                "account_kind",
                BankAccountInput {
                    kind: None,
                    ..bank_input()
                },
            ),
        ];

        for (expected, input) in cases {
            let (field, _) = invalid_field(&setup, bank_request(setup.joao.id(), input)).await;
            assert_eq!(field, expected);
        }
    }

    #[tokio::test]
    async fn ac4_a_bank_account_is_kept_as_typed() {
        let setup = setup();

        let account = setup
            .usecase
            .handle(
                &clerk(&setup.company),
                bank_request(setup.joao.id(), bank_input()),
            )
            .await
            .unwrap()
            .data;

        let bank = account.details().bank_account().unwrap();
        assert_eq!(
            (bank.bank_code(), bank.branch(), bank.number(), bank.kind()),
            ("001", "1234-5", "12345-6", BankAccountKind::Checking)
        );
    }

    #[tokio::test]
    async fn ac5_boleto_cheque_and_cash_hold_only_the_holder_and_the_notes() {
        let setup = setup();
        let actor = clerk(&setup.company);

        for (method, details) in [
            (PaymentMethod::Boleto, PaymentDetails::Boleto),
            (PaymentMethod::Check, PaymentDetails::Check),
            (PaymentMethod::Cash, PaymentDetails::Cash),
        ] {
            let mut request = request(setup.joao.id(), method);
            request.notes = Some("o boleto chega por e-mail".to_string());
            request.holder = Some(HolderInput {
                name: Some("Maria".to_string()),
                document: Some("111.444.777-35".to_string()),
            });
            let account = setup.usecase.handle(&actor, request).await.unwrap().data;
            assert_eq!(account.details(), &details);
            assert_eq!(account.notes(), Some("o boleto chega por e-mail"));
            assert_eq!(account.holder().unwrap().document().as_str(), "11144477735");
        }
    }

    #[tokio::test]
    async fn ac5_a_second_boleto_cheque_or_cash_is_already_registered() {
        let setup = setup();
        let actor = clerk(&setup.company);
        for method in [
            PaymentMethod::Boleto,
            PaymentMethod::Check,
            PaymentMethod::Cash,
        ] {
            setup
                .usecase
                .handle(&actor, request(setup.joao.id(), method))
                .await
                .unwrap();
        }

        for method in [
            PaymentMethod::Boleto,
            PaymentMethod::Check,
            PaymentMethod::Cash,
        ] {
            assert_eq!(
                conflict_code(&setup, request(setup.joao.id(), method)).await,
                "payment_account_exists"
            );
        }
        assert_eq!(setup.accounts.actions().len(), 3);
    }

    #[tokio::test]
    async fn ac5_a_repeated_pix_key_or_bank_account_is_already_registered() {
        let setup = setup();
        let actor = clerk(&setup.company);
        setup
            .usecase
            .handle(
                &actor,
                pix_request(setup.joao.id(), PixKeyType::Email, "joao@example.com"),
            )
            .await
            .unwrap();
        setup
            .usecase
            .handle(&actor, bank_request(setup.joao.id(), bank_input()))
            .await
            .unwrap();
        let mut savings = bank_input();
        savings.kind = Some(BankAccountKind::Savings);

        assert_eq!(
            conflict_code(
                &setup,
                pix_request(setup.joao.id(), PixKeyType::Email, "JOAO@example.com")
            )
            .await,
            "payment_account_exists"
        );
        assert_eq!(
            conflict_code(&setup, bank_request(setup.joao.id(), savings)).await,
            "payment_account_exists"
        );
    }

    #[tokio::test]
    async fn a_removed_account_frees_its_destination() {
        let (company, joao) = people();
        let mut removed = payment_account(&joao, PaymentDetails::Boleto, true);
        removed.remove();
        let setup = build(company, joao, vec![removed]);

        let account = setup
            .usecase
            .handle(
                &clerk(&setup.company),
                request(setup.joao.id(), PaymentMethod::Boleto),
            )
            .await
            .unwrap()
            .data;

        assert!(account.is_primary());
    }

    #[tokio::test]
    async fn ac6_a_holder_needs_the_name_and_the_document_and_the_document_is_checked() {
        let setup = setup();
        let with_holder = |name: Option<&str>, document: Option<&str>| {
            let mut request = request(setup.joao.id(), PaymentMethod::Cash);
            request.holder = Some(HolderInput {
                name: name.map(str::to_string),
                document: document.map(str::to_string),
            });
            request
        };

        let missing_document = invalid_field(&setup, with_holder(Some("Maria"), None)).await;
        let missing_name = invalid_field(&setup, with_holder(None, Some("11144477735"))).await;
        let wrong_document =
            invalid_field(&setup, with_holder(Some("Maria"), Some("111.444.777-36"))).await;

        let both = "Informe o nome e o CPF ou CNPJ do titular.".to_string();
        assert_eq!(missing_document, ("holder", both.clone()));
        assert_eq!(missing_name, ("holder", both));
        assert_eq!(wrong_document, ("holder", "CPF inválido.".to_string()));
    }

    #[tokio::test]
    async fn another_methods_object_is_invalid_on_method() {
        let setup = setup();
        let mut request = request(setup.joao.id(), PaymentMethod::Boleto);
        request.bank_account = Some(bank_input());

        assert_eq!(invalid_field(&setup, request).await.0, "method");
    }

    #[tokio::test]
    async fn ac9_requires_partner_payment_account_create() {
        let setup = setup();
        let actor = restricted_in(
            &setup.company,
            Uuid::now_v7(),
            &["partner_payment_account:read", "partner:create"],
        );

        assert!(matches!(
            setup
                .usecase
                .handle(&actor, request(setup.joao.id(), PaymentMethod::Cash))
                .await,
            Err(UseCaseError::Forbidden("partner_payment_account:create"))
        ));
        assert!(setup.accounts.actions().is_empty());
    }

    #[tokio::test]
    async fn the_owner_registers_without_a_permission_list() {
        let setup = setup();
        let owner = owner_of(&setup.company, Uuid::now_v7());

        assert!(
            setup
                .usecase
                .handle(&owner, request(setup.joao.id(), PaymentMethod::Cash))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn ac10_publishes_the_change_with_the_names_the_method_and_who_did_it() {
        let setup = setup();
        let user_id = Uuid::now_v7();
        let actor = restricted_in(&setup.company, user_id, &["partner_payment_account:create"]);

        let account = setup
            .usecase
            .handle(
                &actor,
                pix_request(setup.joao.id(), PixKeyType::Document, "52998224725"),
            )
            .await
            .unwrap()
            .data;

        let events = setup.accounts.events();
        assert_eq!(events.len(), 1);
        assert_eq!(
            decode::<PartnerPaymentAccountChanged>(&events[0]),
            PartnerPaymentAccountChanged {
                company_id: setup.company.id(),
                company_name: "Cerealista Boa Safra".to_string(),
                partner_id: setup.joao.id(),
                partner_name: "João".to_string(),
                account_id: account.id(),
                method: "pix".to_string(),
                change: "added".to_string(),
                primary: true,
                changed_by: Some(user_id),
            }
        );
        assert!(!events[0].payload.to_string().contains("52998224725"));
    }

    #[tokio::test]
    async fn ac10_an_integration_key_is_told_as_nobody() {
        let setup = setup();
        let key = Actor::integration(
            None,
            Uuid::now_v7(),
            setup.company.id(),
            ["partner_payment_account:create".to_string()].into(),
        );

        setup
            .usecase
            .handle(&key, request(setup.joao.id(), PaymentMethod::Cash))
            .await
            .unwrap();

        let event = decode::<PartnerPaymentAccountChanged>(&setup.accounts.events()[0]);
        assert_eq!(event.changed_by, None);
    }

    #[tokio::test]
    async fn ac11_the_audit_marks_the_personal_fields_with_the_partner_as_subject() {
        let setup = setup();
        let mut request = bank_request(setup.joao.id(), bank_input());
        request.holder = Some(HolderInput {
            name: Some("Maria".to_string()),
            document: Some("11144477735".to_string()),
        });
        request.notes = Some("conta da esposa".to_string());

        let account = setup
            .usecase
            .handle(&clerk(&setup.company), request)
            .await
            .unwrap()
            .data;

        let action = &setup.accounts.actions()[0];
        assert_eq!(action.action, "party.partner_payment_account.register");
        assert_eq!(action.entity, "partner_payment_account");
        assert_eq!(action.entity_id, account.id());
        assert_eq!(action.company_id, Some(setup.company.id()));
        assert_eq!(action.personal_fields, PERSONAL_FIELDS);
        assert_eq!(action.subject_ids, [setup.joao.id()]);
        assert_eq!(
            action.read_permission.as_deref(),
            Some("partner_payment_account:read")
        );
        assert_eq!(action.before, None);
        let after = action.after.as_ref().unwrap();
        assert_eq!(after["holder"]["document"], "11144477735");
        assert_eq!(after["number"], "12345-6");
        assert_eq!(after["notes"], "conta da esposa");
    }

    #[tokio::test]
    async fn a_removed_partner_is_not_found() {
        let (company, mut joao) = people();
        joao.remove();
        let setup = build(company, joao, vec![]);

        assert!(matches!(
            setup
                .usecase
                .handle(
                    &clerk(&setup.company),
                    request(setup.joao.id(), PaymentMethod::Cash)
                )
                .await,
            Err(UseCaseError::NotFound("partner"))
        ));
    }

    #[tokio::test]
    async fn a_partner_of_another_company_is_not_found() {
        let setup = setup();
        let elsewhere = company_owned_by(Uuid::now_v7());

        assert!(matches!(
            setup
                .usecase
                .handle(
                    &clerk(&elsewhere),
                    request(setup.joao.id(), PaymentMethod::Cash)
                )
                .await,
            Err(UseCaseError::NotFound("partner"))
        ));
        assert!(setup.accounts.actions().is_empty());
    }

    #[tokio::test]
    async fn the_same_key_is_free_for_another_partner() {
        let (company, joao) = people();
        let maria = partner(company.id(), "Maria", "11144477735");
        let other = payment_account(&maria, pix(PixKeyType::Document, "52998224725"), true);
        let setup = build(company, joao, vec![other]);

        let account = setup
            .usecase
            .handle(
                &clerk(&setup.company),
                pix_request(setup.joao.id(), PixKeyType::Document, "52998224725"),
            )
            .await
            .unwrap()
            .data;

        assert!(account.is_primary());
    }
}
