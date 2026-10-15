#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PaymentModality {
    Term,
    OnFixation,
    OnDelivery,
}

text_enum!(PaymentModality, "payment_modality", "Modalidade de pagamento inválida.", {
    Term => "term",
    OnFixation => "on_fixation",
    OnDelivery => "on_delivery",
});

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(PaymentModality);
}
