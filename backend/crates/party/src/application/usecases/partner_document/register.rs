use std::sync::Arc;

use shared_kernel::value_objects::{DocumentKind, PartnerType};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{Change, DocumentInput, Documents, carrier_single_document};
use crate::application::repositories::traits::partner_document_repository::{
    DocumentWriteKind, PartnerDocumentRepository,
};
use crate::application::repositories::traits::partner_repository::PartnerRepository;
use crate::enterprise::entities::partner_document::PartnerDocument;

pub struct RegisterPartnerDocumentRequest {
    pub partner_id: Uuid,
    pub input: DocumentInput,
}

pub struct RegisterPartnerDocumentResponse {
    pub data: PartnerDocument,
}

pub struct RegisterPartnerDocumentUseCase {
    documents: Documents,
    several_open: bool,
}

impl RegisterPartnerDocumentUseCase {
    pub fn new(
        partner_repository: Arc<dyn PartnerRepository>,
        document_repository: Arc<dyn PartnerDocumentRepository>,
        several_open: bool,
    ) -> Self {
        Self {
            documents: Documents {
                partner_repository,
                document_repository,
            },
            several_open,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterPartnerDocumentRequest,
    ) -> Result<RegisterPartnerDocumentResponse, UseCaseError> {
        actor.require("partner:update")?;

        let mut loaded = self.documents.load(actor, request.partner_id).await?;
        let fields = request.input.fields()?;
        let seen = loaded.set.seen();
        let of_a_cpf = loaded
            .set
            .mirror()
            .document
            .is_some_and(|document| document.kind() == DocumentKind::Cpf);
        let several_open = self.several_open && !of_a_cpf;
        if several_open
            && !seen.is_empty()
            && loaded.partner.types().contains(&PartnerType::Carrier)
        {
            return Err(carrier_single_document());
        }
        let document = loaded.set.register(fields, several_open)?;
        self.documents
            .check_holder(actor, &loaded.partner, document.document())
            .await?;

        self.documents
            .write(
                actor,
                loaded,
                Change {
                    action_name: "party.partner_document.register",
                    seen,
                    before: None,
                    document: &document,
                    kind: DocumentWriteKind::Insert,
                },
            )
            .await?;

        Ok(RegisterPartnerDocumentResponse { data: document })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;
    use shared_kernel::value_objects::Document;

    use super::*;
    use crate::application::usecases::partner_document::testing::{
        Setup, address_fields, clerk, input, setup, stored,
    };
    use crate::enterprise::value_objects::partner::person_kind::PersonKind;

    fn usecase(setup: &Setup, several_open: bool) -> RegisterPartnerDocumentUseCase {
        RegisterPartnerDocumentUseCase::new(
            setup.partners.clone(),
            setup.documents.clone(),
            several_open,
        )
    }

    fn request(setup: &Setup, input: DocumentInput) -> RegisterPartnerDocumentRequest {
        RegisterPartnerDocumentRequest {
            partner_id: setup.joao.id(),
            input,
        }
    }

    fn code_of(result: Result<RegisterPartnerDocumentResponse, UseCaseError>) -> &'static str {
        match result {
            Err(UseCaseError::Domain(DomainError::Rule { code, .. })) => code,
            Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) => field,
            other => panic!("expected a refusal, got {:?}", other.err()),
        }
    }

