use shared_kernel::DomainError;

/// No ticket is deleted for good by a person: only the company purge deletes them.
pub fn refuse_purge() -> DomainError {
    DomainError::Rule {
        code: "ticket_never_purged",
        message: "Um ticket não é apagado de vez. Use Remover: ele sai das listas e continua guardado com o motivo."
            .to_string(),
    }
}
