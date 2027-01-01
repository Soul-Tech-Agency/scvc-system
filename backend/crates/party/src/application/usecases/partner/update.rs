use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::{AddressFields, PartnerType, Phone};
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::{
    PERSONAL_FIELDS, PartnerPhoneInput, address, document, partner_json, phones, state_registration,
};
use crate::application::repositories::traits::partner_document_repository::PartnerDocumentRepository;
use crate::application::repositories::traits::partner_repository::PartnerRepository;
use crate::application::usecases::conflict;
use crate::application::usecases::partner_document::carrier_single_document;
use crate::enterprise::entities::partner::Partner;
use crate::enterprise::value_objects::partner::person_kind::PersonKind;
use crate::enterprise::value_objects::partner::phones::PartnerPhones;

pub struct UpdatePartnerRequest {
    pub id: Uuid,
    pub name: Option<String>,
    pub phone: Option<String>,
    pub phones: Option<Vec<PartnerPhoneInput>>,
    pub document: Option<Option<String>>,
    pub person_kind: Option<PersonKind>,
    pub types: Option<Vec<PartnerType>>,
    pub state_registration: Option<Option<String>>,
    pub address: Option<Option<AddressFields>>,
}

pub struct UpdatePartnerResponse {
    pub data: Partner,
}

pub struct UpdatePartnerUseCase {
    partner_repository: Arc<dyn PartnerRepository>,
    document_repository: Arc<dyn PartnerDocumentRepository>,
}

impl UpdatePartnerUseCase {
    pub fn new(
        partner_repository: Arc<dyn PartnerRepository>,
        document_repository: Arc<dyn PartnerDocumentRepository>,
    ) -> Self {
        Self {
            partner_repository,
            document_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdatePartnerRequest,
    ) -> Result<UpdatePartnerResponse, UseCaseError> {
        actor.require("partner:update")?;

        let mut partner = self
            .partner_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("partner"))?;
        let before = partner_json(&partner);
        let previous = partner.clone();

        if let Some(name) = &request.name {
            partner.rename(name)?;
        }
        let stored = partner.phones().clone();
        match phones(
            request.phone.as_deref(),
            request.phones.as_deref(),
            Some(&stored),
        )? {
            Some(phones) => partner.change_phones(phones),
            None => {
                if let Some(phone) = &request.phone {
                    if phone.trim().is_empty() {
                        if !partner.phones().others().is_empty() {
                            return Err(DomainError::Invalid {
                                field: "phone",
                                message:
                                    "Informe o telefone principal ou remova os outros telefones."
                                        .to_string(),
                            }
                            .into());
                        }
                        partner.change_phones(PartnerPhones::empty());
                    } else {
                        partner.change_phone(Phone::new(phone)?)?;
                    }
                }
            }
        }
        if request.document.is_some() || request.person_kind.is_some() {
            let next = match &request.document {
                Some(value) => document(value.as_deref())?,
                None => partner.document().cloned(),
            };
            partner.change_document(next, request.person_kind)?;
        }
        if let Some(types) = request.types {
            partner.change_types(types)?;
        }
        if let Some(value) = &request.state_registration {
            partner.change_state_registration(state_registration(value.as_deref())?);
        }
        if let Some(fields) = request.address {
            partner.change_address(address(fields)?);
        }

        let after = partner_json(&partner);
        if before == after {
            return Ok(UpdatePartnerResponse { data: partner });
        }

        let changes_document = partner.document() != previous.document()
            || partner.state_registration() != previous.state_registration();
        let becomes_carrier = partner.types().contains(&PartnerType::Carrier)
            && !previous.types().contains(&PartnerType::Carrier);
        if (changes_document || becomes_carrier)
            && self
                .document_repository
                .list_by_partner(actor.company_id(), partner.id(), false)
                .await?
                .len()
                > 1
        {
            if !changes_document {
                return Err(carrier_single_document().on_field("types"));
            }
            return Err(DomainError::Rule {
                code: "partner_has_several_documents",
                message: "Este parceiro tem mais de um documento fiscal: altere-os em Documentos fiscais."
                    .to_string(),
            }
            .into());
        }

        if let Some(document) = partner.document()
            && Some(document) != previous.document()
            && self
                .partner_repository
                .document_taken(actor.company_id(), document, Some(partner.id()))
                .await?
        {
            return Err(conflict(
                "partner_document_in_use",
                "Já existe um parceiro com este CPF ou CNPJ nesta companhia.",
            ));
        }

        let action = ActionPerformed::new(actor, "party.partner.update", "partner", partner.id())
            .before(before)
            .after(after)
            .personal_fields(PERSONAL_FIELDS)
            .subject_ids([partner.id()]);
        self.partner_repository
            .update(&previous, &partner, &action)
            .await?;

        Ok(UpdatePartnerResponse { data: partner })
    }
}

