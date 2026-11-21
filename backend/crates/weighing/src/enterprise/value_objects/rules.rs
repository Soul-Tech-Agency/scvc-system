use shared_kernel::DomainError;

pub(crate) fn invalid_responsible() -> DomainError {
    DomainError::rule(
        "invalid_responsible",
        "O responsável precisa ser membro da empresa com acesso aos tickets.",
    )
}

pub(crate) fn scale_has_tickets() -> DomainError {
    DomainError::rule(
        "scale_has_tickets",
        "A balança tem tickets e não pode ser apagada.",
    )
}

pub(crate) fn scale_name_in_use() -> DomainError {
    DomainError::rule("name_in_use", "Já existe uma balança com este nome.")
}

pub(crate) fn ticket_not_repostable() -> DomainError {
    DomainError::rule(
        "ticket_not_repostable",
        "Só é possível relançar um ticket rejeitado ou desfeito.",
    )
}

pub(crate) fn ticket_not_posted() -> DomainError {
    DomainError::rule(
        "ticket_not_posted",
        "Só é possível desfazer um ticket lançado no estoque.",
    )
}

pub(crate) fn ticket_in_stock() -> DomainError {
    DomainError::rule(
        "ticket_in_stock",
        "Desfaça o lançamento do ticket no estoque antes de excluí-lo.",
    )
}

pub(crate) fn product_not_in_kilograms() -> DomainError {
    DomainError::rule(
        "product_not_in_kilograms",
        "O produto precisa ser medido em quilos.",
    )
}

pub(crate) const TICKET_CONFLICT: &str = "ticket_conflict";
pub(crate) const TICKET_CONFLICT_MESSAGE: &str = "Este ticket já foi enviado com outros dados.";
