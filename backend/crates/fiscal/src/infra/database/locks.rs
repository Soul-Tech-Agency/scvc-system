use uuid::Uuid;

pub fn sale_notes(company_id: Uuid, sale_id: Uuid) -> String {
    format!("sale-notes:{company_id}:{sale_id}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sale_notes_key_is_the_one_finance_takes() {
        assert_eq!(
            sale_notes(Uuid::nil(), Uuid::max()),
            "sale-notes:00000000-0000-0000-0000-000000000000:ffffffff-ffff-ffff-ffff-ffffffffffff"
        );
    }
}
