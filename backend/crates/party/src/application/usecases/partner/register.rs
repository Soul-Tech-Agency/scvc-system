use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{Attempt, Outcome, RequestKey, key_reused, once, record_removed};
use shared_kernel::value_objects::{AddressFields, PartnerType, Phone};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    PERSONAL_FIELDS, PartnerPhoneInput, address, document, partner_json, phones, state_registration,
};
use crate::application::repositories::traits::partner_repository::PartnerRepository;
use crate::application::usecases::conflict;
use crate::enterprise::entities::partner::Partner;
use crate::enterprise::value_objects::partner::person_kind::PersonKind;
use crate::enterprise::value_objects::partner::phones::PartnerPhones;

pub struct RegisterPartnerRequest {
    pub name: String,
    pub phone: Option<String>,
    pub phones: Option<Vec<PartnerPhoneInput>>,
    pub document: Option<String>,
    pub person_kind: Option<PersonKind>,
    pub types: Vec<PartnerType>,
    pub state_registration: Option<String>,
    pub address: Option<AddressFields>,
    pub retry: Option<RequestKey>,
}

pub struct RegisterPartnerResponse {
    pub data: Partner,
    /// The partner an earlier request with the same key saved; this one saved nothing.
    pub replayed: bool,
}

pub struct RegisterPartnerUseCase {
    partner_repository: Arc<dyn PartnerRepository>,
}

impl RegisterPartnerRequest {
    fn partner(&self, company_id: Uuid) -> Result<Partner, UseCaseError> {
        let phones = match phones(self.phone.as_deref(), self.phones.as_deref(), None)? {
            Some(phones) => phones,
            None => match self
                .phone
                .as_deref()
                .filter(|phone| !phone.trim().is_empty())
            {
                Some(phone) => PartnerPhones::single(Phone::new(phone)?),
                None => PartnerPhones::empty(),
            },
        };
        Ok(Partner::new(
            company_id,
            &self.name,
            phones,
            document(self.document.as_deref())?,
            self.person_kind,
            self.types.clone(),
            state_registration(self.state_registration.as_deref())?,
            address(self.address.clone())?,
        )?)
    }
}

