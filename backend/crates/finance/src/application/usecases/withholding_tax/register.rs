use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{NAME_IN_USE, label_ids, withholding_tax_json};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::{
    Labels, Ports, Repositories, conflict, load_labels, require_partner,
};
use crate::enterprise::entities::withholding_tax::{WithholdingTax, WithholdingTaxDraft};
use crate::enterprise::value_objects::due_day_adjustment::DueDayAdjustment;
use crate::enterprise::value_objects::withholding_rate::WithholdingRate;

pub struct RegisterWithholdingTaxRequest {
    pub name: String,
    pub rate: String,
    pub withheld_by_default: bool,
    pub active: bool,
    pub payee_id: Uuid,
    pub due_day: i16,
    pub due_day_adjustment: Option<String>,
}

pub struct RegisterWithholdingTaxResponse {
    pub data: WithholdingTax,
    pub labels: Labels,
}

pub struct RegisterWithholdingTaxUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl RegisterWithholdingTaxUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterWithholdingTaxRequest,
    ) -> Result<RegisterWithholdingTaxResponse, UseCaseError> {
        actor.require("withholding_tax:create")?;

        let tax = WithholdingTax::new(WithholdingTaxDraft {
            company_id: actor.company_id(),
            name: &request.name,
            rate: WithholdingRate::parse(&request.rate)?,
            withheld_by_default: request.withheld_by_default,
            active: request.active,
            payee_id: request.payee_id,
            due_day: request.due_day,
            due_day_adjustment: request
                .due_day_adjustment
                .as_deref()
                .map(str::parse::<DueDayAdjustment>)
                .transpose()?
                .unwrap_or_default(),
        })?;
        require_partner(&self.ports, actor.company_id(), tax.payee_id()).await?;
        if self
            .repositories
            .withholding_taxes
            .name_taken(actor.company_id(), tax.name(), None)
            .await?
        {
            return Err(conflict("withholding_tax_name_in_use", NAME_IN_USE));
        }

        let action = ActionPerformed::new(
            actor,
            "finance.withholding_tax.register",
            "withholding_tax",
            tax.id(),
        )
        .after(withholding_tax_json(&tax))
        .personal_fields(["/name"])
        .subject_ids([tax.payee_id()]);
        let mut changes = Changes::audited(action);
        changes.withholding_taxes.push(Stored::New(tax.clone()));
        self.repositories.unit_of_work.commit(changes).await?;

        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(std::iter::once(&tax)),
        )
        .await?;
        Ok(RegisterWithholdingTaxResponse { data: tax, labels })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, assert_typed_text_is_personal};

    fn funrural(kit: &Kit) -> RegisterWithholdingTaxRequest {
        RegisterWithholdingTaxRequest {
            name: "Funrural".to_string(),
            rate: "1.63".to_string(),
            withheld_by_default: true,
            active: true,
            payee_id: kit.government,
            due_day: 20,
            due_day_adjustment: None,
        }
    }

    #[tokio::test]
    async fn registers_a_tax_with_its_rate_payee_and_due_day() {
        let kit = Kit::new();

        let response =
            RegisterWithholdingTaxUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&kit.member(&["withholding_tax:create"]), funrural(&kit))
                .await
                .unwrap();

        let tax = response.data;
        assert_eq!(tax.name(), "Funrural");
        assert_eq!(tax.rate().hundredths(), 163);
        assert!(tax.withheld_by_default() && tax.is_active());
        assert_eq!(tax.due_day(), 20);
        assert_eq!(
            response.labels.partner(kit.government),
            Some("Receita Federal")
        );
        assert_eq!(kit.store.state().withholding_taxes, [tax]);
    }

    #[tokio::test]
    async fn a_rate_out_of_range_or_with_more_places_and_a_bad_due_day_are_invalid() {
        let kit = Kit::new();
        let usecase =
            RegisterWithholdingTaxUseCase::new(kit.repositories.clone(), kit.ports.clone());

        for (rate, due_day, field) in [
            ("0", 20, "rate"),
            ("100.01", 20, "rate"),
            ("1.631", 20, "rate"),
            ("1.63", 0, "due_day"),
            ("1.63", 32, "due_day"),
        ] {
            let result = usecase
                .handle(
                    &kit.owner(),
                    RegisterWithholdingTaxRequest {
                        rate: rate.to_string(),
                        due_day,
                        ..funrural(&kit)
                    },
                )
                .await;
            assert!(
                matches!(
                    result,
                    Err(UseCaseError::Domain(DomainError::Invalid { field: got, .. })) if got == field
                ),
                "{rate} {due_day}"
            );
        }
        assert_eq!(kit.store.commits(), 0);
    }

    #[tokio::test]
    async fn a_new_withholding_tax_moves_its_due_date_to_the_previous_business_day_by_default() {
        let kit = Kit::new();
        let usecase =
            RegisterWithholdingTaxUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let default = usecase.handle(&kit.owner(), funrural(&kit)).await.unwrap();
        let none = usecase
            .handle(
                &kit.owner(),
                RegisterWithholdingTaxRequest {
                    name: "Senar".to_string(),
                    due_day_adjustment: Some("none".to_string()),
                    ..funrural(&kit)
                },
            )
            .await
            .unwrap();
        let unknown = usecase
            .handle(
                &kit.owner(),
                RegisterWithholdingTaxRequest {
                    name: "Outro".to_string(),
                    due_day_adjustment: Some("next_business_day".to_string()),
                    ..funrural(&kit)
                },
            )
            .await;

        assert_eq!(
            default.data.due_day_adjustment(),
            DueDayAdjustment::PreviousBusinessDay
        );
        assert_eq!(none.data.due_day_adjustment(), DueDayAdjustment::None);
        match unknown {
            Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => {
                assert_eq!(field, "due_day_adjustment");
                assert_eq!(
                    message,
                    "Escolha como ajustar o vencimento em dia sem expediente."
                );
            }
            Err(other) => panic!("expected invalid due_day_adjustment, got {other:?}"),
            Ok(_) => panic!("expected invalid due_day_adjustment, got a tax"),
        }
        assert_eq!(kit.store.commits(), 2);
    }

    #[tokio::test]
    async fn a_name_another_tax_has_is_refused() {
        let kit = Kit::new();
        let usecase =
            RegisterWithholdingTaxUseCase::new(kit.repositories.clone(), kit.ports.clone());
        usecase.handle(&kit.owner(), funrural(&kit)).await.unwrap();

        assert!(matches!(
            usecase.handle(&kit.owner(), funrural(&kit)).await,
            Err(UseCaseError::Conflict {
                code: "withholding_tax_name_in_use",
                ..
            })
        ));
    }

    #[tokio::test]
    async fn the_name_is_unique_only_among_the_taxes_of_the_company_not_removed() {
        let kit = Kit::new();
        let other = Kit::new();
        let usecase =
            RegisterWithholdingTaxUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let mut removed = kit.withholding_tax("Funrural", 163, true);
        removed.remove();
        kit.store_tax(&removed);
        other.withholding_tax("Senar", 20, true);

        let again = usecase.handle(&kit.owner(), funrural(&kit)).await.unwrap();
        let same_as_other_company = usecase
            .handle(
                &kit.owner(),
                RegisterWithholdingTaxRequest {
                    name: "  Senar ".to_string(),
                    ..funrural(&kit)
                },
            )
            .await
            .unwrap();

        assert_eq!(again.data.name(), "Funrural");
        assert_eq!(same_as_other_company.data.name(), "Senar");
        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    RegisterWithholdingTaxRequest {
                        name: " Senar".to_string(),
                        ..funrural(&kit)
                    },
                )
                .await,
            Err(UseCaseError::Conflict {
                code: "withholding_tax_name_in_use",
                ..
            })
        ));
    }

    #[tokio::test]
    async fn a_blank_or_too_long_name_is_invalid_and_nothing_is_written() {
        let kit = Kit::new();
        let usecase =
            RegisterWithholdingTaxUseCase::new(kit.repositories.clone(), kit.ports.clone());

        for name in ["", "   ", &"a".repeat(201)] {
            assert!(matches!(
                usecase
                    .handle(
                        &kit.owner(),
                        RegisterWithholdingTaxRequest {
                            name: name.to_string(),
                            ..funrural(&kit)
                        },
                    )
                    .await,
                Err(UseCaseError::Domain(DomainError::Invalid {
                    field: "name",
                    ..
                }))
            ));
        }
        assert_eq!(kit.store.commits(), 0);
    }

    #[tokio::test]
    async fn the_payee_must_be_a_partner_of_the_company() {
        let kit = Kit::new();

        assert!(matches!(
            RegisterWithholdingTaxUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    RegisterWithholdingTaxRequest {
                        payee_id: Uuid::now_v7(),
                        ..funrural(&kit)
                    }
                )
                .await,
            Err(UseCaseError::NotFound("partner"))
        ));
    }

    #[tokio::test]
    async fn requires_withholding_tax_create() {
        let kit = Kit::new();

        assert!(matches!(
            RegisterWithholdingTaxUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.member(&["withholding_tax:read", "purchase:create"]),
                    funrural(&kit)
                )
                .await,
            Err(UseCaseError::Forbidden("withholding_tax:create"))
        ));
    }

    #[tokio::test]
    async fn the_audit_marks_the_name_and_names_the_payee() {
        let kit = Kit::new();

        RegisterWithholdingTaxUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), funrural(&kit))
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert_eq!(action.action, "finance.withholding_tax.register");
        assert_eq!(action.subject_ids, [kit.government]);
        assert_typed_text_is_personal(action, &["Funrural"]);
    }
}
