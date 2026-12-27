#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ShortfallDebtor {
    /// The producer of a purchase contract, or the principal buyer of a sale contract.
    Partner,
    /// Only in a sale contract.
    Company,
}

text_enum!(ShortfallDebtor, "shortfall_owed_by", "Quem deve a diferença é inválido.", {
    Partner => "partner",
    Company => "company",
});

/// What was charged when a contract was closed short (#148), kept as it was at the closing. Only
/// read: nothing charges yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContractShortfall {
    pub owed_by: ShortfallDebtor,
    /// Grams that were missing.
    pub quantity: i64,
    /// Cents per saca; `None` in a contract without a price.
    pub contract_price: Option<i64>,
    /// The lousa of the closing, in cents per saca; `None` when there was none.
    pub board_price: Option<i64>,
    /// Cents; `None` when nothing was suggested.
    pub suggested_amount: Option<i64>,
    /// Cents charged.
    pub amount: i64,
}

impl ContractShortfall {
    /// Every value above 0, and a suggestion only from the two prices.
    pub fn is_consistent(&self) -> bool {
        let values = [
            Some(self.quantity),
            self.contract_price,
            self.board_price,
            self.suggested_amount,
            Some(self.amount),
        ];
        values.into_iter().flatten().all(|value| value > 0)
            && (self.suggested_amount.is_none()
                || (self.contract_price.is_some() && self.board_price.is_some()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(ShortfallDebtor);
}
