use uuid::Uuid;

pub const MODULE_FOLDER: &str = "fiscal";

pub fn company_folder(company_id: Uuid) -> String {
    format!("{MODULE_FOLDER}/{company_id}/")
}

#[cfg(test)]
mod tests {
    use shared_kernel::storage::check_company_folder;

    use super::*;

    #[test]
    fn the_company_folder_and_its_keys_are_what_the_kernel_accepts() {
        let company_id = Uuid::now_v7();

        assert_eq!(company_folder(company_id), format!("fiscal/{company_id}/"));
        assert!(check_company_folder(&company_folder(company_id)).is_ok());
    }
}
