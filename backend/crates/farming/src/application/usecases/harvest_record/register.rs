use chrono::NaiveDate;
use shared_kernel::idempotency::{Attempt, Outcome, RequestKey, key_reused, once, record_removed};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    HarvestRecordDeps, HarvestRecordDetails, TicketChoice, record_action,
    require_weight_confirmation,
};
use crate::application::usecases::application::brasilia_today;
use crate::enterprise::entities::harvest_record::{HarvestRecord, NewHarvestRecord};

pub struct RegisterHarvestRecordRequest {
    pub planting_id: Uuid,
    pub harvested_on: NaiveDate,
    pub net_grams: i64,
    pub final_grams: i64,
    pub destination_id: Option<Uuid>,
    pub ticket_code: Option<String>,
    pub ticket: Option<TicketChoice>,
    pub notes: Option<String>,
    pub weight_confirmed: bool,
    pub ticket_code_confirmed: bool,
    pub retry: Option<RequestKey>,
}

pub struct RegisterHarvestRecordResponse {
    pub data: HarvestRecordDetails,
    /// The colheita an earlier request with the same key saved; this one saved nothing.
    pub replayed: bool,
}

pub struct RegisterHarvestRecordUseCase {
    deps: HarvestRecordDeps,
}

impl RegisterHarvestRecordUseCase {
    pub fn new(deps: HarvestRecordDeps) -> Self {
        Self { deps }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterHarvestRecordRequest,
    ) -> Result<RegisterHarvestRecordResponse, UseCaseError> {
        actor.require("field_harvest:create")?;
        let attempt = request
            .retry
            .clone()
            .map(|retry| Attempt::new(actor, retry))
            .transpose()?;

        let outcome = once(
            attempt.as_ref(),
            |attempt| self.deps.harvest_records.find_attempt(attempt),
            self.save(actor, &request, attempt.as_ref()),
        )
        .await?;
        match outcome {
            Outcome::Saved(response) => Ok(response),
            Outcome::Replayed(id) => {
                let record = self
                    .deps
                    .harvest_records
                    .find(actor.company_id(), id)
                    .await?
                    .filter(|record| !record.is_removed())
                    .ok_or_else(record_removed)?;
                if record.version() != 0 && !actor.has("field_harvest:read") {
                    return Err(key_reused());
                }
                Ok(RegisterHarvestRecordResponse {
                    data: self.deps.one(actor, record).await?,
                    replayed: true,
                })
            }
        }
    }

