use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};

use super::{NAME_IN_USE, product_json};
use crate::application::repositories::traits::product_repository::ProductRepository;
use crate::application::usecases::conflict;
use crate::enterprise::entities::product::Product;
use crate::enterprise::value_objects::product::category::ProductCategory;
use crate::enterprise::value_objects::product::measurement_unit::MeasurementUnit;

pub struct RegisterProductRequest {
    pub name: String,
    pub category: String,
    pub subcategory: Option<String>,
    pub unit: String,
    pub package_grams: Option<i64>,
}

pub struct RegisterProductResponse {
    pub data: Product,
}

pub struct RegisterProductUseCase {
    product_repository: Arc<dyn ProductRepository>,
}

impl RegisterProductUseCase {
    pub fn new(product_repository: Arc<dyn ProductRepository>) -> Self {
        Self { product_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterProductRequest,
    ) -> Result<RegisterProductResponse, UseCaseError> {
        actor.require("product:create")?;

        let category = ProductCategory::new(&request.category, request.subcategory.as_deref())?;
        let unit = request.unit.parse::<MeasurementUnit>()?;
        let mut product = Product::new(actor.company_id(), &request.name, category, unit)?;
        product.set_package_grams(request.package_grams)?;

        if self
            .product_repository
            .name_taken(actor.company_id(), product.name(), None)
            .await?
        {
            return Err(conflict("product_name_in_use", NAME_IN_USE));
        }

        let action =
            ActionPerformed::new(actor, "inventory.product.register", "product", product.id())
                .after(product_json(&product));
        self.product_repository.register(&product, &action).await?;

        Ok(RegisterProductResponse { data: product })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::product_repository::FakeProductRepository;
    use crate::application::usecases::fixtures::{diesel, member, owner};

    fn request() -> RegisterProductRequest {
        RegisterProductRequest {
            name: "Diesel S10".to_string(),
            category: "fuel".to_string(),
            subcategory: Some("diesel_s10".to_string()),
            unit: "liter".to_string(),
            package_grams: None,
        }
    }

    async fn field_of(request: RegisterProductRequest) -> &'static str {
        let repository = Arc::new(FakeProductRepository::default());
        match RegisterProductUseCase::new(repository.clone())
            .handle(&owner(Uuid::now_v7()), request)
            .await
        {
            Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) => {
                assert!(repository.actions().is_empty());
                field
            }
            other => panic!("expected invalid, got {:?}", other.err()),
        }
    }

    #[tokio::test]
    async fn registers_a_product_in_the_active_company() {
        let company_id = Uuid::now_v7();
        let repository = Arc::new(FakeProductRepository::default());

        let product = RegisterProductUseCase::new(repository.clone())
            .handle(&member(company_id, &["product:create"]), request())
            .await
            .unwrap()
            .data;

        assert_eq!(product.company_id(), company_id);
        assert_eq!(product.category().subcategory(), Some("diesel_s10"));
        assert_eq!(repository.stored(product.id()), Some(product.clone()));
        let action = &repository.actions()[0];
        assert_eq!(action.action, "inventory.product.register");
        assert_eq!(action.entity_id, product.id());
        assert!(action.before.is_none());
        assert!(action.personal_fields.is_empty());
    }

    #[tokio::test]
    async fn other_takes_no_sub_item() {
        let repository = Arc::new(FakeProductRepository::default());

        let product = RegisterProductUseCase::new(repository)
            .handle(
                &owner(Uuid::now_v7()),
                RegisterProductRequest {
                    name: "Lona velha".to_string(),
                    category: "other".to_string(),
                    subcategory: None,
                    unit: "unit".to_string(),
                    package_grams: None,
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(product.category().subcategory(), None);
    }

    #[tokio::test]
    async fn a_seed_keeps_the_weight_of_its_package_and_another_product_is_refused_with_one() {
        let repository = Arc::new(FakeProductRepository::default());
        let seed = RegisterProductRequest {
            name: "Semente Exemplo".to_string(),
            category: "seed".to_string(),
            subcategory: Some("soybean".to_string()),
            unit: "kilogram".to_string(),
            package_grams: Some(20_000),
        };

        let product = RegisterProductUseCase::new(repository.clone())
            .handle(&owner(Uuid::now_v7()), seed)
            .await
            .unwrap()
            .data;

        assert_eq!(product.package_grams(), Some(20_000));
        let action = &repository.actions()[0];
        assert_eq!(action.after.as_ref().unwrap()["package_grams"], 20_000);
        assert_eq!(
            field_of(RegisterProductRequest {
                package_grams: Some(20_000),
                ..request()
            })
            .await,
            "package_grams"
        );
    }

    #[tokio::test]
    async fn rejects_a_name_already_used_in_the_company() {
        let company_id = Uuid::now_v7();
        let repository = Arc::new(FakeProductRepository::with(vec![diesel(company_id)]));

        match RegisterProductUseCase::new(repository.clone())
            .handle(&owner(company_id), request())
            .await
        {
            Err(UseCaseError::Conflict { code, .. }) => assert_eq!(code, "product_name_in_use"),
            other => panic!("expected conflict, got {:?}", other.err()),
        }
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn the_name_is_free_in_another_company_and_after_removal() {
        let company_id = Uuid::now_v7();
        let mut removed = diesel(company_id);
        removed.remove();
        let repository = Arc::new(FakeProductRepository::with(vec![
            removed,
            diesel(Uuid::now_v7()),
        ]));

        assert!(
            RegisterProductUseCase::new(repository)
                .handle(&owner(company_id), request())
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn rejects_an_unknown_category() {
        let mut request = request();
        request.category = "combustivel".to_string();

        assert_eq!(field_of(request).await, "category");
    }

    #[tokio::test]
    async fn rejects_a_sub_item_of_another_category() {
        let mut request = request();
        request.subcategory = Some("urea".to_string());

        assert_eq!(field_of(request).await, "subcategory");
    }

    #[tokio::test]
    async fn rejects_a_missing_sub_item() {
        let mut request = request();
        request.subcategory = None;

        assert_eq!(field_of(request).await, "subcategory");
    }

    #[tokio::test]
    async fn rejects_a_unit_the_fuel_does_not_allow() {
        let mut request = request();
        request.unit = "kilogram".to_string();

        assert_eq!(field_of(request).await, "unit");
    }

    #[tokio::test]
    async fn rejects_an_unknown_unit() {
        let mut request = request();
        request.unit = "kg".to_string();

        assert_eq!(field_of(request).await, "unit");
    }

    #[tokio::test]
    async fn rejects_an_invalid_name() {
        let mut request = request();
        request.name = "Diesel\nS10".to_string();

        assert_eq!(field_of(request).await, "name");
    }

    #[tokio::test]
    async fn requires_product_create() {
        let repository = Arc::new(FakeProductRepository::default());

        assert!(matches!(
            RegisterProductUseCase::new(repository)
                .handle(&member(Uuid::now_v7(), &["product:read"]), request())
                .await,
            Err(UseCaseError::Forbidden("product:create"))
        ));
    }
}
