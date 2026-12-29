use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};

use super::{PreviewVoidingRequest, ReadyVoiding, prepare};
use crate::application::usecases::invoice::issuing::IssuingDeps;
use crate::application::usecases::invoice::{InvoiceLabels, LabelSources, load_labels};
use crate::enterprise::entities::invoice::Invoice;
use crate::enterprise::entities::number_voiding::NumberVoiding;

pub struct PreviewVoidingResponse {
    pub voiding: NumberVoiding,
    pub rejected: Vec<Invoice>,
    pub labels: InvoiceLabels,
    pub next_number: i64,
    pub sha256: String,
}

pub struct PreviewVoidingUseCase {
    deps: Arc<IssuingDeps>,
}

impl PreviewVoidingUseCase {
    pub fn new(deps: Arc<IssuingDeps>) -> Self {
        Self { deps }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PreviewVoidingRequest,
    ) -> Result<PreviewVoidingResponse, UseCaseError> {
        actor.require("invoice:update")?;
        let deps = self.deps.as_ref();
        let ReadyVoiding {
            voiding,
            rejected,
            next_number,
            sha256,
            ..
        } = prepare(deps, actor, &request, None).await?;
        let labels = load_labels(
            LabelSources {
                invoices: deps.invoices.as_ref(),
                tax_rules: deps.tax_rules.as_ref(),
                finance: deps.finance.as_ref(),
                partners: deps.partners.as_ref(),
            },
            actor.company_id(),
            &rejected,
        )
        .await?;
        Ok(PreviewVoidingResponse {
            voiding,
            rejected,
            labels,
            next_number,
            sha256,
        })
    }
}