    async fn save(
        &self,
        actor: &Actor,
        request: &RegisterHarvestRecordRequest,
        attempt: Option<&Attempt>,
    ) -> Result<RegisterHarvestRecordResponse, UseCaseError> {
        let company_id = actor.company_id();

        let planting = self
            .deps
            .plantings
            .find(company_id, request.planting_id)
            .await?
            .filter(|planting| !planting.is_removed())
            .ok_or(UseCaseError::NotFound("planting"))?;
        let field = self
            .deps
            .fields
            .find(company_id, planting.field_id())
            .await?
            .ok_or(UseCaseError::NotFound("field"))?;
        let mut record = HarvestRecord::new(NewHarvestRecord {
            planting: &planting,
            field: &field,
            today: brasilia_today(),
            harvested_on: request.harvested_on,
            net_grams: request.net_grams,
            final_grams: request.final_grams,
            destination_id: request.destination_id,
            ticket_code: request.ticket_code.as_deref(),
            notes: request.notes.as_deref(),
        })?;
        self.deps
            .require_destination(company_id, record.destination_id())
            .await?;
        if let Some(choice) = request.ticket {
            record.link_ticket(Some(self.deps.chosen_ticket(actor, choice).await?));
        }
        require_weight_confirmation(&record, request.weight_confirmed)?;
        if !request.ticket_code_confirmed {
            self.deps.require_new_ticket_code(actor, &record).await?;
        }

        let action = record_action(actor, "register", None, Some(&record));
        self.deps
            .harvest_records
            .register(&record, &action, attempt)
            .await?;

        Ok(RegisterHarvestRecordResponse {
            data: self.deps.one(actor, record).await?,
            replayed: false,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use shared_kernel::DomainError;
    use shared_kernel::events::ActionPerformed;

    use super::super::TicketState;
    use super::super::get::{GetHarvestRecordRequest, GetHarvestRecordUseCase};
    use super::*;
    use crate::application::ports::grain_merchant_tickets::LinkedMerchant;
    use crate::application::repositories::traits::field_repository::FieldRepository;
    use crate::application::repositories::traits::harvest_record_repository::HarvestRecordRepository;
    use crate::application::repositories::traits::planting_repository::PlantingRepository;
    use crate::application::usecases::fixtures::World;

    fn usecase(world: &World) -> RegisterHarvestRecordUseCase {
        RegisterHarvestRecordUseCase::new(world.harvest_record_deps())
    }

    fn request(planting_id: Uuid) -> RegisterHarvestRecordRequest {
        RegisterHarvestRecordRequest {
            retry: None,
            planting_id,
            harvested_on: "2026-03-10".parse().unwrap(),
            net_grams: 30_000_000,
            final_grams: 28_500_000,
            destination_id: None,
            ticket_code: None,
            ticket: None,
            notes: None,
            weight_confirmed: false,
            ticket_code_confirmed: false,
        }
    }

    #[tokio::test]
    async fn records_a_load_with_its_ticket_destination_and_names_and_audits_it() {
        let world = World::new();
        let parauna = world.property("Paraúna");
        let field = world.field(Some(&parauna), "Talhão A", 2_420_000);
        let planting = world.planting(&field, &world.soybean());
        let cerealista = world.partners.add(world.company_id, "Cerealista Boa Safra");

        let details = usecase(&world)
            .handle(
                &world.member(&["field_harvest:create"]),
                RegisterHarvestRecordRequest {
                    destination_id: Some(cerealista),
                    ticket_code: Some(" 4521 ".to_string()),
                    notes: Some("Chuva no fim".to_string()),
                    ..request(planting.id())
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(details.record.ticket_code(), Some("4521"));
        assert_eq!(details.field_name.as_deref(), Some("Talhão A"));
        assert_eq!(details.property_name.as_deref(), Some("Paraúna"));
        assert_eq!(details.harvest_name.as_deref(), Some("Soja 2025/26"));
        assert_eq!(
            details.destination_name.as_deref(),
            Some("Cerealista Boa Safra")
        );
        assert!(world.store.harvest_record(details.record.id()).is_some());
        let action = &world.store.actions()[0];
        assert_eq!(action.action, "farming.harvest_record.register");
        assert_eq!(action.entity, "harvest_record");
        assert_eq!(action.personal_fields, ["/notes"]);
        assert_eq!(action.subject_ids, [cerealista]);
        assert_eq!(action.after.as_ref().unwrap()["final_grams"], 28_500_000);
        assert!(world.store.events().is_empty());
    }

    #[tokio::test]
    async fn a_final_above_the_net_a_zero_weight_or_a_future_date_is_invalid() {
        let world = World::new();
        let field = world.field(None, "Talhão A", 10_000);
        let planting = world.planting(&field, &world.soybean());
        let invalid = |result: Result<RegisterHarvestRecordResponse, UseCaseError>| match result {
            Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => (field, message),
            other => panic!("expected invalid, got {:?}", other.err()),
        };

        let above = usecase(&world)
            .handle(
                &world.owner(),
                RegisterHarvestRecordRequest {
                    final_grams: 30_000_001,
                    ..request(planting.id())
                },
            )
            .await;
        let zero = usecase(&world)
            .handle(
                &world.owner(),
                RegisterHarvestRecordRequest {
                    net_grams: 0,
                    ..request(planting.id())
                },
            )
            .await;
        let future = usecase(&world)
            .handle(
                &world.owner(),
                RegisterHarvestRecordRequest {
                    harvested_on: brasilia_today().succ_opt().unwrap(),
                    ..request(planting.id())
                },
            )
            .await;

        assert_eq!(
            invalid(above),
            (
                "final_grams",
                "O peso final não pode passar do peso líquido.".to_string()
            )
        );
        assert_eq!(invalid(zero), ("net_grams", "Informe o peso.".to_string()));
        assert_eq!(
            invalid(future),
            ("harvested_on", "A data não pode ser no futuro.".to_string())
        );
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_load_above_100_tonnes_is_refused_and_exactly_100_is_recorded() {
        let world = World::new();
        let field = world.field(None, "Talhão A", 10_000);
        let planting = world.planting(&field, &world.soybean());

        let over = usecase(&world)
            .handle(
                &world.owner(),
                RegisterHarvestRecordRequest {
                    net_grams: 100_000_001,
                    final_grams: 100_000_000,
                    weight_confirmed: true,
                    ..request(planting.id())
                },
            )
            .await;
        let limit = usecase(&world)
            .handle(
                &world.owner(),
                RegisterHarvestRecordRequest {
                    net_grams: 100_000_000,
                    final_grams: 100_000_000,
                    weight_confirmed: true,
                    ..request(planting.id())
                },
            )
            .await;

        assert!(matches!(
            over,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "net_grams",
                ref message,
            })) if message == "O peso não pode passar de 100 toneladas."
        ));
        assert!(limit.is_ok());
    }

    #[tokio::test]
    async fn a_removed_field_answers_field_removed_and_unknown_references_are_not_found() {
        let world = World::new();
        let field = world.field(None, "Talhão A", 10_000);
        let planting = world.planting(&field, &world.soybean());
        let mut removed = field.clone();
        removed.remove(chrono::Utc::now());
        let action =
            ActionPerformed::new(&world.owner(), "farming.field.remove", "field", field.id());
        FieldRepository::save(world.store.as_ref(), &removed, &action)
            .await
            .unwrap();
        let open = world.planting(&world.field(None, "Talhão B", 10_000), &world.soybean());
        let mut removed_planting =
            world.planting(&world.field(None, "Talhão C", 10_000), &world.soybean());
        removed_planting.remove(chrono::Utc::now());
        let action = ActionPerformed::new(
            &world.owner(),
            "farming.planting.remove",
            "planting",
            removed_planting.id(),
        );
        PlantingRepository::save(world.store.as_ref(), &removed_planting, &action)
            .await
            .unwrap();
        let other = World::new();
        let strangers_partner = other.partners.add(other.company_id, "Outra");
        let actions = world.store.actions().len();

        assert!(matches!(
            usecase(&world)
                .handle(&world.owner(), request(planting.id()))
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "field_removed",
                ..
            }))
        ));
        assert!(matches!(
            usecase(&world)
                .handle(
                    &world.owner(),
                    RegisterHarvestRecordRequest {
                        destination_id: Some(strangers_partner),
                        ..request(open.id())
                    }
                )
                .await,
            Err(UseCaseError::NotFound("partner"))
        ));
        assert!(matches!(
            usecase(&world)
                .handle(&world.owner(), request(removed_planting.id()))
                .await,
            Err(UseCaseError::NotFound("planting"))
        ));
        assert!(matches!(
            usecase(&world)
                .handle(&world.stranger(), request(open.id()))
                .await,
            Err(UseCaseError::NotFound("planting"))
        ));
        assert_eq!(world.store.actions().len(), actions);
    }

