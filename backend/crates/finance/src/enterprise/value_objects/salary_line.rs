//! What the accountant adds to or takes off a month's automatic salary (FOL F3, FOL-23). The
//! amount or the rate is always typed: no rate or tax comes with the system. A line that repeats
//! every month (FOL F5) may be a rate of the gross salary.

use shared_kernel::DomainError;

use super::text::{NAME, NOTES};
use super::withholding_rate::WithholdingRate;

pub const MAX_SALARY_LINES: usize = 30;
pub const DEDUCTIONS_EXCEED: &str = "salary_deductions_exceed";
const MAX_LINE_AMOUNT: i64 = 10_000_000_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SalaryLineKind {
    Add,
    Deduct,
}

impl SalaryLineKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Deduct => "deduct",
        }
    }

    pub fn parse(text: &str) -> Result<Self, DomainError> {
        match text {
            "add" => Ok(Self::Add),
            "deduct" => Ok(Self::Deduct),
            _ => Err(DomainError::Invalid {
                field: "kind",
                message: "Escolha se a linha soma ou desconta.".to_string(),
            }),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SalaryLine {
    name: String,
    kind: SalaryLineKind,
    amount: i64,
    notes: Option<String>,
    repeating: bool,
    rate: Option<WithholdingRate>,
}

impl SalaryLine {
    pub fn new(
        name: &str,
        kind: SalaryLineKind,
        amount: i64,
        notes: Option<&str>,
    ) -> Result<Self, DomainError> {
        if !(1..=MAX_LINE_AMOUNT).contains(&amount) {
            return Err(DomainError::Invalid {
                field: "amount",
                message: "Informe um valor maior que zero e de até R$ 100 bilhões.".to_string(),
            });
        }
        Ok(Self {
            name: NAME.required(name)?,
            kind,
            amount,
            notes: NOTES.optional(notes)?,
            repeating: false,
            rate: None,
        })
    }

    /// Reads a saved line, also one whose remark a newer version wrote.
    pub fn restore(
        name: &str,
        kind: SalaryLineKind,
        amount: i64,
        notes: Option<&str>,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            notes: NOTES.stored(notes)?,
            ..Self::new(name, kind, amount, None)?
        })
    }

    /// The same line, as one that came from the employee's repeating lines.
    pub fn repeated(self) -> Self {
        Self {
            repeating: true,
            ..self
        }
    }

    /// A repeating line that is a rate of `gross`, half up to the cent.
    pub fn of_rate(
        name: &str,
        kind: SalaryLineKind,
        rate: WithholdingRate,
        gross: i64,
        notes: Option<&str>,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            name: NAME.required(name)?,
            kind,
            amount: rate.amount_of(gross)?,
            notes: NOTES.stored(notes)?,
            repeating: true,
            rate: Some(rate),
        })
    }

    pub fn for_gross(&self, gross: i64) -> Result<Self, DomainError> {
        let mut line = self.clone();
        if let Some(rate) = self.rate {
            line.amount = rate.amount_of(gross)?;
        }
        Ok(line)
    }

    pub fn is_repeating(&self) -> bool {
        self.repeating
    }

    pub fn rate(&self) -> Option<WithholdingRate> {
        self.rate
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn kind(&self) -> SalaryLineKind {
        self.kind
    }

    pub fn amount(&self) -> i64 {
        self.amount
    }

    pub fn notes(&self) -> Option<&str> {
        self.notes.as_deref()
    }

    /// The amount with its sign on what there is to pay.
    pub fn signed(&self) -> i64 {
        match self.kind {
            SalaryLineKind::Add => self.amount,
            SalaryLineKind::Deduct => -self.amount,
        }
    }
}

/// The deductions leave less than one cent: `excess` is what passes.
pub fn deductions_exceed(excess: i64) -> DomainError {
    DomainError::Rule {
        code: DEDUCTIONS_EXCEED,
        message: format!(
            "Os descontos passam em R$ {},{:02} do que há para pagar. Pelo menos R$ 0,01 precisa sobrar.",
            grouped(excess / 100),
            excess % 100
        ),
    }
}

fn grouped(whole: i64) -> String {
    let digits = whole.to_string();
    let mut text = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push('.');
        }
        text.push(digit);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_has_a_name_and_an_amount_above_zero() {
        let line = SalaryLine::new(" INSS ", SalaryLineKind::Deduct, 25_000, Some(" ")).unwrap();

        assert_eq!((line.name(), line.notes()), ("INSS", None));
        assert_eq!(line.signed(), -25_000);
        assert!(SalaryLine::new(" ", SalaryLineKind::Add, 1, None).is_err());
        assert!(SalaryLine::new("Bônus", SalaryLineKind::Add, 0, None).is_err());
        assert!(SalaryLine::new("Bônus", SalaryLineKind::Add, i64::MAX, None).is_err());
        assert!(SalaryLineKind::parse("tax").is_err());
    }

    #[test]
    fn the_refusal_says_by_how_much_it_passes() {
        assert_eq!(
            deductions_exceed(123_456).to_string(),
            "Os descontos passam em R$ 1.234,56 do que há para pagar. Pelo menos R$ 0,01 precisa sobrar."
        );
    }
}
