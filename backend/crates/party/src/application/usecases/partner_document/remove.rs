use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{Change, Documents, ensure_not_in_use};
use crate::application::ports::fiscal_note_directory::FiscalNoteDirectory;
use crate::application::repositories::traits::partner_document_repository::{
    DocumentWriteKind, PartnerDocumentRepository,
};
use crate::application::repositories::traits::partner_repository::PartnerRepository;

pub struct RemovePartnerDocumentRequest {
    pub partner_id: Uuid,
    pub id: Uuid,
}

pub struct RemovePartnerDocumentUseCase {
    documents: Documents,
    fiscal_notes: Arc<dyn FiscalNoteDirectory>,
}

impl RemovePartnerDocumentUseCase {
    pub fn new(
        partner_repository: Arc<dyn PartnerRepository>,
        document_repository: Arc<dyn PartnerDocumentRepository>,
        fiscal_notes: Arc<dyn FiscalNoteDirectory>,
    ) -> Self {
        Self {
            documents: Documents {
                partner_repository,
                document_repository,
            },
            fiscal_notes,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemovePartnerDocumentRequest,
    ) -> Result<(), UseCaseError> {
        actor.require("partner:update")?;

        let mut loaded = self.documents.load(actor, request.partner_id).await?;
        let seen = loaded.set.seen();
        let stored = loaded
            .set
            .find(request.id)
            .cloned()
            .ok_or(UseCaseError::NotFound("partner_document"))?;
        ensure_not_in_use(self.fiscal_notes.as_ref(), &loaded.set, &stored).await?;
        let removed = loaded
            .set
            .remove(stored.id())
            .ok_or(UseCaseError::NotFound("partner_document"))?;

        self.documents
            .write(
                actor,
                loaded,
                Change {
                    action_name: "party.partner_document.remove",
                    seen,
                    before: Some(&stored),
                    document: &removed,
                    kind: DocumentWriteKind::Update,
                },
            )
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::fiscal_note_directory::no_notes;
    use crate::application::usecases::partner_document::testing::{Setup, clerk, setup, stored};
    use crate::enterprise::entities::partner_document::PartnerDocument;
    use crate::enterprise::value_objects::partner::person_kind::PersonKind;

    fn usecase(setup: &Setup) -> RemovePartnerDocumentUseCase {
        RemovePartnerDocumentUseCase::new(
            setup.partners.clone(),
            setup.documents.clone(),
            no_notes(),
        )
    }

    fn only_document() -> (Setup, PartnerDocument) {
        let mut only = None;
        let setup = setup(|joao| {
            let document = stored(joao, "11444777000161", Some("123"));
            only = Some(document.clone());
            vec![document]
        });
        (setup, only.unwrap())
    }

    #[tokio::test]
    async fn removing_the_only_document_clears_the_mirror_and_keeps_the_kind() {
        let (setup, only) = only_document();

        usecase(&setup)
            .handle(
                &clerk(&setup.company, &["partner:update"]),
                RemovePartnerDocumentRequest {
                    partner_id: setup.joao.id(),
                    id: only.id(),
                },
            )
            .await
            .unwrap();

        assert!(
            setup
                .documents
                .stored(only.id())
                .unwrap()
                .removed_at()
                .is_some()
        );
        let mirrored = &setup.documents.mirrored()[0];
        assert_eq!(mirrored.document(), None);
        assert_eq!(mirrored.state_registration(), None);
        assert_eq!(mirrored.person_kind(), PersonKind::Company);
        assert!(mirrored.incomplete());
        let action = &setup.documents.actions()[0];
        assert_eq!(action.action, "party.partner_document.remove");
        assert!(action.after.as_ref().unwrap()["removed_at"].is_string());
        assert_eq!(
            action.before.as_ref().unwrap()["partner"]["document"],
            "11444777000161"
        );
    }

    #[tokio::test]
    async fn a_document_of_another_company_is_not_found() {
        let (setup, only) = only_document();
        let other = crate::application::usecases::fixtures::company_owned_by(Uuid::now_v7());

        let result = usecase(&setup)
            .handle(
                &clerk(&other, &["partner:update"]),
                RemovePartnerDocumentRequest {
                    partner_id: setup.joao.id(),
                    id: only.id(),
                },
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::NotFound("partner"))));
        assert!(setup.documents.stored(only.id()).unwrap().is_active());
    }

    #[tokio::test]
    async fn needs_partner_update() {
        let (setup, only) = only_document();

        let result = usecase(&setup)
            .handle(
                &clerk(&setup.company, &["partner:read"]),
                RemovePartnerDocumentRequest {
                    partner_id: setup.joao.id(),
                    id: only.id(),
                },
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Forbidden("partner:update"))
        ));
    }
}