    fn unconfirmed(
        result: Result<RegisterHarvestRecordResponse, UseCaseError>,
    ) -> (&'static str, &'static str, String) {
        match result {
            Err(UseCaseError::FieldRule {
                code,
                field,
                message,
            }) => (code, field, message),
            other => panic!("expected a confirmation, got {:?}", other.err()),
        }
    }

    fn with_ticket(planting_id: Uuid, ticket_code: &str) -> RegisterHarvestRecordRequest {
        RegisterHarvestRecordRequest {
            ticket_code: Some(ticket_code.to_string()),
            ..request(planting_id)
        }
    }

    #[tokio::test]
    async fn a_load_from_60_tonnes_is_saved_only_with_the_weight_confirmed() {
        let world = World::new();
        let field = world.field(None, "Talhão A", 10_000);
        let planting = world.planting(&field, &world.soybean());
        let load = |net_grams, weight_confirmed| RegisterHarvestRecordRequest {
            net_grams,
            weight_confirmed,
            ..request(planting.id())
        };
        let usecase = usecase(&world);

        let below = usecase
            .handle(&world.owner(), load(59_999_000, false))
            .await;
        let asked = usecase
            .handle(&world.owner(), load(60_000_000, false))
            .await;
        let saved = world.store.actions().len();
        let confirmed = usecase.handle(&world.owner(), load(60_000_000, true)).await;

        assert!(below.is_ok());
        assert_eq!(
            unconfirmed(asked),
            (
                "weight_confirmation_required",
                "net_grams",
                "Confirme o peso líquido: é de 60.000 kg ou mais.".to_string()
            )
        );
        assert_eq!(saved, 1);
        assert!(confirmed.is_ok());
    }

