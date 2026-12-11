//! Advisory lock keys shared by two modules (ADR 0041 A3.1, A3.2; ADR 0037 Delta 7 §7.4), each taken with
//! `pg_advisory_xact_lock(hashtextextended($1, 0))` and held to the commit.
//!
//! Keys: `sale-notes:{company_id}:{sale_id}`, `purchase-ticket-notes:{company_id}:{ticket_id}`,
//! `purchase-notes:{company_id}:{purchase_id}`.
//!
//! Order, so two writers never deadlock: ticket keys by id, then purchase keys by id, then the rows.

use uuid::Uuid;

pub fn sale_notes(company_id: Uuid, sale_id: Uuid) -> String {
    format!("sale-notes:{company_id}:{sale_id}")
}

pub fn purchase_ticket_notes(company_id: Uuid, ticket_id: Uuid) -> String {
    format!("purchase-ticket-notes:{company_id}:{ticket_id}")
}

pub fn purchase_notes(company_id: Uuid, purchase_id: Uuid) -> String {
    format!("purchase-notes:{company_id}:{purchase_id}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids() -> (Uuid, Uuid) {
        (
            Uuid::parse_str("0193a1b2-0000-7000-8000-000000000001").unwrap(),
            Uuid::parse_str("0193a1b2-0000-7000-8000-000000000002").unwrap(),
        )
    }

    #[test]
    fn sale_notes_key_names_the_company_and_the_sale() {
        let (company_id, sale_id) = ids();

        assert_eq!(
            sale_notes(company_id, sale_id),
            "sale-notes:0193a1b2-0000-7000-8000-000000000001:0193a1b2-0000-7000-8000-000000000002"
        );
    }

    #[test]
    fn purchase_ticket_notes_key_names_the_company_and_the_ticket() {
        let (company_id, ticket_id) = ids();

        assert_eq!(
            purchase_ticket_notes(company_id, ticket_id),
            "purchase-ticket-notes:0193a1b2-0000-7000-8000-000000000001:0193a1b2-0000-7000-8000-000000000002"
        );
    }

    #[test]
    fn purchase_notes_key_names_the_company_and_the_purchase() {
        let (company_id, purchase_id) = ids();

        assert_eq!(
            purchase_notes(company_id, purchase_id),
            "purchase-notes:0193a1b2-0000-7000-8000-000000000001:0193a1b2-0000-7000-8000-000000000002"
        );
    }

    #[test]
    fn keys_of_the_same_ids_differ_by_kind() {
        let (company_id, id) = ids();

        assert_ne!(sale_notes(company_id, id), purchase_notes(company_id, id));
        assert_ne!(
            purchase_ticket_notes(company_id, id),
            purchase_notes(company_id, id)
        );
    }
}
