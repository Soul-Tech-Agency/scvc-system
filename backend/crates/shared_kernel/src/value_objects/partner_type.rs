use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "http", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum PartnerType {
    Customer,
    Producer,
    Carrier,
    GrainMerchant,
    Driver,
    Broker,
    Employee,
    Supplier,
}

text_enum!(PartnerType, "partner_type", "Tipo de parceiro inválido.", {
    Customer => "customer",
    Producer => "producer",
    Carrier => "carrier",
    GrainMerchant => "grain_merchant",
    Driver => "driver",
    Broker => "broker",
    Employee => "employee",
    Supplier => "supplier",
});

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(PartnerType);
}
