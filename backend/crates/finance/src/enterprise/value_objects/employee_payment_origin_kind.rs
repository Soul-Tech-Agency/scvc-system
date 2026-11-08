#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EmployeePaymentOriginKind {
    Manual,
    ScheduledSalary,
}

text_enum!(EmployeePaymentOriginKind, "origin", "Origem inválida.", {
    Manual => "manual",
    ScheduledSalary => "scheduled_salary",
});

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(EmployeePaymentOriginKind);
}
