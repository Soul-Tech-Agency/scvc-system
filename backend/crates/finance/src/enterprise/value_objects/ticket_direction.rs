#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TicketDirection {
    Inbound,
    Outbound,
}

text_enum!(TicketDirection, "direction", "Sentido do ticket inválido.", {
    Inbound => "inbound",
    Outbound => "outbound",
});

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(TicketDirection);
}
