use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::{
    Changes, FreightRepository, OperationWriter, TitleChange, TitleRepository, Write,
};
use crate::application::usecases::{accepted, snapshot};
use crate::enterprise::entities::Freight;
use crate::enterprise::value_objects::TitleOrigin;

pub(crate) struct RemoveFreightRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct RemoveFreightResponse {
    pub(crate) data: Freight,
}

pub(crate) struct RemoveFreightUseCase {
    freights: Arc<dyn FreightRepository>,
    titles: Arc<dyn TitleRepository>,
    writer: Arc<dyn OperationWriter>,
}

impl RemoveFreightUseCase {
    pub(crate) fn new(
        freights: Arc<dyn FreightRepository>,
        titles: Arc<dyn TitleRepository>,
        writer: Arc<dyn OperationWriter>,
    ) -> Self {
        Self {
            freights,
            titles,
            writer,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: RemoveFreightRequest,
    ) -> Result<RemoveFreightResponse, UseCaseError> {
        actor.require("freight:delete")?;

        let company_id = actor.company_id();
        let mut freight = self
            .freights
            .find(company_id, request.id)
            .await?
            .ok_or(UseCaseError::NotFound("freight"))?;
        let before = snapshot::freight(&freight);
        let now = Utc::now();
        let mut titles = Vec::new();
        if let Some(mut title) = self
            .titles
            .find_by_origin(company_id, TitleOrigin::Freight(freight.id()))
            .await?
        {
            title.discard(now)?;
            titles.push(TitleChange::Remove(title));
        }
        freight.remove(now);

        let action = ActionPerformed::new(actor, "finance.freight.remove", "freight", freight.id())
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

        Ok(RemoveFreightResponse { data: freight })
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
    use crate::application::usecases::support::owner;

    #[tokio::test]
    async fn removes_the_freight_with_its_payable() {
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

        let removed = RemoveFreightUseCase::new(fake.clone(), fake.clone(), fake.clone())
            .handle(
                &owner(company_id),
                RemoveFreightRequest { id: freight.id() },
            )
            .await
            .unwrap();

        assert!(removed.data.deleted_at().is_some());
        assert!(fake.title_of(TitleOrigin::Freight(freight.id())).is_none());
    }
}
