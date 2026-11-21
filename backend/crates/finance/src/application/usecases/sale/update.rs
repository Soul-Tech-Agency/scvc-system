use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::FinancePorts;
use crate::application::repositories::{
    CategoryRepository, Changes, OperationWriter, SaleRepository, TitleChange, Write,
};
use crate::application::usecases::operations::sale_title;
use crate::application::usecases::{accepted, product_name, snapshot, subjects, system_category};
use crate::enterprise::entities::Sale;
use crate::enterprise::value_objects::rules::sale_not_pending;
use crate::enterprise::value_objects::{CommercialStatus, SystemCategory};

pub(crate) struct UpdateSaleRequest {
    pub(crate) id: Uuid,
    pub(crate) buyer_id: Option<Option<Uuid>>,
    pub(crate) price_per_sack: Option<Option<i64>>,
}

pub(crate) struct UpdateSaleResponse {
    pub(crate) data: Sale,
}

pub(crate) struct UpdateSaleUseCase {
    sales: Arc<dyn SaleRepository>,
    writer: Arc<dyn OperationWriter>,
    categories: Arc<dyn CategoryRepository>,
    ports: FinancePorts,
}

impl UpdateSaleUseCase {
    pub(crate) fn new(
        sales: Arc<dyn SaleRepository>,
        writer: Arc<dyn OperationWriter>,
        categories: Arc<dyn CategoryRepository>,
        ports: FinancePorts,
    ) -> Self {
        Self {
            sales,
            writer,
            categories,
            ports,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: UpdateSaleRequest,
    ) -> Result<UpdateSaleResponse, UseCaseError> {
        actor.require("sale:update")?;

        let company_id = actor.company_id();
        let mut sale = self
            .sales
            .find(company_id, request.id)
            .await?
            .ok_or(UseCaseError::NotFound("sale"))?;
        if sale.status() != CommercialStatus::Pending {
            return Err(sale_not_pending().into());
        }
        if let Some(Some(buyer_id)) = request.buyer_id
            && !self.ports.partners.exists(company_id, buyer_id).await?
        {
            return Err(UseCaseError::NotFound("partner"));
        }
        let before = snapshot::sale(&sale);
        let previous_buyer = sale.buyer_id();
        sale.update(request.buyer_id, request.price_per_sack)?;
        let title = if sale.status() == CommercialStatus::Priced {
            let name =
                product_name(self.ports.products.as_ref(), company_id, sale.product_id()).await?;
            let category_id =
                system_category(self.categories.as_ref(), actor, SystemCategory::GrainSale).await?;
            sale_title(&sale, &name, category_id, Utc::now())?
        } else {
            None
        };

        let action = ActionPerformed::new(actor, "finance.sale.update", "sale", sale.id())
            .before(before)
            .after(snapshot::sale(&sale))
            .subject_ids(subjects([previous_buyer, sale.buyer_id()]));
        accepted(
            self.writer
                .commit(Changes {
                    sales: vec![Write::Update(sale.clone(), CommercialStatus::Pending)],
                    titles: title.into_iter().map(TitleChange::Insert).collect(),
                    actions: vec![action],
                    ..Changes::default()
                })
                .await?,
        )?;

        Ok(UpdateSaleResponse { data: sale })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::FakePorts;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::support::{is_not_found, owner, rule_code};
    use crate::enterprise::entities::sale::tests::sale;
    use crate::enterprise::value_objects::{SaleSource, TitleOrigin};

    #[tokio::test]
    async fn a_buyer_and_a_price_price_the_sale_and_generate_its_receivable() {
        let fake = FakeFinance::new();
        let ports = FakePorts::new();
        let company_id = Uuid::now_v7();
        let buyer = ports.add_partner(company_id);
        let sold = sale(company_id, SaleSource::Exit, None);
        fake.add_sale(sold.clone());
        let usecase =
            UpdateSaleUseCase::new(fake.clone(), fake.clone(), fake.clone(), ports.ports());

        let unknown = usecase
            .handle(
                &owner(company_id),
                UpdateSaleRequest {
                    id: sold.id(),
                    buyer_id: Some(Some(Uuid::now_v7())),
                    price_per_sack: None,
                },
            )
            .await;
        let half = usecase
            .handle(
                &owner(company_id),
                UpdateSaleRequest {
                    id: sold.id(),
                    buyer_id: None,
                    price_per_sack: Some(Some(7_000)),
                },
            )
            .await
            .unwrap();
        let priced = usecase
            .handle(
                &owner(company_id),
                UpdateSaleRequest {
                    id: sold.id(),
                    buyer_id: Some(Some(buyer)),
                    price_per_sack: None,
                },
            )
            .await
            .unwrap();
        let again = usecase
            .handle(
                &owner(company_id),
                UpdateSaleRequest {
                    id: sold.id(),
                    buyer_id: None,
                    price_per_sack: Some(None),
                },
            )
            .await;

        assert!(is_not_found(&unknown));
        assert_eq!(half.data.status(), CommercialStatus::Pending);
        assert_eq!(priced.data.status(), CommercialStatus::Priced);
        let title = fake.title_of(TitleOrigin::Sale(sold.id())).unwrap();
        assert_eq!((title.amount(), title.partner_id()), (700_000, buyer));
        assert!(title.description().starts_with("Venda de grão em"));
        assert_eq!(rule_code(&again), Some("sale_not_pending"));
    }

    #[tokio::test]
    async fn a_new_buyer_audits_the_old_and_the_new_one() {
        let fake = FakeFinance::new();
        let ports = FakePorts::new();
        let company_id = Uuid::now_v7();
        let (old, new) = (ports.add_partner(company_id), ports.add_partner(company_id));
        let sold = sale(company_id, SaleSource::Exit, Some(old));
        fake.add_sale(sold.clone());
        let usecase =
            UpdateSaleUseCase::new(fake.clone(), fake.clone(), fake.clone(), ports.ports());
        let change = |buyer_id| UpdateSaleRequest {
            id: sold.id(),
            buyer_id: Some(buyer_id),
            price_per_sack: None,
        };

        usecase
            .handle(&owner(company_id), change(Some(new)))
            .await
            .unwrap();
        usecase
            .handle(&owner(company_id), change(None))
            .await
            .unwrap();

        let subjects: Vec<Vec<Uuid>> = fake
            .actions()
            .into_iter()
            .filter(|a| a.action == "finance.sale.update")
            .map(|a| a.subject_ids)
            .collect();
        assert_eq!(subjects, vec![vec![old, new], vec![new]]);
    }
}