#[cfg(test)]
mod tests {

    use super::*;
    use crate::application::repositories::fakes::partner_repository::FakePartnerRepository;
    use crate::application::usecases::fixtures::no_documents;
    use crate::application::usecases::fixtures::{company_owned_by, partner, restricted_in};
    use crate::application::usecases::partner::address_fields;
    use crate::enterprise::entities::company::Company;

    fn empty(id: Uuid) -> UpdatePartnerRequest {
        UpdatePartnerRequest {
            id,
            name: None,
            phone: None,
            phones: None,
            document: None,
            person_kind: None,
            types: None,
            state_registration: None,
            address: None,
        }
    }

    fn actor(company: &Company) -> Actor {
        restricted_in(company, Uuid::now_v7(), &["partner:update"])
    }

    fn setup() -> (Company, Partner, Arc<FakePartnerRepository>) {
        let company = company_owned_by(Uuid::now_v7());
        let mut existing = partner(company.id(), "João", "52998224725");
        existing.change_address(Some(
            shared_kernel::value_objects::Address::new(address_fields()).unwrap(),
        ));
        existing.change_state_registration(Some(
            crate::enterprise::value_objects::partner::state_registration::StateRegistration::new(
                "ISENTO",
            )
            .unwrap(),
        ));
        let repository = Arc::new(FakePartnerRepository::with(vec![existing.clone()]));
        (company, existing, repository)
    }

    #[tokio::test]
    async fn changes_only_the_fields_sent_and_audits() {
        let (company, existing, repository) = setup();
        let mut request = empty(existing.id());
        request.name = Some("João Pedro".to_string());
        request.types = Some(vec![PartnerType::Customer]);

        let updated = UpdatePartnerUseCase::new(repository.clone(), no_documents())
            .handle(&actor(&company), request)
            .await
            .unwrap()
            .data;

        assert_eq!(updated.name(), "João Pedro");
        assert_eq!(updated.types(), &[PartnerType::Customer]);
        assert_eq!(updated.phone(), existing.phone());
        assert_eq!(updated.address(), existing.address());
        assert_eq!(repository.stored(existing.id()), Some(updated));
        let action = &repository.actions()[0];
        assert_eq!(action.action, "party.partner.update");
        assert_eq!(action.before.as_ref().unwrap()["name"], "João");
        assert_eq!(action.personal_fields, PERSONAL_FIELDS);
        for json in [action.before.as_ref(), action.after.as_ref()].map(Option::unwrap) {
            assert_eq!(json["state_registration"], "ISENTO");
            assert_eq!(json["address"]["street"], "Rua das Flores");
            assert_eq!(json["address"]["zip"], "17010000");
        }
        assert_eq!(action.subject_ids, [existing.id()]);
    }

    #[tokio::test]
    async fn null_clears_the_address_and_the_state_registration() {
        let (company, existing, repository) = setup();
        let mut request = empty(existing.id());
        request.address = Some(None);
        request.state_registration = Some(None);

        let updated = UpdatePartnerUseCase::new(repository, no_documents())
            .handle(&actor(&company), request)
            .await
            .unwrap()
            .data;

        assert_eq!(updated.address(), None);
        assert_eq!(updated.state_registration(), None);
    }

    #[tokio::test]
    async fn clearing_the_address_and_the_state_registration_audits_the_previous_values() {
        let (company, existing, repository) = setup();
        let mut request = empty(existing.id());
        request.address = Some(None);
        request.state_registration = Some(None);

        UpdatePartnerUseCase::new(repository.clone(), no_documents())
            .handle(&actor(&company), request)
            .await
            .unwrap();

        let action = &repository.actions()[0];
        let (before, after) = (
            action.before.as_ref().unwrap(),
            action.after.as_ref().unwrap(),
        );
        assert_eq!(action.personal_fields, PERSONAL_FIELDS);
        assert_eq!(action.subject_ids, [existing.id()]);
        assert_eq!(before["state_registration"], "ISENTO");
        assert_eq!(before["address"]["street"], "Rua das Flores");
        assert_eq!(before["address"]["district"], "Centro");
        assert!(after["state_registration"].is_null());
        assert!(after["address"].is_null());
    }

