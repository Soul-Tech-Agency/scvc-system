use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};

use super::snapshot;
use crate::application::repositories::ProductRepository;
use crate::application::usecases::accepted;
use crate::enterprise::entities::Product;
use crate::enterprise::value_objects::rules::product_name_in_use;
use crate::enterprise::value_objects::{MeasurementUnit, ProductCategory};

pub(crate) struct RegisterProductRequest {
    pub(crate) name: String,
    pub(crate) category: String,
    pub(crate) subcategory: Option<String>,
    pub(crate) unit: String,
}

pub(crate) struct RegisterProductResponse {
    pub(crate) data: Product,
}

pub(crate) struct RegisterProductUseCase {
    product_repository: Arc<dyn ProductRepository>,
}

impl RegisterProductUseCase {
    pub(crate) fn new(product_repository: Arc<dyn ProductRepository>) -> Self {
        Self { product_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: RegisterProductRequest,
    ) -> Result<RegisterProductResponse, UseCaseError> {
        actor.require("product:create")?;

        let product = Product::new(
            actor.company_id(),
            &request.name,
            ProductCategory::parse(&request.category, request.subcategory.as_deref())?,
            MeasurementUnit::parse(&request.unit)?,
        )?;
        if self
            .product_repository
            .exists_name(actor.company_id(), product.name(), None)
            .await?
        {
            return Err(product_name_in_use().into());
        }

        let action =
            ActionPerformed::new(actor, "inventory.product.register", "product", product.id())
                .after(snapshot(&product));
        accepted(self.product_repository.register(&product, &action).await?)?;

        Ok(RegisterProductResponse { data: product })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::FakeInventory;
    use crate::application::usecases::support::{
        invalid_field, is_forbidden, owner, restricted, rule_code,
    };
    use crate::enterprise::entities::product::tests::diesel;

    pub(crate) fn request(name: &str) -> RegisterProductRequest {
        RegisterProductRequest {
            name: name.into(),
            category: "fuel".into(),
            subcategory: Some("diesel_s10".into()),
            unit: "liter".into(),
        }
    }

    #[tokio::test]
    async fn registers_a_product_in_the_active_company() {
        let fake = FakeInventory::new();
        let company_id = Uuid::now_v7();

        let product = RegisterProductUseCase::new(fake.clone())
            .handle(&owner(company_id), request("Diesel"))
            .await
            .unwrap()
            .data;

        assert_eq!(product.company_id(), company_id);
        assert_eq!(product.category().subcategory(), Some("diesel_s10"));
        assert!(fake.product(product.id()).is_some());
        assert_eq!(fake.actions()[0].action, "inventory.product.register");
    }

    #[tokio::test]
    async fn requires_product_create() {
        let fake = FakeInventory::new();

        let result = RegisterProductUseCase::new(fake.clone())
            .handle(
                &restricted(Uuid::now_v7(), &["product:read"]),
                request("Diesel"),
            )
            .await;

        assert!(is_forbidden(&result));
        assert!(fake.state().products.is_empty());
    }

    #[tokio::test]
    async fn rejects_a_name_in_use_in_the_company() {
        let fake = FakeInventory::new();
        let company_id = Uuid::now_v7();
        fake.add_product(diesel(company_id));

        let result = RegisterProductUseCase::new(fake.clone())
            .handle(&owner(company_id), request(" Diesel S10 "))
            .await;

        assert_eq!(rule_code(&result), Some("name_in_use"));
    }

    #[tokio::test]
    async fn a_name_in_use_ignores_case_accents_and_punctuation() {
        let fake = FakeInventory::new();
        let company_id = Uuid::now_v7();
        fake.add_product(diesel(company_id));
        let usecase = RegisterProductUseCase::new(fake.clone());

        let same = usecase
            .handle(&owner(company_id), request("diésel  s10"))
            .await;
        let other = usecase
            .handle(&owner(company_id), request("Diesel-S10!"))
            .await;

        assert_eq!(rule_code(&same), Some("name_in_use"));
        assert_eq!(rule_code(&other), Some("name_in_use"));
    }

    #[tokio::test]
    async fn rejects_an_invalid_sub_item_or_unit() {
        let usecase = RegisterProductUseCase::new(FakeInventory::new());
        let company_id = Uuid::now_v7();
        let mut wrong_sub_item = request("Diesel");
        wrong_sub_item.subcategory = Some("corn".into());
        let mut wrong_unit = request("Diesel");
        wrong_unit.unit = "kilogram".into();

        assert_eq!(
            invalid_field(&usecase.handle(&owner(company_id), wrong_sub_item).await),
            Some("subcategory")
        );
        assert_eq!(
            invalid_field(&usecase.handle(&owner(company_id), wrong_unit).await),
            Some("unit")
        );
    }
}
