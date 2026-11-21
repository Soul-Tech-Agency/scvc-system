use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{FreightFields, payable, resolve};
use crate::FinancePorts;
use crate::application::repositories::{
    CategoryRepository, Changes, OperationWriter, TitleChange, Write,
};
use crate::application::usecases::{accepted, snapshot, system_category};
use crate::enterprise::entities::Freight;
use crate::enterprise::value_objects::SystemCategory;

pub(crate) struct RegisterFreightRequest {
    pub(crate) ticket_id: Option<Uuid>,
    pub(crate) fields: FreightFields,
}

pub(crate) struct RegisterFreightResponse {
    pub(crate) data: Freight,
}

pub(crate) struct RegisterFreightUseCase {
    writer: Arc<dyn OperationWriter>,
    categories: Arc<dyn CategoryRepository>,
    ports: FinancePorts,
}

impl RegisterFreightUseCase {
    pub(crate) fn new(
        writer: Arc<dyn OperationWriter>,
        categories: Arc<dyn CategoryRepository>,
        ports: FinancePorts,
    ) -> Self {
        Self {
            writer,
            categories,
            ports,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: RegisterFreightRequest,
    ) -> Result<RegisterFreightResponse, UseCaseError> {
        actor.require("freight:create")?;

        let company_id = actor.company_id();
        let now = Utc::now();
        let draft = resolve(&self.ports, company_id, request.ticket_id, request.fields).await?;
        let freight = Freight::new(company_id, draft, now)?;
        let title = match freight.payment() {
            Some(_) => {
                let category_id = system_category(
                    self.categories.as_ref(),
                    company_id,
                    SystemCategory::Freight,
                )
                .await?;
                payable(&freight, category_id, now)?
            }
            None => None,
        };

        let action =
            ActionPerformed::new(actor, "finance.freight.register", "freight", freight.id())
                .after(snapshot::freight(&freight))
                .subject_ids([freight.carrier_id()]);
        accepted(
            self.writer
                .commit(Changes {
                    freights: vec![Write::Insert(freight.clone())],
                    titles: title.into_iter().map(TitleChange::Insert).collect(),
                    actions: vec![action],
                    ..Changes::default()
                })
                .await?,
        )?;

        Ok(RegisterFreightResponse { data: freight })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::str::FromStr;

    use rust_decimal::Decimal;

    use super::*;
    use crate::application::ports::fakes::FakePorts;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::freight::PaymentFields;
    use crate::application::usecases::support::{invalid_field, is_not_found, owner};
    use crate::enterprise::entities::tests::date;
    use crate::enterprise::value_objects::{FreightMethod, TitleOrigin};

    pub(crate) fn fields(
        carrier_id: Option<Uuid>,
        terms: &str,
        company_pays: Option<bool>,
        payment: Option<(&str, i64, Option<&str>)>,
    ) -> FreightFields {
        FreightFields {
            carrier_id,
            terms: terms.into(),
            company_pays,
            payment: payment.map(|(method, rate, measure)| PaymentFields {
                method: method.into(),
                rate,
                measure: measure.map(|m| Decimal::from_str(m).unwrap()),
                due_on: date("2026-03-20"),
            }),
            informed_value: None,
        }
    }

    #[tokio::test]
    async fn an_outbound_cif_ticket_is_paid_by_the_company_per_ton_of_its_net_weight() {
        let fake = FakeFinance::new();
        let ports = FakePorts::new();
        let company_id = Uuid::now_v7();
        let carrier = ports.add_partner(company_id);
        let ticket = ports.add_ticket(company_id, "outbound", 33_015, Some(carrier));
        let usecase = RegisterFreightUseCase::new(fake.clone(), fake.clone(), ports.ports());

        let freight = usecase
            .handle(
                &owner(company_id),
                RegisterFreightRequest {
                    ticket_id: Some(ticket),
                    fields: fields(None, "cif", None, Some(("per_ton", 4_500, None))),
                },
            )
            .await
            .unwrap()
            .data;

        assert!(freight.company_pays());
        assert_eq!(freight.carrier_id(), carrier);
        let payment = freight.payment().unwrap();
        assert_eq!(payment.method(), FreightMethod::PerTon);
        assert_eq!(
            payment.measure(),
            Some(Decimal::from_str("33.015").unwrap())
        );
        assert_eq!(payment.value(), 148_568);
        let title = fake.title_of(TitleOrigin::Freight(freight.id())).unwrap();
        assert_eq!((title.amount(), title.partner_id()), (148_568, carrier));
    }

    #[tokio::test]
    async fn an_inbound_cif_ticket_is_not_paid_by_the_company() {
        let fake = FakeFinance::new();
        let ports = FakePorts::new();
        let company_id = Uuid::now_v7();
        let carrier = ports.add_partner(company_id);
        let ticket = ports.add_ticket(company_id, "inbound", 30_000, None);
        let usecase = RegisterFreightUseCase::new(fake.clone(), fake.clone(), ports.ports());

        let paid = usecase
            .handle(
                &owner(company_id),
                RegisterFreightRequest {
                    ticket_id: Some(ticket),
                    fields: fields(Some(carrier), "cif", None, Some(("fixed", 100, None))),
                },
            )
            .await;
        let free = usecase
            .handle(
                &owner(company_id),
                RegisterFreightRequest {
                    ticket_id: Some(ticket),
                    fields: fields(Some(carrier), "cif", Some(true), None),
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(invalid_field(&paid), Some("payment"));
        assert!(!free.company_pays());
        assert!(fake.title_of(TitleOrigin::Freight(free.id())).is_none());
    }

    #[tokio::test]
    async fn without_a_ticket_the_user_chooses_and_names_the_carrier() {
        let fake = FakeFinance::new();
        let ports = FakePorts::new();
        let company_id = Uuid::now_v7();
        let carrier = ports.add_partner(company_id);
        let usecase = RegisterFreightUseCase::new(fake.clone(), fake.clone(), ports.ports());

        let no_choice = usecase
            .handle(
                &owner(company_id),
                RegisterFreightRequest {
                    ticket_id: None,
                    fields: fields(Some(carrier), "fob", None, None),
                },
            )
            .await;
        let no_carrier = usecase
            .handle(
                &owner(company_id),
                RegisterFreightRequest {
                    ticket_id: None,
                    fields: fields(None, "fob", Some(false), None),
                },
            )
            .await;
        let unknown_ticket = usecase
            .handle(
                &owner(company_id),
                RegisterFreightRequest {
                    ticket_id: Some(Uuid::now_v7()),
                    fields: fields(Some(carrier), "fob", None, None),
                },
            )
            .await;
        let per_km = usecase
            .handle(
                &owner(company_id),
                RegisterFreightRequest {
                    ticket_id: None,
                    fields: fields(
                        Some(carrier),
                        "fob",
                        Some(true),
                        Some(("per_km", 350, Some("120.5"))),
                    ),
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(invalid_field(&no_choice), Some("company_pays"));
        assert_eq!(invalid_field(&no_carrier), Some("carrier_id"));
        assert!(is_not_found(&unknown_ticket));
        assert_eq!(per_km.payment().map(|p| p.value()), Some(42_175));
    }
}
