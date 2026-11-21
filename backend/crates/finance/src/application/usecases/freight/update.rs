use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{FreightChanges, merge, payable_changes};
use crate::FinancePorts;
use crate::application::repositories::{
    CategoryRepository, Changes, FreightRepository, OperationWriter, TitleRepository, Write,
};
use crate::application::usecases::{accepted, snapshot, subjects, system_category};
use crate::enterprise::entities::Freight;
use crate::enterprise::value_objects::{SystemCategory, TitleOrigin};

pub(crate) struct UpdateFreightRequest {
    pub(crate) id: Uuid,
    pub(crate) changes: FreightChanges,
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
        let previous_carrier = freight.carrier_id();
        let draft = merge(&self.ports, company_id, &freight, request.changes).await?;
        freight.update(draft)?;
        let existing = self
            .titles
            .find_by_origin(company_id, TitleOrigin::Freight(freight.id()))
            .await?;
        let category_id =
            system_category(self.categories.as_ref(), actor, SystemCategory::Freight).await?;
        let titles = payable_changes(&freight, existing, category_id, Utc::now())?;

        let action = ActionPerformed::new(actor, "finance.freight.update", "freight", freight.id())
            .before(before)
            .after(snapshot::freight(&freight))
            .subject_ids(subjects([
                Some(previous_carrier),
                Some(freight.carrier_id()),
            ]));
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
    use crate::application::usecases::freight::{FreightFields, PaymentFields};
    use crate::application::usecases::support::{invalid_field, owner, rule_code};
    use crate::enterprise::entities::tests::date;
    use crate::enterprise::value_objects::FreightTerms;

    fn every(
        carrier_id: Option<Uuid>,
        terms: &str,
        company_pays: Option<bool>,
        payment: Option<(&str, i64, Option<&str>)>,
    ) -> FreightChanges {
        let FreightFields {
            carrier_id,
            terms,
            company_pays,
            payment,
            informed_value,
        } = fields(carrier_id, terms, company_pays, payment);
        FreightChanges {
            carrier_id,
            terms: Some(terms),
            company_pays,
            payment: Some(payment),
            informed_value: Some(informed_value),
        }
    }

    fn none() -> FreightChanges {
        FreightChanges {
            carrier_id: None,
            terms: None,
            company_pays: None,
            payment: None,
            informed_value: None,
        }
    }

    struct Patch {
        fake: Arc<FakeFinance>,
        ports: Arc<FakePorts>,
        company_id: Uuid,
    }

    impl Patch {
        fn new() -> Self {
            Self {
                fake: FakeFinance::new(),
                ports: FakePorts::new(),
                company_id: Uuid::now_v7(),
            }
        }

        async fn register(&self, ticket_id: Option<Uuid>, fields: FreightFields) -> Freight {
            RegisterFreightUseCase::new(self.fake.clone(), self.fake.clone(), self.ports.ports())
                .handle(
                    &owner(self.company_id),
                    RegisterFreightRequest { ticket_id, fields },
                )
                .await
                .unwrap()
                .data
        }

        async fn patch(&self, id: Uuid, changes: FreightChanges) -> Result<Freight, UseCaseError> {
            UpdateFreightUseCase::new(
                self.fake.clone(),
                self.fake.clone(),
                self.fake.clone(),
                self.fake.clone(),
                self.ports.ports(),
            )
            .handle(
                &owner(self.company_id),
                UpdateFreightRequest { id, changes },
            )
            .await
            .map(|r| r.data)
        }
    }

    #[tokio::test]
    async fn a_patch_changes_only_the_fields_it_sends() {
        let s = Patch::new();
        let carrier = s.ports.add_partner(s.company_id);
        let unpaid = s
            .register(
                None,
                FreightFields {
                    informed_value: Some(50_000),
                    ..fields(Some(carrier), "fob", Some(false), None)
                },
            )
            .await;

        let valued = s
            .patch(
                unpaid.id(),
                FreightChanges {
                    informed_value: Some(Some(500)),
                    ..none()
                },
            )
            .await
            .unwrap();
        let cif = s
            .patch(
                unpaid.id(),
                FreightChanges {
                    terms: Some("cif".into()),
                    ..none()
                },
            )
            .await
            .unwrap();

        assert_eq!(
            (valued.informed_value(), valued.terms()),
            (Some(500), FreightTerms::Fob)
        );
        assert_eq!(
            (cif.informed_value(), cif.terms(), cif.carrier_id()),
            (Some(500), FreightTerms::Cif, carrier)
        );
    }

    #[tokio::test]
    async fn a_patch_of_the_terms_keeps_the_payment_the_company_still_owes() {
        let s = Patch::new();
        let carrier = s.ports.add_partner(s.company_id);
        let paid = s
            .register(
                None,
                fields(
                    Some(carrier),
                    "fob",
                    Some(true),
                    Some(("fixed", 1_000, None)),
                ),
            )
            .await;

        let cif = s
            .patch(
                paid.id(),
                FreightChanges {
                    terms: Some("cif".into()),
                    ..none()
                },
            )
            .await
            .unwrap();

        assert_eq!(
            (
                cif.terms(),
                cif.company_pays(),
                cif.payment().map(|p| p.value())
            ),
            (FreightTerms::Cif, true, Some(1_000))
        );
    }

    #[tokio::test]
    async fn a_patch_keeps_the_chosen_carrier_and_the_payment_it_does_not_send() {
        let s = Patch::new();
        let (ticket_carrier, chosen) = (
            s.ports.add_partner(s.company_id),
            s.ports.add_partner(s.company_id),
        );
        let ticket = s
            .ports
            .add_ticket(s.company_id, "outbound", 33_015, Some(ticket_carrier));
        let freight = s
            .register(
                Some(ticket),
                fields(Some(chosen), "cif", None, Some(("fixed", 1_000, None))),
            )
            .await;

        let due = s
            .patch(
                freight.id(),
                FreightChanges {
                    payment: Some(Some(PaymentFields {
                        method: "fixed".into(),
                        rate: 2_000,
                        measure: None,
                        due_on: date("2026-04-20"),
                    })),
                    ..none()
                },
            )
            .await
            .unwrap();
        let fob = s
            .patch(
                freight.id(),
                FreightChanges {
                    terms: Some("fob".into()),
                    ..none()
                },
            )
            .await
            .unwrap();
        let cif_again = s
            .patch(
                freight.id(),
                FreightChanges {
                    terms: Some("cif".into()),
                    ..none()
                },
            )
            .await;

        assert_eq!(
            (due.carrier_id(), due.payment().map(|p| p.value())),
            (chosen, Some(2_000))
        );
        assert_eq!(
            s.fake
                .title_of(TitleOrigin::Freight(freight.id()))
                .map(|t| t.partner_id()),
            None
        );
        assert_eq!(
            (fob.carrier_id(), fob.company_pays(), fob.payment()),
            (chosen, false, None)
        );
        assert_eq!(invalid_field(&cif_again), Some("payment"));
    }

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
                    changes: every(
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
                    changes: every(Some(other), "fob", Some(true), Some(("fixed", 2_000, None))),
                },
            )
            .await
            .unwrap();
        assert_eq!(payable().map(|t| t.partner_id()), Some(other));
        assert_eq!(
            fake.actions()
                .into_iter()
                .filter(|a| a.action == "finance.freight.update")
                .map(|a| a.subject_ids)
                .nth(1),
            Some(vec![carrier, other])
        );

        usecase
            .handle(
                &owner(company_id),
                UpdateFreightRequest {
                    id: freight.id(),
                    changes: every(Some(other), "fob", Some(false), None),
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
                changes: every(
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
