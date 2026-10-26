#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ClosingStatus {
    Closed,
    Reopened,
}

text_enum!(ClosingStatus, "status", "Situação inválida: use closed ou reopened.", {
    Closed => "closed",
    Reopened => "reopened",
});

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(ClosingStatus);
}
