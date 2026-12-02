#![cfg_attr(not(test), allow(dead_code))]

use chrono::Utc;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::approve::{UPDATE, find_charge};
use super::{action, charge_json};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::Repositories;
use crate::enterprise::entities::waiver_shortfall_charge::WaiverShortfallCharge;

pub struct DismissShortfallChargeRequest {
    pub id: Uuid,
    pub version: i64,
    pub reason: String,
}

pub struct DismissShortfallChargeResponse {
    pub data: WaiverShortfallCharge,
}

pub struct DismissShortfallChargeUseCase {
    repositories: Repositories,
}

impl DismissShortfallChargeUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: DismissShortfallChargeRequest,
    ) -> Result<DismissShortfallChargeResponse, UseCaseError> {
        actor.require(UPDATE)?;
        let stored = find_charge(&self.repositories, actor, request.id, request.version).await?;
        let mut charge = stored.clone();
        charge.dismiss(&request.reason, actor.user_id(), Utc::now())?;
        let mut changes = Changes::audited(
            action(actor, "finance.waiver_shortfall_charge.dismiss", &charge)
                .before(charge_json(&stored))
                .after(charge_json(&charge)),
        );
        changes
            .service
            .shortfall_charges
            .push(Stored::Changed(charge.clone()));
        self.repositories.unit_of_work.commit(changes).await?;
        Ok(DismissShortfallChargeResponse { data: charge })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, sacks};
    use crate::application::usecases::shortfall_charge::tests::pending;
    use crate::enterprise::value_objects::waiver_shortfall::ShortfallChargeStatus;

    fn request(charge: &WaiverShortfallCharge, reason: &str) -> DismissShortfallChargeRequest {
        DismissShortfallChargeRequest {
            id: charge.id(),
            version: charge.version(),
            reason: reason.to_string(),
        }
    }

    #[tokio::test]
    async fn dismisses_with_a_written_reason_and_charges_nothing() {
        let kit = Kit::new();
        let charge = pending(&kit, sacks(10), Some(200));

        let dismissed = DismissShortfallChargeUseCase::new(kit.repositories.clone())
            .handle(
                &kit.member(&[UPDATE]),
                request(&charge, " Cliente parceiro "),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(dismissed.status(), ShortfallChargeStatus::Dismissed);
        assert_eq!(dismissed.reason(), Some("Cliente parceiro"));
        assert_eq!(dismissed.version(), charge.version() + 1);
        assert_eq!(
            kit.store.state().shortfall_charges[0].version(),
            dismissed.version()
        );
        assert!(kit.store.live_titles().is_empty());
        let action = kit.store.actions().pop().unwrap();
        assert_eq!(
            action.after.as_ref().unwrap()["version"],
            dismissed.version()
        );
        assert_eq!(action.action, "finance.waiver_shortfall_charge.dismiss");
        assert_eq!(action.personal_fields, ["/reason"]);
        assert_eq!(action.subject_ids, [kit.producer]);
    }

    #[tokio::test]
    async fn a_blank_reason_and_a_second_decision_are_refused() {
        let kit = Kit::new();
        let charge = pending(&kit, sacks(10), Some(200));
        let usecase = DismissShortfallChargeUseCase::new(kit.repositories.clone());

        let blank = usecase.handle(&kit.owner(), request(&charge, "  ")).await;
        usecase
            .handle(&kit.owner(), request(&charge, "Acordo"))
            .await
            .unwrap();
        let mut again = request(&charge, "De novo");
        again.version += 1;
        let twice = usecase.handle(&kit.owner(), again).await;

        assert!(matches!(
            blank,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "reason",
                ..
            }))
        ));
        assert!(matches!(
            twice,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "shortfall_charge_decided",
                ..
            }))
        ));
    }
}
