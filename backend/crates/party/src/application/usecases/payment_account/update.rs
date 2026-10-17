use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    BankAccountInput, HolderInput, PixInput, account_json, already_registered, audit, bank_account,
    changed, holder, not_primary, pix_key, unmark_previous_primary,
};
use crate::application::repositories::traits::company_repository::CompanyRepository;
use crate::application::repositories::traits::partner_repository::PartnerRepository;
use crate::application::repositories::traits::payment_account_repository::PaymentAccountRepository;
use crate::enterprise::entities::partner_payment_account::{
    PartnerPaymentAccount, method_is_fixed,
};
use crate::enterprise::value_objects::payment_account::method::{PaymentDetails, PaymentMethod};

pub struct UpdatePaymentAccountRequest {
    pub partner_id: Uuid,
    pub id: Uuid,
    pub method: Option<PaymentMethod>,
    pub pix: Option<PixInput>,
    pub bank_account: Option<BankAccountInput>,
    pub holder: Option<Option<HolderInput>>,
    pub notes: Option<Option<String>>,
    pub primary: Option<bool>,
}

pub struct UpdatePaymentAccountResponse {
    pub data: PartnerPaymentAccount,
}

pub struct UpdatePaymentAccountUseCase {
    payment_account_repository: Arc<dyn PaymentAccountRepository>,
    partner_repository: Arc<dyn PartnerRepository>,
    company_repository: Arc<dyn CompanyRepository>,
}

