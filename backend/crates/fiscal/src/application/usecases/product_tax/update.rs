use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{product_tax_json, products};
use crate::application::ports::product_catalog::{ProductCatalog, ProductInfo};
use crate::application::repositories::traits::product_tax_repository::ProductTaxRepository;
use crate::application::usecases::invalid;
use crate::enterprise::entities::product_tax::ProductTax;
use crate::enterprise::value_objects::commercial_unit::CommercialUnit;
use crate::enterprise::value_objects::ncm::Ncm;

pub struct UpdateProductTaxRequest {
    pub product_id: Uuid,
    pub ncm: Option<String>,
    pub unit: Option<String>,
}

pub struct UpdateProductTaxResponse {
    pub data: ProductTax,
    pub product: Option<ProductInfo>,
}

pub struct UpdateProductTaxUseCase {
    product_tax_repository: Arc<dyn ProductTaxRepository>,
    catalog: Arc<dyn ProductCatalog>,
}

impl UpdateProductTaxUseCase {
    pub fn new(
        product_tax_repository: Arc<dyn ProductTaxRepository>,
        catalog: Arc<dyn ProductCatalog>,
    ) -> Self {
        Self {
            product_tax_repository,
            catalog,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateProductTaxRequest,
    ) -> Result<UpdateProductTaxResponse, UseCaseError> {
        actor.require("product_tax:update")?;
        let ncm = request.ncm.as_deref().map(Ncm::new).transpose()?;
        let unit = request
            .unit
            .as_deref()
            .map(CommercialUnit::new)
            .transpose()?;

        let mut products = products(
            self.catalog.as_ref(),
            actor.company_id(),
            vec![request.product_id],
        )
        .await?;
        let product = products
            .remove(&request.product_id)
            .ok_or(UseCaseError::NotFound("product"))?;

        let stored = self
            .product_tax_repository
            .find(actor.company_id(), request.product_id)
            .await?;
        let before = stored.as_ref().map(product_tax_json);
        let tax = match stored {
            Some(mut tax) => {
                tax.change(ncm, unit);
                tax
            }
            None => ProductTax::new(
                actor.company_id(),
                request.product_id,
                ncm.ok_or_else(|| invalid("ncm", "Informe o NCM do produto."))?,
                unit,
            ),
        };

        let after = product_tax_json(&tax);
        if before.as_ref() == Some(&after) {
            return Ok(UpdateProductTaxResponse {
                data: tax,
                product: Some(product),
            });
        }
        let mut action = ActionPerformed::new(
            actor,
            "fiscal.product_tax.update",
            "product_tax",
            request.product_id,
        )
        .after(after);
        if let Some(before) = before {
            action = action.before(before);
        }
        self.product_tax_repository.save(&tax, &action).await?;

        Ok(UpdateProductTaxResponse {
            data: tax,
            product: Some(product),
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::ports::fakes::product_catalog::FakeProductCatalog;
    use crate::application::repositories::fakes::product_tax_repository::FakeProductTaxRepository;
    use crate::application::usecases::fixtures::{member, owner, product_tax};

    fn request(product_id: Uuid, ncm: Option<&str>, unit: Option<&str>) -> UpdateProductTaxRequest {
        UpdateProductTaxRequest {
            product_id,
            ncm: ncm.map(str::to_string),
            unit: unit.map(str::to_string),
        }
    }

    #[tokio::test]
    async fn creates_the_fiscal_data_of_a_product_with_kilograms_by_default() {
        let (company_id, product_id) = (Uuid::now_v7(), Uuid::now_v7());
        let repository = Arc::new(FakeProductTaxRepository::default());
        let usecase = UpdateProductTaxUseCase::new(
            repository.clone(),
            Arc::new(FakeProductCatalog::default().with(company_id, product_id, "Milho")),
        );

        let tax = usecase
            .handle(
                &member(company_id, &["product_tax:update"]),
                request(product_id, Some("1005.90.10"), None),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(tax.ncm().as_str(), "10059010");
        assert_eq!(tax.unit().as_str(), "KG");
        let action = &repository.actions()[0];
        assert_eq!(action.action, "fiscal.product_tax.update");
        assert!(action.before.is_none());
    }

    #[tokio::test]
    async fn changes_what_is_sent_and_audits_before_and_after() {
        let (company_id, product_id) = (Uuid::now_v7(), Uuid::now_v7());
        let repository = Arc::new(FakeProductTaxRepository::with(vec![product_tax(
            company_id, product_id,
        )]));
        let usecase = UpdateProductTaxUseCase::new(
            repository.clone(),
            Arc::new(FakeProductCatalog::default().with(company_id, product_id, "Milho")),
        );

        let tax = usecase
            .handle(&owner(company_id), request(product_id, None, Some("sc")))
            .await
            .unwrap()
            .data;

        assert_eq!(tax.unit().as_str(), "SC");
        assert_eq!(tax.ncm().as_str(), "10059010");
        let action = &repository.actions()[0];
        assert_eq!(action.before.as_ref().unwrap()["unit"], "KG");
        assert_eq!(action.after.as_ref().unwrap()["unit"], "SC");
    }

    #[tokio::test]
    async fn a_new_one_needs_the_ncm_and_a_product_of_the_company() {
        let (company_id, product_id) = (Uuid::now_v7(), Uuid::now_v7());
        let usecase = UpdateProductTaxUseCase::new(
            Arc::new(FakeProductTaxRepository::default()),
            Arc::new(FakeProductCatalog::default().with(company_id, product_id, "Milho")),
        );

        assert!(matches!(
            usecase
                .handle(&owner(company_id), request(product_id, None, Some("KG")))
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "ncm",
                ..
            }))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &owner(company_id),
                    request(Uuid::now_v7(), Some("10059010"), None)
                )
                .await,
            Err(UseCaseError::NotFound("product"))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &owner(Uuid::now_v7()),
                    request(product_id, Some("10059010"), None)
                )
                .await,
            Err(UseCaseError::NotFound("product"))
        ));
    }

    #[tokio::test]
    async fn nothing_changed_writes_nothing_and_requires_the_permission() {
        let (company_id, product_id) = (Uuid::now_v7(), Uuid::now_v7());
        let repository = Arc::new(FakeProductTaxRepository::with(vec![product_tax(
            company_id, product_id,
        )]));
        let usecase = UpdateProductTaxUseCase::new(
            repository.clone(),
            Arc::new(FakeProductCatalog::default().with(company_id, product_id, "Milho")),
        );

        usecase
            .handle(
                &owner(company_id),
                request(product_id, Some("10059010"), None),
            )
            .await
            .unwrap();
        assert!(repository.actions().is_empty());
        assert!(matches!(
            usecase
                .handle(
                    &member(company_id, &["product_tax:read"]),
                    request(product_id, Some("10059010"), None)
                )
                .await,
            Err(UseCaseError::Forbidden("product_tax:update"))
        ));
    }
}