    #[tokio::test]
    async fn registers_the_first_document_and_mirrors_it_on_the_partner() {
        let setup = setup(|_| Vec::new());
        let mut first = input("11444777000161", Some("110.042.490.114"));
        first.unit_name = Some("  Matriz ".to_string());
        first.address = Some(address_fields("Bauru"));

        let registered = usecase(&setup, false)
            .handle(
                &clerk(&setup.company, &["partner:update"]),
                request(&setup, first),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(registered.unit_name(), Some("Matriz"));
        assert_eq!(
            registered.state_registration().unwrap().as_str(),
            "110042490114"
        );
        assert_eq!(
            setup.documents.stored(registered.id()),
            Some(registered.clone())
        );
        let mirrored = &setup.documents.mirrored()[0];
        assert_eq!(mirrored.document(), Some(registered.document()));
        assert_eq!(
            mirrored.state_registration().unwrap().as_str(),
            "110042490114"
        );
        assert_eq!(mirrored.address().unwrap().city(), "Bauru");
        assert_eq!(mirrored.person_kind(), PersonKind::Company);
    }

    #[tokio::test]
    async fn records_the_register_with_every_personal_field_and_the_partner_as_subject() {
        let setup = setup(|_| Vec::new());

        let registered = usecase(&setup, false)
            .handle(
                &clerk(&setup.company, &["partner:update"]),
                request(&setup, input("11444777000161", None)),
            )
            .await
            .unwrap()
            .data;

        let action = &setup.documents.actions()[0];
        let value = serde_json::to_value(action).unwrap();
        assert_eq!(value["action"], "party.partner_document.register");
        assert_eq!(value["entity_id"], registered.id().to_string());
        assert_eq!(value["subject_ids"][0], setup.joao.id().to_string());
        for field in [
            "/document",
            "/state_registration",
            "/unit_name",
            "/address/street",
            "/partner/document",
        ] {
            assert!(
                value["personal_fields"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|listed| listed == field),
                "{field}"
            );
        }
    }

    #[tokio::test]
    async fn records_the_partner_before_and_after_the_mirror() {
        let setup = setup(|_| Vec::new());

        usecase(&setup, false)
            .handle(
                &clerk(&setup.company, &["partner:update"]),
                request(&setup, input("11444777000161", Some("123"))),
            )
            .await
            .unwrap();

        let action = &setup.documents.actions()[0];
        let before = action.before.as_ref().unwrap();
        let after = action.after.as_ref().unwrap();
        assert_eq!(before["document"], serde_json::Value::Null);
        assert_eq!(before["partner"]["name"], "Frangos Ltda");
        assert_eq!(before["partner"]["document"], "11444777000161");
        assert_eq!(
            before["partner"]["state_registration"],
            serde_json::Value::Null
        );
        assert_eq!(after["partner"]["state_registration"], "123");
    }

    #[tokio::test]
    async fn a_document_without_address_keeps_the_partner_address() {
        let setup = setup(|_| Vec::new());
        let mut joao = setup.joao.clone();
        joao.change_address(Some(
            shared_kernel::value_objects::Address::new(address_fields("Bauru")).unwrap(),
        ));
        let partners = Arc::new(
            crate::application::repositories::fakes::partner_repository::FakePartnerRepository::with(
                vec![joao],
            ),
        );

        RegisterPartnerDocumentUseCase::new(partners, setup.documents.clone(), false)
            .handle(
                &clerk(&setup.company, &["partner:update"]),
                request(&setup, input("11444777000161", None)),
            )
            .await
            .unwrap();

        assert_eq!(
            setup.documents.mirrored()[0].address().unwrap().city(),
            "Bauru"
        );
    }

    #[tokio::test]
    async fn needs_partner_update() {
        let setup = setup(|_| Vec::new());

        let result = usecase(&setup, false)
            .handle(
                &clerk(&setup.company, &["partner:read"]),
                request(&setup, input("11444777000161", None)),
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Forbidden("partner:update"))
        ));
        assert!(setup.documents.all().is_empty());
    }

    #[tokio::test]
    async fn a_partner_of_another_company_is_not_found() {
        let setup = setup(|_| Vec::new());
        let other = crate::application::usecases::fixtures::company_owned_by(Uuid::now_v7());

        let result = usecase(&setup, false)
            .handle(
                &clerk(&other, &["partner:update"]),
                request(&setup, input("11444777000161", None)),
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::NotFound("partner"))));
    }

    #[tokio::test]
    async fn refuses_a_second_document_while_several_are_not_open() {
        let setup = setup(|joao| vec![stored(joao, "11444777000161", None)]);

        let result = usecase(&setup, false)
            .handle(
                &clerk(&setup.company, &["partner:update"]),
                request(&setup, input("11444777000242", None)),
            )
            .await;

        match result {
            Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                assert_eq!(code, "partner_documents_not_open");
                assert_eq!(
                    message,
                    "Mais de um documento por parceiro estará disponível em breve."
                );
            }
            other => panic!("expected the closed refusal, got {:?}", other.err()),
        }
        assert_eq!(setup.documents.all().len(), 1);
    }

    #[tokio::test]
    async fn with_several_open_a_second_cnpj_of_the_root_clears_the_mirror() {
        let setup = setup(|joao| vec![stored(joao, "11444777000161", Some("123"))]);

        usecase(&setup, true)
            .handle(
                &clerk(&setup.company, &["partner:update"]),
                request(&setup, input("11444777000242", Some("456"))),
            )
            .await
            .unwrap();

        let mirrored = &setup.documents.mirrored()[0];
        assert_eq!(mirrored.document(), None);
        assert_eq!(mirrored.state_registration(), None);
        assert_eq!(mirrored.person_kind(), PersonKind::Company);
    }

    #[tokio::test]
    async fn with_several_open_another_root_is_refused() {
        let setup = setup(|joao| vec![stored(joao, "11444777000161", None)]);

        let result = usecase(&setup, true)
            .handle(
                &clerk(&setup.company, &["partner:update"]),
                request(&setup, input("11222333000181", None)),
            )
            .await;

        assert_eq!(code_of(result), "document_root_mismatch");
    }

    #[tokio::test]
    async fn refuses_a_document_another_partner_holds() {
        let setup = setup(|_| Vec::new());
        let other = crate::application::usecases::fixtures::partner(
            setup.company.id(),
            "Outro",
            "52998224725",
        );
        let documents = Arc::new(
            crate::application::repositories::fakes::partner_document_repository::FakePartnerDocumentRepository::with(
                vec![stored(&other, "11444777000161", None)],
            ),
        );
        let usecase =
            RegisterPartnerDocumentUseCase::new(setup.partners.clone(), documents.clone(), false);

        let result = usecase
            .handle(
                &clerk(&setup.company, &["partner:update"]),
                request(&setup, input("11.444.777/0001-61", None)),
            )
            .await;

        match result {
            Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                assert_eq!(code, "document_taken");
                assert_eq!(
                    message,
                    "Já existe um parceiro com este CPF ou CNPJ nesta companhia."
                );
            }
            other => panic!("expected document_taken, got {:?}", other.err()),
        }
        assert_eq!(documents.all().len(), 1);
    }

    #[tokio::test]
    async fn refuses_an_invalid_document_ie_and_unit_name() {
        let setup = setup(|_| Vec::new());
        let actor = clerk(&setup.company, &["partner:update"]);
        let mut bad_unit = input("11444777000161", None);
        bad_unit.unit_name = Some("a".repeat(201));

        for (body, field) in [
            (input("11444777000100", None), "document"),
            (input("11444777000161", Some("12A")), "state_registration"),
            (bad_unit, "unit_name"),
        ] {
            assert_eq!(
                code_of(
                    usecase(&setup, false)
                        .handle(&actor, request(&setup, body))
                        .await
                ),
                field
            );
        }
        assert!(setup.documents.all().is_empty());
    }

    #[tokio::test]
    async fn a_blank_unit_name_is_none() {
        let setup = setup(|_| Vec::new());
        let mut body = input("11444777000161", None);
        body.unit_name = Some("   ".to_string());

        let registered = usecase(&setup, false)
            .handle(
                &clerk(&setup.company, &["partner:update"]),
                request(&setup, body),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(registered.unit_name(), None);
        assert_eq!(
            registered.document(),
            &Document::new("11444777000161").unwrap()
        );
    }
}
