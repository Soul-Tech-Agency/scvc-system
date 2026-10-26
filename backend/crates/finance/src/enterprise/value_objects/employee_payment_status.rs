#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EmployeePaymentStatus {
    Registered,
    Canceled,
}

text_enum!(EmployeePaymentStatus, "status", "Situação inválida.", {
    Registered => "registered",
    Canceled => "canceled",
});

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(EmployeePaymentStatus);
}
