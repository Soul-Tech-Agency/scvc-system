use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::invoice_repository::InvoiceRepository;

pub struct DownloadCorrectionRequest {
    pub id: Uuid,
    pub sequence: i16,
}

pub struct DownloadCorrectionResponse {
    pub data: Vec<u8>,
    pub file_name: String,
}

pub struct DownloadCorrectionUseCase {
    invoice_repository: Arc<dyn InvoiceRepository>,
}

impl DownloadCorrectionUseCase {
    pub fn new(invoice_repository: Arc<dyn InvoiceRepository>) -> Self {
        Self { invoice_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: DownloadCorrectionRequest,
    ) -> Result<DownloadCorrectionResponse, UseCaseError> {
        actor.require("invoice:read")?;
        let invoice = self
            .invoice_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("invoice"))?;
        let data = self
            .invoice_repository
            .correction_xml(actor.company_id(), invoice.id(), request.sequence)
            .await?
            .ok_or(UseCaseError::NotFound("file"))?;
        let key = invoice.access_key().ok_or(UseCaseError::NotFound("file"))?;
        Ok(DownloadCorrectionResponse {
            data,
            file_name: format!("{}-cce-{}.xml", key.as_str(), request.sequence),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::gateways::fakes::nfe_gateway::FakeNfeGateway;
    use crate::application::usecases::fixtures::member;
    use crate::application::usecases::invoice::correct::tests::{
        TEXT, correct, issued, with_gateway,
    };

    #[tokio::test]
    async fn a_registered_letter_is_downloaded_by_its_note_and_sequence() {
        let world = with_gateway(FakeNfeGateway::authorizing().failing_correction());
        let note = issued(&world).await;
        assert!(correct(&world, note.id(), TEXT, None).await.is_err());
        let usecase = DownloadCorrectionUseCase::new(world.invoices.clone());
        let ask = |company_id: Uuid, permission: &'static str| {
            let actor = member(company_id, &[permission]);
            let (usecase, id) = (&usecase, note.id());
            async move {
                usecase
                    .handle(&actor, DownloadCorrectionRequest { id, sequence: 1 })
                    .await
            }
        };

        assert!(matches!(
            ask(world.company_id, "invoice:read").await,
            Err(UseCaseError::NotFound("file"))
        ));
        let mut settled =
            crate::application::usecases::invoice::correct::tests::letters(&world, note.id())
                .await
                .remove(0);
        crate::application::usecases::invoice::correct::register(
            &mut settled,
            &crate::application::gateways::fakes::nfe_gateway::registered_correction(),
        );
        world.invoices.put_correction(settled);

        let file = ask(world.company_id, "invoice:read").await.unwrap();

        assert_eq!(
            file.file_name,
            format!("{}-cce-1.xml", note.access_key().unwrap().as_str())
        );
        assert_eq!(file.data, b"<procEventoNFe/>");
        assert!(matches!(
            ask(Uuid::now_v7(), "invoice:read").await,
            Err(UseCaseError::NotFound("invoice"))
        ));
        assert!(matches!(
            ask(world.company_id, "invoice:update").await,
            Err(UseCaseError::Forbidden("invoice:read"))
        ));
    }
}
