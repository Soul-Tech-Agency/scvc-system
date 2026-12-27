use async_trait::async_trait;
use finance::{
    ContractForPrint, ContractPrintCommission, ContractPrintKind, ContractPrintModality,
    ContractPrintPricing,
};
use printable_forms::{
    Brokerage, Commission, ContractKind, ContractPrint, PaymentModality, Pricing,
};
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

pub struct FinanceContractPrintSource {
    pool: PgPool,
}

impl FinanceContractPrintSource {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

pub(crate) fn contract_kind(kind: ContractPrintKind) -> ContractKind {
    match kind {
        ContractPrintKind::Purchase => ContractKind::Purchase,
        ContractPrintKind::Sale => ContractKind::Sale,
    }
}

fn pricing(pricing: ContractPrintPricing) -> Pricing {
    match pricing {
        ContractPrintPricing::Fixed { price_per_sack } => Pricing::Fixed { price_per_sack },
        ContractPrintPricing::ToBeFixed => Pricing::ToBeFixed,
        ContractPrintPricing::BoardPrice => Pricing::BoardPrice,
    }
}

fn payment_modality(modality: ContractPrintModality) -> PaymentModality {
    match modality {
        ContractPrintModality::Term => PaymentModality::Term,
        ContractPrintModality::OnFixation => PaymentModality::OnFixation,
        ContractPrintModality::OnDelivery => PaymentModality::OnDelivery,
    }
}

fn commission(commission: ContractPrintCommission) -> Commission {
    match commission {
        ContractPrintCommission::PerSack { cents } => Commission::PerSack { cents },
        ContractPrintCommission::Percentage { hundredths } => Commission::Percentage { hundredths },
        ContractPrintCommission::Fixed { cents } => Commission::Fixed { cents },
    }
}

impl FinanceContractPrintSource {
    async fn names(
        &self,
        company_id: Uuid,
        contract: &ContractForPrint,
    ) -> Result<(Option<String>, Option<String>, Option<String>), UseCaseError> {
        let product_name = inventory::find_products(&self.pool, company_id, &[contract.product_id])
            .await?
            .into_iter()
            .find(|product| product.id == contract.product_id)
            .map(|product| product.name);
        let harvest_name = inventory::find_harvests(&self.pool, company_id, &[contract.harvest_id])
            .await?
            .into_iter()
            .find(|harvest| harvest.id == contract.harvest_id)
            .map(|harvest| harvest.name);
        let broker_name = match &contract.brokerage {
            Some(brokerage) => {
                party::find_partners_for_print(&self.pool, company_id, &[brokerage.broker_id])
                    .await?
                    .into_iter()
                    .find(|partner| partner.id == brokerage.broker_id)
                    .map(|partner| partner.name)
            }
            None => None,
        };
        Ok((product_name, harvest_name, broker_name))
    }
}

#[async_trait]
impl printable_forms::ContractPrintSource for FinanceContractPrintSource {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ContractPrint>, UseCaseError> {
        let Some(contract) = finance::find_contract_for_print(&self.pool, company_id, id).await?
        else {
            return Ok(None);
        };
        let (product_name, harvest_name, broker_name) = self.names(company_id, &contract).await?;
        Ok(Some(ContractPrint {
            id: contract.id,
            kind: contract_kind(contract.kind),
            number: contract.number,
            partner_id: contract.partner_id,
            product_name,
            harvest_name,
            quantity_grams: contract.quantity_grams,
            pricing: pricing(contract.pricing),
            premium_per_sack: contract.premium_per_sack,
            total_value: contract.total_value,
            payment_modality: payment_modality(contract.payment_modality),
            payment_term_days: contract.payment_term_days,
            payment_due_on: contract.payment_due_on,
            delivery_from: contract.delivery_from,
            delivery_until: contract.delivery_until,
            notes: contract.notes,
            brokerage: contract.brokerage.map(|brokerage| Brokerage {
                broker_id: Some(brokerage.broker_id),
                broker_name,
                commission: commission(brokerage.commission),
            }),
            created_at: contract.created_at,
            closed: contract.closed,
            removed: contract.removed,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_every_kind_pricing_modality_and_commission_one_to_one() {
        assert_eq!(
            contract_kind(ContractPrintKind::Purchase),
            ContractKind::Purchase
        );
        assert_eq!(contract_kind(ContractPrintKind::Sale), ContractKind::Sale);
        assert_eq!(
            pricing(ContractPrintPricing::Fixed {
                price_per_sack: 12_000
            }),
            Pricing::Fixed {
                price_per_sack: 12_000
            }
        );
        assert_eq!(pricing(ContractPrintPricing::ToBeFixed), Pricing::ToBeFixed);
        assert_eq!(
            pricing(ContractPrintPricing::BoardPrice),
            Pricing::BoardPrice
        );
        assert_eq!(
            payment_modality(ContractPrintModality::Term),
            PaymentModality::Term
        );
        assert_eq!(
            payment_modality(ContractPrintModality::OnFixation),
            PaymentModality::OnFixation
        );
        assert_eq!(
            payment_modality(ContractPrintModality::OnDelivery),
            PaymentModality::OnDelivery
        );
        assert_eq!(
            commission(ContractPrintCommission::PerSack { cents: 10 }),
            Commission::PerSack { cents: 10 }
        );
        assert_eq!(
            commission(ContractPrintCommission::Percentage { hundredths: 50 }),
            Commission::Percentage { hundredths: 50 }
        );
        assert_eq!(
            commission(ContractPrintCommission::Fixed { cents: 50_000 }),
            Commission::Fixed { cents: 50_000 }
        );
    }
}
