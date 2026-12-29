#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaymentMeans {
    Cash,
    Check,
    BankSlip,
    Deposit,
    DynamicPix,
    BankTransfer,
    StaticPix,
    NoPayment,
}

text_enum!(PaymentMeans, "payment_means", "Escolha o meio de pagamento das parcelas.", {
    Cash => "01",
    Check => "02",
    BankSlip => "15",
    Deposit => "16",
    DynamicPix => "17",
    BankTransfer => "18",
    StaticPix => "20",
    NoPayment => "90",
});

impl PaymentMeans {
    pub fn paid(self, total: i64) -> i64 {
        match self {
            Self::NoPayment => 0,
            _ => total,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_its_codes_and_refuses_the_ones_that_need_more_data() {
        for means in PaymentMeans::ALL {
            assert_eq!(means.as_str().parse::<PaymentMeans>().unwrap(), *means);
        }
        for code in ["", "1", "03", "04", "99", "boleto"] {
            assert!(code.parse::<PaymentMeans>().is_err(), "{code}");
        }
    }

    #[test]
    fn only_a_note_without_payment_pays_nothing() {
        assert_eq!(PaymentMeans::NoPayment.paid(6_500_000), 0);
        assert_eq!(PaymentMeans::BankSlip.paid(6_500_000), 6_500_000);
    }
}