    #[tokio::test]
    async fn a_ticket_code_of_another_colheita_is_saved_only_when_confirmed() {
        let world = World::new();
        let first = world.planting(&world.field(None, "Talhão A", 10_000), &world.soybean());
        let second = world.planting(&world.field(None, "Talhão B", 10_000), &world.soybean());
        let usecase = usecase(&world);
        usecase
            .handle(&world.owner(), with_ticket(first.id(), "T-4521"))
            .await
            .unwrap();

        let asked = usecase
            .handle(&world.owner(), with_ticket(second.id(), " t-4521 "))
            .await;
        let saved = world.store.actions().len();
        let confirmed = usecase
            .handle(
                &world.owner(),
                RegisterHarvestRecordRequest {
                    ticket_code_confirmed: true,
                    ..with_ticket(second.id(), " t-4521 ")
                },
            )
            .await;

        assert_eq!(
            unconfirmed(asked),
            (
                "ticket_code_confirmation_required",
                "ticket_code",
                "O ticket t-4521 já está em outra colheita: 10/03/2026, Talhão A, 30.000 kg de \
                 peso líquido. Confirme para salvar assim mesmo."
                    .to_string()
            )
        );
        assert_eq!(saved, 1);
        assert!(confirmed.is_ok());
    }

    #[tokio::test]
    async fn a_member_who_cannot_read_colheitas_is_asked_without_the_other_ones_data() {
        let world = World::new();
        let planting = world.planting(&world.field(None, "Talhão A", 10_000), &world.soybean());
        let member = world.member(&["field_harvest:create"]);
        let usecase = usecase(&world);
        usecase
            .handle(&member, with_ticket(planting.id(), "4521"))
            .await
            .unwrap();

        let asked = usecase
            .handle(&member, with_ticket(planting.id(), "4521"))
            .await;

        assert_eq!(
            unconfirmed(asked).2,
            "O ticket 4521 já está em outra colheita. Confirme para salvar assim mesmo."
        );
    }

    #[tokio::test]
    async fn no_ticket_code_and_the_code_of_a_removed_colheita_are_not_asked() {
        let world = World::new();
        let planting = world.planting(&world.field(None, "Talhão A", 10_000), &world.soybean());
        let usecase = usecase(&world);
        let mut removed = usecase
            .handle(&world.owner(), with_ticket(planting.id(), "4521"))
            .await
            .unwrap()
            .data
            .record;
        removed.remove(chrono::Utc::now());
        let action = record_action(&world.owner(), "remove", None, Some(&removed));
        HarvestRecordRepository::save(world.store.as_ref(), &removed, &action)
            .await
            .unwrap();

        for ticket_code in ["4521", "", "  "] {
            usecase
                .handle(&world.owner(), with_ticket(planting.id(), ticket_code))
                .await
                .unwrap();
        }
    }

