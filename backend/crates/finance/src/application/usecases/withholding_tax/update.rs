use shared_kernel::events::{ActionPerformed, EventEnvelope, WithholdingTaxPaymentChanged};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{NAME_IN_USE, label_ids, withholding_tax_json};
use crate::application::repositories::traits::unit_of_work::{Changes, RecalculatedTax, Stored};
use crate::application::usecases::period_lock::closed_months;
use crate::application::usecases::title::title_json;
use crate::application::usecases::withholding::{required_reason, reversed_of};
use crate::application::usecases::{
    Labels, Ports, Repositories, conflict, load_labels, require_partner,
};
use crate::enterprise::entities::monthly_withholding::MonthlyWithholding;
use crate::enterprise::entities::title::{InstallmentDraft, Title};
use crate::enterprise::entities::withholding_notice::{WithholdingChange, WithholdingNotice};
use crate::enterprise::entities::withholding_tax::WithholdingTax;
use crate::enterprise::value_objects::due_day_adjustment::DueDayAdjustment;
use crate::enterprise::value_objects::period_touch::PeriodTouch;
use crate::enterprise::value_objects::title_origin::TitleOrigin;
use crate::enterprise::value_objects::withholding_rate::WithholdingRate;

#[derive(Default)]
pub struct UpdateWithholdingTaxRequest {
    pub id: Uuid,
    pub name: Option<String>,
    pub rate: Option<String>,
    pub rate_reason: Option<String>,
    pub withheld_by_default: Option<bool>,
    pub withholding_reason: Option<String>,
    pub active: Option<bool>,
    pub payee_id: Option<Uuid>,
    pub due_day: Option<i16>,
    pub due_day_adjustment: Option<String>,
}

pub struct UpdateWithholdingTaxResponse {
    pub data: WithholdingTax,
    pub labels: Labels,
    pub months_recalculated: usize,
    pub months_kept: usize,
}

#[derive(Default)]
struct Recalculation {
    recalculated: usize,
    kept: usize,
}

pub struct UpdateWithholdingTaxUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl UpdateWithholdingTaxUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateWithholdingTaxRequest,
    ) -> Result<UpdateWithholdingTaxResponse, UseCaseError> {
        actor.require("withholding_tax:update")?;

        let stored = self
            .repositories
            .withholding_taxes
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("withholding_tax"))?;
        let mut tax = stored.clone();
        if let Some(name) = &request.name {
            tax.rename(name)?;
        }
        if let Some(rate) = &request.rate {
            tax.set_rate(WithholdingRate::parse(rate)?);
        }
        if let Some(withheld) = request.withheld_by_default {
            tax.set_withheld_by_default(withheld);
        }
        if let Some(active) = request.active {
            tax.set_active(active);
        }
        if let Some(due_day) = request.due_day {
            tax.set_due_day(due_day)?;
        }
        if let Some(adjustment) = &request.due_day_adjustment {
            tax.set_due_day_adjustment(adjustment.parse::<DueDayAdjustment>()?);
        }
        if let Some(payee_id) = request.payee_id {
            tax.set_payee(payee_id);
        }

        let mut recalculation = Recalculation::default();
        if tax != stored {
            if tax.payee_id() != stored.payee_id() {
                require_partner(&self.ports, actor.company_id(), tax.payee_id()).await?;
            }
            if tax.name() != stored.name()
                && self
                    .repositories
                    .withholding_taxes
                    .name_taken(actor.company_id(), tax.name(), Some(tax.id()))
                    .await?
            {
                return Err(conflict("withholding_tax_name_in_use", NAME_IN_USE));
            }
            let rate_reason = if tax.rate() != stored.rate() {
                Some(required_reason(
                    "rate_reason",
                    "Diga por que o percentual mudou.",
                    request.rate_reason.as_deref(),
                )?)
            } else {
                None
            };
            let stopped = (stored.is_active() && !tax.is_active())
                || (stored.withheld_by_default() && !tax.withheld_by_default());
            let stop_reason = if stopped {
                Some(required_reason(
                    "withholding_reason",
                    "Diga por que o imposto deixa de ser retido.",
                    request.withholding_reason.as_deref(),
                )?)
            } else {
                None
            };
            let mut after = withholding_tax_json(&tax);
            let mut personal = vec!["/name"];
            if let Some(reason) = &rate_reason {
                after["rate_reason"] = reason.as_str().into();
                personal.push("/rate_reason");
            }
            if let Some(reason) = &stop_reason {
                after["withholding_reason"] = reason.as_str().into();
                personal.push("/withholding_reason");
            }
            let mut subjects = vec![stored.payee_id(), tax.payee_id()];
            subjects.dedup();
            let action = ActionPerformed::new(
                actor,
                "finance.withholding_tax.update",
                "withholding_tax",
                tax.id(),
            )
            .before(withholding_tax_json(&stored))
            .after(after)
            .personal_fields(personal)
            .subject_ids(subjects);
            let mut changes = Changes::audited(action);
            changes.withholding_taxes.push(Stored::Changed(tax.clone()));
            changes.withholding_taxes_read.push(stored.clone());
            let told = [
                rate_reason.map(|reason| WithholdingChange::RateChanged {
                    reason,
                    previous: stored.rate(),
                    rate: tax.rate(),
                }),
                stop_reason.map(|reason| WithholdingChange::TaxStopped { reason }),
            ];
            changes
                .withholding_notices
                .extend(told.into_iter().flatten().map(|change| {
                    WithholdingNotice::new(
                        actor.company_id(),
                        &[tax.name()],
                        change,
                        actor.user_id(),
                    )
                }));
            let setting_changed = tax.due_day() != stored.due_day()
                || tax.due_day_adjustment() != stored.due_day_adjustment();
            if setting_changed {
                recalculation = self.recalculate(actor, &tax, &mut changes).await?;
            }
            if tax.payee_id() != stored.payee_id() || setting_changed {
                changes
                    .events
                    .push(self.payment_changed(actor, &stored, &tax).await?);
            }
            self.repositories.unit_of_work.commit(changes).await?;
        }

        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(std::iter::once(&tax)),
        )
        .await?;
        Ok(UpdateWithholdingTaxResponse {
            data: tax,
            labels,
            months_recalculated: recalculation.recalculated,
            months_kept: recalculation.kept,
        })
    }

    async fn recalculate(
        &self,
        actor: &Actor,
        tax: &WithholdingTax,
        changes: &mut Changes,
    ) -> Result<Recalculation, UseCaseError> {
        let company_id = actor.company_id();
        let months = self
            .repositories
            .monthly_withholdings
            .of_tax(company_id, tax.id())
            .await?;
        let mut recalculation = Recalculation::default();
        if months.is_empty() {
            changes.recalculated_tax = Some(RecalculatedTax {
                company_id,
                tax_id: tax.id(),
                month_ids: Vec::new(),
                title_ids: Vec::new(),
            });
            return Ok(recalculation);
        }
        let origins: Vec<TitleOrigin> = months
            .iter()
            .map(|month| TitleOrigin::MonthlyWithholding(month.id()))
            .collect();
        let titles = self
            .repositories
            .titles
            .by_origins(company_id, &origins)
            .await?;
        let title_ids: Vec<Uuid> = titles.iter().map(Title::id).collect();
        changes.recalculated_tax = Some(RecalculatedTax {
            company_id,
            tax_id: tax.id(),
            month_ids: months.iter().map(MonthlyWithholding::id).collect(),
            title_ids: title_ids.clone(),
        });
        let ever_settled = self
            .repositories
            .monthly_withholdings
            .titles_ever_settled(company_id, &title_ids)
            .await?;
        let reversed = reversed_of(&self.repositories, company_id, &title_ids).await?;
        let dates: Vec<_> = months.iter().map(MonthlyWithholding::month).collect();
        let closed = closed_months(&self.repositories, company_id, &dates).await?;
        for mut month in months {
            let is_closed = closed.contains(&month.month());
            let origin = TitleOrigin::MonthlyWithholding(month.id());
            let due_on = month.due_on_for(tax);
            let emptied = |title: &Title| {
                title.open_amount() == 0 && reversed.get(&title.id()) == Some(&title.settled())
            };
            let guides: Vec<&Title> = titles
                .iter()
                .filter(|title| title.origin() == origin && !emptied(title))
                .collect();
            if guides.is_empty() {
                if month.due_on() != due_on && !is_closed {
                    changes
                        .periods
                        .push(PeriodTouch::month(company_id, month.month()));
                    month.set_due_on(due_on);
                    changes.month_due_dates.push(month);
                }
                continue;
            }
            let (mut already, mut kept, mut moved) = (false, false, false);
            for title in guides {
                if month.due_on() == due_on
                    && title
                        .installments()
                        .iter()
                        .all(|installment| installment.due_on() == due_on)
                {
                    already = true;
                    continue;
                }
                let reversed = reversed.get(&title.id()).copied().unwrap_or(0);
                let [installment] = title.installments() else {
                    kept = true;
                    continue;
                };
                if is_closed
                    || ever_settled.contains(&title.id())
                    || title.counts_settled(reversed)
                    || title.is_reimbursed()
                {
                    kept = true;
                    continue;
                }
                let mut changed = title.clone();
                changed.redate(
                    reversed,
                    vec![InstallmentDraft {
                        due_on,
                        amount: installment.amount(),
                    }],
                )?;
                let mut after = title_json(&changed);
                after["cause"] = serde_json::json!({
                    "action": "finance.withholding_tax.update",
                    "withholding_tax_id": tax.id(),
                });
                changes.actions.push(
                    ActionPerformed::new(actor, "finance.title.update", "title", changed.id())
                        .before(title_json(title))
                        .after(after)
                        .personal_fields(["/description"])
                        .subject_ids(changed.partner_id()),
                );
                changes.titles.push(Stored::Changed(changed));
                moved = true;
            }
            if !moved {
                if kept && !already {
                    recalculation.kept += 1;
                }
                continue;
            }
            changes
                .periods
                .push(PeriodTouch::month(company_id, month.month()));
            month.set_due_on(due_on);
            changes.month_due_dates.push(month);
            recalculation.recalculated += 1;
        }
        Ok(recalculation)
    }

    async fn payment_changed(
        &self,
        actor: &Actor,
        stored: &WithholdingTax,
        tax: &WithholdingTax,
    ) -> Result<EventEnvelope, UseCaseError> {
        let names = self
            .ports
            .partners
            .names(actor.company_id(), &[stored.payee_id(), tax.payee_id()])
            .await?;
        Ok(EventEnvelope::new(
            actor,
            &WithholdingTaxPaymentChanged {
                company_id: actor.company_id(),
                tax_id: tax.id(),
                tax_name: tax.name().to_string(),
                previous_payee_id: stored.payee_id(),
                previous_payee_name: names.get(&stored.payee_id()).cloned(),
                payee_id: tax.payee_id(),
                payee_name: names.get(&tax.payee_id()).cloned(),
                previous_due_day: stored.due_day(),
                due_day: tax.due_day(),
                changed_by: actor.user_id(),
                previous_due_day_adjustment: Some(stored.due_day_adjustment().as_str().to_string()),
                due_day_adjustment: Some(tax.due_day_adjustment().as_str().to_string()),
            },
        ))
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, assert_typed_text_is_personal};

    #[tokio::test]
    async fn changes_only_what_the_request_names() {
        let kit = Kit::new();
        let tax = kit.withholding_tax("Funrural", 163, true);

        let updated = UpdateWithholdingTaxUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["withholding_tax:update"]),
                UpdateWithholdingTaxRequest {
                    id: tax.id(),
                    rate: Some("1.5".to_string()),
                    rate_reason: Some("Nova lei do Funrural".to_string()),
                    withholding_reason: Some("Lei nova dispensou".to_string()),
                    active: Some(false),
                    ..UpdateWithholdingTaxRequest::default()
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(updated.rate().hundredths(), 150);
        assert!(!updated.is_active());
        assert_eq!(updated.name(), "Funrural");
        assert_eq!(updated.due_day(), 20);
        assert_eq!(kit.store.state().withholding_taxes, [updated]);
    }

    #[tokio::test]
    async fn a_new_rate_needs_a_reason_which_goes_to_the_audit_and_to_the_bell() {
        let kit = Kit::new();
        let tax = kit.withholding_tax("Funrural", 163, true);
        let usecase = UpdateWithholdingTaxUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let request = |reason: Option<&str>| UpdateWithholdingTaxRequest {
            id: tax.id(),
            rate: Some("1.5".to_string()),
            rate_reason: reason.map(str::to_string),
            ..UpdateWithholdingTaxRequest::default()
        };
        let actor = kit.member(&["withholding_tax:update"]);

        for reason in [None, Some(" "), Some("curto")] {
            assert!(matches!(
                usecase.handle(&actor, request(reason)).await,
                Err(UseCaseError::Domain(DomainError::Invalid {
                    field: "rate_reason",
                    ..
                }))
            ));
        }
        assert_eq!(kit.store.commits(), 0);
        usecase
            .handle(&actor, request(Some("Nova lei do Funrural")))
            .await
            .unwrap();

        let notices = kit.store.state().withholding_notices.clone();
        assert_eq!(notices.len(), 1);
        assert_eq!(notices[0].changed_by, actor.user_id());
        assert_eq!(
            notices[0].change,
            WithholdingChange::RateChanged {
                reason: required_reason("rate_reason", "", Some("Nova lei do Funrural")).unwrap(),
                previous: tax.rate(),
                rate: WithholdingRate::new(150).unwrap(),
            }
        );
        assert_typed_text_is_personal(
            &kit.store.actions()[0],
            &["Funrural", "Nova lei do Funrural"],
        );
    }

    #[tokio::test]
    async fn a_tax_no_longer_withheld_needs_a_reason_which_goes_to_the_audit_and_to_the_bell() {
        for (withheld_by_default, active) in [(None, Some(false)), (Some(false), None)] {
            let kit = Kit::new();
            let tax = kit.withholding_tax("Funrural", 163, true);
            let usecase =
                UpdateWithholdingTaxUseCase::new(kit.repositories.clone(), kit.ports.clone());
            let request = |reason: Option<&str>| UpdateWithholdingTaxRequest {
                id: tax.id(),
                withheld_by_default,
                active,
                withholding_reason: reason.map(str::to_string),
                ..UpdateWithholdingTaxRequest::default()
            };
            let actor = kit.member(&["withholding_tax:update"]);

            for reason in [None, Some(" "), Some("curto")] {
                assert!(matches!(
                    usecase.handle(&actor, request(reason)).await,
                    Err(UseCaseError::Domain(DomainError::Invalid {
                        field: "withholding_reason",
                        ..
                    }))
                ));
            }
            assert_eq!(kit.store.commits(), 0);
            usecase
                .handle(&actor, request(Some("Lei nova dispensou")))
                .await
                .unwrap();

            let notices = kit.store.state().withholding_notices.clone();
            assert_eq!(notices.len(), 1);
            assert_eq!(notices[0].changed_by, actor.user_id());
            assert_eq!(notices[0].change.kind(), "tax_stopped");
            assert_typed_text_is_personal(
                &kit.store.actions()[0],
                &["Funrural", "Lei nova dispensou"],
            );
        }
    }

    #[tokio::test]
    async fn turning_the_withholding_on_needs_no_reason_and_tells_nobody() {
        let kit = Kit::new();
        let mut tax = kit.withholding_tax("Funrural", 163, false);
        tax.set_active(false);
        kit.store_tax(&tax);

        UpdateWithholdingTaxUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateWithholdingTaxRequest {
                    id: tax.id(),
                    withheld_by_default: Some(true),
                    active: Some(true),
                    ..UpdateWithholdingTaxRequest::default()
                },
            )
            .await
            .unwrap();

        assert_eq!(kit.store.commits(), 1);
        assert!(kit.store.state().withholding_notices.is_empty());
    }

    #[tokio::test]
    async fn an_update_that_changes_nothing_writes_nothing() {
        let kit = Kit::new();
        let tax = kit.withholding_tax("Funrural", 163, true);

        UpdateWithholdingTaxUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateWithholdingTaxRequest {
                    id: tax.id(),
                    name: Some(" Funrural ".to_string()),
                    rate: Some("1.63".to_string()),
                    ..UpdateWithholdingTaxRequest::default()
                },
            )
            .await
            .unwrap();

        assert_eq!(kit.store.commits(), 0);
    }

    #[tokio::test]
    async fn the_name_of_another_tax_and_invalid_values_are_refused() {
        let kit = Kit::new();
        kit.withholding_tax("Senar", 20, true);
        let tax = kit.withholding_tax("Funrural", 163, true);
        let usecase = UpdateWithholdingTaxUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    UpdateWithholdingTaxRequest {
                        id: tax.id(),
                        name: Some("Senar".to_string()),
                        ..UpdateWithholdingTaxRequest::default()
                    }
                )
                .await,
            Err(UseCaseError::Conflict {
                code: "withholding_tax_name_in_use",
                ..
            })
        ));
        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    UpdateWithholdingTaxRequest {
                        id: tax.id(),
                        due_day: Some(32),
                        ..UpdateWithholdingTaxRequest::default()
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "due_day",
                ..
            }))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    UpdateWithholdingTaxRequest {
                        id: tax.id(),
                        payee_id: Some(Uuid::now_v7()),
                        ..UpdateWithholdingTaxRequest::default()
                    }
                )
                .await,
            Err(UseCaseError::NotFound("partner"))
        ));
    }

    #[tokio::test]
    async fn a_tax_of_another_company_is_not_found_and_updating_needs_permission() {
        let kit = Kit::new();
        let other = Kit::new();
        let foreign = other.withholding_tax("Funrural", 163, true);
        let usecase = UpdateWithholdingTaxUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    UpdateWithholdingTaxRequest {
                        id: foreign.id(),
                        ..UpdateWithholdingTaxRequest::default()
                    }
                )
                .await,
            Err(UseCaseError::NotFound("withholding_tax"))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &kit.member(&["withholding_tax:read", "purchase:update"]),
                    UpdateWithholdingTaxRequest {
                        id: foreign.id(),
                        ..UpdateWithholdingTaxRequest::default()
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("withholding_tax:update"))
        ));
    }

    #[tokio::test]
    async fn the_audit_names_the_old_and_the_new_payee_and_marks_the_name() {
        let kit = Kit::new();
        let tax = kit.withholding_tax("Funrural", 163, true);

        UpdateWithholdingTaxUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateWithholdingTaxRequest {
                    id: tax.id(),
                    name: Some("Funrural PF".to_string()),
                    payee_id: Some(kit.supplier),
                    ..UpdateWithholdingTaxRequest::default()
                },
            )
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert_eq!(action.subject_ids, [kit.government, kit.supplier]);
        assert_typed_text_is_personal(action, &["Funrural", "Funrural PF"]);
    }

    fn payment_changes(kit: &Kit) -> Vec<WithholdingTaxPaymentChanged> {
        kit.store
            .events()
            .iter()
            .filter(|event| event.event_type == "WithholdingTaxPaymentChanged")
            .map(|event| event.decode().unwrap())
            .collect()
    }

    #[tokio::test]
    async fn a_new_payee_tells_the_owners_who_changed_it_and_the_old_and_new_payees() {
        let kit = Kit::new();
        let tax = kit.withholding_tax("Funrural", 163, true);
        let actor = kit.member(&["withholding_tax:update"]);

        UpdateWithholdingTaxUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &actor,
                UpdateWithholdingTaxRequest {
                    id: tax.id(),
                    payee_id: Some(kit.supplier),
                    ..UpdateWithholdingTaxRequest::default()
                },
            )
            .await
            .unwrap();

        assert_eq!(
            payment_changes(&kit),
            [WithholdingTaxPaymentChanged {
                company_id: kit.company_id,
                tax_id: tax.id(),
                tax_name: "Funrural".to_string(),
                previous_payee_id: kit.government,
                previous_payee_name: Some("Receita Federal".to_string()),
                payee_id: kit.supplier,
                payee_name: Some("Posto Estrada".to_string()),
                previous_due_day: 20,
                due_day: 20,
                changed_by: actor.user_id(),
                previous_due_day_adjustment: Some("previous_business_day".to_string()),
                due_day_adjustment: Some("previous_business_day".to_string()),
            }]
        );
        assert_eq!(kit.store.commits(), 1);
    }

    #[tokio::test]
    async fn a_new_due_day_tells_the_owners_too() {
        let kit = Kit::new();
        let tax = kit.withholding_tax("Funrural", 163, true);

        UpdateWithholdingTaxUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateWithholdingTaxRequest {
                    id: tax.id(),
                    name: Some("Funrural PF".to_string()),
                    due_day: Some(31),
                    ..UpdateWithholdingTaxRequest::default()
                },
            )
            .await
            .unwrap();

        let changes = payment_changes(&kit);
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].tax_name, "Funrural PF");
        assert_eq!(changes[0].previous_payee_id, kit.government);
        assert_eq!(changes[0].payee_id, kit.government);
        assert_eq!((changes[0].previous_due_day, changes[0].due_day), (20, 31));
    }

    #[tokio::test]
    async fn a_new_payee_and_a_new_due_day_together_publish_one_event_in_the_same_commit() {
        let kit = Kit::new();
        let tax = kit.withholding_tax("Funrural", 163, true);

        UpdateWithholdingTaxUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateWithholdingTaxRequest {
                    id: tax.id(),
                    payee_id: Some(kit.supplier),
                    due_day: Some(5),
                    ..UpdateWithholdingTaxRequest::default()
                },
            )
            .await
            .unwrap();

        let changes = payment_changes(&kit);
        assert_eq!(changes.len(), 1);
        assert_eq!(
            (changes[0].previous_payee_id, changes[0].payee_id),
            (kit.government, kit.supplier)
        );
        assert_eq!((changes[0].previous_due_day, changes[0].due_day), (20, 5));
        assert_eq!(kit.store.commits(), 1);
        assert_eq!(kit.store.actions().len(), 1);
    }

    #[tokio::test]
    async fn a_change_of_the_name_the_rate_or_the_flags_sends_no_message() {
        let kit = Kit::new();
        let tax = kit.withholding_tax("Funrural", 163, true);

        UpdateWithholdingTaxUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateWithholdingTaxRequest {
                    id: tax.id(),
                    name: Some("Funrural PF".to_string()),
                    rate: Some("1.5".to_string()),
                    rate_reason: Some("Nova lei do Funrural".to_string()),
                    withheld_by_default: Some(false),
                    withholding_reason: Some("Lei nova dispensou".to_string()),
                    active: Some(false),
                    payee_id: Some(kit.government),
                    due_day: Some(20),
                    due_day_adjustment: Some("previous_business_day".to_string()),
                },
            )
            .await
            .unwrap();

        assert_eq!(kit.store.commits(), 1);
        assert!(kit.store.events().is_empty());
    }

    #[tokio::test]
    async fn a_payee_the_directory_no_longer_finds_goes_without_its_name() {
        let kit = Kit::new();
        let gone = Uuid::now_v7();
        let mut tax = kit.withholding_tax("Funrural", 163, true);
        tax.set_payee(gone);
        kit.store_tax(&tax);

        UpdateWithholdingTaxUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateWithholdingTaxRequest {
                    id: tax.id(),
                    payee_id: Some(kit.government),
                    ..UpdateWithholdingTaxRequest::default()
                },
            )
            .await
            .unwrap();

        let changes = payment_changes(&kit);
        assert_eq!(changes[0].previous_payee_id, gone);
        assert_eq!(changes[0].previous_payee_name, None);
        assert_eq!(changes[0].payee_name.as_deref(), Some("Receita Federal"));
    }

    #[tokio::test]
    async fn a_change_by_an_integration_key_has_no_author() {
        let kit = Kit::new();
        let tax = kit.withholding_tax("Funrural", 163, true);
        let key = Actor::integration(
            Some(Uuid::now_v7()),
            Uuid::now_v7(),
            kit.company_id,
            ["withholding_tax:update".to_string()].into(),
        );

        UpdateWithholdingTaxUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &key,
                UpdateWithholdingTaxRequest {
                    id: tax.id(),
                    due_day: Some(10),
                    ..UpdateWithholdingTaxRequest::default()
                },
            )
            .await
            .unwrap();

        assert_eq!(payment_changes(&kit)[0].changed_by, None);
    }

    #[tokio::test]
    async fn a_refused_payee_tells_nobody() {
        let kit = Kit::new();
        let tax = kit.withholding_tax("Funrural", 163, true);

        let result = UpdateWithholdingTaxUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateWithholdingTaxRequest {
                    id: tax.id(),
                    payee_id: Some(Uuid::now_v7()),
                    ..UpdateWithholdingTaxRequest::default()
                },
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::NotFound("partner"))));
        assert!(kit.store.events().is_empty());
        assert_eq!(kit.store.commits(), 0);
    }

    mod setting_change {
        use chrono::NaiveDate;

        use super::*;
        use crate::application::usecases::fixtures::date;
        use crate::enterprise::entities::monthly_withholding::MonthlyWithholding;
        use crate::enterprise::entities::settlement::{Settlement, SettlementDraft};
        use crate::enterprise::entities::title::TitleDraft;
        use crate::enterprise::value_objects::title_kind::TitleKind;

        fn month(
            kit: &Kit,
            tax: &WithholdingTax,
            competence: &str,
            installments: &[(&str, i64)],
        ) -> Title {
            let mut month = MonthlyWithholding::new(tax, date(competence));
            month.set_due_on(date(installments[0].0));
            let title = Title::new(TitleDraft {
                company_id: kit.company_id,
                kind: TitleKind::Payable,
                partner_id: Some(month.payee_id()),
                description: "Funrural retido",
                category_id: kit.expense().id(),
                origin: TitleOrigin::MonthlyWithholding(month.id()),
                installments: installments
                    .iter()
                    .map(|(due_on, amount)| InstallmentDraft {
                        due_on: date(due_on),
                        amount: *amount,
                    })
                    .collect(),
            })
            .unwrap();
            kit.store.seed(|state| {
                state.monthly_withholdings.push(month);
                state.titles.push(title.clone());
            });
            title
        }

        fn settle(kit: &Kit, title: &Title, amount: i64, reversed: bool) {
            let mut settlement = Settlement::new(SettlementDraft {
                company_id: kit.company_id,
                title_id: title.id(),
                installment_number: 1,
                account_id: Uuid::now_v7(),
                amount,
                interest: 0,
                discount: 0,
                settled_on: date("2026-10-15"),
            })
            .unwrap();
            if reversed {
                settlement.remove("Lançada em duplicidade.");
            } else {
                kit.pay(title, amount);
            }
            kit.store.seed(|state| state.settlements.push(settlement));
        }

        fn dates(kit: &Kit, title: &Title) -> (NaiveDate, Vec<NaiveDate>, i64, Option<Uuid>) {
            let state = kit.store.state();
            let stored = state
                .titles
                .iter()
                .find(|stored| stored.id() == title.id())
                .unwrap();
            let TitleOrigin::MonthlyWithholding(month_id) = stored.origin() else {
                panic!("not a month payable");
            };
            let month = state
                .monthly_withholdings
                .iter()
                .find(|month| month.id() == month_id)
                .unwrap();
            (
                month.due_on(),
                stored
                    .installments()
                    .iter()
                    .map(|installment| installment.due_on())
                    .collect(),
                stored.amount(),
                stored.partner_id(),
            )
        }

        async fn change(
            kit: &Kit,
            request: UpdateWithholdingTaxRequest,
        ) -> UpdateWithholdingTaxResponse {
            UpdateWithholdingTaxUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&kit.owner(), request)
                .await
                .unwrap()
        }

        fn to_none(tax: &WithholdingTax) -> UpdateWithholdingTaxRequest {
            UpdateWithholdingTaxRequest {
                id: tax.id(),
                due_day_adjustment: Some("none".to_string()),
                ..UpdateWithholdingTaxRequest::default()
            }
        }

        #[tokio::test]
        async fn a_due_day_adjustment_change_tells_the_owners() {
            let kit = Kit::new();
            let tax = kit.withholding_tax("Funrural", 163, true);
            let actor = kit.member(&["withholding_tax:update"]);

            UpdateWithholdingTaxUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&actor, to_none(&tax))
                .await
                .unwrap();

            assert_eq!(
                payment_changes(&kit),
                [WithholdingTaxPaymentChanged {
                    company_id: kit.company_id,
                    tax_id: tax.id(),
                    tax_name: "Funrural".to_string(),
                    previous_payee_id: kit.government,
                    previous_payee_name: Some("Receita Federal".to_string()),
                    payee_id: kit.government,
                    payee_name: Some("Receita Federal".to_string()),
                    previous_due_day: 20,
                    due_day: 20,
                    changed_by: actor.user_id(),
                    previous_due_day_adjustment: Some("previous_business_day".to_string()),
                    due_day_adjustment: Some("none".to_string()),
                }]
            );
            assert_eq!(kit.store.commits(), 1);
            assert_eq!(
                kit.store.state().withholding_taxes[0].due_day_adjustment(),
                DueDayAdjustment::None
            );
        }

        #[tokio::test]
        async fn an_unknown_due_day_adjustment_is_invalid_and_nothing_is_written() {
            let kit = Kit::new();
            let tax = kit.withholding_tax("Funrural", 163, true);

            let result =
                UpdateWithholdingTaxUseCase::new(kit.repositories.clone(), kit.ports.clone())
                    .handle(
                        &kit.owner(),
                        UpdateWithholdingTaxRequest {
                            id: tax.id(),
                            due_day_adjustment: Some("next_business_day".to_string()),
                            ..UpdateWithholdingTaxRequest::default()
                        },
                    )
                    .await;

            assert!(matches!(
                result,
                Err(UseCaseError::Domain(DomainError::Invalid {
                    field: "due_day_adjustment",
                    ..
                }))
            ));
            assert_eq!(kit.store.commits(), 0);
        }

        #[tokio::test]
        async fn a_due_day_adjustment_change_recalculates_the_tax_months_never_settled() {
            let kit = Kit::new();
            let tax = kit.withholding_tax("Funrural", 163, true);
            let october = month(&kit, &tax, "2026-10-01", &[("2026-11-19", 48_900)]);
            let november = month(&kit, &tax, "2026-11-01", &[("2026-12-18", 97_800)]);

            let response = change(&kit, to_none(&tax)).await;

            assert_eq!(
                dates(&kit, &october),
                (
                    date("2026-11-20"),
                    vec![date("2026-11-20")],
                    48_900,
                    Some(kit.government)
                )
            );
            assert_eq!(
                dates(&kit, &november),
                (
                    date("2026-12-20"),
                    vec![date("2026-12-20")],
                    97_800,
                    Some(kit.government)
                )
            );
            assert_eq!((response.months_recalculated, response.months_kept), (2, 0));
            assert_eq!(kit.store.commits(), 1);
            assert_eq!(
                MonthlyWithholding::new(&response.data, date("2026-11-01")).due_on(),
                date("2026-12-20")
            );
        }

        #[tokio::test]
        async fn a_due_day_change_recalculates_the_tax_months_never_settled() {
            let kit = Kit::new();
            let tax = kit.withholding_tax("Funrural", 163, true);
            let october = month(&kit, &tax, "2026-10-01", &[("2026-11-19", 48_900)]);
            let november = month(&kit, &tax, "2026-11-01", &[("2026-12-18", 97_800)]);

            let response = change(
                &kit,
                UpdateWithholdingTaxRequest {
                    id: tax.id(),
                    due_day: Some(15),
                    ..UpdateWithholdingTaxRequest::default()
                },
            )
            .await;

            assert_eq!(dates(&kit, &october).1, [date("2026-11-13")]);
            assert_eq!(dates(&kit, &october).0, date("2026-11-13"));
            assert_eq!(dates(&kit, &november).1, [date("2026-12-15")]);
            assert_eq!(dates(&kit, &november).0, date("2026-12-15"));
            assert_eq!(response.months_recalculated, 2);
        }

        #[tokio::test]
        async fn a_tax_setting_change_overwrites_a_due_date_moved_by_hand_while_never_settled() {
            let kit = Kit::new();
            let tax = kit.withholding_tax("Funrural", 163, true);
            let november = month(&kit, &tax, "2026-11-01", &[("2026-12-10", 97_800)]);

            change(&kit, to_none(&tax)).await;

            assert_eq!(
                dates(&kit, &november),
                (
                    date("2026-12-20"),
                    vec![date("2026-12-20")],
                    97_800,
                    Some(kit.government)
                )
            );
        }

        #[tokio::test]
        async fn a_tax_setting_change_keeps_the_dates_of_a_month_that_ever_had_a_settlement() {
            let kit = Kit::new();
            let tax = kit.withholding_tax("Funrural", 163, true);
            let paid = month(&kit, &tax, "2026-10-01", &[("2026-11-19", 48_900)]);
            settle(&kit, &paid, 1_000, false);
            let reversed = month(&kit, &tax, "2026-08-01", &[("2026-09-18", 30_000)]);
            settle(&kit, &reversed, 30_000, true);

            let response = change(&kit, to_none(&tax)).await;

            assert_eq!(dates(&kit, &paid).0, date("2026-11-19"));
            assert_eq!(dates(&kit, &paid).1, [date("2026-11-19")]);
            assert_eq!(dates(&kit, &reversed).0, date("2026-09-18"));
            assert_eq!(dates(&kit, &reversed).1, [date("2026-09-18")]);
            assert_eq!((response.months_recalculated, response.months_kept), (0, 2));
        }

        #[tokio::test]
        async fn a_tax_setting_change_keeps_the_dates_of_a_closed_month() {
            let kit = Kit::new();
            let tax = kit.withholding_tax("Funrural", 163, true);
            let october = month(&kit, &tax, "2026-10-01", &[("2026-11-19", 48_900)]);
            let november = month(&kit, &tax, "2026-11-01", &[("2026-12-18", 97_800)]);
            kit.store.close_month(kit.company_id, date("2026-10-01"));

            let response = change(&kit, to_none(&tax)).await;

            assert_eq!(dates(&kit, &october).0, date("2026-11-19"));
            assert_eq!(dates(&kit, &october).1, [date("2026-11-19")]);
            assert_eq!(dates(&kit, &november).0, date("2026-12-20"));
            assert_eq!((response.months_recalculated, response.months_kept), (1, 1));
        }

        #[tokio::test]
        async fn a_month_already_on_the_computed_date_counts_neither_as_recalculated_nor_as_kept() {
            let kit = Kit::new();
            let tax = kit.withholding_tax("Funrural", 163, true);
            let paid = month(&kit, &tax, "2026-09-01", &[("2026-10-20", 48_900)]);
            settle(&kit, &paid, 1_000, false);
            month(&kit, &tax, "2026-12-01", &[("2027-01-20", 97_800)]);
            month(
                &kit,
                &tax,
                "2027-01-01",
                &[("2027-02-20", 50_000), ("2027-02-20", 47_800)],
            );
            month(&kit, &tax, "2027-02-01", &[("2027-03-19", 10_000)]);

            let response = change(&kit, to_none(&tax)).await;

            assert_eq!((response.months_recalculated, response.months_kept), (1, 0));
            assert_eq!(dates(&kit, &paid).1, [date("2026-10-20")]);
        }

        #[tokio::test]
        async fn a_tax_setting_change_keeps_the_dates_of_a_month_split_into_installments() {
            let kit = Kit::new();
            let tax = kit.withholding_tax("Funrural", 163, true);
            let split = month(
                &kit,
                &tax,
                "2026-11-01",
                &[("2026-12-10", 50_000), ("2026-12-18", 47_800)],
            );

            let response = change(&kit, to_none(&tax)).await;

            assert_eq!(
                dates(&kit, &split),
                (
                    date("2026-12-10"),
                    vec![date("2026-12-10"), date("2026-12-18")],
                    97_800,
                    Some(kit.government)
                )
            );
            assert_eq!((response.months_recalculated, response.months_kept), (0, 1));
        }

        #[tokio::test]
        async fn a_payee_change_reaches_only_months_created_after_it() {
            let kit = Kit::new();
            let tax = kit.withholding_tax("Funrural", 163, true);
            let november = month(&kit, &tax, "2026-11-01", &[("2026-12-10", 97_800)]);

            let payee_only = change(
                &kit,
                UpdateWithholdingTaxRequest {
                    id: tax.id(),
                    payee_id: Some(kit.supplier),
                    ..UpdateWithholdingTaxRequest::default()
                },
            )
            .await;

            assert_eq!(
                dates(&kit, &november),
                (
                    date("2026-12-10"),
                    vec![date("2026-12-10")],
                    97_800,
                    Some(kit.government)
                )
            );
            assert_eq!(
                (payee_only.months_recalculated, payee_only.months_kept),
                (0, 0)
            );
            assert_eq!(
                MonthlyWithholding::new(&payee_only.data, date("2026-12-01")).payee_id(),
                kit.supplier
            );
            assert!(
                kit.store
                    .actions()
                    .iter()
                    .all(|action| action.action != "finance.title.update")
            );

            change(&kit, to_none(&tax)).await;

            let audits: Vec<_> = kit
                .store
                .actions()
                .into_iter()
                .filter(|action| action.action == "finance.title.update")
                .collect();
            assert_eq!(audits.len(), 1);
            assert_eq!(audits[0].entity_id, november.id());
            assert_eq!(audits[0].subject_ids, [kit.government]);
            assert_eq!(
                audits[0].after.as_ref().unwrap()["cause"],
                serde_json::json!({
                    "action": "finance.withholding_tax.update",
                    "withholding_tax_id": tax.id(),
                })
            );
            assert_eq!(dates(&kit, &november).3, Some(kit.government));
            assert_eq!(dates(&kit, &november).1, [date("2026-12-20")]);
        }

        #[tokio::test]
        async fn a_setting_change_never_touches_the_months_of_another_companys_tax() {
            let kit = Kit::new();
            let tax = kit.withholding_tax("Funrural", 163, true);
            let own = month(&kit, &tax, "2026-11-01", &[("2026-12-18", 97_800)]);
            let foreign_company = Uuid::now_v7();
            let foreign_tax = WithholdingTax::new(
                crate::enterprise::entities::withholding_tax::WithholdingTaxDraft {
                    company_id: foreign_company,
                    name: "Funrural",
                    rate: crate::enterprise::value_objects::withholding_rate::WithholdingRate::new(
                        163,
                    )
                    .unwrap(),
                    withheld_by_default: true,
                    active: true,
                    payee_id: kit.government,
                    due_day: 20,
                    due_day_adjustment: DueDayAdjustment::PreviousBusinessDay,
                },
            )
            .unwrap();
            let mut foreign_month = MonthlyWithholding::new(&foreign_tax, date("2026-11-01"));
            foreign_month.set_due_on(date("2026-12-18"));
            let foreign_title = Title::new(TitleDraft {
                company_id: foreign_company,
                kind: TitleKind::Payable,
                partner_id: Some(kit.government),
                description: "Funrural retido",
                category_id: kit.expense().id(),
                origin: TitleOrigin::MonthlyWithholding(foreign_month.id()),
                installments: vec![InstallmentDraft {
                    due_on: date("2026-12-18"),
                    amount: 97_800,
                }],
            })
            .unwrap();
            kit.store.seed(|state| {
                state.withholding_taxes.push(foreign_tax.clone());
                state.monthly_withholdings.push(foreign_month);
                state.titles.push(foreign_title.clone());
            });

            let response = change(&kit, to_none(&tax)).await;

            assert_eq!(response.months_recalculated, 1);
            assert_eq!(dates(&kit, &own).0, date("2026-12-20"));
            assert_eq!(dates(&kit, &foreign_title).0, date("2026-12-18"));
            assert_eq!(dates(&kit, &foreign_title).1, [date("2026-12-18")]);
        }

        #[tokio::test]
        async fn a_month_without_a_live_payable_takes_the_new_due_date_and_counts_in_neither() {
            let kit = Kit::new();
            let tax = kit.withholding_tax("Funrural", 163, true);
            let removed = month(&kit, &tax, "2026-10-01", &[("2026-11-19", 48_900)]);
            kit.store.seed(|state| {
                state
                    .titles
                    .iter_mut()
                    .find(|title| title.id() == removed.id())
                    .unwrap()
                    .remove();
            });
            let mut payable_less = MonthlyWithholding::new(&tax, date("2026-09-01"));
            payable_less.set_due_on(date("2026-10-19"));
            kit.store
                .seed(|state| state.monthly_withholdings.push(payable_less));

            let response = change(&kit, to_none(&tax)).await;

            assert_eq!((response.months_recalculated, response.months_kept), (0, 0));
            let state = kit.store.state();
            let months: Vec<_> = state
                .monthly_withholdings
                .iter()
                .map(|month| (month.month(), month.due_on()))
                .collect();
            assert!(months.contains(&(date("2026-10-01"), date("2026-11-20"))));
            assert!(months.contains(&(date("2026-09-01"), date("2026-10-20"))));
            assert!(
                state
                    .actions
                    .iter()
                    .all(|action| action.action != "finance.title.update")
            );
        }

        #[tokio::test]
        async fn a_recalculated_date_never_falls_in_the_competence_month() {
            let kit = Kit::new();
            let tax = kit.withholding_tax("Funrural", 163, true);
            let december = month(&kit, &tax, "2026-12-01", &[("2027-01-20", 97_800)]);

            change(
                &kit,
                UpdateWithholdingTaxRequest {
                    id: tax.id(),
                    due_day: Some(1),
                    ..UpdateWithholdingTaxRequest::default()
                },
            )
            .await;

            assert_eq!(dates(&kit, &december).0, date("2027-01-04"));
            assert_eq!(dates(&kit, &december).1, [date("2027-01-04")]);

            change(&kit, to_none(&tax)).await;

            assert_eq!(dates(&kit, &december).0, date("2027-01-01"));
            assert_eq!(dates(&kit, &december).1, [date("2027-01-01")]);
        }

        #[tokio::test]
        async fn each_recalculated_month_is_audited_with_its_old_and_new_dates() {
            let kit = Kit::new();
            let tax = kit.withholding_tax("Funrural", 163, true);
            let october = month(&kit, &tax, "2026-10-01", &[("2026-11-19", 48_900)]);
            let november = month(&kit, &tax, "2026-11-01", &[("2026-12-10", 97_800)]);

            change(&kit, to_none(&tax)).await;

            let audits: Vec<_> = kit
                .store
                .actions()
                .into_iter()
                .filter(|action| action.action == "finance.title.update")
                .collect();
            assert_eq!(audits.len(), 2);
            for (title, before, after) in [
                (&october, "2026-11-19", "2026-11-20"),
                (&november, "2026-12-10", "2026-12-20"),
            ] {
                let audit = audits
                    .iter()
                    .find(|audit| audit.entity_id == title.id())
                    .unwrap();
                assert_eq!(audit.entity, "title");
                assert_eq!(audit.company_id, Some(kit.company_id));
                assert_eq!(audit.personal_fields, ["/description"]);
                assert_eq!(
                    audit.before.as_ref().unwrap()["installments"][0]["due_on"],
                    before
                );
                assert_eq!(
                    audit.after.as_ref().unwrap()["installments"][0]["due_on"],
                    after
                );
            }
        }

        #[tokio::test]
        async fn a_payee_a_day_and_an_adjustment_changed_together_recalculate_and_publish_once() {
            let kit = Kit::new();
            let tax = kit.withholding_tax("Funrural", 163, true);
            let november = month(&kit, &tax, "2026-11-01", &[("2026-12-18", 97_800)]);

            let response = change(
                &kit,
                UpdateWithholdingTaxRequest {
                    id: tax.id(),
                    payee_id: Some(kit.supplier),
                    due_day: Some(15),
                    due_day_adjustment: Some("none".to_string()),
                    ..UpdateWithholdingTaxRequest::default()
                },
            )
            .await;

            assert_eq!(response.months_recalculated, 1);
            assert_eq!(dates(&kit, &november).0, date("2026-12-15"));
            assert_eq!(dates(&kit, &november).1, [date("2026-12-15")]);
            assert_eq!(dates(&kit, &november).3, Some(kit.government));
            let events = payment_changes(&kit);
            assert_eq!(events.len(), 1);
            assert_eq!(events[0].previous_due_day, 20);
            assert_eq!(events[0].due_day, 15);
            assert_eq!(
                events[0].previous_due_day_adjustment.as_deref(),
                Some("previous_business_day")
            );
            assert_eq!(events[0].due_day_adjustment.as_deref(), Some("none"));
            assert_eq!(kit.store.commits(), 1);
        }

        #[tokio::test]
        async fn a_member_without_the_permission_cannot_change_the_adjustment() {
            let kit = Kit::new();
            let tax = kit.withholding_tax("Funrural", 163, true);
            let november = month(&kit, &tax, "2026-11-01", &[("2026-12-18", 97_800)]);

            let result =
                UpdateWithholdingTaxUseCase::new(kit.repositories.clone(), kit.ports.clone())
                    .handle(&kit.member(&["withholding_tax:read"]), to_none(&tax))
                    .await;

            assert!(matches!(
                result,
                Err(UseCaseError::Forbidden("withholding_tax:update"))
            ));
            assert_eq!(dates(&kit, &november).0, date("2026-12-18"));
            assert_eq!(kit.store.commits(), 0);
            assert!(payment_changes(&kit).is_empty());
        }
    }
}
