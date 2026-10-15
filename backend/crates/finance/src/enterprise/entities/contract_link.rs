use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractLink {
    id: Uuid,
    company_id: Uuid,
    sale_contract_id: Uuid,
    purchase_contract_id: Uuid,
    quantity: i64,
    created_at: DateTime<Utc>,
}

pub struct ContractLinkRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub sale_contract_id: Uuid,
    pub purchase_contract_id: Uuid,
    pub quantity: i64,
    pub created_at: DateTime<Utc>,
}

fn check_quantity(quantity: i64) -> Result<(), DomainError> {
    if quantity <= 0 {
        return Err(DomainError::Invalid {
            field: "quantity",
            message: "A quantidade deve ser maior que zero.".to_string(),
        });
    }
    Ok(())
}

impl ContractLink {
    pub fn new(
        company_id: Uuid,
        sale_contract_id: Uuid,
        purchase_contract_id: Uuid,
        quantity: i64,
    ) -> Result<Self, DomainError> {
        check_quantity(quantity)?;
        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            sale_contract_id,
            purchase_contract_id,
            quantity,
            created_at: Utc::now(),
        })
    }

    pub fn restore(record: ContractLinkRecord) -> Result<Self, DomainError> {
        check_quantity(record.quantity)?;
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            sale_contract_id: record.sale_contract_id,
            purchase_contract_id: record.purchase_contract_id,
            quantity: record.quantity,
            created_at: record.created_at,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn sale_contract_id(&self) -> Uuid {
        self.sale_contract_id
    }

    pub fn purchase_contract_id(&self) -> Uuid {
        self.purchase_contract_id
    }

    pub fn quantity(&self) -> i64 {
        self.quantity
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn other_side(&self, contract_id: Uuid) -> Uuid {
        if self.sale_contract_id == contract_id {
            self.purchase_contract_id
        } else {
            self.sale_contract_id
        }
    }

    pub fn touches(&self, contract_id: Uuid) -> bool {
        self.sale_contract_id == contract_id || self.purchase_contract_id == contract_id
    }

    pub fn set_quantity(&mut self, quantity: i64) -> Result<(), DomainError> {
        check_quantity(quantity)?;
        self.quantity = quantity;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_has_a_positive_quantity_and_knows_both_sides() {
        let sale = Uuid::now_v7();
        let purchase = Uuid::now_v7();
        let mut link = ContractLink::new(Uuid::now_v7(), sale, purchase, 30_000_000).unwrap();

        assert_eq!(link.other_side(sale), purchase);
        assert_eq!(link.other_side(purchase), sale);
        assert!(link.touches(sale) && link.touches(purchase));
        assert!(!link.touches(Uuid::now_v7()));
        assert!(matches!(
            link.set_quantity(0),
            Err(DomainError::Invalid {
                field: "quantity",
                ..
            })
        ));
        assert!(ContractLink::new(Uuid::now_v7(), sale, purchase, -1).is_err());
    }
}
