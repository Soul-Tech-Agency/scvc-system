use std::sync::Arc;

use shared_kernel::{Actor, RepositoryError, UseCaseError};

use super::{
    ReadyVoiding, SEND_ACTION, VoidNumbersRequest, prepare, save_refused, save_registered, send,
    voiding_action,
};
use crate::application::gateways::nfe_gateway::{VoidingReply, gateway_error};
use crate::application::usecases::invoice::issuing::{IssuingDeps, detached};
use crate::application::usecases::rule;
use crate::enterprise::entities::number_voiding::{NumberVoiding, VoidingStatus};

pub struct VoidNumbersResponse {
    pub data: NumberVoiding,
}

pub struct VoidNumbersUseCase {
    deps: Arc<IssuingDeps>,
}

impl VoidNumbersUseCase {
    pub fn new(deps: Arc<IssuingDeps>) -> Self {
        Self { deps }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: VoidNumbersRequest,
    ) -> Result<VoidNumbersResponse, UseCaseError> {
        actor.require("invoice:update")?;
        let ready = prepare(
            &self.deps,
            actor,
            &request.numbers,
            Some(&request.preview_sha256),
        )
        .await?;
        let (deps, actor) = (Arc::clone(&self.deps), actor.clone());
        let data = detached(async move { register_and_send(&deps, &actor, &request, ready).await })
            .await?;
        Ok(VoidNumbersResponse { data })
    }
}

