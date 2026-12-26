use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{QuoteFiles, QuoteFilesResponse, SEES};

pub struct ListQuoteFilesRequest {
    pub request_id: Uuid,
    pub quote_id: Uuid,
}

pub struct ListQuoteFilesUseCase {
    quotes: QuoteFiles,
}

impl ListQuoteFilesUseCase {
    pub fn new(quotes: QuoteFiles) -> Self {
        Self { quotes }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListQuoteFilesRequest,
    ) -> Result<QuoteFilesResponse, UseCaseError> {
        let purchase_request = self
            .quotes
            .reach(actor, &SEES, request.request_id, request.quote_id)
            .await?;
        let files = self
            .quotes
            .files
            .of_quote(actor.company_id(), request.quote_id)
            .await?;
        self.quotes
            .respond(actor, &purchase_request, request.quote_id, files)
            .await
    }
}
