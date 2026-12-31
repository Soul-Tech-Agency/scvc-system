use uuid::Uuid;

/// What a purchase buys from: one producer's grain of a product and harvest (`None`: without one).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProducerGrain {
    pub company_id: Uuid,
    pub producer_id: Uuid,
    pub product_id: Uuid,
    pub harvest_id: Option<Uuid>,
}