    #[tokio::test]
    async fn a_chosen_ticket_is_kept_as_it_was_and_asks_again_in_another_colheita() {
        let world = World::new();
        let first = world.planting(&world.field(None, "Talhão A", 10_000), &world.soybean());
        let second = world.planting(&world.field(None, "Talhão B", 10_000), &world.soybean());
        let merchant = world.tickets.link(world.company_id, "Cerealista A", true);
        let id = world
            .tickets
            .ticket(&merchant, "4521", "2026-03-11T02:00:00Z", 30_000_000);
        let choosing = |planting_id, ticket_code_confirmed| RegisterHarvestRecordRequest {
            net_grams: 15_000_000,
            final_grams: 14_500_000,
            ticket: Some(TicketChoice {
                grain_merchant_id: merchant.company_id,
                id,
            }),
            ticket_code_confirmed,
            ..request(planting_id)
        };
        let usecase = usecase(&world);

        let saved = usecase
            .handle(&world.owner(), choosing(first.id(), false))
            .await
            .unwrap()
            .data;
        let asked = usecase
            .handle(&world.owner(), choosing(second.id(), false))
            .await;
        let split = usecase
            .handle(&world.owner(), choosing(second.id(), true))
            .await;

        let ticket = saved.record.ticket().unwrap();
        assert_eq!((ticket.id, ticket.code.as_str()), (id, "4521"));
        assert_eq!(ticket.weighed_on, "2026-03-10".parse().unwrap());
        assert_eq!(ticket.net_grams, 30_000_000);
        assert_eq!(saved.record.net_grams(), 15_000_000);
        let details = saved.ticket.unwrap();
        assert_eq!(details.grain_merchant_name.as_deref(), Some("Cerealista A"));
        assert_eq!(details.state, Some(TicketState::Same));
        assert_eq!(unconfirmed(asked).0, "ticket_code_confirmation_required");
        assert!(split.is_ok());
        let kept = world.store.actions()[0].after.as_ref().unwrap()["ticket"].clone();
        assert_eq!(kept["code"], "4521");
        assert_eq!(
            kept.get("id"),
            None,
            "the history doesn't keep the merchant's id"
        );

        let record_id = saved.record.id();
        let read = async |actor: Actor| {
            GetHarvestRecordUseCase::new(world.harvest_record_deps())
                .handle(&actor, GetHarvestRecordRequest { id: record_id })
                .await
                .unwrap()
                .data
                .ticket
        };
        let key = Actor::integration(
            None,
            Uuid::now_v7(),
            world.company_id,
            BTreeSet::from(["field_harvest:read".to_string()]),
        );
        assert!(read(world.member(&["field_harvest:read"])).await.is_some());
        assert_eq!(
            read(key).await,
            None,
            "a key gets nothing of another company"
        );
    }

    #[tokio::test]
    async fn a_ticket_is_chosen_only_by_a_person_who_reads_it_in_the_linked_grain_merchant() {
        let world = World::new();
        let planting = world.planting(&world.field(None, "Talhão A", 10_000), &world.soybean());
        let open = world.tickets.link(world.company_id, "Cerealista A", true);
        let closed = world.tickets.link(world.company_id, "Cerealista B", false);
        let elsewhere = world.tickets.link(Uuid::now_v7(), "Cerealista C", true);
        let ticket = |merchant: &LinkedMerchant| {
            let at = "2026-03-10T12:00:00Z";
            let id = world.tickets.ticket(merchant, "4521", at, 30_000_000);
            (merchant.company_id, id)
        };
        let (own, hidden, foreign) = (ticket(&open), ticket(&closed), ticket(&elsewhere));
        let usecase = usecase(&world);
        let choose = async |actor: Actor, (grain_merchant_id, id): (Uuid, Uuid)| {
            usecase
                .handle(
                    &actor,
                    RegisterHarvestRecordRequest {
                        ticket: Some(TicketChoice {
                            grain_merchant_id,
                            id,
                        }),
                        ..request(planting.id())
                    },
                )
                .await
                .err()
        };
        let assistant = world.owner().with_assistant_connection(Uuid::now_v7());
        let key = Actor::integration(
            None,
            Uuid::now_v7(),
            world.company_id,
            ["field_harvest:create".to_string()].into(),
        );

        for (actor, choice) in [(world.owner(), hidden), (assistant, own), (key, own)] {
            assert!(matches!(
                choose(actor, choice).await,
                Some(UseCaseError::Forbidden("ticket:read"))
            ));
        }
        for choice in [foreign, (own.0, hidden.1)] {
            assert!(matches!(
                choose(world.owner(), choice).await,
                Some(UseCaseError::NotFound("ticket"))
            ));
        }
        assert!(world.store.actions().is_empty());
        assert!(choose(world.owner(), own).await.is_none());
    }

    #[tokio::test]
    async fn needs_field_harvest_create() {
        let world = World::new();
        let field = world.field(None, "Talhão A", 10_000);
        let planting = world.planting(&field, &world.soybean());

        assert!(matches!(
            usecase(&world)
                .handle(
                    &world.member(&["field_harvest:read"]),
                    request(planting.id())
                )
                .await,
            Err(UseCaseError::Forbidden("field_harvest:create"))
        ));
    }
}