    #[tokio::test]
    async fn a_change_only_in_the_address_is_audited_with_both_addresses() {
        let (company, existing, repository) = setup();
        let mut fields = address_fields();
        fields.street = "Avenida Nova".to_string();
        fields.zip = "17020-000".to_string();
        let mut request = empty(existing.id());
        request.address = Some(Some(fields));

        UpdatePartnerUseCase::new(repository.clone(), no_documents())
            .handle(&actor(&company), request)
            .await
            .unwrap();

        let action = &repository.actions()[0];
        let (before, after) = (
            action.before.as_ref().unwrap(),
            action.after.as_ref().unwrap(),
        );
        assert_eq!(before["address"]["street"], "Rua das Flores");
        assert_eq!(before["address"]["zip"], "17010000");
        assert_eq!(after["address"]["street"], "Avenida Nova");
        assert_eq!(after["address"]["zip"], "17020000");
        assert_eq!(after["state_registration"], before["state_registration"]);
        assert_eq!(action.personal_fields, PERSONAL_FIELDS);
    }

    #[tokio::test]
    async fn a_change_only_in_the_state_registration_is_audited_with_both_values() {
        let (company, existing, repository) = setup();
        let mut request = empty(existing.id());
        request.state_registration = Some(Some("110.042.490.114".to_string()));

        UpdatePartnerUseCase::new(repository.clone(), no_documents())
            .handle(&actor(&company), request)
            .await
            .unwrap();

        let action = &repository.actions()[0];
        assert_eq!(
            action.before.as_ref().unwrap()["state_registration"],
            "ISENTO"
        );
        assert_eq!(
            action.after.as_ref().unwrap()["state_registration"],
            "110042490114"
        );
        assert_eq!(action.personal_fields, PERSONAL_FIELDS);
        assert_eq!(action.subject_ids, [existing.id()]);
    }

