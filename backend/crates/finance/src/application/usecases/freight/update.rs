use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    PaymentInput, find_ticket, freight_json, freight_title, label_ids, refuse_purchase_freight,
};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::commercial::title_of;
use crate::application::usecases::period_lock::due_months;
use crate::application::usecases::{
    Labels, Ports, Repositories, load_labels, require_partner, rule, system_category,
};
use crate::enterprise::entities::freight::{Freight, FreightTermsDraft, company_pays};
use crate::enterprise::entities::title::InstallmentDraft;
use crate::enterprise::value_objects::freight_terms::FreightTerms;
use crate::enterprise::value_objects::system_category::SystemCategory;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

pub struct UpdateFreightRequest {
    pub id: Uuid,
    pub carrier_id: Option<Uuid>,
    pub terms: Option<String>,
    pub company_pays: Option<bool>,
    pub payment: Option<Option<PaymentInput>>,
    pub informed_value: Option<Option<i64>>,
}

pub struct UpdateFreightResponse {
    pub data: Freight,
    pub labels: Labels,
}

pub struct UpdateFreightUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl UpdateFreightUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateFreightRequest,
    ) -> Result<UpdateFreightResponse, UseCaseError> {
        actor.require("freight:update")?;
        request
            .informed_value
            .flatten()
            .map(|value| capped_money("informed_value", value))
            .transpose()?;

        let stored = self
            .repositories
            .freights
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("freight"))?;
        let ticket = match stored.ticket_id() {
            Some(id) => Some(find_ticket(&self.ports, actor.company_id(), id).await?),
            None => None,
        };
        let terms = match &request.terms {
            Some(terms) => terms.parse::<FreightTerms>()?,
            None => stored.terms(),
        };
        let pays = match &ticket {
            Some(ticket) => company_pays(ticket.direction, terms),
            None => request.company_pays.unwrap_or(stored.company_pays()),
        };
        if pays != stored.company_pays() {
            return Err(rule(
                "freight_payer_fixed",
                "Quem paga o frete não muda depois de registrado. Remova o frete e registre de novo.",
            ));
        }
        let payment = match &request.payment {
            Some(payment) => payment
                .as_ref()
                .map(|payment| payment.payment(ticket.as_ref()))
                .transpose()?,
            None => stored.payment(),
        };
        let carrier_id = request.carrier_id.unwrap_or(stored.carrier_id());
        let mut freight = stored.clone();
        freight.change(FreightTermsDraft {
            carrier_id,
            terms,
            company_pays: pays,
            payment,
            informed_value: request.informed_value.unwrap_or(stored.informed_value()),
        })?;
        if freight == stored {
            return self.respond(actor, freight).await;
        }
        refuse_purchase_freight(&self.repositories, &stored).await?;
        if carrier_id != stored.carrier_id() {
            require_partner(&self.ports, actor.company_id(), carrier_id).await?;
        }

        let mut changes = Changes::default();
        let title = title_of(
            &self.repositories,
            actor.company_id(),
            TitleOrigin::Freight(freight.id()),
        )
        .await?;
        let title_id = match (title, freight.payment()) {
            (Some(mut title), Some(payment)) => {
                let id = title.id();
                let revalued = stored.payment().is_none_or(|before| {
                    before.value() != payment.value() || before.due_on() != payment.due_on()
                });
                if revalued || carrier_id != stored.carrier_id() {
                    changes.periods.extend(due_months(&title));
                    let result = title.reassign(carrier_id).and_then(|()| {
                        if revalued {
                            title.revalue(vec![InstallmentDraft {
                                due_on: payment.due_on(),
                                amount: payment.value(),
                            }])
                        } else {
                            Ok(())
                        }
                    });
                    crate::application::usecases::not_charged::origin_guard::checked(
                        &self.repositories,
                        actor.company_id(),
                        &[id],
                        result,
                    )
                    .await?;
                    changes.periods.extend(due_months(&title));
                    changes.titles.push(Stored::Changed(title));
                }
                Some(id)
            }
            (None, Some(_)) => {
                let category =
                    system_category(&self.repositories, actor, SystemCategory::Freight).await?;
                let created = freight_title(&freight, category.id())?;
                let id = created.as_ref().map(|title| title.id());
                if let Some(created) = created {
                    changes.periods.extend(due_months(&created));
                    changes.titles.push(Stored::New(created));
                }
                id
            }
            _ => None,
        };
        let mut subjects = vec![stored.carrier_id(), carrier_id];
        subjects.dedup();
        changes.actions.push(
            ActionPerformed::new(actor, "finance.freight.update", "freight", freight.id())
                .before(freight_json(&stored))
                .after(json!({
                    "freight": freight_json(&freight),
                    "title_id": title_id,
                }))
                .subject_ids(subjects),
        );
        changes.freights.push(Stored::Changed(freight.clone()));
        self.repositories.unit_of_work.commit(changes).await?;

        self.respond(actor, freight).await
    }

    async fn respond(
        &self,
        actor: &Actor,
        freight: Freight,
    ) -> Result<UpdateFreightResponse, UseCaseError> {
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(std::iter::once(&freight)),
        )
        .await?;
        Ok(UpdateFreightResponse {
            data: freight,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, date};
    use crate::enterprise::entities::input_purchase::{
        InputPurchase, InputPurchaseDraft, InputPurchaseItem,
    };

    fn request(id: Uuid) -> UpdateFreightRequest {
        UpdateFreightRequest {
            id,
            carrier_id: None,
            terms: None,
            company_pays: None,
            payment: None,
            informed_value: None,
        }
    }

    #[tokio::test]
    async fn a_freight_does_not_leave_or_enter_a_closed_month() {
        for closed in ["2026-04-01", "2026-05-01"] {
            let kit = Kit::new();
            let freight = kit.freight(true);
            kit.store.close_month(kit.company_id, date(closed));

            assert!(matches!(
                UpdateFreightUseCase::new(kit.repositories.clone(), kit.ports.clone())
                    .handle(
                        &kit.owner(),
                        UpdateFreightRequest {
                            payment: Some(Some(PaymentInput {
                                method: "fixed".to_string(),
                                rate: 95_000,
                                measure: None,
                                due_on: date("2026-05-20"),
                            })),
                            ..request(freight.id())
                        },
                    )
                    .await,
                Err(UseCaseError::PeriodClosed { month, .. }) if month == date(closed)
            ));
            assert_eq!(kit.store.live_titles()[0].amount(), 80_000);
        }
    }

    #[tokio::test]
    async fn a_new_rate_recalculates_the_value_and_the_payable() {
        let kit = Kit::new();
        let freight = kit.freight(true);

        let updated = UpdateFreightUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["freight:update"]),
                UpdateFreightRequest {
                    payment: Some(Some(PaymentInput {
                        method: "fixed".to_string(),
                        rate: 95_000,
                        measure: None,
                        due_on: date("2026-04-20"),
                    })),
                    ..request(freight.id())
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(updated.payment().unwrap().value(), 95_000);
        let title = &kit.store.live_titles()[0];
        assert_eq!(title.amount(), 95_000);
        assert_eq!(title.installments()[0].due_on(), date("2026-04-20"));
    }

    #[tokio::test]
    async fn who_pays_does_not_change_and_a_settled_payable_keeps_its_value() {
        let kit = Kit::new();
        let freight = kit.freight(true);
        let usecase = UpdateFreightUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    UpdateFreightRequest {
                        company_pays: Some(false),
                        payment: Some(None),
                        ..request(freight.id())
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "freight_payer_fixed",
                ..
            }))
        ));
        let mut title = kit.store.live_titles()[0].clone();
        title.settle(1, 1).unwrap();
        kit.store_title(&title);
        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    UpdateFreightRequest {
                        payment: Some(Some(PaymentInput {
                            method: "fixed".to_string(),
                            rate: 1,
                            measure: None,
                            due_on: date("2026-04-20"),
                        })),
                        ..request(freight.id())
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "title_has_settlements",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn the_freight_of_an_input_purchase_does_not_change() {
        let kit = Kit::new();
        let freight = kit.freight(true);
        let mut purchase = InputPurchase::new(InputPurchaseDraft {
            company_id: kit.company_id,
            supplier_id: kit.supplier,
            invoice_number: None,
            purchased_on: date("2026-03-10"),
            category_id: kit.expense().id(),
            items: vec![InputPurchaseItem::new(kit.diesel.id, 1, 600_000).unwrap()],
        })
        .unwrap();
        purchase.add_freight(80_000).unwrap();
        purchase.link_freight(freight.id());
        kit.store.seed(|state| state.input_purchases.push(purchase));

        assert!(matches!(
            UpdateFreightUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    UpdateFreightRequest {
                        carrier_id: Some(kit.supplier),
                        ..request(freight.id())
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "freight_of_input_purchase",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn changing_only_the_terms_of_a_freight_with_a_settled_payable_keeps_the_payable() {
        let kit = Kit::new();
        let freight = kit.freight(true);
        let mut title = kit.store.live_titles()[0].clone();
        title.settle(1, 1).unwrap();
        kit.store_title(&title);

        let result = UpdateFreightUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateFreightRequest {
                    terms: Some("fob".to_string()),
                    ..request(freight.id())
                },
            )
            .await;

        let updated = result.unwrap().data;
        assert_eq!(updated.terms().as_str(), "fob");
        assert_eq!(kit.store.live_titles()[0].amount(), 80_000);
    }

    #[tokio::test]
    async fn a_new_due_date_on_a_settled_payable_is_refused() {
        let kit = Kit::new();
        let freight = kit.freight(true);
        let mut title = kit.store.live_titles()[0].clone();
        title.settle(1, 1).unwrap();
        kit.store_title(&title);

        let result = UpdateFreightUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateFreightRequest {
                    payment: Some(Some(PaymentInput {
                        method: "fixed".to_string(),
                        rate: 80_000,
                        measure: None,
                        due_on: date("2026-05-10"),
                    })),
                    ..request(freight.id())
                },
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "title_has_settlements",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn requires_freight_update() {
        let kit = Kit::new();

        assert!(matches!(
            UpdateFreightUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&kit.member(&["freight:read"]), request(Uuid::now_v7()))
                .await,
            Err(UseCaseError::Forbidden("freight:update"))
        ));
    }

    #[tokio::test]
    async fn the_audit_of_a_new_carrier_names_both_carriers_and_marks_nothing_as_personal() {
        let kit = Kit::new();
        let freight = kit.freight(true);

        UpdateFreightUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateFreightRequest {
                    carrier_id: Some(kit.supplier),
                    ..request(freight.id())
                },
            )
            .await
            .unwrap();

        let action = kit
            .store
            .actions()
            .into_iter()
            .find(|action| action.action == "finance.freight.update")
            .unwrap();
        assert!(action.personal_fields.is_empty());
        assert_eq!(action.subject_ids, [kit.carrier, kit.supplier]);
    }

    #[tokio::test]
    async fn the_audit_of_an_update_that_keeps_the_carrier_names_it_once() {
        let kit = Kit::new();
        let freight = kit.freight(true);

        UpdateFreightUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateFreightRequest {
                    payment: Some(Some(PaymentInput {
                        method: "fixed".to_string(),
                        rate: 95_000,
                        measure: None,
                        due_on: date("2026-04-20"),
                    })),
                    ..request(freight.id())
                },
            )
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert!(action.personal_fields.is_empty());
        assert_eq!(action.subject_ids, [kit.carrier]);
    }
}
