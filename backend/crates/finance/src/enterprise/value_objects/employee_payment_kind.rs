#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum EmployeePaymentKind {
    Salary,
    DailyWage,
    Advance,
    Overtime,
    Vacation,
    ThirteenthSalary,
    Termination,
    Bonus,
    Other,
}

text_enum!(EmployeePaymentKind, "kind", "Tipo de pagamento inválido.", {
    Salary => "salary",
    DailyWage => "daily_wage",
    Advance => "advance",
    Overtime => "overtime",
    Vacation => "vacation",
    ThirteenthSalary => "thirteenth_salary",
    Termination => "termination",
    Bonus => "bonus",
    Other => "other",
});

impl EmployeePaymentKind {
    pub const EVERY: [EmployeePaymentKind; 9] = [
        EmployeePaymentKind::Salary,
        EmployeePaymentKind::DailyWage,
        EmployeePaymentKind::Advance,
        EmployeePaymentKind::Overtime,
        EmployeePaymentKind::Vacation,
        EmployeePaymentKind::ThirteenthSalary,
        EmployeePaymentKind::Termination,
        EmployeePaymentKind::Bonus,
        EmployeePaymentKind::Other,
    ];

    pub fn payable_label(&self) -> &'static str {
        match self {
            EmployeePaymentKind::Salary => "Salário",
            EmployeePaymentKind::DailyWage => "Diárias",
            EmployeePaymentKind::Advance => "Adiantamento",
            EmployeePaymentKind::Overtime => "Hora extra",
            EmployeePaymentKind::Vacation => "Férias",
            EmployeePaymentKind::ThirteenthSalary => "13º salário",
            EmployeePaymentKind::Termination => "Rescisão",
            EmployeePaymentKind::Bonus => "Prêmio",
            EmployeePaymentKind::Other => "Pagamento",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(EmployeePaymentKind);

    #[test]
    fn every_lists_each_kind_once() {
        assert_eq!(
            EmployeePaymentKind::EVERY.as_slice(),
            EmployeePaymentKind::ALL
        );
    }

    #[test]
    fn the_payable_names_each_kind_as_the_user_decided() {
        assert_eq!(
            EmployeePaymentKind::EVERY.map(|kind| kind.payable_label()),
            [
                "Salário",
                "Diárias",
                "Adiantamento",
                "Hora extra",
                "Férias",
                "13º salário",
                "Rescisão",
                "Prêmio",
                "Pagamento",
            ]
        );
    }
}
