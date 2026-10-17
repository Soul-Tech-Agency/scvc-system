use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{QualityItemInput, personal_paths, quality_items, standard_json};
use crate::application::repositories::traits::unit_of_work::Changes;
use crate::application::usecases::board_price::register::PRODUCT_NOT_GRAIN;
use crate::application::usecases::{
    LabelIds, Labels, Ports, Repositories, find_product, load_labels, rule,
};
use crate::enterprise::entities::quality_standard::{QualityItems, QualityStandard};

const FIELD: &str = "items";

pub struct UpdateQualityStandardRequest {
    pub product_id: Uuid,
    pub items: Vec<QualityItemInput>,
}

pub struct UpdateQualityStandardResponse {
    pub data: QualityStandard,
    pub labels: Labels,
}

pub struct UpdateQualityStandardUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl UpdateQualityStandardUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateQualityStandardRequest,
    ) -> Result<UpdateQualityStandardResponse, UseCaseError> {
        actor.require("quality_standard:update")?;
        let items = quality_items(FIELD, &request.items)?;
        let product = find_product(&self.ports, actor.company_id(), request.product_id).await?;
        if !product.is_grain() {
            return Err(rule("product_not_grain", PRODUCT_NOT_GRAIN));
        }

        let stored = self
            .repositories
            .quality_standards
            .find(actor.company_id(), request.product_id)
            .await?
            .map(QualityStandard::into_items)
            .unwrap_or_default();
        let standard = QualityStandard::new(actor.company_id(), request.product_id, items);
        if *standard.items() != stored {
            self.repositories
                .unit_of_work
                .commit(change(actor, &stored, &standard))
                .await?;
        }

        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            LabelIds {
                products: vec![request.product_id],
                ..LabelIds::default()
            },
        )
        .await?;
        Ok(UpdateQualityStandardResponse {
            data: standard,
            labels,
        })
    }
}

