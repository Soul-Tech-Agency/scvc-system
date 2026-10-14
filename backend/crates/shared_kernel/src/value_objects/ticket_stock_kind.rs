use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "http", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum TicketStockKind {
    Entry,
    Exit,
}

text_enum!(TicketStockKind, "ticket_stock_kind", "Tipo de lançamento no estoque inválido.", {
    Entry => "entry",
    Exit => "exit",
});

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(TicketStockKind);
}
