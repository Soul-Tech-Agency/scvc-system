use std::sync::Arc;

use serde_json::Value;
use shared_kernel::{Actor, UseCaseError};

use super::{not_found, require_manage};
use crate::application::definition::check::{DefinitionRoute, convert_to_designed};
use crate::application::definition::json::document_definition_json;
use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::ports::font_coverage::FontCoverage;
use crate::application::usecases::image::draw::DocumentImages;

pub struct ConvertDefinitionRequest {
    pub definition: Value,
}

#[derive(Debug)]
pub struct ConvertDefinitionResponse {
    pub definition: Value,
}

pub struct ConvertDefinitionUseCase {
    company_directory: Arc<dyn CompanyDirectory>,
    font_coverage: Arc<dyn FontCoverage>,
    images: DocumentImages,
}

impl ConvertDefinitionUseCase {
    pub fn new(
        company_directory: Arc<dyn CompanyDirectory>,
        font_coverage: Arc<dyn FontCoverage>,
        images: DocumentImages,
    ) -> Self {
        Self {
            company_directory,
            font_coverage,
            images,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ConvertDefinitionRequest,
    ) -> Result<ConvertDefinitionResponse, UseCaseError> {
        require_manage(actor)?;
        let company_kind = self
            .company_directory
            .kind(actor.company_id())
            .await?
            .ok_or_else(not_found)?;
        let definition = convert_to_designed(
            &request.definition,
            company_kind,
            self.font_coverage.as_ref(),
        )?;
        self.images
            .check(
                actor.company_id(),
                &definition,
                DefinitionRoute::BuilderPreview,
            )
            .await?;
        Ok(ConvertDefinitionResponse {
            definition: document_definition_json(&definition),
        })
    }
}
