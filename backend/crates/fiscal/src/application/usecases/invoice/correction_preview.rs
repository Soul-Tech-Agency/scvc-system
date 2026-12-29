use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::correct::{CorrectInvoiceRequest, ReadyCorrection, prepare_correction};
use super::issuing::IssuingDeps;
use super::{LabelSources, load_labels};
use crate::enterprise::entities::correction::{InvoiceCorrection, in_force};
use crate::enterprise::entities::invoice::Invoice;
use crate::enterprise::value_objects::nfe_environment::NfeEnvironment;

pub struct PreviewCorrectionRequest {
    pub id: Uuid,
    pub text: String,
}

pub struct PreviewCorrectionResponse {
    pub invoice: Invoice,
    pub recipient_name: Option<String>,
    pub environment: NfeEnvironment,
    pub in_force: Option<InvoiceCorrection>,
    pub text: String,
    pub expected_sequence: i16,
}

pub struct PreviewCorrectionUseCase {
    deps: Arc<IssuingDeps>,
}

impl PreviewCorrectionUseCase {
    pub fn new(deps: Arc<IssuingDeps>) -> Self {
        Self { deps }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PreviewCorrectionRequest,
    ) -> Result<PreviewCorrectionResponse, UseCaseError> {
        actor.require("invoice:update")?;
        let deps = self.deps.as_ref();
        let ReadyCorrection {
            invoice,
            note,
            letters,
            correction,
            ..
        } = prepare_correction(
            deps,
            actor,
            &CorrectInvoiceRequest {
                id: request.id,
                text: request.text,
                expected_sequence: None,
            },
        )
        .await?;
        let labels = load_labels(
            LabelSources {
                invoices: deps.invoices.as_ref(),
                tax_rules: deps.tax_rules.as_ref(),
                finance: deps.finance.as_ref(),
                partners: deps.partners.as_ref(),
            },
            actor.company_id(),
            std::slice::from_ref(&invoice),
        )
        .await?;
        Ok(PreviewCorrectionResponse {
            recipient_name: labels.recipient(&invoice).map(str::to_string),
            environment: note.environment,
            in_force: in_force(&letters).cloned(),
            text: correction.text,
            expected_sequence: correction.sequence,
            invoice,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::gateways::fakes::nfe_gateway::{Call, FakeNfeGateway};
    use crate::application::usecases::fixtures::member;
    use crate::application::usecases::invoice::correct::tests::{
        TEXT, code_of, correct, issued, letters, with_gateway,
    };

    #[tokio::test]
    async fn the_preview_shows_the_letter_in_force_and_binds_the_next_sequence() {
        let world = with_gateway(FakeNfeGateway::authorizing());
        let note = issued(&world).await;
        correct(&world, note.id(), TEXT, None).await.unwrap();
        let actions = world.invoices.actions().len();
        let preview = |text: &'static str, permission: &'static str| {
            let usecase = PreviewCorrectionUseCase::new(world.deps.clone());
            let actor = member(world.company_id, &[permission]);
            let id = note.id();
            async move {
                usecase
                    .handle(
                        &actor,
                        PreviewCorrectionRequest {
                            id,
                            text: text.to_string(),
                        },
                    )
                    .await
            }
        };

        let shown = preview(" Carta nova com tudo junto ", "invoice:update")
            .await
            .unwrap();

        assert_eq!(shown.expected_sequence, 2);
        assert_eq!(shown.text, "Carta nova com tudo junto");
        assert_eq!(shown.in_force.unwrap().text, TEXT);
        assert_eq!(shown.recipient_name.as_deref(), Some("João da Silva"));
        assert_eq!(
            code_of(preview("curto", "invoice:update").await),
            "invalid text"
        );
        assert!(matches!(
            preview(TEXT, "invoice:read").await,
            Err(UseCaseError::Forbidden("invoice:update"))
        ));
        assert_eq!(letters(&world, note.id()).await.len(), 1);
        assert_eq!(world.invoices.actions().len(), actions);
        let sends = world
            .gateway
            .calls()
            .iter()
            .filter(|call| matches!(call, Call::Correct { .. }))
            .count();
        assert_eq!(sends, 1);

        correct(&world, note.id(), "Uma carta no meio do caminho", None)
            .await
            .unwrap();
        assert_eq!(
            code_of(correct(&world, note.id(), TEXT, Some(2)).await),
            "correction_preview_changed"
        );
    }
}
