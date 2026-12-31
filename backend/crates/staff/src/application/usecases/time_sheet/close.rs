use std::collections::HashMap;
use std::sync::Arc;

use chrono::{NaiveDate, Utc};
use serde_json::{Value, json};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{Documents, SheetSources, TimeSheetView, closing_json, closing_names, time_sheet};
use crate::application::repositories::traits::employee_repository::EmployeeRepository;
use crate::application::usecases::{conflict, rule, subjects, today};
use crate::enterprise::entities::time_sheet_closing::{NewClosing, TimeSheetClosing};
use crate::enterprise::value_objects::month::Month;
use crate::enterprise::value_objects::pairing::Pair;
use crate::enterprise::value_objects::text::LONG_NIGHT_REASON;
use crate::enterprise::value_objects::time_sheet::SheetDay;

pub struct LongNight {
    pub punch_id: Uuid,
    pub reason: Option<String>,
}

pub struct CloseTimeSheetRequest {
    pub employee_id: Uuid,
    pub month: String,
    pub signed_on: Option<NaiveDate>,
    pub confirm_long_days: bool,
    pub confirm_roles_to_check: bool,
    pub long_nights: Vec<LongNight>,
}

pub struct CloseTimeSheetResponse {
    pub data: TimeSheetClosing,
    pub names: HashMap<Uuid, String>,
}

pub struct CloseTimeSheetUseCase {
    employee_repository: Arc<dyn EmployeeRepository>,
    sources: SheetSources,
}

/// Whether a role the employee picked and nobody checked refuses the closing, confirmed or not
/// (user, 2026-12-30: it does; `false` only asks for the confirmation).
pub const ROLES_TO_CHECK_REFUSE: bool = true;

fn check_roles(
    pending: usize,
    name: &str,
    confirmed: bool,
    refuse: bool,
) -> Result<(), UseCaseError> {
    if pending == 0 || (confirmed && !refuse) {
        return Ok(());
    }
    let punches = if pending == 1 {
        "1 marcação".to_string()
    } else {
        format!("{pending} marcações")
    };
    let next = if refuse {
        "Confira antes de fechar o mês."
    } else {
        "Confira ou confirme para fechar o mês."
    };
    Err(rule(
        "roles_to_check_unconfirmed",
        &format!(
            "{name} tem {punches} com Entrada ou Saída escolhida no ponto e ainda sem conferir. {next}"
        ),
    ))
}

fn days_text<'a>(pairs: impl IntoIterator<Item = &'a Pair>) -> String {
    let mut days: Vec<NaiveDate> = pairs.into_iter().map(Pair::day).collect();
    days.dedup();
    let days: Vec<String> = days
        .iter()
        .map(|day| day.format("%d/%m/%Y").to_string())
        .collect();
    days.join(", ")
}

fn check_days(
    view: &TimeSheetView,
    confirm_long_days: bool,
    long_nights: &[LongNight],
) -> Result<Vec<Value>, UseCaseError> {
    let name = view
        .header
        .employee_name
        .as_deref()
        .unwrap_or("uma pessoa removida");
    let pairs = || view.sheet.days().iter().flat_map(|day| day.pairs());

    let open = days_text(pairs().filter(|pair| pair.saida().is_none()));
    if !open.is_empty() {
        return Err(rule(
            "month_incomplete",
            &format!("Falta marcação de {name} em: {open}. Corrija antes de fechar o mês."),
        ));
    }

    let confirmation = |punch_id: Uuid| long_nights.iter().find(|night| night.punch_id == punch_id);
    let nights = || pairs().filter(|pair| pair.long() && pair.crosses_midnight());
    let unconfirmed =
        days_text(nights().filter(|pair| confirmation(pair.entrada().punch_id).is_none()));
    if !unconfirmed.is_empty() {
        return Err(rule(
            "long_nights_unconfirmed",
            &format!(
                "Jornada de {name} com mais de 12 horas que passa da meia-noite em: {unconfirmed}. \
                 Corrija ou confirme cada uma com o motivo."
            ),
        ));
    }

    let long = days_text(pairs().filter(|pair| pair.long() && !pair.crosses_midnight()));
    if !long.is_empty() && !confirm_long_days {
        return Err(rule(
            "long_days_unconfirmed",
            &format!(
                "Jornada de {name} com mais de 12 horas em: {long}. \
                 Confira e confirme para fechar o mês."
            ),
        ));
    }

    let mut confirmed = Vec::new();
    for pair in nights() {
        let punch_id = pair.entrada().punch_id;
        let reason = confirmation(punch_id).and_then(|night| night.reason.as_deref());
        confirmed.push(json!({
            "punch_id": punch_id,
            "date": pair.day(),
            "minutes": pair.minutes(),
            "reason": LONG_NIGHT_REASON.required(reason)?,
        }));
    }
    Ok(confirmed)
}

