use shared_kernel::DomainError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Pricing {
    Fixed(i64),
    ToBeFixed,
    /// The lousa in effect at each sale, plus the contract's `premium`: only a sale contract by
    /// value (#149), which `Contract` checks.
    BoardPrice,
}

const BOARD_PRICE: &str = "board_price";

impl Pricing {
    pub fn new(kind: &str, price_per_sack: Option<i64>) -> Result<Self, DomainError> {
        match (kind, price_per_sack) {
            ("fixed", Some(price)) if price > 0 => Ok(Pricing::Fixed(price)),
            ("fixed", _) => Err(DomainError::Invalid {
                field: "price_per_sack",
                message: "Informe o preço por saca, maior que zero.".to_string(),
            }),
            ("to_be_fixed", None) => Ok(Pricing::ToBeFixed),
            ("to_be_fixed", Some(_)) => Err(DomainError::Invalid {
                field: "price_per_sack",
                message: "Um contrato a fixar não tem preço por saca.".to_string(),
            }),
            (BOARD_PRICE, None) => Ok(Pricing::BoardPrice),
            _ => Err(DomainError::Invalid {
                field: "pricing",
                message: "Forma de preço inválida.".to_string(),
            }),
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Pricing::Fixed(_) => "fixed",
            Pricing::ToBeFixed => "to_be_fixed",
            Pricing::BoardPrice => BOARD_PRICE,
        }
    }

    pub fn price_per_sack(&self) -> Option<i64> {
        match self {
            Pricing::Fixed(price) => Some(*price),
            Pricing::ToBeFixed | Pricing::BoardPrice => None,
        }
    }

    pub fn is_to_be_fixed(&self) -> bool {
        matches!(self, Pricing::ToBeFixed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fixed_pricing_needs_a_positive_price() {
        assert_eq!(
            Pricing::new("fixed", Some(6_000)).unwrap(),
            Pricing::Fixed(6_000)
        );
        for price in [None, Some(0), Some(-1)] {
            assert!(matches!(
                Pricing::new("fixed", price),
                Err(DomainError::Invalid {
                    field: "price_per_sack",
                    ..
                })
            ));
        }
    }

    #[test]
    fn a_pricing_to_be_fixed_has_no_price() {
        assert_eq!(
            Pricing::new("to_be_fixed", None).unwrap(),
            Pricing::ToBeFixed
        );
        assert!(Pricing::new("to_be_fixed", Some(6_000)).is_err());
        assert!(matches!(
            Pricing::new("a_fixar", None),
            Err(DomainError::Invalid {
                field: "pricing",
                ..
            })
        ));
    }

    #[test]
    fn the_board_price_has_no_price_of_its_own() {
        assert_eq!(
            Pricing::new("board_price", None).unwrap(),
            Pricing::BoardPrice
        );
        assert_eq!(Pricing::BoardPrice.as_str(), "board_price");
        assert_eq!(Pricing::BoardPrice.price_per_sack(), None);
        assert!(!Pricing::BoardPrice.is_to_be_fixed());
        assert!(matches!(
            Pricing::new("board_price", Some(6_000)),
            Err(DomainError::Invalid {
                field: "pricing",
                ..
            })
        ));
    }

    #[test]
    fn the_stored_text_and_price_come_back() {
        assert_eq!(Pricing::Fixed(6_000).as_str(), "fixed");
        assert_eq!(Pricing::Fixed(6_000).price_per_sack(), Some(6_000));
        assert_eq!(Pricing::ToBeFixed.as_str(), "to_be_fixed");
        assert_eq!(Pricing::ToBeFixed.price_per_sack(), None);
    }
}
