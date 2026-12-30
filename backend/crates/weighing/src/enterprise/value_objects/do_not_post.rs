use chrono::{DateTime, Utc};
use uuid::Uuid;

/// The exit typed by hand that covers a ticket marked "Não lançar" (#150).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoveringExitKind {
    Movement,
    ManualTicket,
}

text_enum!(CoveringExitKind, "covered_by", "Tipo de saída inválido.", {
    Movement => "movement",
    ManualTicket => "manual_ticket",
});

/// The mark "Não lançar": which exit covers the ticket, who chose it and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoNotPost {
    pub at: DateTime<Utc>,
    pub user_id: Uuid,
    pub reason: String,
    pub covered_by: CoveringExitKind,
    pub covered_by_id: Uuid,
    /// What the exit still had free when it was chosen; the ticket's difference
    /// is computed against it.
    pub covered_quantity_grams: Option<i64>,
}

/// A weight as people read it: "29.500,00", with a third decimal only when the
/// weight has grams that need it.
pub fn kilograms_text(grams: i64) -> String {
    let grams = grams.unsigned_abs();
    let digits = (grams / 1000).to_string();
    let mut whole = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            whole.push('.');
        }
        whole.push(digit);
    }
    let rest = grams % 1000;
    if rest.is_multiple_of(10) {
        format!("{whole},{:02}", rest / 10)
    } else {
        format!("{whole},{rest:03}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_weight_reads_with_a_dot_per_thousand_and_a_comma() {
        assert_eq!(
            [500_000, -29_500_000, 1_234_567_890, 5, 0].map(kilograms_text),
            ["500,00", "29.500,00", "1.234.567,89", "0,005", "0,00"]
        );
    }

    #[test]
    fn reads_only_the_two_kinds_of_exit() {
        for kind in CoveringExitKind::ALL {
            assert_eq!(kind.as_str().parse::<CoveringExitKind>().unwrap(), *kind);
        }
        assert!("transfer".parse::<CoveringExitKind>().is_err());
    }
}
