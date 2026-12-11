use shared_kernel::DomainError;
use uuid::Uuid;

pub const ALREADY_INVOICED: &str =
    "Esta venda já tem uma nota emitida em processamento ou autorizada.";
pub const BASIS_CONFLICT: &str = "Esta venda já tem nota em outra base. Uma venda tem notas só por ticket ou só por sacas: cancele a nota da outra base antes.";
pub const PART_ALREADY_INVOICED: &str =
    "Esta parte da venda já tem uma nota emitida em processamento ou autorizada.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum NoteBasis {
    #[default]
    Ticket,
    Sacas {
        contract_id: Option<Uuid>,
    },
}

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

fn rule(code: &'static str, message: &str) -> DomainError {
    DomainError::Rule {
        code,
        message: message.to_string(),
    }
}

impl NoteBasis {
    pub fn read(basis: Option<&str>, part: Option<Option<Uuid>>) -> Result<Self, DomainError> {
        match (basis.unwrap_or("ticket"), part) {
            ("ticket", None) => Ok(NoteBasis::Ticket),
            ("ticket", Some(_)) => Err(invalid(
                "part",
                "A parte da venda só vai na nota por sacas.",
            )),
            ("sacas", Some(contract_id)) => Ok(NoteBasis::Sacas { contract_id }),
            ("sacas", None) => Err(invalid(
                "part",
                "Escolha a parte da venda da nota por sacas.",
            )),
            _ => Err(invalid("basis", "Escolha a base da nota: ticket ou sacas.")),
        }
    }

    pub fn restore(basis: &str, part_contract_id: Option<Uuid>) -> Result<Self, DomainError> {
        match (basis, part_contract_id) {
            ("ticket", None) => Ok(NoteBasis::Ticket),
            ("sacas", contract_id) => Ok(NoteBasis::Sacas { contract_id }),
            _ => Err(invalid("basis", "Base da nota inválida.")),
        }
    }

    pub fn is_already_invoiced(error: &DomainError) -> bool {
        matches!(
            error,
            DomainError::Rule {
                code: "sale_already_invoiced",
                ..
            }
        )
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            NoteBasis::Ticket => "ticket",
            NoteBasis::Sacas { .. } => "sacas",
        }
    }

    pub fn part_contract_id(&self) -> Option<Uuid> {
        match self {
            NoteBasis::Ticket => None,
            NoteBasis::Sacas { contract_id } => *contract_id,
        }
    }

    pub fn claim(&self, live: &[NoteBasis]) -> Result<(), DomainError> {
        match self {
            NoteBasis::Ticket => {
                if live
                    .iter()
                    .any(|note| matches!(note, NoteBasis::Sacas { .. }))
                {
                    return Err(rule("sale_note_basis_conflict", BASIS_CONFLICT));
                }
                if live.contains(&NoteBasis::Ticket) {
                    return Err(rule("sale_already_invoiced", ALREADY_INVOICED));
                }
            }
            NoteBasis::Sacas { .. } => {
                if live.contains(&NoteBasis::Ticket) {
                    return Err(rule("sale_note_basis_conflict", BASIS_CONFLICT));
                }
                if live.contains(self) {
                    return Err(rule("sale_part_already_invoiced", PART_ALREADY_INVOICED));
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(result: Result<(), DomainError>) -> &'static str {
        match result {
            Err(DomainError::Rule { code, .. }) => code,
            other => panic!("expected a rule, got {other:?}"),
        }
    }

    fn sacas(contract_id: Option<Uuid>) -> NoteBasis {
        NoteBasis::Sacas { contract_id }
    }

    #[test]
    fn without_a_basis_the_note_is_by_ticket() {
        assert_eq!(NoteBasis::read(None, None).unwrap(), NoteBasis::Ticket);
        assert_eq!(
            NoteBasis::read(Some("ticket"), None).unwrap(),
            NoteBasis::Ticket
        );
    }

    #[test]
    fn a_note_by_sacas_names_its_part_and_null_is_the_remainder() {
        let contract = Uuid::now_v7();
        assert_eq!(
            NoteBasis::read(Some("sacas"), Some(Some(contract))).unwrap(),
            sacas(Some(contract))
        );
        assert_eq!(
            NoteBasis::read(Some("sacas"), Some(None)).unwrap(),
            sacas(None)
        );
    }

    #[test]
    fn rejects_a_part_by_ticket_a_sacas_without_part_and_an_unknown_basis() {
        assert!(matches!(
            NoteBasis::read(None, Some(None)),
            Err(DomainError::Invalid { field: "part", .. })
        ));
        assert!(matches!(
            NoteBasis::read(Some("sacas"), None),
            Err(DomainError::Invalid { field: "part", .. })
        ));
        assert!(matches!(
            NoteBasis::read(Some("contrato"), None),
            Err(DomainError::Invalid { field: "basis", .. })
        ));
    }

    #[test]
    fn a_ticket_note_never_carries_a_part_when_restored() {
        assert!(NoteBasis::restore("ticket", Some(Uuid::now_v7())).is_err());
        assert!(NoteBasis::restore("other", None).is_err());
        assert_eq!(
            NoteBasis::restore("ticket", None).unwrap(),
            NoteBasis::Ticket
        );
    }

    #[test]
    fn a_ticket_note_is_refused_while_the_sale_has_a_ticket_note() {
        assert_eq!(
            code(NoteBasis::Ticket.claim(&[NoteBasis::Ticket])),
            "sale_already_invoiced"
        );
    }

    #[test]
    fn a_ticket_note_is_refused_while_the_sale_has_a_sacas_note() {
        assert_eq!(
            code(NoteBasis::Ticket.claim(&[sacas(None)])),
            "sale_note_basis_conflict"
        );
    }

    #[test]
    fn a_sacas_note_is_refused_while_the_sale_has_a_ticket_note() {
        assert_eq!(
            code(sacas(Some(Uuid::now_v7())).claim(&[NoteBasis::Ticket])),
            "sale_note_basis_conflict"
        );
    }

    #[test]
    fn a_sacas_note_is_refused_on_a_part_that_already_has_one() {
        let contract = Uuid::now_v7();
        assert_eq!(
            code(sacas(Some(contract)).claim(&[sacas(Some(contract))])),
            "sale_part_already_invoiced"
        );
        assert_eq!(
            code(sacas(None).claim(&[sacas(None)])),
            "sale_part_already_invoiced"
        );
    }

    #[test]
    fn a_sacas_note_of_another_part_passes_the_basis_rules() {
        assert!(sacas(Some(Uuid::now_v7())).claim(&[sacas(None)]).is_ok());
        assert!(NoteBasis::Ticket.claim(&[]).is_ok());
    }
}