async fn register_and_send(
    deps: &IssuingDeps,
    actor: &Actor,
    request: &VoidNumbersRequest,
    ready: ReadyVoiding,
) -> Result<NumberVoiding, UseCaseError> {
    let ReadyVoiding {
        voiding, issuer, ..
    } = ready;
    let action = voiding_action(actor, SEND_ACTION, &voiding);
    if let Err(error) = deps
        .invoices
        .register_voiding(&voiding, &issuer.state, &action)
        .await
    {
        if matches!(error, RepositoryError::Conflict(_)) {
            prepare(deps, actor, &request.numbers, Some(&request.preview_sha256)).await?;
        }
        return Err(error.into());
    }
    let id = voiding.id;
    let unsettled = |error: UseCaseError| {
        tracing::warn!(
            voiding_id = %id,
            error = %error,
            "SEFAZ did not settle the voiding; the 5-minute check sends it again"
        );
        error
    };
    let saved = match send(deps, &issuer, &voiding).await {
        Ok(VoidingReply::Registered(registered)) => {
            save_registered(deps, actor, voiding, registered).await?
        }
        Ok(VoidingReply::Refused { code, message }) => {
            save_refused(deps, actor, voiding, &code, &message).await?
        }
        Ok(VoidingReply::Duplicate { code, message }) => {
            return Err(unsettled(gateway_error(format!("{code}: {message}"))));
        }
        Err(error) => return Err(unsettled(error)),
    };
    match saved.status {
        VoidingStatus::Registered => Ok(saved),
        _ => Err(rule(
            "voiding_rejected",
            saved.message.as_deref().unwrap_or_default(),
        )),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::application::gateways::fakes::nfe_gateway::{Call, FakeNfeGateway, reply};
    use crate::application::repositories::traits::invoice_repository::InvoiceRepository;
    use crate::application::usecases::fixtures::{FARMER_CPF, member, profile_data, ready_profile};
    use crate::application::usecases::invoice::correct::tests::{code_of, issued};
    use crate::application::usecases::invoice::issue::tests::{
        Options, World, calls_of, dropped_after, ids, refusal, world,
    };
    use crate::application::usecases::invoice::retry::{RetryInvoiceRequest, RetryInvoiceUseCase};
    use crate::application::usecases::number_voiding::PreviewVoidingRequest;
    use crate::application::usecases::number_voiding::preview::PreviewVoidingUseCase;
    use crate::enterprise::entities::fiscal_profile::ProfileData;
    use crate::enterprise::entities::number_voiding::{NumberRange, PERSONAL_FIELDS};
    use crate::enterprise::value_objects::invoice::IssueStatus;
    use crate::enterprise::value_objects::nfe_environment::NfeEnvironment;

    pub const REASON: &str = "Números pulados na troca de sistema";

    pub fn rejecting() -> FakeNfeGateway {
        FakeNfeGateway::default().transmitting(reply(IssueStatus::Rejected, "539", None))
    }

    /// The next number is 10 in homologation and 5 in production.
    pub fn numbered(gateway: FakeNfeGateway, environment: NfeEnvironment) -> World {
        let ids = ids();
        let mut profile = ready_profile(ids.0);
        profile
            .change(ProfileData {
                next_number: Some(10),
                next_production_number: Some(5),
                ..profile_data()
            })
            .unwrap();
        profile
            .set_environment(environment, chrono::Utc::now())
            .unwrap();
        world(ids, |_| Options {
            gateway,
            profile: Some(profile),
            ..Options::default()
        })
    }

    pub fn homologation(gateway: FakeNfeGateway) -> World {
        numbered(gateway, NfeEnvironment::Homologation)
    }

    pub fn asked(first_number: i64, last_number: i64) -> PreviewVoidingRequest {
        PreviewVoidingRequest {
            first_number,
            last_number,
            reason: REASON.to_string(),
        }
    }

    /// Previews the numbers and sends them with the hash of that preview.
    pub async fn void(
        world: &World,
        numbers: PreviewVoidingRequest,
    ) -> Result<NumberVoiding, UseCaseError> {
        let previewed = PreviewVoidingRequest {
            reason: numbers.reason.clone(),
            ..numbers
        };
        let preview_sha256 = preview(world, previewed).await?;
        send_with(world, numbers, &preview_sha256).await
    }

    async fn send_with(
        world: &World,
        numbers: PreviewVoidingRequest,
        preview_sha256: &str,
    ) -> Result<NumberVoiding, UseCaseError> {
        VoidNumbersUseCase::new(world.deps.clone())
            .handle(
                &member(world.company_id, &["invoice:update"]),
                VoidNumbersRequest {
                    numbers,
                    preview_sha256: preview_sha256.to_string(),
                },
            )
            .await
            .map(|response| response.data)
    }

    async fn preview(
        world: &World,
        numbers: PreviewVoidingRequest,
    ) -> Result<String, UseCaseError> {
        PreviewVoidingUseCase::new(world.deps.clone())
            .handle(&member(world.company_id, &["invoice:update"]), numbers)
            .await
            .map(|response| response.sha256)
    }

    pub fn sent(world: &World) -> usize {
        calls_of(world, |call| matches!(call, Call::VoidNumbers { .. }))
    }

    #[tokio::test]
    async fn a_range_is_registered_and_its_rejected_note_becomes_voided() {
        let world = homologation(rejecting());
        let note = issued(&world).await;
        let actions = world.invoices.actions().len();

        let voiding = void(&world, asked(3, 10)).await.unwrap();

        assert_eq!(voiding.status, VoidingStatus::Registered);
        assert_eq!(voiding.protocol.unwrap().number, "141260000000102");
        assert!(world.gateway.calls().contains(&Call::VoidNumbers {
            range: NumberRange {
                environment: NfeEnvironment::Homologation,
                series: 1,
                first: 3,
                last: 10,
            },
            year: voiding.year,
            reason: REASON.to_string(),
        }));
        assert_eq!(
            world.invoices.stored(note.id()).unwrap().status(),
            Some(IssueStatus::Voided)
        );
        assert_eq!(
            world
                .invoices
                .voiding_xml(world.company_id, voiding.id)
                .await
                .unwrap()
                .unwrap(),
            "<ProcInutNFe>inutilizada</ProcInutNFe>".as_bytes()
        );
        let written = world.invoices.actions().split_off(actions);
        assert_eq!(
            written
                .iter()
                .map(|action| (action.action.as_str(), action.entity_id))
                .collect::<Vec<_>>(),
            [
                ("fiscal.number_voiding.send", voiding.id),
                ("fiscal.number_voiding.register", voiding.id),
                ("fiscal.invoice.void", note.id())
            ]
        );
        assert_eq!(written[0].after.as_ref().unwrap()["status"], "sending");
        let after = written[1].after.as_ref().unwrap();
        assert_eq!(after.pointer(PERSONAL_FIELDS[0]).unwrap(), REASON);
        assert_eq!(after["status"], "registered");
        assert_eq!(
            written[2].before.as_ref().unwrap()["issue"]["status"],
            "rejected"
        );
        assert_eq!(
            written[2].after.as_ref().unwrap()["issue"]["status"],
            "voided"
        );
    }

    #[tokio::test]
    async fn numbers_the_system_can_not_void_are_refused_with_nothing_sent_or_audited() {
        let world = homologation(FakeNfeGateway::authorizing());
        issued(&world).await;
        let actions = world.invoices.actions().len();

        assert_eq!(
            refusal(void(&world, asked(3, 11)).await),
            (
                "numbers_not_skipped",
                "Só é possível inutilizar números que o sistema já passou. O próximo número da série é 11."
                    .to_string()
            )
        );
        assert_eq!(
            refusal(void(&world, asked(3, 10)).await),
            (
                "numbers_in_use",
                "O número 10 já é de uma nota autorizada. Só números sem nota autorizada, denegada ou em processamento podem ser inutilizados."
                    .to_string()
            )
        );
        for (request, code) in [
            (asked(5, 4), "invalid last_number"),
            (asked(0, 4), "invalid first_number"),
            (
                PreviewVoidingRequest {
                    reason: "curto".to_string(),
                    ..asked(3, 4)
                },
                "invalid reason",
            ),
        ] {
            assert_eq!(code_of(void(&world, request).await), code);
        }
        assert!(matches!(
            VoidNumbersUseCase::new(world.deps.clone())
                .handle(
                    &member(world.company_id, &["invoice:read", "invoice:create"]),
                    VoidNumbersRequest {
                        numbers: asked(3, 4),
                        preview_sha256: "outra".to_string(),
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("invoice:update"))
        ));
        assert_eq!(sent(&world), 0);
        assert!(world.invoices.stored_voidings().is_empty());
        assert_eq!(world.invoices.actions().len(), actions);
    }

    #[tokio::test]
    async fn a_company_with_a_cpf_is_refused_before_anything_is_saved_or_sent() {
        for environment in [NfeEnvironment::Homologation, NfeEnvironment::Production] {
            let ids = ids();
            let mut profile = ready_profile(ids.0);
            profile
                .change(ProfileData {
                    next_number: Some(10),
                    next_production_number: Some(10),
                    ..profile_data()
                })
                .unwrap();
            profile
                .set_environment(environment, chrono::Utc::now())
                .unwrap();
            let world = world(ids, |_| Options {
                profile: Some(profile),
                company_document: FARMER_CPF,
                ..Options::default()
            });
            let wanted = (
                "voiding_needs_cnpj",
                "A SEFAZ só aceita inutilizar números de companhia com CNPJ, e esta companhia tem CPF."
                    .to_string(),
            );

            assert_eq!(refusal(void(&world, asked(3, 6)).await), wanted);
            assert_eq!(
                refusal(send_with(&world, asked(3, 6), "outra").await),
                wanted
            );

            assert!(world.invoices.stored_voidings().is_empty());
            assert!(world.invoices.actions().is_empty());
            assert_eq!(sent(&world), 0);
        }
    }

    #[tokio::test]
    async fn numbers_already_voided_are_refused_but_refused_ones_can_be_asked_again() {
        let world = homologation(
            FakeNfeGateway::authorizing().voiding(VoidingReply::Refused {
                code: "241".to_string(),
                message: "Rejeição: Um número da faixa já foi utilizado".to_string(),
            }),
        );

        assert_eq!(
            refusal(void(&world, asked(3, 6)).await),
            (
                "voiding_rejected",
                "Rejeição: Um número da faixa já foi utilizado".to_string()
            )
        );
        assert_eq!(
            world.invoices.stored_voidings()[0].status,
            VoidingStatus::Rejected
        );
        void(&world, asked(3, 6)).await.unwrap();
        assert_eq!(
            refusal(void(&world, asked(5, 9)).await),
            (
                "numbers_already_voided",
                "Os números 5 a 6 já foram inutilizados ou estão sendo inutilizados.".to_string()
            )
        );
        assert_eq!(
            refusal(void(&world, asked(6, 9)).await),
            (
                "numbers_already_voided",
                "O número 6 já foi inutilizado ou está sendo inutilizado.".to_string()
            )
        );
        assert_eq!(sent(&world), 2);
    }

    #[tokio::test]
    async fn a_lost_answer_keeps_the_request_sending_and_the_note_can_not_be_sent_again() {
        let world = homologation(rejecting().failing_voiding());
        let note = issued(&world).await;

        assert_eq!(code_of(void(&world, asked(10, 10)).await), "gateway");
        let sent_by = member(world.company_id, &["invoice:update"]);
        let action = world.invoices.actions().pop().unwrap();
        assert_eq!(action.action, "fiscal.number_voiding.send");
        assert_eq!(
            std::mem::discriminant(&action.actor),
            std::mem::discriminant(sent_by.caller().kind())
        );
        assert_eq!(
            action.after.unwrap().pointer(PERSONAL_FIELDS[0]).unwrap(),
            REASON
        );

        assert_eq!(
            world.invoices.stored_voidings()[0].status,
            VoidingStatus::Sending
        );
        assert_eq!(
            world.invoices.stored(note.id()).unwrap().status(),
            Some(IssueStatus::Rejected)
        );
        let retry = RetryInvoiceUseCase::new(world.deps.clone())
            .handle(
                &member(world.company_id, &["invoice:create"]),
                RetryInvoiceRequest {
                    id: note.id(),
                    additional_info: None,
                    document_sha256: None,
                    confirm_second_note: false,
                },
            )
            .await;
        assert_eq!(code_of(retry), "numbers_already_voided");
        assert_eq!(
            code_of(void(&world, asked(10, 10)).await),
            "numbers_already_voided"
        );
        assert_eq!(sent(&world), 1);
    }

    #[tokio::test]
    async fn the_answer_is_saved_when_the_caller_goes_away() {
        let world = homologation(FakeNfeGateway::authorizing());
        let hold = world.gateway.hold_next_voiding();

        dropped_after(20, void(&world, asked(3, 4))).await;
        hold.asked().await;
        hold.answer();
        for _ in 0..100 {
            tokio::task::yield_now().await;
        }

        assert_eq!(
            world.invoices.stored_voidings()[0].status,
            VoidingStatus::Registered
        );
    }

    #[tokio::test]
    async fn what_changed_after_the_preview_is_not_sent() {
        let world = homologation(rejecting());
        let sha256 = preview(&world, asked(3, 9)).await.unwrap();

        for (last, sha256) in [(8, sha256.as_str()), (9, "outra"), (11, sha256.as_str())] {
            assert_eq!(
                code_of(send_with(&world, asked(3, last), sha256).await),
                "voiding_preview_changed"
            );
        }
        assert_eq!(sent(&world), 0);
        send_with(&world, asked(3, 9), &sha256).await.unwrap();
        assert_eq!(
            code_of(send_with(&world, asked(3, 9), &sha256).await),
            "voiding_preview_changed"
        );
    }

    #[tokio::test]
    async fn production_is_closed_with_nothing_saved_or_sent() {
        let world = numbered(FakeNfeGateway::authorizing(), NfeEnvironment::Production);
        let wanted = (
            "production_voiding_closed",
            "A inutilização de números em produção ainda não está liberada neste sistema. Use o ambiente de homologação."
                .to_string(),
        );

        assert_eq!(refusal(preview(&world, asked(3, 4)).await), wanted);
        assert_eq!(
            refusal(send_with(&world, asked(3, 4), "outra").await),
            wanted
        );

        assert!(world.invoices.stored_voidings().is_empty());
        assert!(world.invoices.actions().is_empty());
        assert_eq!(sent(&world), 0);
    }

    #[tokio::test]
    async fn an_exhausted_series_still_voids_and_an_empty_one_is_pending() {
        for (series, next_number, first, code) in [
            (Some(1), Some(1_000_000_000), 999_999_999, "ok"),
            (None, None, 1, "nfe_data_pending"),
        ] {
            let ids = ids();
            let mut profile = ready_profile(ids.0);
            profile
                .change(ProfileData {
                    series,
                    next_number,
                    ..profile_data()
                })
                .unwrap();
            let world = world(ids, |_| Options {
                profile: Some(profile),
                ..Options::default()
            });

            assert_eq!(code_of(void(&world, asked(first, first)).await), code);
        }
    }
}