fn change(actor: &Actor, stored: &QualityItems, standard: &QualityStandard) -> Changes {
    let mut action = ActionPerformed::new(
        actor,
        "finance.quality_standard.update",
        "quality_standard",
        standard.product_id(),
    )
    .after(standard_json(standard.product_id(), standard.items()))
    .personal_fields(personal_paths("/items", &[stored, standard.items()]));
    if !stored.is_empty() {
        action = action.before(standard_json(standard.product_id(), stored));
    }
    let mut changes = Changes::audited(action);
    changes.quality_standards.push(standard.clone());
    changes
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, assert_typed_text_is_personal};
    use crate::application::usecases::quality_standard::testing::{
        maximum, seed_standard, soybean_standard, text, yes_no,
    };
    use crate::enterprise::value_objects::quality_limit::{QualityLimit, QualityUnit};

    fn usecase(kit: &Kit) -> UpdateQualityStandardUseCase {
        UpdateQualityStandardUseCase::new(kit.repositories.clone(), kit.ports.clone())
    }

    fn request(kit: &Kit, items: Vec<QualityItemInput>) -> UpdateQualityStandardRequest {
        UpdateQualityStandardRequest {
            product_id: kit.soybean.id,
            items,
        }
    }

    fn stored(kit: &Kit) -> Option<QualityStandard> {
        kit.store
            .state()
            .quality_standards
            .iter()
            .find(|standard| standard.product_id() == kit.soybean.id)
            .cloned()
    }

    fn invalid_message(result: Result<UpdateQualityStandardResponse, UseCaseError>) -> String {
        match result {
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "items",
                message,
            })) => message,
            Err(other) => panic!("expected invalid items, got {other:?}"),
            Ok(_) => panic!("expected invalid items, got a standard"),
        }
    }

    #[tokio::test]
    async fn sets_the_soybean_standard_keeping_its_items_in_order() {
        let kit = Kit::new();

        let response = usecase(&kit)
            .handle(
                &kit.member(&["quality_standard:update"]),
                request(&kit, soybean_standard()),
            )
            .await
            .unwrap();

        let items: Vec<(i16, &str, &QualityLimit)> = response
            .data
            .items()
            .items()
            .iter()
            .map(|item| (item.position(), item.name(), item.limit()))
            .collect();
        assert_eq!(
            items,
            [
                (
                    1,
                    "Umidade",
                    &QualityLimit::Maximum {
                        value: "14".parse().unwrap(),
                        unit: QualityUnit::Percent
                    }
                ),
                (
                    2,
                    "Matérias estranhas e impurezas",
                    &QualityLimit::Maximum {
                        value: "0".parse().unwrap(),
                        unit: QualityUnit::Percent
                    }
                ),
                (
                    3,
                    "Ardidos e avariados (total)",
                    &QualityLimit::Maximum {
                        value: "8".parse().unwrap(),
                        unit: QualityUnit::Percent
                    }
                ),
                (4, "Insetos vivos", &QualityLimit::YesNo { allowed: false }),
                (
                    5,
                    "Tipo de produto",
                    &QualityLimit::Text {
                        text: "Declarado Intacta".to_string()
                    }
                ),
            ]
        );
        assert_eq!(stored(&kit), Some(response.data));
        assert_eq!(
            response
                .labels
                .product(kit.soybean.id)
                .map(|product| product.name.as_str()),
            Some("Soja")
        );
    }

    #[tokio::test]
    async fn replaces_the_whole_list() {
        let kit = Kit::new();
        seed_standard(&kit, kit.soybean.id, &soybean_standard());

        usecase(&kit)
            .handle(
                &kit.owner(),
                request(&kit, vec![maximum("Umidade", "13", "percent")]),
            )
            .await
            .unwrap();

        let standard = stored(&kit).unwrap();
        assert_eq!(standard.items().len(), 1);
        assert_eq!(standard.items().items()[0].name(), "Umidade");
    }

    #[tokio::test]
    async fn an_empty_list_removes_the_standard() {
        let kit = Kit::new();
        seed_standard(&kit, kit.soybean.id, &soybean_standard());

        let response = usecase(&kit)
            .handle(&kit.owner(), request(&kit, vec![]))
            .await
            .unwrap();

        assert!(response.data.is_removed());
        assert_eq!(stored(&kit), None);
        let action = &kit.store.actions()[0];
        assert_eq!(action.action, "finance.quality_standard.update");
        assert!(action.before.is_some());
    }

    #[tokio::test]
    async fn an_update_that_changes_nothing_writes_nothing() {
        let kit = Kit::new();
        seed_standard(&kit, kit.soybean.id, &soybean_standard());

        usecase(&kit)
            .handle(&kit.owner(), request(&kit, soybean_standard()))
            .await
            .unwrap();
        usecase(&kit)
            .handle(
                &kit.owner(),
                UpdateQualityStandardRequest {
                    product_id: kit.corn.id,
                    items: vec![],
                },
            )
            .await
            .unwrap();

        assert_eq!(kit.store.commits(), 0);
    }

    #[tokio::test]
    async fn the_audit_marks_every_item_name_and_text_and_names_no_partner() {
        let kit = Kit::new();
        seed_standard(&kit, kit.soybean.id, &[text("Observação", "Sem impurezas")]);

        usecase(&kit)
            .handle(&kit.owner(), request(&kit, soybean_standard()))
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert_eq!(action.entity, "quality_standard");
        assert_eq!(action.entity_id, kit.soybean.id);
        assert!(action.subject_ids.is_empty());
        assert_typed_text_is_personal(
            action,
            &[
                "Observação",
                "Sem impurezas",
                "Umidade",
                "Insetos vivos",
                "Tipo de produto",
                "Declarado Intacta",
            ],
        );
    }

    #[tokio::test]
    async fn a_product_outside_grain_is_refused() {
        let kit = Kit::new();

        assert!(matches!(
            usecase(&kit)
                .handle(
                    &kit.owner(),
                    UpdateQualityStandardRequest {
                        product_id: kit.diesel.id,
                        items: soybean_standard(),
                    },
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "product_not_grain",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn a_product_of_another_company_is_not_found() {
        let kit = Kit::new();
        let other = Kit::new();

        assert!(matches!(
            usecase(&kit)
                .handle(
                    &kit.owner(),
                    UpdateQualityStandardRequest {
                        product_id: other.soybean.id,
                        items: soybean_standard(),
                    },
                )
                .await,
            Err(UseCaseError::NotFound("product"))
        ));
        assert_eq!(kit.store.commits(), 0);
    }

    #[tokio::test]
    async fn rejects_two_items_of_the_same_name_ignoring_case() {
        let kit = Kit::new();

        assert_eq!(
            invalid_message(
                usecase(&kit)
                    .handle(
                        &kit.owner(),
                        request(
                            &kit,
                            vec![
                                maximum("Umidade", "14", "percent"),
                                yes_no("UMIDADE", false)
                            ]
                        ),
                    )
                    .await
            ),
            "Este item já está no padrão."
        );
    }

    #[tokio::test]
    async fn rejects_invalid_items() {
        let kit = Kit::new();
        let many: Vec<QualityItemInput> = (1..=51)
            .map(|index| maximum(&format!("Item {index}"), "1", "units"))
            .collect();
        let cases = [
            vec![maximum("  ", "14", "percent")],
            vec![maximum("Umi\u{7}dade", "14", "percent")],
            vec![maximum(&"a".repeat(201), "14", "percent")],
            vec![maximum("Umidade", "-1", "percent")],
            vec![maximum("Umidade", "100.5", "percent")],
            vec![maximum("Temperatura", "30.125", "celsius")],
            vec![text("Tipo de produto", " ")],
            many,
        ];

        for items in cases {
            invalid_message(
                usecase(&kit)
                    .handle(&kit.owner(), request(&kit, items))
                    .await,
            );
        }
        assert_eq!(kit.store.commits(), 0);
    }

    #[tokio::test]
    async fn requires_quality_standard_update() {
        let kit = Kit::new();

        assert!(matches!(
            usecase(&kit)
                .handle(
                    &kit.member(&["quality_standard:read", "contract:update"]),
                    request(&kit, soybean_standard()),
                )
                .await,
            Err(UseCaseError::Forbidden("quality_standard:update"))
        ));
    }
}
