//! #140 A2.5 D2.7, A11.2: undoing in `finance` an operation whose title has a live "Não cobrar"
//! keeps the path's own refusal code and answers the "Não cobrar" text (NC-19).
use shared_kernel::{DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::usecases::Repositories;
use crate::application::usecases::contract_advance::undo_deduction::only_deducted;

const TITLE_HAS_SETTLEMENTS: &str = "title_has_settlements";
pub const NOT_CHARGED_LIVE: &str = "Estorne o Não cobrado antes.";
pub const ENCONTRO_LIVE: &str = "Estorne o encontro de contas antes.";
pub const DEDUCTION_LIVE: &str = "Desfaça o abatimento do adiantamento antes.";

/// The refusal a path answers: a `title_has_settlements` gets the NC-19 text when any of
/// `title_ids` has a live `not_charged` or `creditor_forgave`, or says to reverse the encontro when
/// one has a live `encontro`, or to undo the deduction when only a contract's advance settles them;
/// any other refusal is kept.
pub async fn settled_refusal(
    repositories: &Repositories,
    company_id: Uuid,
    title_ids: &[Uuid],
    refusal: impl Into<UseCaseError>,
) -> UseCaseError {
    let mut refusal = refusal.into();
    let settled = match &refusal {
        UseCaseError::Domain(DomainError::Rule { code, .. }) => *code == TITLE_HAS_SETTLEMENTS,
        UseCaseError::Detailed(detailed) => detailed.code == TITLE_HAS_SETTLEMENTS,
        _ => false,
    };
    if !settled {
        return refusal;
    }
    let settlements = &repositories.settlements;
    let text: Result<Option<&str>, UseCaseError> = async {
        if settlements.has_live_encontro(company_id, title_ids).await? {
            return Ok(Some(ENCONTRO_LIVE));
        }
        if settlements
            .has_live_not_charged(company_id, title_ids)
            .await?
        {
            return Ok(Some(NOT_CHARGED_LIVE));
        }
        let deducted = only_deducted(repositories, company_id, title_ids).await?;
        Ok(deducted.then_some(DEDUCTION_LIVE))
    }
    .await;
    match text {
        Ok(Some(text)) => {
            match &mut refusal {
                UseCaseError::Domain(DomainError::Rule { message, .. }) => {
                    *message = text.to_string();
                }
                UseCaseError::Detailed(detailed) => {
                    detailed.message = text.to_string();
                }
                _ => {}
            }
            refusal
        }
        Ok(None) => refusal,
        Err(error) => error,
    }
}

/// `result`, its refusal passed through [`settled_refusal`].
pub async fn checked<T, E: Into<UseCaseError>>(
    repositories: &Repositories,
    company_id: Uuid,
    title_ids: &[Uuid],
    result: Result<T, E>,
) -> Result<T, UseCaseError> {
    match result {
        Ok(value) => Ok(value),
        Err(refusal) => Err(settled_refusal(repositories, company_id, title_ids, refusal).await),
    }
}

#[cfg(test)]
pub mod testing {
    use shared_kernel::{DomainError, UseCaseError};

    use super::NOT_CHARGED_LIVE;
    use crate::application::usecases::fixtures::Kit;
    use crate::application::usecases::not_charged::NotChargedInput;
    use crate::application::usecases::not_charged::preview::PreviewNotChargedUseCase;
    use crate::application::usecases::not_charged::register::{
        RegisterNotChargedRequest, RegisterNotChargedUseCase,
    };
    use crate::application::usecases::not_charged::token::PreviewKey;
    use crate::enterprise::entities::title::Title;
    use crate::enterprise::value_objects::calendar::today;

    /// The owner's "Não cobrar" of `amount` on the stored `title`, through preview and register.
    pub async fn not_charge(kit: &Kit, title: &Title, amount: i64) -> Title {
        let key = || PreviewKey::new(&[7u8; 32]).unwrap();
        let owner = kit.owner();
        let input = || NotChargedInput {
            title_id: title.id(),
            amount,
            settled_on: today(),
            reason: "Combinado com o dono: não será cobrado.".to_string(),
            version: title.version(),
            reverse_commission: false,
        };
        let preview_token =
            PreviewNotChargedUseCase::new(kit.repositories.clone(), kit.ports.clone(), key())
                .handle(&owner, input())
                .await
                .unwrap()
                .data
                .preview_token
                .unwrap();
        RegisterNotChargedUseCase::new(kit.repositories.clone(), kit.ports.clone(), key())
            .handle(
                &owner,
                RegisterNotChargedRequest {
                    input: input(),
                    preview_token,
                    retry: None,
                },
            )
            .await
            .unwrap()
            .data
            .title
    }

    /// The path refused with its `title_has_settlements` and the NC-19 text.
    pub fn assert_refused_for_not_charged<T: std::fmt::Debug>(result: Result<T, UseCaseError>) {
        let (code, message) = match result {
            Err(UseCaseError::Domain(DomainError::Rule { code, message })) => (code, message),
            Err(UseCaseError::Detailed(detailed)) => (detailed.code, detailed.message),
            other => panic!("expected the Não cobrar refusal, got {other:?}"),
        };
        assert_eq!(code, "title_has_settlements");
        assert_eq!(message, NOT_CHARGED_LIVE);
        assert_eq!(message, "Estorne o Não cobrado antes.");
    }
}
