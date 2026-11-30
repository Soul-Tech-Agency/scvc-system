#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BillingBasis {
    #[default]
    NetBeforeDiscounts,
    FinalAfterDiscounts,
}

text_enum!(BillingBasis, "billing_basis", "Base de cobrança inválida.", {
    NetBeforeDiscounts => "net_before_discounts",
    FinalAfterDiscounts => "final_after_discounts",
});

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(BillingBasis);

    #[test]
    fn the_net_weight_is_the_default() {
        assert_eq!(BillingBasis::default(), BillingBasis::NetBeforeDiscounts);
    }
}
