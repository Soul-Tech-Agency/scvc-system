use chrono::NaiveDate;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    HarvestRecordDeps, HarvestRecordDetails, TicketChoice, record_action,
    require_weight_confirmation,
};
use crate::application::usecases::application::brasilia_today;
use crate::enterprise::entities::harvest_record::HarvestRecord;

pub struct UpdateHarvestRecordRequest {
    pub id: Uuid,
    pub harvested_on: Option<NaiveDate>,
    pub net_grams: Option<i64>,
    pub final_grams: Option<i64>,
    pub destination_id: Option<Option<Uuid>>,
    pub ticket_code: Option<Option<String>>,
    pub ticket: Option<Option<TicketChoice>>,
    pub notes: Option<Option<String>>,
    pub weight_confirmed: bool,
    pub ticket_code_confirmed: bool,
}

pub struct UpdateHarvestRecordResponse {
    pub data: HarvestRecordDetails,
}

pub struct UpdateHarvestRecordUseCase {
    deps: HarvestRecordDeps,
}

impl UpdateHarvestRecordUseCase {
    pub fn new(deps: HarvestRecordDeps) -> Self {
        Self { deps }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateHarvestRecordRequest,
    ) -> Result<UpdateHarvestRecordResponse, UseCaseError> {
        actor.require("field_harvest:update")?;

        let before = self.deps.active(actor, request.id).await?;
        let mut record = before.clone();
        if let Some(harvested_on) = request.harvested_on {
            record.change_harvested_on(brasilia_today(), harvested_on)?;
        }
        if request.net_grams.is_some() || request.final_grams.is_some() {
            record.change_weights(
                request.net_grams.unwrap_or(before.net_grams()),
                request.final_grams.unwrap_or(before.final_grams()),
            )?;
        }
        if let Some(destination_id) = request.destination_id {
            record.change_destination(destination_id);
        }
        if let Some(ticket_code) = request.ticket_code {
            record.change_ticket_code(ticket_code.as_deref())?;
        }
        match request.ticket {
            Some(Some(choice)) => {
                record.link_ticket(Some(self.deps.chosen_ticket(actor, choice).await?));
            }
            // A key reads `null` for a linked ticket too, so sending it back must not unlink.
            Some(None) if actor.user_id().is_some() => record.link_ticket(None),
            Some(None) | None => {}
        }
        if let Some(notes) = request.notes {
            record.change_notes(notes.as_deref())?;
        }

        if record != before {
            if record.destination_id() != before.destination_id() {
                self.deps
                    .require_destination(actor.company_id(), record.destination_id())
                    .await?;
            }
            if record.net_grams() != before.net_grams() {
                require_weight_confirmation(&record, request.weight_confirmed)?;
            }
            let code_changed = record.ticket_code().map(str::to_lowercase)
                != before.ticket_code().map(str::to_lowercase);
            let ticket_id = |record: &HarvestRecord| record.ticket().map(|ticket| ticket.id);
            let chose_another =
                record.ticket().is_some() && ticket_id(&record) != ticket_id(&before);
            if (code_changed || chose_another) && !request.ticket_code_confirmed {
                self.deps.require_new_ticket_code(actor, &record).await?;
            }
            let action = record_action(actor, "update", Some(&before), Some(&record));
            self.deps.harvest_records.save(&record, &action).await?;
        }

        Ok(UpdateHarvestRecordResponse {
            data: self.deps.one(actor, record).await?,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::super::TicketState;
    use super::super::get::{GetHarvestRecordRequest, GetHarvestRecordUseCase};
    use super::*;
    use crate::application::usecases::fixtures::World;

    fn request(id: Uuid) -> UpdateHarvestRecordRequest {
        UpdateHarvestRecordRequest {
            id,
            harvested_on: None,
            net_grams: None,
            final_grams: None,
            destination_id: None,
            ticket_code: None,
            ticket: None,
            notes: None,
            weight_confirmed: false,
            ticket_code_confirmed: false,
        }
    }

    #[tokio::test]
    async fn a_ticket_corrected_later_only_marks_the_colheita_until_it_is_chosen_again() {
        let world = World::new();
        let planting = world.planting(&world.field(None, "Talhão A", 10_000), &world.soybean());
        let merchant = world.tickets.link(world.company_id, "Cerealista A", true);
        let at = "2026-03-10T12:00:00Z";
        let id = world.tickets.ticket(&merchant, "4521", at, 30_000_000);
        let record = world.harvest_record(&planting, 1_000, 900);
        let update = UpdateHarvestRecordUseCase::new(world.harvest_record_deps());
        let get = GetHarvestRecordUseCase::new(world.harvest_record_deps());
        let choose = || UpdateHarvestRecordRequest {
            ticket: Some(Some(TicketChoice {
                grain_merchant_id: merchant.company_id,
                id,
            })),
            ..request(record.id())
        };
        let read = async || {
            let request = GetHarvestRecordRequest { id: record.id() };
            get.handle(&world.owner(), request).await.unwrap().data
        };
        let state = async || read().await.ticket.unwrap().state;

        update.handle(&world.owner(), choose()).await.unwrap();
        let same = state().await;
        world.tickets.correct(id, 31_000_000);
        let changed = read().await;
        update.handle(&world.owner(), choose()).await.unwrap();
        let again = state().await;
        world.tickets.undo(id);
        let gone = state().await;
        world.tickets.hide(&merchant);
        let hidden = state().await;
        update
            .handle(
                &world.owner(),
                UpdateHarvestRecordRequest {
                    ticket: Some(None),
                    ..request(record.id())
                },
            )
            .await
            .unwrap();

        assert_eq!(same, Some(TicketState::Same));
        assert_eq!(changed.ticket.unwrap().state, Some(TicketState::Changed));
        assert_eq!(changed.record.net_grams(), 1_000);
        assert_eq!(again, Some(TicketState::Same));
        assert_eq!(gone, Some(TicketState::Gone));
        assert_eq!(hidden, None);
        assert!(read().await.ticket.is_none());
    }

    #[tokio::test]
    async fn a_key_that_sends_back_what_it_read_keeps_the_linked_ticket() {
        let world = World::new();
        let planting = world.planting(&world.field(None, "Talhão A", 10_000), &world.soybean());
        let merchant = world.tickets.link(world.company_id, "Cerealista A", true);
        let at = "2026-03-10T12:00:00Z";
        let id = world.tickets.ticket(&merchant, "4521", at, 30_000_000);
        let record = world.harvest_record(&planting, 1_000, 900);
        let update = UpdateHarvestRecordUseCase::new(world.harvest_record_deps());
        let choice = TicketChoice {
            grain_merchant_id: merchant.company_id,
            id,
        };
        let linked = UpdateHarvestRecordRequest {
            ticket: Some(Some(choice)),
            ..request(record.id())
        };
        update.handle(&world.owner(), linked).await.unwrap();
        let key = Actor::integration(
            None,
            Uuid::now_v7(),
            world.company_id,
            ["field_harvest:update".to_string()].into(),
        );

        let edited = UpdateHarvestRecordRequest {
            ticket: Some(None),
            notes: Some(Some("Conferida".to_string())),
            ..request(record.id())
        };
        let answered = update.handle(&key, edited).await.unwrap().data;

        assert_eq!(answered.record.notes(), Some("Conferida"));
        assert_eq!(answered.record.ticket().map(|ticket| ticket.id), Some(id));
        assert!(answered.ticket.is_none(), "the key still isn't told");
    }

    #[tokio::test]
    async fn changes_the_weights_and_destination_and_audits_both_destinations() {
        let world = World::new();
        let field = world.field(None, "Talhão A", 10_000);
        let planting = world.planting(&field, &world.soybean());
        let first = world.partners.add(world.company_id, "Cerealista A");
        let second = world.partners.add(world.company_id, "Cerealista B");
        let usecase = UpdateHarvestRecordUseCase::new(world.harvest_record_deps());
        let record = world.harvest_record(&planting, 1_000, 900);
        usecase
            .handle(
                &world.owner(),
                UpdateHarvestRecordRequest {
                    destination_id: Some(Some(first)),
                    ..request(record.id())
                },
            )
            .await
            .unwrap();

        let updated = usecase
            .handle(
                &world.member(&["field_harvest:update"]),
                UpdateHarvestRecordRequest {
                    final_grams: Some(1_000),
                    destination_id: Some(Some(second)),
                    notes: Some(Some("Úmida".to_string())),
                    ..request(record.id())
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(updated.record.final_grams(), 1_000);
        assert_eq!(updated.record.net_grams(), 1_000);
        assert_eq!(updated.destination_name.as_deref(), Some("Cerealista B"));
        let stored = world.store.harvest_record(record.id()).unwrap();
        assert_eq!(stored.version(), 2);
        let action = &world.store.actions()[1];
        assert_eq!(action.action, "farming.harvest_record.update");
        let mut expected = vec![first, second];
        expected.sort();
        assert_eq!(action.subject_ids, expected);
        assert_eq!(action.personal_fields, ["/notes"]);
    }

    #[tokio::test]
    async fn only_a_new_net_weight_from_60_tonnes_asks_for_the_confirmation() {
        let world = World::new();
        let planting = world.planting(&world.field(None, "Talhão A", 10_000), &world.soybean());
        let record = world.harvest_record(&planting, 70_000_000, 65_000_000);
        let usecase = UpdateHarvestRecordUseCase::new(world.harvest_record_deps());
        let change = |net_grams, weight_confirmed| UpdateHarvestRecordRequest {
            net_grams: Some(net_grams),
            final_grams: Some(60_000_000),
            weight_confirmed,
            ..request(record.id())
        };

        let same = usecase
            .handle(&world.owner(), change(70_000_000, false))
            .await;
        let asked = usecase
            .handle(&world.owner(), change(80_000_000, false))
            .await;
        let kept = world.store.harvest_record(record.id()).unwrap();
        let confirmed = usecase
            .handle(&world.owner(), change(80_000_000, true))
            .await;

        assert!(same.is_ok());
        assert!(matches!(
            asked,
            Err(UseCaseError::FieldRule {
                code: "weight_confirmation_required",
                field: "net_grams",
                ..
            })
        ));
        assert_eq!(kept.net_grams(), 70_000_000);
        assert!(confirmed.is_ok());
    }

    #[tokio::test]
    async fn only_a_new_ticket_code_of_another_colheita_asks_for_the_confirmation() {
        let world = World::new();
        let planting = world.planting(&world.field(None, "Talhão A", 10_000), &world.soybean());
        let first = world.harvest_record(&planting, 1_000, 900);
        let second = world.harvest_record(&planting, 1_000, 900);
        let usecase = UpdateHarvestRecordUseCase::new(world.harvest_record_deps());
        let change = |id, ticket_code: &str, ticket_code_confirmed| UpdateHarvestRecordRequest {
            ticket_code: Some(Some(ticket_code.to_string())),
            ticket_code_confirmed,
            ..request(id)
        };
        usecase
            .handle(&world.owner(), change(first.id(), "T-1", false))
            .await
            .unwrap();

        let asked = usecase
            .handle(&world.owner(), change(second.id(), "t-1", false))
            .await;
        let confirmed = usecase
            .handle(&world.owner(), change(second.id(), "t-1", true))
            .await;
        let recased = usecase
            .handle(&world.owner(), change(second.id(), "T-1", false))
            .await;
        let notes = usecase
            .handle(
                &world.owner(),
                UpdateHarvestRecordRequest {
                    notes: Some(Some("Úmida".to_string())),
                    ..request(first.id())
                },
            )
            .await;

        assert!(matches!(
            asked,
            Err(UseCaseError::FieldRule {
                code: "ticket_code_confirmation_required",
                field: "ticket_code",
                ..
            })
        ));
        assert!(confirmed.is_ok());
        assert!(recased.is_ok());
        assert!(notes.is_ok());
    }

    #[tokio::test]
    async fn the_same_rules_apply_and_nothing_changed_writes_nothing() {
        let world = World::new();
        let field = world.field(None, "Talhão A", 10_000);
        let planting = world.planting(&field, &world.soybean());
        let record = world.harvest_record(&planting, 1_000, 900);
        let usecase = UpdateHarvestRecordUseCase::new(world.harvest_record_deps());

        let above = usecase
            .handle(
                &world.owner(),
                UpdateHarvestRecordRequest {
                    final_grams: Some(1_001),
                    ..request(record.id())
                },
            )
            .await;
        let unknown_partner = usecase
            .handle(
                &world.owner(),
                UpdateHarvestRecordRequest {
                    destination_id: Some(Some(Uuid::now_v7())),
                    ..request(record.id())
                },
            )
            .await;
        usecase
            .handle(
                &world.owner(),
                UpdateHarvestRecordRequest {
                    net_grams: Some(1_000),
                    ticket_code: Some(None),
                    ..request(record.id())
                },
            )
            .await
            .unwrap();

        assert!(matches!(
            above,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "final_grams",
                ..
            }))
        ));
        assert!(matches!(
            unknown_partner,
            Err(UseCaseError::NotFound("partner"))
        ));
        assert!(world.store.actions().is_empty());
        assert!(matches!(
            usecase
                .handle(&world.member(&["field_harvest:read"]), request(record.id()))
                .await,
            Err(UseCaseError::Forbidden("field_harvest:update"))
        ));
        assert!(matches!(
            usecase
                .handle(&world.stranger(), request(record.id()))
                .await,
            Err(UseCaseError::NotFound("harvest_record"))
        ));
    }
}
