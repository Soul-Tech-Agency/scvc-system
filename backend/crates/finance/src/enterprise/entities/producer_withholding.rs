use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProducerWithholding {
    company_id: Uuid,
    producer_id: Uuid,
    tax_id: Uuid,
    withheld: bool,
}

impl ProducerWithholding {
    pub fn new(company_id: Uuid, producer_id: Uuid, tax_id: Uuid, withheld: bool) -> Self {
        Self {
            company_id,
            producer_id,
            tax_id,
            withheld,
        }
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn producer_id(&self) -> Uuid {
        self.producer_id
    }

    pub fn tax_id(&self) -> Uuid {
        self.tax_id
    }

    pub fn withheld(&self) -> bool {
        self.withheld
    }
}