impl UpdatePaymentAccountUseCase {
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
        request: UpdatePaymentAccountRequest,
    ) -> Result<UpdatePaymentAccountResponse, UseCaseError> {
        actor.require("partner_payment_account:update")?;

        let partner = self
            .partner_repository
            .find_by_id(actor.company_id(), request.partner_id)
            .await?
            .ok_or(UseCaseError::NotFound("partner"))?;
        let mut account = self
            .payment_account_repository
            .find_by_id(actor.company_id(), partner.id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("payment_account"))?;
        if request.method.is_some() {
            return Err(method_is_fixed().into());
        }
        if request.primary == Some(false) {
            return Err(not_primary().into());
        }

        let before = account_json(&account);
        let was_primary = account.is_primary();
        if let Some(input) = request.pix {
            let current = account.details().pix_key().ok_or_else(method_is_fixed)?;
            let key = pix_key(Some(current), input)?;
            account.change_details(PaymentDetails::Pix(key))?;
        }
        if let Some(input) = request.bank_account {
            let current = account
                .details()
                .bank_account()
                .ok_or_else(method_is_fixed)?;
            let bank = bank_account(Some(current), input)?;
            account.change_details(PaymentDetails::BankAccount(bank))?;
        }
        if let Some(input) = request.holder {
            account.change_holder(input.map(holder).transpose()?);
        }
        if let Some(notes) = &request.notes {
            account.change_notes(notes.as_deref())?;
        }
        if request.primary == Some(true) {
            account.make_primary();
        }

        let after = account_json(&account);
        if before == after {
            return Ok(UpdatePaymentAccountResponse { data: account });
        }

        let others: Vec<PartnerPaymentAccount> = self
            .payment_account_repository
            .list_all(actor.company_id(), partner.id())
            .await?
            .into_iter()
            .filter(|other| other.id() != account.id())
            .collect();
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
            "party.partner_payment_account.update",
            &account,
            Some(before),
            Some(after),
        )];
        let unmark = if account.is_primary() && !was_primary {
            unmark_previous_primary(actor, &others, &mut actions)
        } else {
            None
        };
        let event = changed(actor, &company, &partner, &account, "updated");
        self.payment_account_repository
            .save(&account, unmark, &actions, &[event])
            .await?;

        Ok(UpdatePaymentAccountResponse { data: account })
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
        bank, company_owned_by, decode, owner_of, partner, payment_account, pix, restricted_in,
    };
    use crate::application::usecases::payment_account::PERSONAL_FIELDS;
    use crate::enterprise::entities::company::Company;
    use crate::enterprise::entities::partner::Partner;
    use crate::enterprise::value_objects::payment_account::bank_account::BankAccountKind;
    use crate::enterprise::value_objects::payment_account::pix_key::PixKeyType;

    struct Setup {
        company: Company,
        joao: Partner,
        pix: PartnerPaymentAccount,
        bank: PartnerPaymentAccount,
        accounts: Arc<FakePaymentAccountRepository>,
        usecase: UpdatePaymentAccountUseCase,
    }

    fn setup_with(removed_partner: bool) -> Setup {
        let company = company_owned_by(Uuid::now_v7());
        let joao = partner(company.id(), "João", "52998224725");
        let pix = payment_account(&joao, pix(PixKeyType::Document, "52998224725"), true);
        let bank = payment_account(&joao, bank("12345-6"), false);
        let accounts = Arc::new(FakePaymentAccountRepository::with(vec![
            pix.clone(),
            bank.clone(),
        ]));
        let mut stored_partner = joao.clone();
        if removed_partner {
            stored_partner.remove();
        }
        let usecase = UpdatePaymentAccountUseCase::new(
            accounts.clone(),
            Arc::new(FakePartnerRepository::with(vec![stored_partner])),
            Arc::new(FakeCompanyRepository::with(vec![company.clone()])),
        );
        Setup {
            company,
            joao,
            pix,
            bank,
            accounts,
            usecase,
        }
    }

    fn setup() -> Setup {
        setup_with(false)
    }

    fn clerk(company: &Company) -> Actor {
        restricted_in(company, Uuid::now_v7(), &["partner_payment_account:update"])
    }

    fn empty(account: &PartnerPaymentAccount) -> UpdatePaymentAccountRequest {
        UpdatePaymentAccountRequest {
            partner_id: account.partner_id(),
            id: account.id(),
            method: None,
            pix: None,
            bank_account: None,
            holder: None,
            notes: None,
            primary: None,
        }
    }

    async fn invalid_field(
        setup: &Setup,
        request: UpdatePaymentAccountRequest,
    ) -> (&'static str, String) {
        match setup.usecase.handle(&clerk(&setup.company), request).await {
            Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => {
                assert!(setup.accounts.actions().is_empty());
                assert!(setup.accounts.events().is_empty());
                (field, message)
            }
            other => panic!("expected invalid, got {:?}", other.err()),
        }
    }

    #[tokio::test]
    async fn ac2_making_an_account_primary_unmarks_the_previous_one() {
        let setup = setup();
        let mut request = empty(&setup.bank);
        request.primary = Some(true);

        let updated = setup
            .usecase
            .handle(&clerk(&setup.company), request)
            .await
            .unwrap()
            .data;

        assert!(updated.is_primary());
        assert!(setup.accounts.stored(setup.bank.id()).unwrap().is_primary());
        assert!(!setup.accounts.stored(setup.pix.id()).unwrap().is_primary());
        let actions = setup.accounts.actions();
        assert_eq!(actions.len(), 2);
        assert_eq!(actions[0].entity_id, setup.bank.id());
        assert_eq!(actions[0].before.as_ref().unwrap()["primary"], false);
        assert_eq!(actions[0].after.as_ref().unwrap()["primary"], true);
        assert_eq!(actions[1].entity_id, setup.pix.id());
        assert_eq!(actions[1].action, "party.partner_payment_account.update");
        assert_eq!(actions[1].after.as_ref().unwrap()["primary"], false);
    }

    #[tokio::test]
    async fn ac2_primary_false_is_invalid() {
        let setup = setup();
        let mut request = empty(&setup.pix);
        request.primary = Some(false);

        assert_eq!(
            invalid_field(&setup, request).await,
            ("primary", "Escolha outra conta como principal.".to_string())
        );
    }

    #[tokio::test]
    async fn making_the_primary_primary_again_changes_nothing() {
        let setup = setup();
        let mut request = empty(&setup.pix);
        request.primary = Some(true);

        let updated = setup
            .usecase
            .handle(&clerk(&setup.company), request)
            .await
            .unwrap()
            .data;

        assert_eq!(updated, setup.pix);
        assert!(setup.accounts.actions().is_empty());
        assert!(setup.accounts.events().is_empty());
    }

    #[tokio::test]
    async fn ac8_the_method_never_changes() {
        let setup = setup();
        let mut request = empty(&setup.pix);
        request.method = Some(PaymentMethod::BankAccount);

        assert_eq!(
            invalid_field(&setup, request).await,
            (
                "method",
                "A forma de pagamento não muda. Cadastre outra conta.".to_string()
            )
        );
    }

    #[tokio::test]
    async fn ac8_a_bank_accounts_fields_on_a_pix_account_are_invalid_on_method() {
        let setup = setup();
        let mut request = empty(&setup.pix);
        request.bank_account = Some(BankAccountInput {
            number: Some("1".to_string()),
            ..BankAccountInput::default()
        });

        assert_eq!(invalid_field(&setup, request).await.0, "method");
    }

    #[tokio::test]
    async fn pix_fields_on_a_bank_account_are_invalid_on_method() {
        let setup = setup();
        let mut request = empty(&setup.bank);
        request.pix = Some(PixInput {
            key_type: None,
            key: Some("joao@example.com".to_string()),
        });

        assert_eq!(invalid_field(&setup, request).await.0, "method");
    }

    #[tokio::test]
    async fn changes_the_pix_key_checking_it_by_its_type() {
        let setup = setup();
        let mut request = empty(&setup.pix);
        request.pix = Some(PixInput {
            key_type: Some(PixKeyType::Email),
            key: Some("Joao@Example.com".to_string()),
        });

        let updated = setup
            .usecase
            .handle(&clerk(&setup.company), request)
            .await
            .unwrap()
            .data;

        let key = updated.details().pix_key().unwrap();
        assert_eq!(key.key_type(), PixKeyType::Email);
        assert_eq!(key.as_str(), "joao@example.com");
    }

    #[tokio::test]
    async fn ac3_a_new_key_type_that_does_not_match_the_stored_key_is_invalid() {
        let setup = setup();
        let mut request = empty(&setup.pix);
        request.pix = Some(PixInput {
            key_type: Some(PixKeyType::Random),
            key: None,
        });

        assert_eq!(invalid_field(&setup, request).await.0, "pix_key");
    }

    #[tokio::test]
    async fn changes_one_bank_field_and_keeps_the_others() {
        let setup = setup();
        let mut request = empty(&setup.bank);
        request.bank_account = Some(BankAccountInput {
            kind: Some(BankAccountKind::Savings),
            ..BankAccountInput::default()
        });

        let updated = setup
            .usecase
            .handle(&clerk(&setup.company), request)
            .await
            .unwrap()
            .data;

        let bank = updated.details().bank_account().unwrap();
        assert_eq!(bank.kind(), BankAccountKind::Savings);
        assert_eq!(bank.number(), "12345-6");
    }

    #[tokio::test]
    async fn ac4_a_blank_bank_field_is_invalid_on_that_field() {
        let setup = setup();
        let mut request = empty(&setup.bank);
        request.bank_account = Some(BankAccountInput {
            branch: Some(" ".to_string()),
            ..BankAccountInput::default()
        });

        assert_eq!(invalid_field(&setup, request).await.0, "branch");
    }

    #[tokio::test]
    async fn ac5_an_update_repeating_another_accounts_key_is_already_registered() {
        let setup = setup();
        let accounts = Arc::new(FakePaymentAccountRepository::with(vec![
            setup.pix.clone(),
            payment_account(
                &setup.joao,
                pix(PixKeyType::Email, "joao@example.com"),
                false,
            ),
        ]));
        let usecase = UpdatePaymentAccountUseCase::new(
            accounts.clone(),
            Arc::new(FakePartnerRepository::with(vec![setup.joao.clone()])),
            Arc::new(FakeCompanyRepository::with(vec![setup.company.clone()])),
        );
        let mut request = empty(&setup.pix);
        request.pix = Some(PixInput {
            key_type: Some(PixKeyType::Email),
            key: Some("joao@example.com".to_string()),
        });

        match usecase.handle(&clerk(&setup.company), request).await {
            Err(UseCaseError::Conflict { code, .. }) => assert_eq!(code, "payment_account_exists"),
            other => panic!("expected conflict, got {:?}", other.err()),
        }
        assert!(accounts.actions().is_empty());
    }

    #[tokio::test]
    async fn the_holder_and_the_notes_are_set_and_cleared() {
        let setup = setup();
        let actor = clerk(&setup.company);
        let mut set = empty(&setup.bank);
        set.holder = Some(Some(HolderInput {
            name: Some("Maria".to_string()),
            document: Some("111.444.777-35".to_string()),
        }));
        set.notes = Some(Some("conta da esposa".to_string()));
        let with_holder = setup.usecase.handle(&actor, set).await.unwrap().data;
        let mut clear = empty(&setup.bank);
        clear.holder = Some(None);
        clear.notes = Some(None);

        let cleared = setup.usecase.handle(&actor, clear).await.unwrap().data;

        assert_eq!(
            with_holder.holder().unwrap().document().as_str(),
            "11144477735"
        );
        assert_eq!(with_holder.notes(), Some("conta da esposa"));
        assert_eq!(cleared.holder(), None);
        assert_eq!(cleared.notes(), None);
        assert_eq!(setup.accounts.actions().len(), 2);
    }

    #[tokio::test]
    async fn ac6_a_holder_without_its_document_is_invalid() {
        let setup = setup();
        let mut request = empty(&setup.bank);
        request.holder = Some(Some(HolderInput {
            name: Some("Maria".to_string()),
            document: None,
        }));

        assert_eq!(
            invalid_field(&setup, request).await,
            (
                "holder",
                "Informe o nome e o CPF ou CNPJ do titular.".to_string()
            )
        );
    }

    #[tokio::test]
    async fn an_update_that_changes_nothing_writes_nothing() {
        let setup = setup();
        let mut request = empty(&setup.bank);
        request.bank_account = Some(BankAccountInput {
            number: Some(" 12345-6 ".to_string()),
            ..BankAccountInput::default()
        });
        request.holder = Some(None);
        request.notes = Some(Some("  ".to_string()));

        setup
            .usecase
            .handle(&clerk(&setup.company), request)
            .await
            .unwrap();

        assert!(setup.accounts.actions().is_empty());
        assert!(setup.accounts.events().is_empty());
    }

    #[tokio::test]
    async fn ac10_publishes_the_change_as_updated_with_whether_it_is_the_primary() {
        let setup = setup();
        let user_id = Uuid::now_v7();
        let actor = restricted_in(&setup.company, user_id, &["partner_payment_account:update"]);
        let mut request = empty(&setup.bank);
        request.primary = Some(true);

        setup.usecase.handle(&actor, request).await.unwrap();

        let events = setup.accounts.events();
        assert_eq!(events.len(), 1);
        assert_eq!(
            decode::<PartnerPaymentAccountChanged>(&events[0]),
            PartnerPaymentAccountChanged {
                company_id: setup.company.id(),
                company_name: "Cerealista Boa Safra".to_string(),
                partner_id: setup.joao.id(),
                partner_name: "João".to_string(),
                account_id: setup.bank.id(),
                method: "bank_account".to_string(),
                change: "updated".to_string(),
                primary: true,
                changed_by: Some(user_id),
            }
        );
        assert!(!events[0].payload.to_string().contains("12345-6"));
    }

    #[tokio::test]
    async fn ac11_the_audit_keeps_before_and_after_with_the_personal_fields() {
        let setup = setup();
        let mut request = empty(&setup.bank);
        request.notes = Some(Some("conta da esposa".to_string()));

        setup
            .usecase
            .handle(&clerk(&setup.company), request)
            .await
            .unwrap();

        let action = &setup.accounts.actions()[0];
        assert_eq!(action.action, "party.partner_payment_account.update");
        assert_eq!(action.personal_fields, PERSONAL_FIELDS);
        assert_eq!(action.subject_ids, [setup.joao.id()]);
        assert!(action.before.as_ref().unwrap()["notes"].is_null());
        assert_eq!(action.after.as_ref().unwrap()["notes"], "conta da esposa");
    }

    #[tokio::test]
    async fn ac5_an_update_repeating_another_bank_account_is_already_registered() {
        let setup = setup();
        let second = payment_account(&setup.joao, bank("99999-9"), false);
        let accounts = Arc::new(FakePaymentAccountRepository::with(vec![
            setup.pix.clone(),
            setup.bank.clone(),
            second.clone(),
        ]));
        let usecase = UpdatePaymentAccountUseCase::new(
            accounts.clone(),
            Arc::new(FakePartnerRepository::with(vec![setup.joao.clone()])),
            Arc::new(FakeCompanyRepository::with(vec![setup.company.clone()])),
        );
        let mut request = empty(&second);
        request.bank_account = Some(BankAccountInput {
            number: Some("12345-6".to_string()),
            ..BankAccountInput::default()
        });

        match usecase.handle(&clerk(&setup.company), request).await {
            Err(UseCaseError::Conflict { code, message }) => {
                assert_eq!(code, "payment_account_exists");
                assert_eq!(message, "Esta conta já está cadastrada para este parceiro.");
            }
            other => panic!("expected conflict, got {:?}", other.err()),
        }
        assert!(accounts.actions().is_empty());
        assert!(accounts.events().is_empty());
    }

    #[tokio::test]
    async fn a_pix_or_bank_object_on_a_cash_account_is_invalid_on_method() {
        let setup = setup();
        let cash = payment_account(&setup.joao, PaymentDetails::Cash, false);
        let usecase = UpdatePaymentAccountUseCase::new(
            Arc::new(FakePaymentAccountRepository::with(vec![
                setup.pix.clone(),
                cash.clone(),
            ])),
            Arc::new(FakePartnerRepository::with(vec![setup.joao.clone()])),
            Arc::new(FakeCompanyRepository::with(vec![setup.company.clone()])),
        );
        let mut with_pix = empty(&cash);
        with_pix.pix = Some(PixInput {
            key_type: Some(PixKeyType::Email),
            key: Some("a@b.com".to_string()),
        });
        let mut with_bank = empty(&cash);
        with_bank.bank_account = Some(BankAccountInput::default());

        for request in [with_pix, with_bank] {
            match usecase.handle(&clerk(&setup.company), request).await {
                Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => {
                    assert_eq!(field, "method");
                    assert_eq!(
                        message,
                        "A forma de pagamento não muda. Cadastre outra conta."
                    );
                }
                other => panic!("expected invalid, got {:?}", other.err()),
            }
        }
    }

    #[tokio::test]
    async fn changing_the_primarys_notes_keeps_it_primary_and_unmarks_nobody() {
        let setup = setup();
        let mut request = empty(&setup.pix);
        request.notes = Some(Some("chave principal".to_string()));

        let updated = setup
            .usecase
            .handle(&clerk(&setup.company), request)
            .await
            .unwrap()
            .data;

        assert!(updated.is_primary());
        assert!(!setup.accounts.stored(setup.bank.id()).unwrap().is_primary());
        let actions = setup.accounts.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].entity_id, setup.pix.id());
        let events = setup.accounts.events();
        assert_eq!(events.len(), 1);
        let told = decode::<PartnerPaymentAccountChanged>(&events[0]);
        assert_eq!(told.change, "updated");
        assert!(told.primary);
        assert_eq!(told.account_id, setup.pix.id());
    }

    #[tokio::test]
    async fn ac10_changing_the_holder_is_told_without_the_holders_data() {
        let setup = setup();
        let mut request = empty(&setup.bank);
        request.holder = Some(Some(HolderInput {
            name: Some("Maria da Silva".to_string()),
            document: Some("111.444.777-35".to_string()),
        }));
        request.notes = Some(Some("conta da esposa".to_string()));

        setup
            .usecase
            .handle(&clerk(&setup.company), request)
            .await
            .unwrap();

        let events = setup.accounts.events();
        assert_eq!(events.len(), 1);
        let told = decode::<PartnerPaymentAccountChanged>(&events[0]);
        assert_eq!(told.change, "updated");
        assert!(!told.primary);
        let payload = events[0].payload.to_string();
        for private in [
            "Maria da Silva",
            "11144477735",
            "conta da esposa",
            "12345-6",
            "1234-5",
        ] {
            assert!(!payload.contains(private), "{private}");
        }
    }

    #[tokio::test]
    async fn ac10_an_integration_key_updating_is_told_as_nobody() {
        let setup = setup();
        let key = Actor::integration(
            None,
            Uuid::now_v7(),
            setup.company.id(),
            ["partner_payment_account:update".to_string()].into(),
        );
        let mut request = empty(&setup.bank);
        request.primary = Some(true);

        setup.usecase.handle(&key, request).await.unwrap();

        let event = decode::<PartnerPaymentAccountChanged>(&setup.accounts.events()[0]);
        assert_eq!(event.changed_by, None);
        assert!(event.primary);
    }

    #[tokio::test]
    async fn a_removed_account_is_not_found() {
        let company = company_owned_by(Uuid::now_v7());
        let joao = partner(company.id(), "João", "52998224725");
        let mut removed = payment_account(&joao, PaymentDetails::Cash, true);
        removed.remove();
        let usecase = UpdatePaymentAccountUseCase::new(
            Arc::new(FakePaymentAccountRepository::with(vec![removed.clone()])),
            Arc::new(FakePartnerRepository::with(vec![joao])),
            Arc::new(FakeCompanyRepository::with(vec![company.clone()])),
        );
        let mut request = empty(&removed);
        request.notes = Some(Some("x".to_string()));

        assert!(matches!(
            usecase.handle(&clerk(&company), request).await,
            Err(UseCaseError::NotFound("payment_account"))
        ));
    }

    #[tokio::test]
    async fn ac9_requires_partner_payment_account_update() {
        let setup = setup();
        let actor = restricted_in(
            &setup.company,
            Uuid::now_v7(),
            &["partner_payment_account:create", "partner:update"],
        );
        let mut request = empty(&setup.bank);
        request.primary = Some(true);

        assert!(matches!(
            setup.usecase.handle(&actor, request).await,
            Err(UseCaseError::Forbidden("partner_payment_account:update"))
        ));
        assert!(setup.accounts.actions().is_empty());
    }

    #[tokio::test]
    async fn the_owner_updates_without_a_permission_list() {
        let setup = setup();
        let mut request = empty(&setup.bank);
        request.primary = Some(true);

        assert!(
            setup
                .usecase
                .handle(&owner_of(&setup.company, Uuid::now_v7()), request)
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn an_account_of_a_removed_partner_is_not_found() {
        let setup = setup_with(true);
        let mut request = empty(&setup.bank);
        request.primary = Some(true);

        assert!(matches!(
            setup.usecase.handle(&clerk(&setup.company), request).await,
            Err(UseCaseError::NotFound("partner"))
        ));
    }

    #[tokio::test]
    async fn an_account_of_another_partner_is_not_found() {
        let setup = setup();
        let maria = partner(setup.company.id(), "Maria", "11144477735");
        let mut request = empty(&setup.bank);
        request.partner_id = maria.id();
        let usecase = UpdatePaymentAccountUseCase::new(
            setup.accounts.clone(),
            Arc::new(FakePartnerRepository::with(vec![setup.joao.clone(), maria])),
            Arc::new(FakeCompanyRepository::with(vec![setup.company.clone()])),
        );

        assert!(matches!(
            usecase.handle(&clerk(&setup.company), request).await,
            Err(UseCaseError::NotFound("payment_account"))
        ));
    }

    #[tokio::test]
    async fn an_account_of_another_company_is_not_found() {
        let setup = setup();
        let elsewhere = company_owned_by(Uuid::now_v7());
        let mut request = empty(&setup.bank);
        request.primary = Some(true);

        assert!(matches!(
            setup.usecase.handle(&clerk(&elsewhere), request).await,
            Err(UseCaseError::NotFound("partner"))
        ));
        assert!(setup.accounts.actions().is_empty());
    }
}
