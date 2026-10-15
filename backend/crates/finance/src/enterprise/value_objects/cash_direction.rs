#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CashDirection {
    In,
    Out,
}

text_enum!(CashDirection, "direction", "Direção inválida.", {
    In => "in",
    Out => "out",
});

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(CashDirection);
}
