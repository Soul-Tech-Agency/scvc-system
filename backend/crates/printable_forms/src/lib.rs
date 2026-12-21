use shared_kernel::value_objects::CompanyKind;

pub const PERMISSIONS: &[&str] = &[
    "printable_form_template:manage",
    "printable_form:issue",
    "printable_form:read",
];

pub const COMPANY_KINDS: &[CompanyKind] = &[CompanyKind::Farm, CompanyKind::GrainMerchant];

#[cfg(test)]
mod tests {
    use shared_kernel::value_objects::Permission;

    use super::*;

    #[test]
    fn exports_the_permissions_to_manage_issue_and_read() {
        assert_eq!(
            PERMISSIONS,
            [
                "printable_form_template:manage",
                "printable_form:issue",
                "printable_form:read",
            ]
        );
    }

    #[test]
    fn every_exported_permission_is_valid_in_its_own_catalog() {
        for permission in PERMISSIONS {
            assert!(
                Permission::new(permission, PERMISSIONS).is_ok(),
                "{permission}"
            );
        }
    }

    #[test]
    fn serves_farms_and_grain_merchants() {
        assert_eq!(
            COMPANY_KINDS,
            [CompanyKind::Farm, CompanyKind::GrainMerchant]
        );
    }
}
