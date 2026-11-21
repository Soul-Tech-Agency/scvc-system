use shared_kernel::DomainError;

pub(crate) fn insufficient_stock() -> DomainError {
    DomainError::rule("insufficient_stock", "Saldo insuficiente.")
}

pub(crate) fn harvest_overlap() -> DomainError {
    DomainError::rule(
        "harvest_overlap",
        "Já existe uma safra desta cultura neste período.",
    )
}

pub(crate) fn harvest_has_stock() -> DomainError {
    DomainError::rule("harvest_has_stock", "A safra ainda tem saldo em estoque.")
}

pub(crate) fn harvest_in_use() -> DomainError {
    DomainError::rule(
        "harvest_in_use",
        "A safra já foi usada em movimentos e não pode ser apagada.",
    )
}

pub(crate) fn product_has_stock() -> DomainError {
    DomainError::rule("product_has_stock", "O produto ainda tem saldo em estoque.")
}

pub(crate) fn product_in_use() -> DomainError {
    DomainError::rule(
        "product_in_use",
        "O produto já foi usado em movimentos e não pode ser apagado.",
    )
}

pub(crate) fn movement_not_reversible() -> DomainError {
    DomainError::rule(
        "movement_not_reversible",
        "Este movimento não pode ser estornado.",
    )
}

pub(crate) fn companies_not_same_owner() -> DomainError {
    DomainError::rule(
        "companies_not_same_owner",
        "Só é possível transferir entre empresas do mesmo dono (mesmo CPF ou raiz de CNPJ).",
    )
}

pub(crate) fn product_name_in_use() -> DomainError {
    DomainError::rule("name_in_use", "Já existe um produto com este nome.")
}

pub(crate) fn harvest_name_in_use() -> DomainError {
    DomainError::rule("name_in_use", "Já existe uma safra com este nome.")
}
