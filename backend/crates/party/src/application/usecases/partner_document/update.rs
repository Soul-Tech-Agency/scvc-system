use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{Change, DocumentInput, Documents, check_version, ensure_not_in_use};
use crate::application::ports::fiscal_note_directory::FiscalNoteDirectory;
use crate::application::repositories::traits::partner_document_repository::{
    DocumentWriteKind, PartnerDocumentRepository,
};
use crate::application::repositories::traits::partner_repository::PartnerRepository;
use crate::enterprise::entities::partner_document::PartnerDocument;

pub struct UpdatePartnerDocumentRequest {
    pub partner_id: Uuid,
    pub id: Uuid,
    pub version: i64,
    pub input: DocumentInput,
}

pub struct UpdatePartnerDocumentResponse {
    pub data: PartnerDocument,
}

pub struct UpdatePartnerDocumentUseCase {
    documents: Documents,
    fiscal_notes: Arc<dyn FiscalNoteDirectory>,
    several_open: bool,
}

impl UpdatePartnerDocumentUseCase {
    pub fn new(
        partner_repository: Arc<dyn PartnerRepository>,
        document_repository: Arc<dyn PartnerDocumentRepository>,
        fiscal_notes: Arc<dyn FiscalNoteDirectory>,
        several_open: bool,
    ) -> Self {
        Self {
            documents: Documents {
                partner_repository,
                document_repository,
            },
            fiscal_notes,
            several_open,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdatePartnerDocumentRequest,
    ) -> Result<UpdatePartnerDocumentResponse, UseCaseError> {
        actor.require("partner:update")?;

        let mut loaded = self.documents.load(actor, request.partner_id).await?;
        let stored = loaded
            .set
            .find(request.id)
            .cloned()
            .ok_or(UseCaseError::NotFound("partner_document"))?;
        check_version(&stored, request.version)?;
        let fields = request.input.fields()?;
        let seen = loaded.set.seen();
        if !loaded.set.update(stored.id(), fields)? {
            return Ok(UpdatePartnerDocumentResponse { data: stored });
        }
        let updated = loaded
            .set
            .find(stored.id())
            .cloned()
            .ok_or(UseCaseError::NotFound("partner_document"))?;
        let mut kept = None;
        if updated.document() != stored.document() {
            ensure_not_in_use(self.fiscal_notes.as_ref(), &loaded.set, &stored).await?;
            self.documents
                .check_holder(actor, &loaded.partner, updated.document())
                .await?;
            if self.several_open || loaded.set.has_several() {
                kept = stored.kept_as_removed();
            }
        }

        self.documents
            .write(
                actor,
                loaded,
                Change {
                    action_name: "party.partner_document.update",
                    seen,
                    before: Some(&stored),
                    document: &updated,
                    kind: kept
                        .as_ref()
                        .map_or(DocumentWriteKind::Update, DocumentWriteKind::Renumber),
                },
            )
            .await?;

        let saved = self
            .documents
            .document_repository
            .find_by_id(actor.company_id(), request.partner_id, request.id)
            .await?
            .ok_or(UseCaseError::NotFound("partner_document"))?;
        Ok(UpdatePartnerDocumentResponse { data: saved })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::{DomainError, RepositoryError};

    use super::*;
    use crate::application::ports::fakes::fiscal_note_directory::no_notes;
    use crate::application::usecases::partner_document::testing::{
        Setup, address_fields, clerk, input, setup, stored,
    };

    fn usecase(setup: &Setup) -> UpdatePartnerDocumentUseCase {
        UpdatePartnerDocumentUseCase::new(
            setup.partners.clone(),
            setup.documents.clone(),
            no_notes(),
            false,
        )
    }

    fn request(
        setup: &Setup,
        document: &PartnerDocument,
        input: DocumentInput,
    ) -> UpdatePartnerDocumentRequest {
        UpdatePartnerDocumentRequest {
            partner_id: setup.joao.id(),
            id: document.id(),
            version: document.version(),
            input,
        }
    }

    #[tokio::test]
    async fn changes_the_only_document_and_its_mirror_and_bumps_the_version() {
        let mut only = None;
        let setup = setup(|joao| {
            let document = stored(joao, "11444777000161", Some("123"));
            only = Some(document.clone());
            vec![document]
        });
        let only = only.unwrap();
        let mut body = input("11444777000161", Some("456"));
        body.address = Some(address_fields("Marília"));
        body.unit_name = Some("Matriz".to_string());

        let updated = usecase(&setup)
            .handle(
                &clerk(&setup.company, &["partner:update"]),
                request(&setup, &only, body),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(updated.version(), 1);
        assert_eq!(updated.unit_name(), Some("Matriz"));
        assert_eq!(updated.state_registration().unwrap().as_str(), "456");
        let mirrored = &setup.documents.mirrored()[0];
        assert_eq!(mirrored.state_registration().unwrap().as_str(), "456");
        assert_eq!(mirrored.address().unwrap().city(), "Marília");
        let action = &setup.documents.actions()[0];
        assert_eq!(action.action, "party.partner_document.update");
        assert_eq!(action.before.as_ref().unwrap()["state_registration"], "123");
        assert_eq!(action.after.as_ref().unwrap()["state_registration"], "456");
        assert_eq!(action.subject_ids, [setup.joao.id()]);
    }

    #[tokio::test]
    async fn a_stale_version_is_a_conflict() {
        let mut only = None;
        let setup = setup(|joao| {
            let document = stored(joao, "11444777000161", None);
            only = Some(document.clone());
            vec![document]
        });
        let only = only.unwrap();
        let mut stale = request(&setup, &only, input("11444777000161", Some("456")));
        stale.version = 3;

        let result = usecase(&setup)
            .handle(&clerk(&setup.company, &["partner:update"]), stale)
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
        ));
        assert!(setup.documents.actions().is_empty());
    }

    #[tokio::test]
    async fn a_document_of_another_partner_is_not_found() {
        let setup = setup(|_| Vec::new());
        let other = crate::application::usecases::fixtures::partner(
            setup.company.id(),
            "Outro",
            "52998224725",
        );
        let foreign = stored(&other, "52998224725", None);

        let result = usecase(&setup)
            .handle(
                &clerk(&setup.company, &["partner:update"]),
                request(&setup, &foreign, input("52998224725", None)),
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::NotFound("partner_document"))
        ));
    }

    #[tokio::test]
    async fn an_update_that_changes_nothing_writes_nothing() {
        let mut only = None;
        let setup = setup(|joao| {
            let document = stored(joao, "11444777000161", Some("123"));
            only = Some(document.clone());
            vec![document]
        });
        let only = only.unwrap();

        let unchanged = usecase(&setup)
            .handle(
                &clerk(&setup.company, &["partner:update"]),
                request(&setup, &only, input("11444777000161", Some("123"))),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(unchanged, only);
        assert!(setup.documents.actions().is_empty());
    }

    #[tokio::test]
    async fn needs_partner_update() {
        let mut only = None;
        let setup = setup(|joao| {
            let document = stored(joao, "11444777000161", None);
            only = Some(document.clone());
            vec![document]
        });

        let result = usecase(&setup)
            .handle(
                &clerk(&setup.company, &["partner:read"]),
                request(&setup, &only.unwrap(), input("11444777000161", Some("1"))),
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Forbidden("partner:update"))
        ));
    }

    #[tokio::test]
    async fn a_new_document_another_partner_holds_is_refused() {
        let mut only = None;
        let setup = setup(|joao| {
            let document = stored(joao, "11444777000161", None);
            only = Some(document.clone());
            let other = crate::application::usecases::fixtures::partner(
                joao.company_id(),
                "Outro",
                "11222333000181",
            );
            vec![document, stored(&other, "11222333000181", None)]
        });

        let result = usecase(&setup)
            .handle(
                &clerk(&setup.company, &["partner:update"]),
                request(&setup, &only.unwrap(), input("11222333000181", None)),
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "document_taken",
                ..
            }))
        ));
    }
}