impl RegisterPartnerUseCase {
    pub fn new(partner_repository: Arc<dyn PartnerRepository>) -> Self {
        Self { partner_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterPartnerRequest,
    ) -> Result<RegisterPartnerResponse, UseCaseError> {
        actor.require("partner:create")?;
        let attempt = request
            .retry
            .clone()
            .map(|retry| Attempt::new(actor, retry))
            .transpose()?;

        let outcome = once(
            attempt.as_ref(),
            |attempt| self.partner_repository.find_attempt(attempt),
            self.save(actor, &request, attempt.as_ref()),
        )
        .await?;
        match outcome {
            Outcome::Saved(partner) => Ok(RegisterPartnerResponse {
                data: partner,
                replayed: false,
            }),
            Outcome::Replayed(id) => {
                let partner = self
                    .partner_repository
                    .find_by_id(actor.company_id(), id)
                    .await?
                    .ok_or_else(record_removed)?;
                if !actor.has("partner:read")
                    && !partner.is_as_registered(request.partner(actor.company_id())?)
                {
                    return Err(key_reused());
                }
                Ok(RegisterPartnerResponse {
                    data: partner,
                    replayed: true,
                })
            }
        }
    }

    async fn save(
        &self,
        actor: &Actor,
        request: &RegisterPartnerRequest,
        attempt: Option<&Attempt>,
    ) -> Result<Partner, UseCaseError> {
        let partner = request.partner(actor.company_id())?;

        if let Some(document) = partner.document()
            && self
                .partner_repository
                .document_taken(actor.company_id(), document, None)
                .await?
        {
            return Err(conflict(
                "partner_document_in_use",
                "Já existe um parceiro com este CPF ou CNPJ nesta companhia.",
            ));
        }

        let action = ActionPerformed::new(actor, "party.partner.register", "partner", partner.id())
            .after(partner_json(&partner))
            .personal_fields(PERSONAL_FIELDS)
            .subject_ids([partner.id()]);
        match attempt {
            Some(attempt) => {
                self.partner_repository
                    .register_attempt(&partner, &action, attempt)
                    .await?
            }
            None => self.partner_repository.register(&partner, &action).await?,
        }

        Ok(partner)
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::repositories::fakes::partner_repository::FakePartnerRepository;
    use crate::application::usecases::fixtures::{company_owned_by, partner, restricted_in};
    use crate::application::usecases::partner::address_fields;
    use crate::enterprise::entities::company::Company;

    fn request() -> RegisterPartnerRequest {
        RegisterPartnerRequest {
            retry: None,
            name: "João da Silva".to_string(),
            phone: Some("(14) 98888-7777".to_string()),
            phones: None,
            document: Some("529.982.247-25".to_string()),
            person_kind: None,
            types: vec![PartnerType::Producer, PartnerType::Driver],
            state_registration: Some("110.042.490.114".to_string()),
            address: Some(address_fields()),
        }
    }

    fn actor(company: &Company) -> Actor {
        restricted_in(company, Uuid::now_v7(), &["partner:create"])
    }

    #[tokio::test]
    async fn registers_a_partner_in_the_active_company() {
        let company = company_owned_by(Uuid::now_v7());
        let repository = Arc::new(FakePartnerRepository::default());

        let partner = RegisterPartnerUseCase::new(repository.clone())
            .handle(&actor(&company), request())
            .await
            .unwrap()
            .data;

        assert_eq!(partner.company_id(), company.id());
        assert_eq!(partner.document().unwrap().as_str(), "52998224725");
        assert_eq!(partner.phone().unwrap().as_str(), "+5514988887777");
        assert_eq!(
            partner.state_registration().unwrap().as_str(),
            "110042490114"
        );
        assert_eq!(partner.address().unwrap().zip(), "17010000");
        assert_eq!(repository.stored(partner.id()), Some(partner));
    }

    #[tokio::test]
    async fn the_state_registration_and_the_address_are_optional() {
        let company = company_owned_by(Uuid::now_v7());
        let repository = Arc::new(FakePartnerRepository::default());
        let mut request = request();
        request.state_registration = Some("  ".to_string());
        request.address = None;

        let partner = RegisterPartnerUseCase::new(repository)
            .handle(&actor(&company), request)
            .await
            .unwrap()
            .data;

        assert_eq!(partner.state_registration(), None);
        assert_eq!(partner.address(), None);
    }

    #[tokio::test]
    async fn audits_with_the_partners_personal_fields() {
        let company = company_owned_by(Uuid::now_v7());
        let repository = Arc::new(FakePartnerRepository::default());

        let partner = RegisterPartnerUseCase::new(repository.clone())
            .handle(&actor(&company), request())
            .await
            .unwrap()
            .data;

        let action = &repository.actions()[0];
        assert_eq!(action.action, "party.partner.register");
        assert_eq!(action.personal_fields, PERSONAL_FIELDS);
        let after = action.after.as_ref().unwrap();
        assert_eq!(after["state_registration"], "110042490114");
        assert_eq!(after["address"]["street"], "Rua das Flores");
        assert_eq!(after["address"]["zip"], "17010000");
        assert_eq!(action.subject_ids, [partner.id()]);
        assert_eq!(
            action.after.as_ref().unwrap()["types"],
            serde_json::json!(["producer", "driver"])
        );
        assert_eq!(
            action.after.as_ref().unwrap()["address"]["city_code"],
            "3506003"
        );
    }

    #[tokio::test]
    async fn every_personal_field_of_the_audit_points_to_a_value_of_the_registered_partner() {
        let company = company_owned_by(Uuid::now_v7());
        let repository = Arc::new(FakePartnerRepository::default());
        let mut request = request();
        let mut fields = address_fields();
        fields.complement = Some("Sala 2".to_string());
        request.address = Some(fields);

        RegisterPartnerUseCase::new(repository.clone())
            .handle(&actor(&company), request)
            .await
            .unwrap();

        let action = &repository.actions()[0];
        let after = action.after.as_ref().unwrap();
        assert_eq!(after["address"]["number"], "100");
        assert_eq!(after["address"]["complement"], "Sala 2");
        assert_eq!(after["address"]["district"], "Centro");
        for pointer in &action.personal_fields {
            assert!(
                after
                    .pointer(pointer)
                    .is_some_and(|value| value.is_string() || value.is_array()),
                "{pointer}"
            );
        }
    }

    #[tokio::test]
    async fn a_partner_without_state_registration_and_address_is_audited_with_the_same_fields() {
        let company = company_owned_by(Uuid::now_v7());
        let repository = Arc::new(FakePartnerRepository::default());
        let mut request = request();
        request.state_registration = None;
        request.address = None;

        let partner = RegisterPartnerUseCase::new(repository.clone())
            .handle(&actor(&company), request)
            .await
            .unwrap()
            .data;

        let action = &repository.actions()[0];
        let after = action.after.as_ref().unwrap();
        assert_eq!(action.personal_fields, PERSONAL_FIELDS);
        assert_eq!(action.subject_ids, [partner.id()]);
        assert!(after["state_registration"].is_null());
        assert!(after["address"].is_null());
    }

    #[tokio::test]
    async fn rejects_a_document_already_used_in_the_company() {
        let company = company_owned_by(Uuid::now_v7());
        let existing = partner(company.id(), "Outro", "52998224725");
        let repository = Arc::new(FakePartnerRepository::with(vec![existing]));

        match RegisterPartnerUseCase::new(repository.clone())
            .handle(&actor(&company), request())
            .await
        {
            Err(UseCaseError::Conflict { code, .. }) => {
                assert_eq!(code, "partner_document_in_use")
            }
            other => panic!("expected conflict, got {:?}", other.err()),
        }
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn the_same_document_is_free_in_another_company_and_after_removal() {
        let company = company_owned_by(Uuid::now_v7());
        let elsewhere = partner(Uuid::now_v7(), "Outro", "52998224725");
        let mut removed = partner(company.id(), "Antigo", "52998224725");
        removed.remove();
        let repository = Arc::new(FakePartnerRepository::with(vec![elsewhere, removed]));

        assert!(
            RegisterPartnerUseCase::new(repository)
                .handle(&actor(&company), request())
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn needs_at_least_one_type() {
        let company = company_owned_by(Uuid::now_v7());
        let repository = Arc::new(FakePartnerRepository::default());
        let mut request = request();
        request.types = vec![];

        assert!(matches!(
            RegisterPartnerUseCase::new(repository)
                .handle(&actor(&company), request)
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "types",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn rejects_an_invalid_city_code() {
        let company = company_owned_by(Uuid::now_v7());
        let repository = Arc::new(FakePartnerRepository::default());
        let mut request = request();
        let mut fields = address_fields();
        fields.city_code = "35060".to_string();
        request.address = Some(fields);

        assert!(matches!(
            RegisterPartnerUseCase::new(repository)
                .handle(&actor(&company), request)
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "city_code",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn requires_partner_create() {
        let company = company_owned_by(Uuid::now_v7());
        let repository = Arc::new(FakePartnerRepository::default());
        let actor = restricted_in(&company, Uuid::now_v7(), &["partner:read"]);

        assert!(matches!(
            RegisterPartnerUseCase::new(repository)
                .handle(&actor, request())
                .await,
            Err(UseCaseError::Forbidden("partner:create"))
        ));
    }

    async fn rejects(request: RegisterPartnerRequest, field: &str) {
        let company = company_owned_by(Uuid::now_v7());
        let repository = Arc::new(FakePartnerRepository::default());

        match RegisterPartnerUseCase::new(repository.clone())
            .handle(&actor(&company), request)
            .await
        {
            Err(UseCaseError::Domain(DomainError::Invalid { field: found, .. })) => {
                assert_eq!(found, field)
            }
            other => panic!("expected invalid {field}, got {:?}", other.err()),
        }
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn rejects_an_empty_name() {
        let mut request = request();
        request.name = "   ".to_string();

        rejects(request, "name").await;
    }

    #[tokio::test]
    async fn rejects_an_invalid_phone() {
        let mut request = request();
        request.phone = Some("123".to_string());

        rejects(request, "phone").await;
    }

    fn item(phone: &str, label: Option<&str>, is_main: bool) -> PartnerPhoneInput {
        PartnerPhoneInput {
            phone: phone.to_string(),
            label: label.map(|label| Some(label.to_string())),
            is_main,
        }
    }

    #[tokio::test]
    async fn registers_several_phones_with_the_main_first_and_audits_them() {
        let company = company_owned_by(Uuid::now_v7());
        let repository = Arc::new(FakePartnerRepository::default());
        let mut request = request();
        request.phone = None;
        request.phones = Some(vec![
            item("(14) 3222-1111", Some("Fazenda"), false),
            item("(14) 98888-7777", Some("Celular"), true),
        ]);

        let partner = RegisterPartnerUseCase::new(repository.clone())
            .handle(&actor(&company), request)
            .await
            .unwrap()
            .data;

        assert_eq!(partner.phone().unwrap().as_str(), "+5514988887777");
        assert_eq!(partner.phones().others().len(), 1);
        assert_eq!(
            partner.phones().others()[0].phone().as_str(),
            "+551432221111"
        );
        let after = repository.actions()[0].after.clone().unwrap();
        assert_eq!(after["phone"], "+5514988887777");
        assert_eq!(after["phones"][1]["label"], "Fazenda");
        assert!(
            repository.actions()[0]
                .personal_fields
                .contains(&"/phones".to_string())
        );
    }

    #[tokio::test]
    async fn phone_with_phones_must_be_the_main() {
        let mut both = request();
        both.phones = Some(vec![item("(14) 3222-1111", None, true)]);
        rejects(both, "phone").await;

        let mut agreeing = request();
        agreeing.phones = Some(vec![
            item("+5514988887777", None, true),
            item("(14) 3222-1111", None, false),
        ]);
        let company = company_owned_by(Uuid::now_v7());
        let partner = RegisterPartnerUseCase::new(Arc::new(FakePartnerRepository::default()))
            .handle(&actor(&company), agreeing)
            .await
            .unwrap()
            .data;
        assert_eq!(partner.phones().as_slice().len(), 2);
    }

    #[tokio::test]
    async fn a_partner_needs_no_phone() {
        let company = company_owned_by(Uuid::now_v7());
        for (phone, phones) in [
            (None, None),
            (None, Some(vec![])),
            (Some("  ".to_string()), None),
        ] {
            let mut request = request();
            request.phone = phone;
            request.phones = phones;
            let partner = RegisterPartnerUseCase::new(Arc::new(FakePartnerRepository::default()))
                .handle(&actor(&company), request)
                .await
                .unwrap()
                .data;

            assert!(partner.phones().is_empty());
            assert!(partner.phone().is_none());
        }

        let mut no_document = request();
        no_document.phone = None;
        no_document.document = Some(String::new());
        rejects(no_document, "person_kind").await;
    }

    #[tokio::test]
    async fn registers_without_document_and_phone_as_an_incomplete_partner() {
        use crate::enterprise::value_objects::partner::missing_field::MissingField;

        let company = company_owned_by(Uuid::now_v7());
        for document in [None, Some(String::new()), Some("   ".to_string())] {
            let repository = Arc::new(FakePartnerRepository::default());
            let mut request = request();
            request.phone = None;
            request.document = document;
            request.person_kind = Some(PersonKind::Company);

            let partner = RegisterPartnerUseCase::new(repository.clone())
                .handle(&actor(&company), request)
                .await
                .unwrap()
                .data;

            assert_eq!(partner.document(), None);
            assert_eq!(partner.person_kind(), PersonKind::Company);
            assert!(partner.incomplete());
            assert_eq!(
                partner.missing_fields(),
                [MissingField::Document, MissingField::Phone]
            );
            assert_eq!(repository.stored(partner.id()), Some(partner));
            let after = repository.actions()[0].after.clone().unwrap();
            assert!(after["document"].is_null());
            assert_eq!(after["person_kind"], "company");
        }
    }

    #[tokio::test]
    async fn the_kind_follows_the_document_and_a_disagreeing_kind_is_refused_on_document() {
        let company = company_owned_by(Uuid::now_v7());
        let partner = RegisterPartnerUseCase::new(Arc::new(FakePartnerRepository::default()))
            .handle(&actor(&company), request())
            .await
            .unwrap()
            .data;
        assert_eq!(partner.person_kind(), PersonKind::Individual);

        let mut request = request();
        request.person_kind = Some(PersonKind::Company);
        rejects(request, "document").await;
    }

    #[tokio::test]
    async fn two_partners_without_a_document_in_one_company_are_both_saved() {
        let company = company_owned_by(Uuid::now_v7());
        let repository = Arc::new(FakePartnerRepository::default());
        for _ in 0..2 {
            let mut request = request();
            request.document = None;
            request.person_kind = Some(PersonKind::Individual);
            RegisterPartnerUseCase::new(repository.clone())
                .handle(&actor(&company), request)
                .await
                .unwrap();
        }

        assert_eq!(repository.actions().len(), 2);
    }

    #[tokio::test]
    async fn rejects_an_invalid_phone_list_on_phones() {
        for list in [
            vec![item("14988887777", None, false)],
            vec![
                item("14988887777", None, true),
                item("(14) 98888-7777", None, false),
            ],
            vec![item("123", None, true)],
            (1..=6)
                .map(|index| item(&format!("1498888777{index}"), None, index == 1))
                .collect(),
        ] {
            let mut request = request();
            request.phone = None;
            request.phones = Some(list);
            rejects(request, "phones").await;
        }
    }

    #[tokio::test]
    async fn rejects_an_invalid_document() {
        let mut request = request();
        request.document = Some("529.982.247-24".to_string());

        rejects(request, "document").await;
    }

    #[tokio::test]
    async fn rejects_duplicated_types() {
        let mut request = request();
        request.types = vec![PartnerType::Customer, PartnerType::Customer];

        rejects(request, "types").await;
    }

    #[tokio::test]
    async fn rejects_an_invalid_state_registration() {
        let mut request = request();
        request.state_registration = Some("12A45".to_string());

        rejects(request, "state_registration").await;
    }

    #[tokio::test]
    async fn rejects_an_invalid_state() {
        let mut request = request();
        let mut fields = address_fields();
        fields.state = "XX".to_string();
        request.address = Some(fields);

        rejects(request, "state").await;
    }

    #[tokio::test]
    async fn accepts_a_cnpj_with_letters() {
        let company = company_owned_by(Uuid::now_v7());
        let repository = Arc::new(FakePartnerRepository::default());
        let mut request = request();
        request.document = Some("12.ABC.345/01DE-35".to_string());

        let partner = RegisterPartnerUseCase::new(repository)
            .handle(&actor(&company), request)
            .await
            .unwrap()
            .data;

        assert_eq!(partner.document().unwrap().as_str(), "12ABC34501DE35");
    }

    #[tokio::test]
    async fn the_exempt_registration_is_kept_in_capitals() {
        let company = company_owned_by(Uuid::now_v7());
        let repository = Arc::new(FakePartnerRepository::default());
        let mut request = request();
        request.state_registration = Some("isento".to_string());

        let partner = RegisterPartnerUseCase::new(repository)
            .handle(&actor(&company), request)
            .await
            .unwrap()
            .data;

        assert_eq!(partner.state_registration().unwrap().as_str(), "ISENTO");
    }

    #[tokio::test]
    async fn the_audit_record_has_no_before_and_no_event_is_published() {
        let company = company_owned_by(Uuid::now_v7());
        let repository = Arc::new(FakePartnerRepository::default());

        RegisterPartnerUseCase::new(repository.clone())
            .handle(&actor(&company), request())
            .await
            .unwrap();

        let action = &repository.actions()[0];
        assert_eq!(action.before, None);
        assert_eq!(action.entity, "partner");
        assert_eq!(action.company_id, Some(company.id()));
        assert!(repository.events().is_empty());
    }

    #[tokio::test]
    async fn the_owner_registers_without_a_permission_list() {
        let owner_id = Uuid::now_v7();
        let company = company_owned_by(owner_id);
        let repository = Arc::new(FakePartnerRepository::default());

        assert!(
            RegisterPartnerUseCase::new(repository)
                .handle(
                    &crate::application::usecases::fixtures::owner_of(&company, owner_id),
                    request()
                )
                .await
                .is_ok()
        );
    }
}
