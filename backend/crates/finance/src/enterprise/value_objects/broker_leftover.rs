/// What a paid broker still had to receive, when he left a contract and didn't keep all of it: given
/// up, or passed on to the next broker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrokerLeftover {
    Dropped,
    Passed,
}

text_enum!(BrokerLeftover, "leftover", "Destino inválido para o que faltava pagar ao corretor.", {
    Dropped => "dropped",
    Passed => "passed",
});

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(BrokerLeftover);
}
