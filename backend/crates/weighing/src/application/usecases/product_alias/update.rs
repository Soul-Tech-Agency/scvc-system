use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::snapshot;
use crate::application::ports::product_catalog::ProductCatalog;
use crate::application::repositories::AliasRepository;
use crate::enterprise::entities::ProductAlias;
use crate::enterprise::value_objects::rules;

pub(crate) struct UpdateProductAliasRequest {
    pub(crate) id: Uuid,
    pub(crate) product_id: Option<Option<Uuid>>,
}

pub(crate) struct UpdateProductAliasResponse {
    pub(crate) data: ProductAlias,
}

pub(crate) struct UpdateProductAliasUseCase {
    alias_repository: Arc<dyn AliasRepository>,
    products: Arc<dyn ProductCatalog>,
}

impl UpdateProductAliasUseCase {
    pub(crate) fn new(
        alias_repository: Arc<dyn AliasRepository>,
        products: Arc<dyn ProductCatalog>,
    ) -> Self {
        Self {
            alias_repository,
            products,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: UpdateProductAliasRequest,
    ) -> Result<UpdateProductAliasResponse, UseCaseError> {
        actor.require("product_alias:update")?;

        let mut alias = self
            .alias_repository
            .find_product(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("product_alias"))?;
        if let Some(Some(product_id)) = request.product_id {
            let product = self
                .products
                .find(actor.company_id(), &[product_id])
                .await?
                .into_iter()
                .find(|p| p.id == product_id)
                .ok_or(UseCaseError::NotFound("product"))?;
            if !product.measured_in_kilograms {
                return Err(rules::product_not_in_kilograms().into());
            }
        }
        let before = snapshot(&alias);
        if let Some(product_id) = request.product_id {
            alias.link(product_id);
        }

        let action = ActionPerformed::new(
            actor,
            "weighing.product_alias.update",
            "product_alias",
            alias.id(),
        )
        .before(before)
        .after(snapshot(&alias));
        if !self
            .alias_repository
            .update_product(&alias, &action)
            .await?
        {
            return Err(UseCaseError::NotFound("product_alias"));
        }

        Ok(UpdateProductAliasResponse { data: alias })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::FakePorts;
    use crate::application::repositories::fakes::FakeWeighing;
    use crate::application::usecases::support::{
        is_forbidden, not_found, owner, restricted, rule_code,
    };
    use crate::application::usecases::ticket::register::RegisterTicketUseCase;
    use crate::application::usecases::ticket::register::tests::request;
    use crate::enterprise::entities::scale::tests::scale;

    async fn alias(fake: &Arc<FakeWeighing>, company: Uuid) -> ProductAlias {
        let scale = fake.add_scale(scale(company));
        RegisterTicketUseCase::new(fake.clone())
            .handle(&owner(company), request(scale.id(), "1"))
            .await
            .unwrap();
        fake.product_aliases()[0].clone()
    }

    #[tokio::test]
    async fn links_to_a_product_in_kilograms_and_unlinks() {
        let (fake, ports) = (FakeWeighing::new(), FakePorts::new());
        let company = Uuid::now_v7();
        let alias = alias(&fake, company).await;
        let product = Uuid::now_v7();
        ports.add_product(company, product, true);
        let usecase = UpdateProductAliasUseCase::new(fake.clone(), ports);
        let actor = restricted(company, &["product_alias:update"]);

        let linked = usecase
            .handle(
                &actor,
                UpdateProductAliasRequest {
                    id: alias.id(),
                    product_id: Some(Some(product)),
                },
            )
            .await
            .unwrap()
            .data;
        let unchanged = usecase
            .handle(
                &actor,
                UpdateProductAliasRequest {
                    id: alias.id(),
                    product_id: None,
                },
            )
            .await
            .unwrap()
            .data;
        let unlinked = usecase
            .handle(
                &actor,
                UpdateProductAliasRequest {
                    id: alias.id(),
                    product_id: Some(None),
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(linked.product_id(), Some(product));
        assert_eq!(unchanged.product_id(), Some(product));
        assert_eq!(unlinked.product_id(), None);
        assert_eq!(
            fake.actions().last().unwrap().action,
            "weighing.product_alias.update"
        );
    }

    #[tokio::test]
    async fn rejects_an_unknown_product_one_not_in_kilograms_and_a_missing_permission() {
        let (fake, ports) = (FakeWeighing::new(), FakePorts::new());
        let company = Uuid::now_v7();
        let alias = alias(&fake, company).await;
        let liters = Uuid::now_v7();
        ports.add_product(company, liters, false);
        let usecase = UpdateProductAliasUseCase::new(fake.clone(), ports);
        let request = |product_id| UpdateProductAliasRequest {
            id: alias.id(),
            product_id,
        };

        let unknown = usecase
            .handle(&owner(company), request(Some(Some(Uuid::now_v7()))))
            .await;
        let not_kg = usecase
            .handle(&owner(company), request(Some(Some(liters))))
            .await;
        let forbidden = usecase
            .handle(&restricted(company, &["product_alias:read"]), request(None))
            .await;

        assert_eq!(not_found(&unknown), Some("product"));
        assert_eq!(rule_code(&not_kg), Some("product_not_in_kilograms"));
        assert!(is_forbidden(&forbidden));
        assert_eq!(fake.actions().len(), 1);
    }
}
