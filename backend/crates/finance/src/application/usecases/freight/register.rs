use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{Attempt, Outcome, RequestKey, key_reused, once};
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    PaymentInput, company_pays_required, find_ticket, freight_json, freight_title, label_ids,
};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::period_lock::due_months;
use crate::application::usecases::{
    Labels, Ports, Repositories, attempt_of, invalid, load_labels, record_removed, require_partner,
    system_category,
};
use crate::enterprise::entities::freight::{Freight, FreightTermsDraft, company_pays};
use crate::enterprise::value_objects::freight_terms::FreightTerms;
use crate::enterprise::value_objects::system_category::SystemCategory;

pub struct RegisterFreightRequest {
    pub ticket_id: Option<Uuid>,
    pub carrier_id: Option<Uuid>,
    pub terms: String,
    pub company_pays: Option<bool>,
    pub payment: Option<PaymentInput>,
    pub informed_value: Option<i64>,
    pub retry: Option<RequestKey>,
}

pub struct RegisterFreightResponse {
    pub data: Freight,
    pub labels: Labels,
    /// The freight an earlier request with the same key saved; this one saved nothing.
    pub replayed: bool,
}

pub struct RegisterFreightUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl RegisterFreightUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterFreightRequest,
    ) -> Result<RegisterFreightResponse, UseCaseError> {
        actor.require("freight:create")?;
        let attempt = attempt_of(actor, request.retry.as_ref())?;

        let outcome = once(
            attempt.as_ref(),
            |attempt| self.repositories.write_idempotency.find(attempt),
            self.save(actor, &request, attempt.as_ref()),
        )
        .await?;
        match outcome {
            Outcome::Saved(response) => Ok(response),
            Outcome::Replayed(id) => {
                let freight = self
                    .repositories
                    .freights
                    .find(actor.company_id(), id)
                    .await?
                    .ok_or_else(record_removed)?;
                if freight.version() != 0 && !actor.has("freight:read") {
                    return Err(key_reused());
                }
                self.respond(actor, freight, true).await
            }
        }
    }

    async fn save(
        &self,
        actor: &Actor,
        request: &RegisterFreightRequest,
        attempt: Option<&Attempt>,
    ) -> Result<RegisterFreightResponse, UseCaseError> {
        request
            .informed_value
            .map(|value| capped_money("informed_value", value))
            .transpose()?;

        let terms = request.terms.parse::<FreightTerms>()?;
        let ticket = match request.ticket_id {
            Some(id) => Some(find_ticket(&self.ports, actor.company_id(), id).await?),
            None => None,
        };
        let pays = match &ticket {
            Some(ticket) => {
                let pays = company_pays(ticket.direction, terms);
                if request.company_pays.is_some_and(|given| given != pays) {
                    return Err(invalid(
                        "company_pays",
                        "Com ticket, quem paga o frete vem do sentido do ticket e da modalidade (CIF ou FOB).",
                    ));
                }
                pays
            }
            None => request.company_pays.ok_or_else(company_pays_required)?,
        };
        let carrier_id = request
            .carrier_id
            .or(ticket.as_ref().and_then(|ticket| ticket.carrier_id))
            .ok_or_else(|| invalid("carrier_id", "Informe o transportador."))?;
        let payment = request
            .payment
            .as_ref()
            .map(|payment| payment.payment(ticket.as_ref()))
            .transpose()?;
        let freight = Freight::new(
            actor.company_id(),
            request.ticket_id,
            FreightTermsDraft {
                carrier_id,
                terms,
                company_pays: pays,
                payment,
                informed_value: request.informed_value,
            },
        )?;
        require_partner(&self.ports, actor.company_id(), carrier_id).await?;
        let title = if freight.company_pays() {
            let category =
                system_category(&self.repositories, actor, SystemCategory::Freight).await?;
            freight_title(&freight, category.id())?
        } else {
            None
        };

        let mut changes = Changes::audited(
            ActionPerformed::new(actor, "finance.freight.register", "freight", freight.id())
                .after(json!({
                    "freight": freight_json(&freight),
                    "title_id": title.as_ref().map(|title| title.id()),
                }))
                .subject_ids([carrier_id]),
        );
        if let Some(title) = title {
            changes.periods.extend(due_months(&title));
            changes.titles.push(Stored::New(title));
        }
        changes.idempotency = attempt.map(|attempt| (attempt.clone(), freight.id()));
        changes.freights.push(Stored::New(freight.clone()));
        self.repositories.unit_of_work.commit(changes).await?;

        self.respond(actor, freight, false).await
    }

    async fn respond(
        &self,
        actor: &Actor,
        freight: Freight,
        replayed: bool,
    ) -> Result<RegisterFreightResponse, UseCaseError> {
        let mut ids = label_ids(std::iter::once(&freight));
        if replayed && !actor.has("freight:read") {
            ids.titles.clear();
        }
        let labels = load_labels(&self.repositories, &self.ports, actor.company_id(), ids).await?;
        Ok(RegisterFreightResponse {
            data: freight,
            labels,
            replayed,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use rust_decimal::Decimal;
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, date};
    use crate::enterprise::value_objects::ticket_direction::TicketDirection;
    use crate::enterprise::value_objects::title_origin::TitleOrigin;

    fn request(ticket_id: Option<Uuid>, terms: &str) -> RegisterFreightRequest {
        RegisterFreightRequest {
            retry: None,
            ticket_id,
            carrier_id: None,
            terms: terms.to_string(),
            company_pays: None,
            payment: Some(PaymentInput {
                method: "per_ton".to_string(),
                rate: 4_500,
                measure: None,
                due_on: date("2026-04-10"),
            }),
            informed_value: None,
        }
    }

    #[tokio::test]
    async fn a_freight_due_in_a_closed_month_is_not_registered() {
        let kit = Kit::new();
        let ticket = kit.ticket(TicketDirection::Outbound, 32_450);
        kit.store.close_month(kit.company_id, date("2026-04-01"));

        assert!(matches!(
            RegisterFreightUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&kit.owner(), request(Some(ticket.id), "cif"))
                .await,
            Err(UseCaseError::PeriodClosed { month, .. }) if month == date("2026-04-01")
        ));
        assert!(kit.store.state().freights.is_empty());
        assert!(kit.store.titles().is_empty());
    }

    #[tokio::test]
    async fn an_outbound_cif_ticket_is_paid_by_the_company_per_ton_of_its_net_weight() {
        let kit = Kit::new();
        let ticket = kit.ticket(TicketDirection::Outbound, 32_450);

        let freight = RegisterFreightUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["freight:create"]),
                request(Some(ticket.id), "cif"),
            )
            .await
            .unwrap()
            .data;

        assert!(freight.company_pays());
        assert_eq!(freight.carrier_id(), kit.carrier);
        let payment = freight.payment().unwrap();
        assert_eq!(payment.measure(), Some(Decimal::from_str("32.45").unwrap()));
        assert_eq!(payment.value(), 146_025);
        let title = &kit.store.titles()[0];
        assert_eq!(title.origin(), TitleOrigin::Freight(freight.id()));
        assert_eq!(title.partner_id(), Some(kit.carrier));
        assert_eq!(title.installments()[0].due_on(), date("2026-04-10"));
    }

    #[tokio::test]
    async fn an_outbound_fob_ticket_is_not_paid_by_the_company() {
        let kit = Kit::new();
        let ticket = kit.ticket(TicketDirection::Outbound, 32_450);
        let usecase = RegisterFreightUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(&kit.owner(), request(Some(ticket.id), "fob"))
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "payment",
                ..
            }))
        ));
        let freight = usecase
            .handle(
                &kit.owner(),
                RegisterFreightRequest {
                    retry: None,
                    payment: None,
                    informed_value: Some(90_000),
                    ..request(Some(ticket.id), "fob")
                },
            )
            .await
            .unwrap()
            .data;
        assert!(!freight.company_pays());
        assert!(kit.store.titles().is_empty());
    }

    #[tokio::test]
    async fn without_a_ticket_the_user_says_who_pays_and_the_carrier() {
        let kit = Kit::new();
        let usecase = RegisterFreightUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase.handle(&kit.owner(), request(None, "cif")).await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "company_pays",
                ..
            }))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    RegisterFreightRequest {
                        retry: None,
                        company_pays: Some(true),
                        ..request(None, "cif")
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "carrier_id",
                ..
            }))
        ));
        let freight = usecase
            .handle(
                &kit.owner(),
                RegisterFreightRequest {
                    retry: None,
                    company_pays: Some(true),
                    carrier_id: Some(kit.carrier),
                    payment: Some(PaymentInput {
                        method: "fixed".to_string(),
                        rate: 80_000,
                        measure: None,
                        due_on: date("2026-04-10"),
                    }),
                    ..request(None, "cif")
                },
            )
            .await
            .unwrap()
            .data;
        assert_eq!(freight.payment().unwrap().value(), 80_000);
    }

    #[tokio::test]
    async fn the_ticket_and_the_carrier_belong_to_the_company() {
        let kit = Kit::new();
        let usecase = RegisterFreightUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(&kit.owner(), request(Some(Uuid::now_v7()), "cif"))
                .await,
            Err(UseCaseError::NotFound("ticket"))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    RegisterFreightRequest {
                        retry: None,
                        company_pays: Some(false),
                        carrier_id: Some(Uuid::now_v7()),
                        payment: None,
                        ..request(None, "fob")
                    }
                )
                .await,
            Err(UseCaseError::NotFound("partner"))
        ));
    }

    #[tokio::test]
    async fn requires_freight_create() {
        let kit = Kit::new();

        assert!(matches!(
            RegisterFreightUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&kit.member(&["freight:read"]), request(None, "cif"))
                .await,
            Err(UseCaseError::Forbidden("freight:create"))
        ));
    }

    #[tokio::test]
    async fn the_audit_names_the_carrier_of_the_ticket_or_the_one_typed() {
        let kit = Kit::new();
        let ticket = kit.ticket(TicketDirection::Outbound, 32_450);
        let usecase = RegisterFreightUseCase::new(kit.repositories.clone(), kit.ports.clone());

        usecase
            .handle(&kit.owner(), request(Some(ticket.id), "cif"))
            .await
            .unwrap();
        usecase
            .handle(
                &kit.owner(),
                RegisterFreightRequest {
                    retry: None,
                    carrier_id: Some(kit.supplier),
                    company_pays: Some(true),
                    payment: Some(PaymentInput {
                        method: "fixed".to_string(),
                        rate: 80_000,
                        measure: None,
                        due_on: date("2026-04-10"),
                    }),
                    ..request(None, "cif")
                },
            )
            .await
            .unwrap();

        let actions: Vec<_> = kit
            .store
            .actions()
            .into_iter()
            .filter(|action| action.action == "finance.freight.register")
            .collect();
        assert_eq!(actions.len(), 2);
        assert_eq!(actions[0].subject_ids, [kit.carrier]);
        assert_eq!(actions[1].subject_ids, [kit.supplier]);
        assert!(
            actions
                .iter()
                .all(|action| action.personal_fields.is_empty())
        );
    }
}
