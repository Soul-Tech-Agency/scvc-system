use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError, now};
use uuid::Uuid;

use super::{RunDetail, personal_fields, run_changed, subjects, version_json};
use crate::application::repositories::traits::run_repository::{RUN_CHANGED, RunRepository};
use crate::application::usecases::{
    AUDIT_READ_PERMISSION, PAYROLL_CREATE, actor_id, conflict, map_conflict, require_write,
};
use crate::enterprise::entities::run::{RunVersion, current};

pub struct ReverseRunRequest {
    pub run_id: Uuid,
    pub base_number: i32,
    pub reason: String,
}

pub struct ReverseRunResponse {
    pub data: RunDetail,
}

pub struct ReverseRunUseCase {
    run_repository: Arc<dyn RunRepository>,
}

impl ReverseRunUseCase {
    pub fn new(run_repository: Arc<dyn RunRepository>) -> Self {
        Self { run_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ReverseRunRequest,
    ) -> Result<ReverseRunResponse, UseCaseError> {
        require_write(actor, PAYROLL_CREATE)?;

        let company_id = actor.company_id();
        let run = self
            .run_repository
            .find(company_id, request.run_id)
            .await?
            .ok_or(UseCaseError::NotFound("payroll_run"))?;
        let versions = self.run_repository.versions(company_id, run.id()).await?;
        let previous = current(&versions).ok_or(UseCaseError::NotFound("payroll_run"))?;
        if previous.number() != request.base_number {
            return Err(run_changed());
        }
        if previous.is_void() {
            return Err(conflict("run_void", "Esta folha já está estornada."));
        }
        let number = previous.number() + 1;
        let version =
            RunVersion::reversal(&run, number, Some(&request.reason), actor_id(actor), now())?;

        let action = ActionPerformed::new(actor, "payroll.run.reverse", "payroll_run", run.id())
            .before(version_json(&run, previous))
            .after(version_json(&run, &version))
            .personal_fields(personal_fields(previous))
            .subject_ids(subjects(&[previous]))
            .read_permission(AUDIT_READ_PERMISSION);
        self.run_repository
            .add_version(&version, &[], &action)
            .await
            .map_err(|error| map_conflict(error, RUN_CHANGED, run_changed))?;
        Ok(ReverseRunResponse {
            data: RunDetail::of(run, version, number),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::october::{record_request, seed};
    use crate::application::usecases::fixtures::{World, conflict_code, folha};
    use crate::application::usecases::run::ReportedTotalsInput;
    use crate::application::usecases::run::correct::{CorrectRunRequest, CorrectRunUseCase};
    use crate::application::usecases::run::record::RecordRunUseCase;
    use crate::farm_2026_10::{REPORTED_DEDUCTIONS, REPORTED_EARNINGS, REPORTED_NET};

    #[tokio::test]
    async fn a_reversal_voids_the_run_and_a_later_version_brings_it_back() {
        let mut world = World::farm();
        let october = seed(&mut world);
        let actor = folha(world.company_id);
        let run_id = RecordRunUseCase::new(
            world.store.clone(),
            world.store.clone(),
            world.directories(),
        )
        .handle(&actor, record_request(&october, REPORTED_NET))
        .await
        .unwrap()
        .data
        .run
        .id();
        let usecase = ReverseRunUseCase::new(world.store.clone());
        let reverse = |base| ReverseRunRequest {
            run_id,
            base_number: base,
            reason: "Folha lançada na empresa errada".to_string(),
        };

        let reversed = usecase.handle(&actor, reverse(1)).await.unwrap();

        assert!(reversed.data.version.is_void());
        assert_eq!(reversed.data.version.number(), 2);
        assert_eq!(
            conflict_code(
                usecase
                    .handle(&actor, reverse(2))
                    .await
                    .map(|response| response.data)
            ),
            "run_void"
        );
        let again = CorrectRunUseCase::new(
            world.store.clone(),
            world.store.clone(),
            world.directories(),
        )
        .handle(
            &actor,
            CorrectRunRequest {
                run_id,
                base_number: 2,
                reason: "Registrada de novo".to_string(),
                reported: ReportedTotalsInput {
                    earnings: REPORTED_EARNINGS,
                    deductions: REPORTED_DEDUCTIONS,
                    net: REPORTED_NET,
                },
                employees: october.inputs.clone(),
            },
        )
        .await
        .unwrap();
        assert_eq!(again.data.version.number(), 3);
        assert!(!again.data.version.is_void());
        assert_eq!(
            world.store.action_names(),
            [
                "payroll.run.record",
                "payroll.run.reverse",
                "payroll.run.correct"
            ]
        );
    }
}
