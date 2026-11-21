use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{FreightFields, payable_changes, resolve};
use crate::FinancePorts;
use crate::application::repositories::{
    CategoryRepository, Changes, FreightRepository, OperationWriter, TitleRepository, Write,
};
use crate::application::usecases::{accepted, snapshot, system_category};
use crate::enterprise::entities::Freight;
use crate::enterprise::value_objects::{SystemCategory, TitleOrigin};

pub(crate) struct UpdateFreightRequest {
    pub(crate) id: Uuid,
    pub(crate) fields: FreightFields,
}

pub(crate) struct UpdateFreightResponse {
    pub(crate) data: Freight,
}

pub(crate) struct UpdateFreightUseCase {
    freights: Arc<dyn FreightRepository>,
    titles: Arc<dyn TitleRepository>,
    writer: Arc<dyn OperationWriter>,
    categories: Arc<dyn CategoryRepository>,
    ports: FinancePorts,
}

impl UpdateFreightUseCase {
    pub(crate) fn new(
        freights: Arc<dyn FreightRepository>,
        titles: Arc<dyn TitleRepository>,
        writer: Arc<dyn OperationWriter>,
        categories: Arc<dyn CategoryRepository>,
        ports: FinancePorts,
    ) -> Self {
        Self {
            freights,
            titles,
            writer,
            categories,
            ports,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: UpdateFreightRequest,
    ) -> Result<UpdateFreightResponse, UseCaseError> {
        actor.require("freight:update")?;

        let company_id = actor.company_id();
        let mut freight = self
            .freights
            .find(company_id, request.id)
            .await?
            .ok_or(UseCaseError::NotFound("freight"))?;
        let before = snapshot::freight(&freight);
        let draft = resolve(&self.ports, company_id, freight.ticket_id(), request.fields).await?;
        freight.update(draft)?;
        let existing = self
            .titles
            .find_by_origin(company_id, TitleOrigin::Freight(freight.id()))
            .await?;
        let category_id = system_category(
            self.categories.as_ref(),
            company_id,
            SystemCategory::Freight,
        )
        .await?;
        let titles = payable_changes(&freight, existing, category_id, Utc::now())?;

        let action = ActionPerformed::new(actor, "finance.freight.update", "freight", freight.id())
            .before(before)
            .after(snapshot::freight(&freight))
            .subject_ids([freight.carrier_id()]);
        accepted(
            self.writer
                .commit(Changes {
                    freights: vec![Write::Update(freight.clone(), ())],
                    titles,
                    actions: vec![action],
                    ..Changes::default()
                })
                .await?,
        )?;

        Ok(UpdateFreightResponse { data: freight })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::FakePorts;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::freight::register::tests::fields;
    use crate::application::usecases::freight::register::{
        RegisterFreightRequest, RegisterFreightUseCase,
    };
    use crate::application::usecases::support::{owner, rule_code};

    #[tokio::test]
    async fn recalculates_moves_and_drops_the_payable() {
        let fake = FakeFinance::new();
        let ports = FakePorts::new();
        let company_id = Uuid::now_v7();
        let (carrier, other) = (ports.add_partner(company_id), ports.add_partner(company_id));
        let freight = RegisterFreightUseCase::new(fake.clone(), fake.clone(), ports.ports())
            .handle(
                &owner(company_id),
                RegisterFreightRequest {
                    ticket_id: None,
                    fields: fields(
                        Some(carrier),
                        "fob",
                        Some(true),
                        Some(("fixed", 1_000, None)),
                    ),
                },
            )
            .await
            .unwrap()
            .data;
        let usecase = UpdateFreightUseCase::new(
            fake.clone(),
            fake.clone(),
            fake.clone(),
            fake.clone(),
            ports.ports(),
        );
        let payable = || fake.title_of(TitleOrigin::Freight(freight.id()));

        usecase
            .handle(
                &owner(company_id),
                UpdateFreightRequest {
                    id: freight.id(),
                    fields: fields(
                        Some(carrier),
                        "fob",
                        Some(true),
                        Some(("fixed", 2_000, None)),
                    ),
                },
            )
            .await
            .unwrap();
        assert_eq!(
            payable().map(|t| (t.amount(), t.version())),
            Some((2_000, 1))
        );

        usecase
            .handle(
                &owner(company_id),
                UpdateFreightRequest {
                    id: freight.id(),
                    fields: fields(Some(other), "fob", Some(true), Some(("fixed", 2_000, None))),
                },
            )
            .await
            .unwrap();
        assert_eq!(payable().map(|t| t.partner_id()), Some(other));

        usecase
            .handle(
                &owner(company_id),
                UpdateFreightRequest {
                    id: freight.id(),
                    fields: fields(Some(other), "fob", Some(false), None),
                },
            )
            .await
            .unwrap();
        assert!(payable().is_none());
    }

    #[tokio::test]
    async fn a_settled_payable_keeps_the_freight() {
        let fake = FakeFinance::new();
        let ports = FakePorts::new();
        let company_id = Uuid::now_v7();
        let carrier = ports.add_partner(company_id);
        let freight = RegisterFreightUseCase::new(fake.clone(), fake.clone(), ports.ports())
            .handle(
                &owner(company_id),
                RegisterFreightRequest {
                    ticket_id: None,
                    fields: fields(
                        Some(carrier),
                        "fob",
                        Some(true),
                        Some(("fixed", 1_000, None)),
                    ),
                },
            )
            .await
            .unwrap()
            .data;
        let mut title = fake.title_of(TitleOrigin::Freight(freight.id())).unwrap();
        title.settle(1, 1).unwrap();
        fake.state().titles.retain(|t| t.id() != title.id());
        fake.add_title(title);

        let result = UpdateFreightUseCase::new(
            fake.clone(),
            fake.clone(),
            fake.clone(),
            fake.clone(),
            ports.ports(),
        )
        .handle(
            &owner(company_id),
            UpdateFreightRequest {
                id: freight.id(),
                fields: fields(
                    Some(carrier),
                    "fob",
                    Some(true),
                    Some(("fixed", 2_000, None)),
                ),
            },
        )
        .await;

        assert_eq!(rule_code(&result), Some("title_has_settlements"));
    }
}