    #[tokio::test]
    async fn rejects_a_document_of_another_partner_of_the_company() {
        let (company, existing, _) = setup();
        let other = partner(company.id(), "Maria", "11144477735");
        let repository = Arc::new(FakePartnerRepository::with(vec![existing.clone(), other]));
        let mut request = empty(existing.id());
        request.document = Some(Some("111.444.777-35".to_string()));

        match UpdatePartnerUseCase::new(repository.clone(), no_documents())
            .handle(&actor(&company), request)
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
    async fn keeping_its_own_document_is_no_conflict() {
        let (company, existing, repository) = setup();
        let mut request = empty(existing.id());
        request.document = Some(Some("529.982.247-25".to_string()));
        request.name = Some("João Pedro".to_string());

        assert!(
            UpdatePartnerUseCase::new(repository, no_documents())
                .handle(&actor(&company), request)
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn rejects_duplicated_types() {
        let (company, existing, repository) = setup();
        let mut request = empty(existing.id());
        request.types = Some(vec![PartnerType::Driver, PartnerType::Driver]);

        assert!(matches!(
            UpdatePartnerUseCase::new(repository, no_documents())
                .handle(&actor(&company), request)
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "types",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn without_changes_writes_nothing() {
        let (company, existing, repository) = setup();

        UpdatePartnerUseCase::new(repository.clone(), no_documents())
            .handle(&actor(&company), empty(existing.id()))
            .await
            .unwrap();

        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn requires_partner_update() {
        let (company, existing, repository) = setup();

        assert!(matches!(
            UpdatePartnerUseCase::new(repository, no_documents())
                .handle(
                    &restricted_in(&company, Uuid::now_v7(), &["partner:read"]),
                    empty(existing.id())
                )
                .await,
            Err(UseCaseError::Forbidden("partner:update"))
        ));
    }

    #[tokio::test]
    async fn a_partner_of_another_company_is_not_found() {
        let (_, existing, repository) = setup();
        let other = company_owned_by(Uuid::now_v7());

        assert!(matches!(
            UpdatePartnerUseCase::new(repository, no_documents())
                .handle(&actor(&other), empty(existing.id()))
                .await,
            Err(UseCaseError::NotFound("partner"))
        ));
    }

    #[tokio::test]
    async fn the_new_name_is_searchable_through_the_normalized_name() {
        let (company, existing, repository) = setup();
        let mut request = empty(existing.id());
        request.name = Some("  CONCEIÇÃO  Dias ".to_string());

        let updated = UpdatePartnerUseCase::new(repository, no_documents())
            .handle(&actor(&company), request)
            .await
            .unwrap()
            .data;

        assert_eq!(updated.name(), "CONCEIÇÃO  Dias");
        assert_eq!(updated.normalized_name().as_str(), "conceicao dias");
    }

    #[tokio::test]
    async fn changes_the_phone_normalized() {
        let (company, existing, repository) = setup();
        let mut request = empty(existing.id());
        request.phone = Some("(14) 3222-1111".to_string());

        let updated = UpdatePartnerUseCase::new(repository, no_documents())
            .handle(&actor(&company), request)
            .await
            .unwrap()
            .data;

        assert_eq!(updated.phone().unwrap().as_str(), "+551432221111");
    }

    fn item(phone: &str, is_main: bool) -> PartnerPhoneInput {
        PartnerPhoneInput {
            phone: phone.to_string(),
            label: None,
            is_main,
        }
    }

    async fn update(
        repository: &Arc<FakePartnerRepository>,
        company: &Company,
        request: UpdatePartnerRequest,
    ) -> Result<Partner, UseCaseError> {
        UpdatePartnerUseCase::new(repository.clone(), no_documents())
            .handle(&actor(company), request)
            .await
            .map(|response| response.data)
    }

    fn numbers(partner: &Partner) -> Vec<&str> {
        partner
            .phones()
            .as_slice()
            .iter()
            .map(|phone| phone.phone().as_str())
            .collect()
    }

    #[tokio::test]
    async fn phones_replace_the_whole_set_and_a_legacy_phone_replaces_only_the_main() {
        let (company, existing, repository) = setup();
        let mut request = empty(existing.id());
        request.phones = Some(vec![
            item("(14) 3222-1111", false),
            item("(14) 98888-7777", true),
            item("(14) 3222-2222", false),
        ]);
        let replaced = update(&repository, &company, request).await.unwrap();
        assert_eq!(
            numbers(&replaced),
            ["+5514988887777", "+551432221111", "+551432222222"]
        );
        let action = repository.actions()[0].clone();
        assert_eq!(
            action.before.unwrap()["phones"].as_array().unwrap().len(),
            1
        );
        assert_eq!(action.after.unwrap()["phones"].as_array().unwrap().len(), 3);

        let mut legacy = empty(existing.id());
        legacy.phone = Some("(14) 97777-6666".to_string());
        let changed = update(&repository, &company, legacy).await.unwrap();
        assert_eq!(
            numbers(&changed),
            ["+5514977776666", "+551432221111", "+551432222222"]
        );

        let mut moved = empty(existing.id());
        moved.phones = Some(vec![item("(14) 3222-2222", true)]);
        let fewer = update(&repository, &company, moved).await.unwrap();
        assert_eq!(numbers(&fewer), ["+551432222222"]);
        assert_eq!(repository.stored(existing.id()), Some(fewer));
    }

    fn labeled(phone: &str, label: Option<Option<&str>>, is_main: bool) -> PartnerPhoneInput {
        PartnerPhoneInput {
            phone: phone.to_string(),
            label: label.map(|label| label.map(str::to_string)),
            is_main,
        }
    }

    fn labels(partner: &Partner) -> Vec<(&str, Option<&str>)> {
        partner
            .phones()
            .as_slice()
            .iter()
            .map(|phone| {
                (
                    phone.phone().as_str(),
                    phone.label().map(|label| label.as_str()),
                )
            })
            .collect()
    }

    #[tokio::test]
    async fn an_omitted_label_keeps_the_stored_label_of_the_same_number() {
        let (company, existing, repository) = setup();
        let mut first = empty(existing.id());
        first.phones = Some(vec![
            labeled("(14) 98888-7777", Some(Some("Celular")), true),
            labeled("(14) 3222-1111", Some(Some("Fazenda")), false),
            labeled("(14) 3222-2222", Some(Some("Casa")), false),
            labeled("(14) 3222-3333", Some(Some("Galpão")), false),
        ]);
        update(&repository, &company, first).await.unwrap();

        let mut second = empty(existing.id());
        second.phones = Some(vec![
            labeled("+55 14 98888 7777", None, true),
            labeled("14 3222-1111", Some(None), false),
            labeled("(14) 3222-2222", Some(Some("  ")), false),
            labeled("(14) 3222-4444", None, false),
            labeled("(14) 3222-5555", Some(Some("Novo")), false),
        ]);
        let changed = update(&repository, &company, second).await.unwrap();

        assert_eq!(
            labels(&changed),
            [
                ("+5514988887777", Some("Celular")),
                ("+551432221111", None),
                ("+551432222222", None),
                ("+551432224444", None),
                ("+551432225555", Some("Novo")),
            ]
        );
    }

    #[tokio::test]
    async fn a_changed_number_loses_the_old_label_and_another_partner_is_untouched() {
        let company = company_owned_by(Uuid::now_v7());
        let mut joao = partner(company.id(), "João", "52998224725");
        let mut maria = partner(company.id(), "Maria", "11144477735");
        for stored in [&mut joao, &mut maria] {
            stored.change_phones(
                super::super::phone_list(
                    &[labeled("(14) 98888-7777", Some(Some("Celular")), true)],
                    None,
                )
                .unwrap(),
            );
        }
        let repository = Arc::new(FakePartnerRepository::with(vec![
            joao.clone(),
            maria.clone(),
        ]));

        let mut request = empty(joao.id());
        request.phones = Some(vec![labeled("(14) 98888-7778", None, true)]);
        let changed = update(&repository, &company, request).await.unwrap();

        assert_eq!(labels(&changed), [("+5514988887778", None)]);
        assert_eq!(repository.stored(maria.id()), Some(maria));
    }

    #[tokio::test]
    async fn omitted_labels_that_change_nothing_write_nothing() {
        let (company, existing, repository) = setup();
        let mut first = empty(existing.id());
        first.phones = Some(vec![labeled(
            "(14) 98888-7777",
            Some(Some("Celular")),
            true,
        )]);
        update(&repository, &company, first).await.unwrap();

        let mut again = empty(existing.id());
        again.phones = Some(vec![labeled("(14) 98888-7777", None, true)]);
        update(&repository, &company, again).await.unwrap();

        assert_eq!(repository.actions().len(), 1);
    }

    #[tokio::test]
    async fn the_last_phone_can_be_removed_and_a_legacy_phone_then_becomes_the_only_one() {
        let (company, existing, repository) = setup();
        let mut clear = empty(existing.id());
        clear.phones = Some(vec![]);
        let cleared = update(&repository, &company, clear).await.unwrap();
        assert!(cleared.phones().is_empty());
        assert_eq!(repository.stored(existing.id()), Some(cleared));

        let mut legacy = empty(existing.id());
        legacy.phone = Some("(14) 97777-6666".to_string());
        let changed = update(&repository, &company, legacy).await.unwrap();
        assert_eq!(numbers(&changed), ["+5514977776666"]);
    }

    #[tokio::test]
    async fn a_blank_phone_alone_clears_the_only_phone_but_is_refused_while_others_remain() {
        let (company, existing, repository) = setup();
        let mut blank = empty(existing.id());
        blank.phone = Some("  ".to_string());
        // the fixture partner has a single phone
        let cleared = update(&repository, &company, blank).await.unwrap();
        assert!(cleared.phones().is_empty());

        let (company, existing, repository) = setup();
        let mut two = empty(existing.id());
        two.phones = Some(vec![item("14988887777", true), item("1432221111", false)]);
        update(&repository, &company, two).await.unwrap();
        let mut blank = empty(existing.id());
        blank.phone = Some(String::new());
        match update(&repository, &company, blank).await {
            Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) => {
                assert_eq!(field, "phone")
            }
            other => panic!("{:?}", other.err()),
        }
        assert_eq!(
            repository
                .stored(existing.id())
                .unwrap()
                .phones()
                .as_slice()
                .len(),
            2
        );
    }

    #[tokio::test]
    async fn an_empty_phones_list_with_a_phone_is_refused_on_phone() {
        let (company, existing, repository) = setup();
        let mut request = empty(existing.id());
        request.phones = Some(vec![]);
        request.phone = Some("14988887777".to_string());
        match update(&repository, &company, request).await {
            Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) => {
                assert_eq!(field, "phone")
            }
            other => panic!("{:?}", other.err()),
        }
        assert_eq!(repository.stored(existing.id()), Some(existing));
    }

    #[tokio::test]
    async fn a_legacy_phone_equal_to_another_phone_is_refused() {
        let (company, existing, repository) = setup();
        let mut request = empty(existing.id());
        request.phones = Some(vec![item("14988887777", true), item("1432221111", false)]);
        update(&repository, &company, request).await.unwrap();

        let mut legacy = empty(existing.id());
        legacy.phone = Some("(14) 3222-1111".to_string());

        assert!(matches!(
            update(&repository, &company, legacy).await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "phone",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn an_invalid_phone_set_changes_nothing() {
        let (company, existing, repository) = setup();
        for (list, field) in [
            (vec![item("14988887777", false)], "phones"),
            (
                (1..=6)
                    .map(|index| item(&format!("1498888777{index}"), index == 1))
                    .collect(),
                "phones",
            ),
        ] {
            let mut request = empty(existing.id());
            request.phones = Some(list);
            match update(&repository, &company, request).await {
                Err(UseCaseError::Domain(DomainError::Invalid { field: found, .. })) => {
                    assert_eq!(found, field)
                }
                other => panic!("{:?}", other.err()),
            }
        }
        let mut mismatch = empty(existing.id());
        mismatch.phone = Some("14977776666".to_string());
        mismatch.phones = Some(vec![item("14988887777", true)]);
        assert!(matches!(
            update(&repository, &company, mismatch).await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "phone",
                ..
            }))
        ));
        assert!(repository.actions().is_empty());
        assert_eq!(repository.stored(existing.id()), Some(existing));
    }

    #[tokio::test]
    async fn the_same_phones_write_nothing() {
        let (company, existing, repository) = setup();
        let mut request = empty(existing.id());
        request.phones = Some(vec![item(existing.phone().unwrap().as_str(), true)]);

        update(&repository, &company, request).await.unwrap();

        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn moves_to_a_free_document_and_audits_the_change() {
        let (company, existing, repository) = setup();
        let mut request = empty(existing.id());
        request.document = Some(Some("111.444.777-35".to_string()));

        let updated = UpdatePartnerUseCase::new(repository.clone(), no_documents())
            .handle(&actor(&company), request)
            .await
            .unwrap()
            .data;

        assert_eq!(updated.document().unwrap().as_str(), "11144477735");
        let action = &repository.actions()[0];
        assert_eq!(action.before.as_ref().unwrap()["document"], "52998224725");
        assert_eq!(action.after.as_ref().unwrap()["document"], "11144477735");
        assert_eq!(action.personal_fields, PERSONAL_FIELDS);
    }

    #[tokio::test]
    async fn the_document_of_a_removed_partner_is_free() {
        let (company, existing, _) = setup();
        let mut gone = partner(company.id(), "Antigo", "11144477735");
        gone.remove();
        let repository = Arc::new(FakePartnerRepository::with(vec![existing.clone(), gone]));
        let mut request = empty(existing.id());
        request.document = Some(Some("11144477735".to_string()));

        assert!(
            UpdatePartnerUseCase::new(repository, no_documents())
                .handle(&actor(&company), request)
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn rejects_an_invalid_state_registration_and_keeps_the_partner() {
        let (company, existing, repository) = setup();
        let mut request = empty(existing.id());
        request.state_registration = Some(Some("ABC".to_string()));

        assert!(matches!(
            UpdatePartnerUseCase::new(repository.clone(), no_documents())
                .handle(&actor(&company), request)
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "state_registration",
                ..
            }))
        ));
        assert_eq!(repository.stored(existing.id()), Some(existing));
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn rejects_an_empty_type_list_an_empty_name_and_an_invalid_phone() {
        let (company, existing, repository) = setup();
        let usecase = UpdatePartnerUseCase::new(repository.clone(), no_documents());

        let mut no_types = empty(existing.id());
        no_types.types = Some(vec![]);
        let mut no_name = empty(existing.id());
        no_name.name = Some(" ".to_string());
        let mut bad_phone = empty(existing.id());
        bad_phone.phone = Some("abc".to_string());

        for (request, field) in [(no_types, "types"), (no_name, "name"), (bad_phone, "phone")] {
            match usecase.handle(&actor(&company), request).await {
                Err(UseCaseError::Domain(DomainError::Invalid { field: found, .. })) => {
                    assert_eq!(found, field)
                }
                other => panic!("expected invalid {field}, got {:?}", other.err()),
            }
        }
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn replaces_the_whole_address() {
        let (company, existing, repository) = setup();
        let mut fields = address_fields();
        fields.street = "Avenida Nova".to_string();
        fields.complement = Some("Sala 3".to_string());
        let mut request = empty(existing.id());
        request.address = Some(Some(fields));

        let updated = UpdatePartnerUseCase::new(repository, no_documents())
            .handle(&actor(&company), request)
            .await
            .unwrap()
            .data;

        let address = updated.address().unwrap();
        assert_eq!(address.street(), "Avenida Nova");
        assert_eq!(address.complement(), Some("Sala 3"));
    }

    #[tokio::test]
    async fn a_removed_partner_is_not_found() {
        let (company, existing, _) = setup();
        let mut removed = existing.clone();
        removed.remove();
        let repository = Arc::new(FakePartnerRepository::with(vec![removed]));

        assert!(matches!(
            UpdatePartnerUseCase::new(repository, no_documents())
                .handle(&actor(&company), empty(existing.id()))
                .await,
            Err(UseCaseError::NotFound("partner"))
        ));
    }

    #[tokio::test]
    async fn an_update_publishes_no_event() {
        let (company, existing, repository) = setup();
        let mut request = empty(existing.id());
        request.name = Some("Novo".to_string());

        UpdatePartnerUseCase::new(repository.clone(), no_documents())
            .handle(&actor(&company), request)
            .await
            .unwrap();

        assert!(repository.events().is_empty());
    }

    #[tokio::test]
    async fn null_or_blank_clears_the_document_and_the_partner_keeps_its_kind() {
        use crate::enterprise::value_objects::partner::missing_field::MissingField;

        for cleared in [None, Some(String::new()), Some("  ".to_string())] {
            let (company, existing, repository) = setup();
            let mut request = empty(existing.id());
            request.document = Some(cleared);

            let updated = UpdatePartnerUseCase::new(repository.clone(), no_documents())
                .handle(&actor(&company), request)
                .await
                .unwrap()
                .data;

            assert_eq!(updated.document(), None);
            assert_eq!(updated.person_kind(), PersonKind::Individual);
            assert_eq!(updated.missing_fields(), [MissingField::Document]);
            assert_eq!(repository.stored(existing.id()), Some(updated));
            let action = &repository.actions()[0];
            assert_eq!(action.before.as_ref().unwrap()["document"], "52998224725");
            assert!(action.after.as_ref().unwrap()["document"].is_null());
            assert_eq!(action.after.as_ref().unwrap()["person_kind"], "individual");
        }
    }

    #[tokio::test]
    async fn filling_the_document_and_the_phone_completes_the_partner() {
        let (company, existing, repository) = setup();
        let mut cleared = empty(existing.id());
        cleared.document = Some(None);
        cleared.phone = Some(String::new());
        let incomplete = UpdatePartnerUseCase::new(repository.clone(), no_documents())
            .handle(&actor(&company), cleared)
            .await
            .unwrap()
            .data;
        assert!(incomplete.incomplete());

        let mut filled = empty(existing.id());
        filled.document = Some(Some("111.444.777-35".to_string()));
        filled.phone = Some("(14) 98888-7777".to_string());
        let complete = UpdatePartnerUseCase::new(repository, no_documents())
            .handle(&actor(&company), filled)
            .await
            .unwrap()
            .data;

        assert!(!complete.incomplete());
        assert!(complete.missing_fields().is_empty());
    }

    #[tokio::test]
    async fn the_kind_is_checked_against_the_resulting_document() {
        let (company, existing, repository) = setup();
        let mut disagreeing = empty(existing.id());
        disagreeing.person_kind = Some(PersonKind::Company);
        assert!(matches!(
            UpdatePartnerUseCase::new(repository.clone(), no_documents())
                .handle(&actor(&company), disagreeing)
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "document",
                ..
            }))
        ));

        let mut to_company = empty(existing.id());
        to_company.document = Some(None);
        to_company.person_kind = Some(PersonKind::Company);
        let updated = UpdatePartnerUseCase::new(repository.clone(), no_documents())
            .handle(&actor(&company), to_company)
            .await
            .unwrap()
            .data;
        assert_eq!(updated.person_kind(), PersonKind::Company);

        let mut cnpj = empty(existing.id());
        cnpj.document = Some(Some("11.222.333/0001-81".to_string()));
        let updated = UpdatePartnerUseCase::new(repository, no_documents())
            .handle(&actor(&company), cnpj)
            .await
            .unwrap()
            .data;
        assert_eq!(updated.person_kind(), PersonKind::Company);
    }

    #[tokio::test]
    async fn the_same_kind_without_a_document_change_writes_nothing() {
        let (company, existing, repository) = setup();
        let mut request = empty(existing.id());
        request.person_kind = Some(PersonKind::Individual);

        UpdatePartnerUseCase::new(repository.clone(), no_documents())
            .handle(&actor(&company), request)
            .await
            .unwrap();

        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn an_invalid_document_is_refused_and_a_cleared_one_is_never_a_duplicate() {
        let (company, existing, _) = setup();
        let mut other = partner(company.id(), "Maria", "11144477735");
        other.change_document(None, None).unwrap();
        let repository = Arc::new(FakePartnerRepository::with(vec![existing.clone(), other]));
        let mut invalid = empty(existing.id());
        invalid.document = Some(Some("529.982.247-24".to_string()));
        assert!(matches!(
            UpdatePartnerUseCase::new(repository.clone(), no_documents())
                .handle(&actor(&company), invalid)
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "document",
                ..
            }))
        ));

        let mut cleared = empty(existing.id());
        cleared.document = Some(None);
        assert!(
            UpdatePartnerUseCase::new(repository, no_documents())
                .handle(&actor(&company), cleared)
                .await
                .is_ok()
        );
    }

    fn two_cpf_documents(
        existing: &Partner,
    ) -> Arc<crate::application::repositories::fakes::partner_document_repository::FakePartnerDocumentRepository>
{
        let ie = |value: &str| {
            Some(
                crate::enterprise::value_objects::partner::state_registration::StateRegistration::new(
                    value,
                )
                .unwrap(),
            )
        };
        let document = |registration| {
            crate::enterprise::entities::partner_document::PartnerDocument::new(
                existing.company_id(),
                existing.id(),
                crate::enterprise::entities::partner_document::DocumentFields {
                    unit_name: None,
                    document: shared_kernel::value_objects::Document::new("52998224725").unwrap(),
                    state_registration: registration,
                    address: None,
                },
            )
        };
        Arc::new(
            crate::application::repositories::fakes::partner_document_repository::FakePartnerDocumentRepository::with(
                vec![document(ie("123")), document(ie("456"))],
            ),
        )
    }

    #[tokio::test]
    async fn a_partner_with_several_documents_refuses_a_document_or_ie_change() {
        let (company, existing, repository) = setup();
        let documents = two_cpf_documents(&existing);

        for request in [
            UpdatePartnerRequest {
                document: Some(Some("111.444.777-35".to_string())),
                ..empty(existing.id())
            },
            UpdatePartnerRequest {
                state_registration: Some(Some("789".to_string())),
                ..empty(existing.id())
            },
        ] {
            match UpdatePartnerUseCase::new(repository.clone(), documents.clone())
                .handle(&actor(&company), request)
                .await
            {
                Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                    assert_eq!(code, "partner_has_several_documents");
                    assert_eq!(
                        message,
                        "Este parceiro tem mais de um documento fiscal: altere-os em Documentos fiscais."
                    );
                }
                other => panic!("expected the refusal, got {:?}", other.err()),
            }
        }
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn a_partner_with_several_documents_does_not_become_a_carrier() {
        let (company, existing, repository) = setup();
        let documents = two_cpf_documents(&existing);
        let becoming_carrier = || UpdatePartnerRequest {
            types: Some(vec![PartnerType::Producer, PartnerType::Carrier]),
            ..empty(existing.id())
        };

        let refused = UpdatePartnerUseCase::new(repository.clone(), documents)
            .handle(&actor(&company), becoming_carrier())
            .await;
        assert!(repository.actions().is_empty());
        UpdatePartnerUseCase::new(repository, no_documents())
            .handle(&actor(&company), becoming_carrier())
            .await
            .unwrap();

        match refused {
            Err(UseCaseError::FieldRule {
                code,
                field,
                message,
            }) => {
                assert_eq!((code, field), ("carrier_single_document", "types"));
                assert_eq!(
                    message,
                    "Uma transportadora tem um CNPJ só. Cadastre a outra unidade separada."
                );
            }
            other => panic!("expected the refusal, got {:?}", other.err()),
        }
    }

    #[tokio::test]
    async fn a_partner_with_several_documents_still_changes_its_name() {
        let (company, existing, repository) = setup();
        let documents = two_cpf_documents(&existing);

        let updated = UpdatePartnerUseCase::new(repository, documents)
            .handle(
                &actor(&company),
                UpdatePartnerRequest {
                    name: Some("João Silva".to_string()),
                    ..empty(existing.id())
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(updated.name(), "João Silva");
    }
}