impl CloseTimeSheetUseCase {
    pub fn new(employee_repository: Arc<dyn EmployeeRepository>, sources: SheetSources) -> Self {
        Self {
            employee_repository,
            sources,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: CloseTimeSheetRequest,
    ) -> Result<CloseTimeSheetResponse, UseCaseError> {
        actor.require("time_punch:update")?;
        let user_id = actor.caller().require_user()?;

        let month = Month::parse(&request.month)?;
        let read = self
            .sources
            .closings
            .sheet_read(actor.company_id(), request.employee_id)
            .await?;
        let employee = self
            .employee_repository
            .find_by_id(actor.company_id(), request.employee_id)
            .await?
            .ok_or(UseCaseError::NotFound("employee"))?;
        let closing = TimeSheetClosing::new(
            NewClosing {
                company_id: actor.company_id(),
                employee_id: employee.id(),
                month,
                signed_on: request.signed_on,
                closed_by: user_id,
            },
            today(),
        )?;
        let view = time_sheet(
            &self.sources,
            employee,
            month,
            Documents::Hidden,
            Utc::now(),
        )
        .await?;
        if view.closing.is_some() {
            return Err(conflict("month_already_closed", "Este mês já foi fechado."));
        }
        let long_nights = check_days(&view, request.confirm_long_days, &request.long_nights)?;
        let roles_to_check: usize = view.sheet.days().iter().map(SheetDay::roles_to_check).sum();
        check_roles(
            roles_to_check,
            view.header
                .employee_name
                .as_deref()
                .unwrap_or("uma pessoa removida"),
            request.confirm_roles_to_check,
            ROLES_TO_CHECK_REFUSE,
        )?;

        let mut after = closing_json(&closing);
        if !long_nights.is_empty() {
            after["long_nights"] = Value::Array(long_nights);
        }
        if roles_to_check > 0 {
            after["roles_to_check"] = json!(roles_to_check);
        }
        let action = ActionPerformed::new(
            actor,
            "staff.time_sheet_closing.register",
            "time_sheet_closing",
            closing.id(),
        )
        .after(after)
        .personal_fields(["/long_nights"])
        .read_permission("time_punch:read")
        .subject_ids(subjects(&view.employee));
        self.sources
            .closings
            .register(&closing, read, &action)
            .await?;

        let names = closing_names(self.sources.memberships.as_ref(), Some(&closing)).await?;
        Ok(CloseTimeSheetResponse {
            data: closing,
            names,
        })
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use chrono::Duration;
    use shared_kernel::RepositoryError;

    use super::*;
    use crate::application::repositories::traits::time_sheet_closing_repository::{
        SheetRead, TimeSheetClosingRepository,
    };
    use crate::application::usecases::fixtures::{
        FULL_WEEK, World, at, conflict_code, days_ago, integration, invalid_field, member, owner,
        rule_code,
    };
    use crate::application::usecases::time_punch::check_role::{
        CheckRoleRequest, CheckRoleUseCase,
    };
    use crate::enterprise::value_objects::pairing::PunchRole;

    fn usecase(world: &World) -> CloseTimeSheetUseCase {
        CloseTimeSheetUseCase::new(world.store.clone(), world.sources())
    }

    fn last_month() -> Month {
        let first = Month::of(days_ago(0)).first_day();
        Month::of(first - Duration::days(1))
    }

    fn request(world: &World, month: Month, signed_on: NaiveDate) -> CloseTimeSheetRequest {
        CloseTimeSheetRequest {
            employee_id: world.jose.id(),
            month: month.label(),
            signed_on: Some(signed_on),
            confirm_long_days: false,
            confirm_roles_to_check: false,
            long_nights: Vec::new(),
        }
    }

    fn day(number: i64) -> NaiveDate {
        last_month().first_day() + Duration::days(number - 1)
    }

    async fn close(
        world: &World,
        confirm_long_days: bool,
        long_nights: Vec<LongNight>,
    ) -> Result<CloseTimeSheetResponse, UseCaseError> {
        usecase(world)
            .handle(
                &world.manager(&["time_punch:update"]),
                CloseTimeSheetRequest {
                    confirm_long_days,
                    long_nights,
                    ..request(world, last_month(), days_ago(0))
                },
            )
            .await
    }

    fn message<T>(result: Result<T, UseCaseError>) -> String {
        match result {
            Err(UseCaseError::Domain(shared_kernel::DomainError::Rule { message, .. })) => message,
            _ => panic!("expected a rule"),
        }
    }

    #[tokio::test]
    async fn refuses_a_month_with_a_missing_punch_naming_the_person_and_the_days() {
        let world = World::new();
        world.punches(&world.jose, day(10), &["07:58", "11:30", "13:00"]);
        world.punches(&world.jose, day(20), &["08:00"]);

        let refused = close(&world, true, Vec::new()).await;

        assert_eq!(
            message(refused),
            format!(
                "Falta marcação de José da Silva em: {}, {}. Corrija antes de fechar o mês.",
                day(10).format("%d/%m/%Y"),
                day(20).format("%d/%m/%Y")
            )
        );
        assert_eq!(
            rule_code(close(&world, true, Vec::new()).await),
            "month_incomplete"
        );
        assert!(world.store.closings().is_empty());
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_picked_role_not_checked_holds_the_month_until_someone_checks_it() {
        let world = World::new();
        let picked = world.punch_choosing(&world.jose, at(day(10), "07:00"), PunchRole::Entrada);
        world.punch(&world.jose, at(day(10), "11:00"));
        let close = |confirm_roles_to_check| {
            let request = CloseTimeSheetRequest {
                confirm_roles_to_check,
                ..request(&world, last_month(), days_ago(0))
            };
            let usecase = usecase(&world);
            let manager = world.manager(&["time_punch:update"]);
            async move { usecase.handle(&manager, request).await }
        };

        for confirmed in [false, true] {
            let refused = message(close(confirmed).await);
            assert!(
                refused.starts_with("José da Silva tem 1 marcação com")
                    && refused.ends_with("Confira antes de fechar o mês."),
                "{refused}"
            );
        }
        assert!(world.store.closings().is_empty());
        assert!(world.store.actions().is_empty());

        CheckRoleUseCase::new(
            world.store.clone(),
            world.store.clone(),
            world.store.clone(),
            Arc::new(world.memberships()),
        )
        .handle(
            &world.manager(&["time_punch:update"]),
            CheckRoleRequest {
                id: picked.id(),
                accept: true,
                reason: None,
                version: None,
            },
        )
        .await
        .unwrap();

        assert!(close(false).await.is_ok());
        assert_eq!(world.store.closings().len(), 1);
    }

    #[test]
    fn a_refusal_is_not_lifted_by_the_confirmation_nor_offers_one() {
        let refused = message(check_roles(2, "José", true, true));

        assert!(
            refused.ends_with("Confira antes de fechar o mês."),
            "{refused}"
        );
        assert!(check_roles(0, "José", false, true).is_ok());
        assert!(check_roles(2, "José", true, false).is_ok());
    }

    #[tokio::test]
    async fn another_employees_missing_punch_does_not_hold_the_month() {
        let world = World::new();
        world.punches(&world.maria, day(10), &["07:58"]);

        assert!(close(&world, false, Vec::new()).await.is_ok());
    }

    #[tokio::test]
    async fn a_night_shift_closes_the_month() {
        let world = World::new();
        world.punch(&world.jose, at(day(10), "22:00"));
        world.punch(&world.jose, at(day(11), "06:00"));

        assert!(close(&world, false, Vec::new()).await.is_ok());
    }

    #[tokio::test]
    async fn a_long_pair_past_midnight_closes_only_with_a_reason_of_its_own() {
        let world = World::new();
        world.punches(&world.jose, day(10), &["07:58", "11:30"]);
        let entrada = world.punch(&world.jose, at(day(10), "13:00"));
        world.punch(&world.jose, at(day(11), "07:00"));
        let confirmed = |punch_id: Uuid, reason: &str| {
            vec![LongNight {
                punch_id,
                reason: Some(reason.to_string()),
            }]
        };

        let silent = close(&world, true, Vec::new()).await;
        let other = close(&world, true, confirmed(Uuid::now_v7(), "Virou a noite")).await;
        let blank = close(&world, true, confirmed(entrada.id(), "  ")).await;
        let closed = close(&world, false, confirmed(entrada.id(), "Virou a noite")).await;

        assert_eq!(rule_code(silent), "long_nights_unconfirmed");
        assert_eq!(rule_code(other), "long_nights_unconfirmed");
        assert_eq!(invalid_field(blank), "reason");
        assert!(closed.is_ok());
        let action = &world.store.actions()[0];
        assert_eq!(action.personal_fields, ["/long_nights"]);
        assert_eq!(action.read_permission.as_deref(), Some("time_punch:read"));
        assert_eq!(
            action.after.as_ref().unwrap()["long_nights"],
            json!([{
                "punch_id": entrada.id(),
                "date": day(10),
                "minutes": 18 * 60,
                "reason": "Virou a noite",
            }])
        );
    }

    #[tokio::test]
    async fn a_long_pair_within_the_day_only_asks_for_a_confirmation() {
        let world = World::new();
        world.punches(&world.jose, day(10), &["06:00", "20:00"]);

        let asked = close(&world, false, Vec::new()).await;
        let closed = close(&world, true, Vec::new()).await;

        assert_eq!(rule_code(asked), "long_days_unconfirmed");
        assert!(closed.is_ok());
    }

    #[tokio::test]
    async fn a_month_closed_before_with_a_missing_punch_stays_closed() {
        let world = World::new();
        world.punches(&world.jose, day(10), &["07:58"]);
        world.close_month(&world.jose, &last_month().label());

        let again = close(&world, true, Vec::new()).await;

        assert_eq!(conflict_code(again), "month_already_closed");
        assert_eq!(world.store.closings().len(), 1);
        assert!(!world.store.closings()[0].is_reopened());
    }

    #[tokio::test]
    async fn closes_an_ended_month_with_the_signature_date() {
        let world = World::new();

        let response = usecase(&world)
            .handle(
                &world.manager(&["time_punch:update"]),
                request(&world, last_month(), days_ago(0)),
            )
            .await
            .unwrap();

        assert_eq!(response.data.month(), last_month());
        assert_eq!(response.data.signed_on(), days_ago(0));
        assert_eq!(
            response.names.get(&world.manager_user).map(String::as_str),
            Some("Ana Gestora")
        );
        assert_eq!(world.store.closings().len(), 1);
        let action = &world.store.actions()[0];
        assert_eq!(action.action, "staff.time_sheet_closing.register");
        assert!(action.subject_ids.contains(&world.jose.partner_id()));
    }

    #[tokio::test]
    async fn the_current_month_is_not_closed() {
        let world = World::new();

        assert_eq!(
            rule_code(
                usecase(&world)
                    .handle(
                        &owner(world.company_id),
                        request(&world, Month::of(days_ago(0)), days_ago(0))
                    )
                    .await
            ),
            "month_not_ended"
        );
    }

    /// A change committed right after the closing started reading.
    struct ChangedMeanwhile {
        world: Arc<World>,
        change: fn(&World),
    }

    #[async_trait]
    impl TimeSheetClosingRepository for ChangedMeanwhile {
        async fn open_of(
            &self,
            company_id: Uuid,
            employee_ids: &[Uuid],
        ) -> Result<Vec<TimeSheetClosing>, RepositoryError> {
            self.world.store.open_of(company_id, employee_ids).await
        }

        async fn find_open(
            &self,
            company_id: Uuid,
            employee_id: Uuid,
            month: Month,
        ) -> Result<Option<TimeSheetClosing>, RepositoryError> {
            self.world
                .store
                .find_open(company_id, employee_id, month)
                .await
        }

        async fn own_closings(
            &self,
            company_id: Uuid,
            since: chrono::DateTime<chrono::Utc>,
        ) -> Result<Vec<TimeSheetClosing>, RepositoryError> {
            self.world.store.own_closings(company_id, since).await
        }

        async fn sheet_read(
            &self,
            company_id: Uuid,
            employee_id: Uuid,
        ) -> Result<SheetRead, RepositoryError> {
            let read = self.world.store.sheet_read(company_id, employee_id).await;
            (self.change)(&self.world);
            read
        }

        async fn register(
            &self,
            closing: &TimeSheetClosing,
            read: SheetRead,
            action: &ActionPerformed,
        ) -> Result<(), RepositoryError> {
            TimeSheetClosingRepository::register(&*self.world.store, closing, read, action).await
        }

        async fn save(
            &self,
            closing: &TimeSheetClosing,
            action: &ActionPerformed,
        ) -> Result<(), RepositoryError> {
            TimeSheetClosingRepository::save(&*self.world.store, closing, action).await
        }
    }

    #[tokio::test]
    async fn a_change_of_what_makes_the_sheet_while_the_month_is_closing_makes_the_closing_retry() {
        type Change = (&'static str, fn(&World));
        let changes: [Change; 4] = [
            ("a punch", |world| {
                world.punch(&world.jose, at(days_ago(0), "12:00"));
            }),
            ("a schedule", |world| {
                world.schedule(&world.jose, "2026-01-01", FULL_WEEK);
            }),
            ("an absence", |world| {
                world.absence(&world.jose, "day_off", "2026-01-05", "2026-01-05");
            }),
            ("a dismissal", |world| {
                world.store.update_employee(world.jose.id(), |jose| {
                    jose.change_termination(Some(days_ago(0)));
                    jose.mark_saved();
                });
            }),
        ];
        for (changed, change) in changes {
            let world = Arc::new(World::new());
            let sources = SheetSources {
                closings: Arc::new(ChangedMeanwhile {
                    world: world.clone(),
                    change,
                }),
                ..world.sources()
            };

            let result = CloseTimeSheetUseCase::new(world.store.clone(), sources)
                .handle(
                    &owner(world.company_id),
                    request(&world, last_month(), days_ago(0)),
                )
                .await;

            assert!(
                matches!(
                    result,
                    Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
                ),
                "{changed}"
            );
            assert!(world.store.closings().is_empty(), "{changed}");
        }
    }

    #[tokio::test]
    async fn closing_twice_is_a_conflict() {
        let world = World::new();
        let usecase = usecase(&world);
        let actor = owner(world.company_id);

        usecase
            .handle(&actor, request(&world, last_month(), days_ago(0)))
            .await
            .unwrap();

        assert_eq!(
            conflict_code(
                usecase
                    .handle(&actor, request(&world, last_month(), days_ago(0)))
                    .await
            ),
            "month_already_closed"
        );
    }

    #[tokio::test]
    async fn a_signature_before_the_months_end_or_in_the_future_is_invalid() {
        let world = World::new();
        let usecase = usecase(&world);
        let actor = owner(world.company_id);

        for signed_on in [last_month().last_day() - Duration::days(1), days_ago(-1)] {
            assert_eq!(
                invalid_field(
                    usecase
                        .handle(&actor, request(&world, last_month(), signed_on))
                        .await
                ),
                "signed_on"
            );
        }
    }

    #[tokio::test]
    async fn only_a_user_with_time_punch_update_closes() {
        let world = World::new();

        assert!(matches!(
            usecase(&world)
                .handle(
                    &world.jose_actor(),
                    request(&world, last_month(), days_ago(0))
                )
                .await,
            Err(UseCaseError::Forbidden("time_punch:update"))
        ));
        assert!(matches!(
            usecase(&world)
                .handle(
                    &integration(world.company_id, &["time_punch:update"]),
                    request(&world, last_month(), days_ago(0))
                )
                .await,
            Err(UseCaseError::Forbidden("user"))
        ));
    }

    #[tokio::test]
    async fn the_audit_has_no_before_and_keeps_the_month_and_the_signature() {
        let world = World::new();

        let response = usecase(&world)
            .handle(
                &world.manager(&["time_punch:update"]),
                request(&world, last_month(), days_ago(0)),
            )
            .await
            .unwrap();

        let action = &world.store.actions()[0];
        assert_eq!(action.entity, "time_sheet_closing");
        assert_eq!(action.entity_id, response.data.id());
        assert!(action.before.is_none());
        let after = action.after.as_ref().unwrap();
        assert_eq!(after["month"], serde_json::json!(last_month().first_day()));
        assert_eq!(after["signed_on"], serde_json::json!(days_ago(0)));
        assert_eq!(after["closed_by"], serde_json::json!(world.manager_user));
        assert!(after["reopened_at"].is_null());
        assert!(action.subject_ids.contains(&world.jose_user));
        assert!(action.subject_ids.contains(&world.jose.partner_id()));
    }

    #[tokio::test]
    async fn the_last_day_of_the_month_is_a_valid_signature_date() {
        let world = World::new();

        let response = usecase(&world)
            .handle(
                &owner(world.company_id),
                request(&world, last_month(), last_month().last_day()),
            )
            .await;

        assert!(response.is_ok());
    }

    #[tokio::test]
    async fn a_missing_signature_or_a_bad_month_is_invalid_on_its_field() {
        let world = World::new();
        let usecase = usecase(&world);
        let actor = owner(world.company_id);

        let without_signature = usecase
            .handle(
                &actor,
                CloseTimeSheetRequest {
                    signed_on: None,
                    ..request(&world, last_month(), days_ago(0))
                },
            )
            .await;
        let bad_month = usecase
            .handle(
                &actor,
                CloseTimeSheetRequest {
                    month: "10/2025".to_string(),
                    ..request(&world, last_month(), days_ago(0))
                },
            )
            .await;

        assert_eq!(invalid_field(without_signature), "signed_on");
        assert_eq!(invalid_field(bad_month), "month");
        assert!(world.store.closings().is_empty());
    }

    #[tokio::test]
    async fn another_companys_or_a_removed_employee_is_not_found() {
        let world = World::new();
        world
            .store
            .update_employee(world.maria.id(), |maria| maria.remove());
        let usecase = usecase(&world);

        let elsewhere = usecase
            .handle(
                &owner(Uuid::now_v7()),
                request(&world, last_month(), days_ago(0)),
            )
            .await;
        let removed = usecase
            .handle(
                &owner(world.company_id),
                CloseTimeSheetRequest {
                    employee_id: world.maria.id(),
                    ..request(&world, last_month(), days_ago(0))
                },
            )
            .await;

        assert!(matches!(elsewhere, Err(UseCaseError::NotFound("employee"))));
        assert!(matches!(removed, Err(UseCaseError::NotFound("employee"))));
    }

    #[tokio::test]
    async fn a_month_far_in_the_future_has_not_ended_either() {
        let world = World::new();

        let result = usecase(&world)
            .handle(
                &owner(world.company_id),
                CloseTimeSheetRequest {
                    month: "2999-01".to_string(),
                    ..request(&world, last_month(), days_ago(0))
                },
            )
            .await;

        assert_eq!(rule_code(result), "month_not_ended");
    }

    #[tokio::test]
    async fn a_member_with_only_the_read_permission_cannot_close() {
        let world = World::new();

        let result = usecase(&world)
            .handle(
                &member(world.company_id, &["time_punch:read"]),
                request(&world, last_month(), days_ago(0)),
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Forbidden("time_punch:update"))
        ));
    }
}
