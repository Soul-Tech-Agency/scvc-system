use std::collections::BTreeSet;

use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use shared_kernel::value_objects::{OWNER_GRANTED_PERMISSIONS, Permission, key_forbidden_message};
use uuid::Uuid;

use crate::enterprise::value_objects::secret::{Secret, SecretHash};

/// How many keys a company has at the same time, the revoked ones left out.
pub const KEYS_OF_A_COMPANY: i64 = 50;

const MAX_NAME_LENGTH: usize = 200;
const KEY_PERMISSION_PREFIX: &str = "integration_key:";
const PAYMENT_ACCOUNT_WRITES: [&str; 3] = [
    "partner_payment_account:create",
    "partner_payment_account:update",
    "partner_payment_account:delete",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntegrationKey {
    id: Uuid,
    company_id: Uuid,
    name: String,
    secret_hash: SecretHash,
    last_four: String,
    permissions: BTreeSet<Permission>,
    created_by: Uuid,
    created_at: DateTime<Utc>,
    revoked_at: Option<DateTime<Utc>>,
}

pub struct IntegrationKeyRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub name: String,
    pub secret_hash: SecretHash,
    pub last_four: String,
    pub permissions: BTreeSet<Permission>,
    pub created_by: Uuid,
    pub created_at: DateTime<Utc>,
    pub revoked_at: Option<DateTime<Utc>>,
}

impl IntegrationKey {
    pub fn new(
        company_id: Uuid,
        name: &str,
        permissions: BTreeSet<Permission>,
        created_by: Uuid,
        secret: &Secret,
    ) -> Result<Self, DomainError> {
        let name = required_name(name)?;
        check_grantable(&permissions)?;

        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            name,
            secret_hash: secret.hash(),
            last_four: secret.last_four().to_string(),
            permissions,
            created_by,
            created_at: shared_kernel::now(),
            revoked_at: None,
        })
    }

    pub fn restore(record: IntegrationKeyRecord) -> Result<Self, DomainError> {
        let name = required_name(&record.name)?;
        check_permissions(&record.permissions)?;

        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            name,
            secret_hash: record.secret_hash,
            last_four: record.last_four,
            permissions: record.permissions,
            created_by: record.created_by,
            created_at: record.created_at,
            revoked_at: record.revoked_at,
        })
    }

    pub fn parse(key: &str) -> Option<(Uuid, &str)> {
        let (id, secret) = key.trim().split_once('.')?;
        let id = Uuid::try_parse(id).ok()?;
        (!secret.is_empty()).then_some((id, secret))
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn secret_hash(&self) -> &SecretHash {
        &self.secret_hash
    }

    pub fn last_four(&self) -> &str {
        &self.last_four
    }

    pub fn permissions(&self) -> &BTreeSet<Permission> {
        &self.permissions
    }

    pub fn created_by(&self) -> Uuid {
        self.created_by
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn revoked_at(&self) -> Option<DateTime<Utc>> {
        self.revoked_at
    }

    pub fn key(&self, secret: &Secret) -> String {
        format!("{}.{}", self.id, secret.as_str())
    }

    pub fn rename(&mut self, name: &str) -> Result<(), DomainError> {
        self.name = required_name(name)?;
        Ok(())
    }

    pub fn change_permissions(
        &mut self,
        permissions: BTreeSet<Permission>,
    ) -> Result<(), DomainError> {
        check_grantable(&permissions)?;
        self.permissions = permissions;
        Ok(())
    }

    pub fn revoke(&mut self, now: DateTime<Utc>) {
        if self.revoked_at.is_none() {
            self.revoked_at = Some(now);
        }
    }
}

fn required_name(input: &str) -> Result<String, DomainError> {
    let name = input.trim();
    let invalid = |message: &str| DomainError::Invalid {
        field: "name",
        message: message.to_string(),
    };

    if name.is_empty() {
        return Err(invalid("Informe o nome."));
    }
    if name.chars().any(char::is_control) {
        return Err(invalid("O nome tem caracteres inválidos."));
    }
    if name.chars().count() > MAX_NAME_LENGTH {
        return Err(invalid("O nome deve ter no máximo 200 caracteres."));
    }
    Ok(name.to_string())
}

fn check_permissions(permissions: &BTreeSet<Permission>) -> Result<(), DomainError> {
    let invalid = |message: &str| DomainError::Invalid {
        field: "permissions",
        message: message.to_string(),
    };

    if permissions.is_empty() {
        return Err(invalid("Informe pelo menos uma permissão."));
    }
    if permissions
        .iter()
        .any(|permission| permission.as_str().starts_with(KEY_PERMISSION_PREFIX))
    {
        return Err(invalid(
            "Uma chave de integração não pode ter permissões de chaves de integração.",
        ));
    }
    Ok(())
}

const SHAREHOLDER_ACCOUNT_PREFIX: &str = "shareholder_account:";
const FISCAL_PREFIXES: [&str; 6] = [
    "tax_rule:",
    "fiscal_profile:",
    "product_tax:",
    "tax_profile:",
    "partner_tax_profile:",
    "withholding_tax:",
];

fn check_grantable(permissions: &BTreeSet<Permission>) -> Result<(), DomainError> {
    check_permissions(permissions)?;
    if permissions
        .iter()
        .any(|permission| PAYMENT_ACCOUNT_WRITES.contains(&permission.as_str()))
    {
        return Err(DomainError::Invalid {
            field: "permissions",
            message: "Uma chave de integração não pode cadastrar, alterar nem remover contas para pagamento dos parceiros.".to_string(),
        });
    }
    if let Some(message) = permissions
        .iter()
        .find_map(|permission| key_forbidden_message(permission.as_str()))
    {
        return Err(DomainError::Invalid {
            field: "permissions",
            message: message.to_string(),
        });
    }
    if let Some(permission) = permissions
        .iter()
        .map(Permission::as_str)
        .find(|permission| OWNER_GRANTED_PERMISSIONS.contains(permission))
    {
        let message = if permission.starts_with(SHAREHOLDER_ACCOUNT_PREFIX) {
            "Chaves de integração não acessam a conta corrente de sócios."
        } else if FISCAL_PREFIXES
            .iter()
            .any(|prefix| permission.starts_with(prefix))
        {
            "Chaves de integração não alteram dados fiscais nem leem o perfil fiscal."
        } else {
            "Chaves de integração não usam conta de outra companhia."
        };
        return Err(DomainError::Invalid {
            field: "permissions",
            message: message.to_string(),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::convert::Infallible;

    use super::*;

    const CATALOG: &[&str] = &[
        "partner:read",
        "ticket:create",
        "integration_key:create",
        "integration_key:read",
        "partner_payment_account:create",
        "partner_payment_account:read",
        "partner_payment_account:update",
        "partner_payment_account:delete",
        "shared_account:use",
        "shareholder_account:read",
        "shareholder_account:post",
        "tax_rule:read",
        "tax_rule:create",
        "tax_rule:update",
        "tax_rule:delete",
        "fiscal_profile:read",
        "product_tax:read",
        "tax_profile:read",
        "partner_tax_profile:read",
        "product_tax:update",
        "tax_profile:create",
        "tax_profile:update",
        "tax_profile:delete",
        "partner_tax_profile:update",
        "withholding_tax:create",
        "withholding_tax:read",
        "withholding_tax:update",
        "withholding_tax:delete",
        "camera:read",
        "camera:create",
        "camera:update",
        "camera:delete",
        "camera:watch",
        "camera_recording:read",
        "camera_recording:delete",
        "cameraman:read",
        "manual_ticket:create",
        "bank_statement:create",
        "bank_statement:reconcile",
    ];

    fn permissions(values: &[&str]) -> BTreeSet<Permission> {
        values
            .iter()
            .map(|value| Permission::new(value, CATALOG).unwrap())
            .collect()
    }

    fn secret() -> Secret {
        Secret::generate(|bytes| {
            bytes.fill(9);
            Ok::<_, Infallible>(())
        })
        .unwrap()
    }

    fn new_key(name: &str, granted: &[&str]) -> Result<IntegrationKey, DomainError> {
        IntegrationKey::new(
            Uuid::now_v7(),
            name,
            permissions(granted),
            Uuid::now_v7(),
            &secret(),
        )
    }

    fn invalid_field(result: Result<IntegrationKey, DomainError>) -> (&'static str, String) {
        match result {
            Err(DomainError::Invalid { field, message }) => (field, message),
            other => panic!("expected invalid, got {other:?}"),
        }
    }

    #[test]
    fn keeps_the_hash_and_the_last_four_characters_of_the_secret() {
        let secret = secret();
        let key = IntegrationKey::new(
            Uuid::now_v7(),
            " Automação da balança ",
            permissions(&["ticket:create"]),
            Uuid::now_v7(),
            &secret,
        )
        .unwrap();

        assert_eq!(key.name(), "Automação da balança");
        assert!(key.secret_hash().matches(secret.as_str()));
        assert_eq!(key.last_four(), secret.last_four());
        assert_eq!(key.revoked_at(), None);
    }

    #[test]
    fn the_full_key_is_the_id_a_dot_and_the_secret() {
        let secret = secret();
        let key = IntegrationKey::new(
            Uuid::now_v7(),
            "Balança",
            permissions(&["ticket:create"]),
            Uuid::now_v7(),
            &secret,
        )
        .unwrap();

        let full = key.key(&secret);

        assert_eq!(full, format!("{}.{}", key.id(), secret.as_str()));
        assert_eq!(
            IntegrationKey::parse(&full),
            Some((key.id(), secret.as_str()))
        );
    }

    #[test]
    fn parse_rejects_anything_but_an_id_a_dot_and_a_secret() {
        for key in [
            "",
            "abc",
            "not-a-uuid.secret",
            &format!("{}.", Uuid::now_v7()),
            &Uuid::now_v7().to_string(),
        ] {
            assert_eq!(IntegrationKey::parse(key), None, "{key}");
        }
    }

    #[test]
    fn needs_at_least_one_permission() {
        assert_eq!(
            invalid_field(new_key("Balança", &[])),
            (
                "permissions",
                "Informe pelo menos uma permissão.".to_string()
            )
        );
    }

    #[test]
    fn can_never_carry_integration_key_permissions() {
        for permission in ["integration_key:create", "integration_key:read"] {
            assert_eq!(
                invalid_field(new_key("Balança", &["ticket:create", permission])).0,
                "permissions"
            );
        }
    }

    #[test]
    fn can_never_use_another_companys_account() {
        assert_eq!(
            invalid_field(new_key("ERP", &["partner:read", "shared_account:use"])),
            (
                "permissions",
                "Chaves de integração não usam conta de outra companhia.".to_string()
            )
        );
    }

    #[test]
    fn can_never_hold_the_shareholder_account() {
        for code in ["shareholder_account:read", "shareholder_account:post"] {
            assert_eq!(
                invalid_field(new_key("ERP", &["partner:read", code])),
                (
                    "permissions",
                    "Chaves de integração não acessam a conta corrente de sócios.".to_string()
                ),
                "{code}"
            );
        }
    }

    #[test]
    fn can_never_change_fiscal_data_or_read_the_fiscal_profile_but_may_read_the_rest() {
        for code in [
            "tax_rule:create",
            "tax_rule:update",
            "tax_rule:delete",
            "fiscal_profile:read",
            "product_tax:update",
            "tax_profile:create",
            "tax_profile:update",
            "tax_profile:delete",
            "partner_tax_profile:update",
            "withholding_tax:create",
            "withholding_tax:update",
            "withholding_tax:delete",
        ] {
            assert_eq!(
                invalid_field(new_key("ERP", &["partner:read", code])),
                (
                    "permissions",
                    "Chaves de integração não alteram dados fiscais nem leem o perfil fiscal."
                        .to_string()
                ),
                "{code}"
            );
        }
        assert!(
            new_key(
                "ERP",
                &[
                    "tax_rule:read",
                    "product_tax:read",
                    "tax_profile:read",
                    "partner_tax_profile:read",
                    "withholding_tax:read",
                ],
            )
            .is_ok()
        );
    }

    #[test]
    fn a_stored_key_with_fiscal_permissions_keeps_them_until_its_permissions_change() {
        let key = new_key("ERP", &["partner:read"]).unwrap();
        let held = permissions(&["partner:read", "tax_rule:update", "product_tax:update"]);
        let mut restored = IntegrationKey::restore(IntegrationKeyRecord {
            id: key.id(),
            company_id: key.company_id(),
            name: key.name().to_string(),
            secret_hash: key.secret_hash().clone(),
            last_four: key.last_four().to_string(),
            permissions: held.clone(),
            created_by: key.created_by(),
            created_at: key.created_at(),
            revoked_at: None,
        })
        .unwrap();

        restored.rename("ERP novo").unwrap();
        assert!(restored.change_permissions(held.clone()).is_err());
        assert_eq!(restored.permissions(), &held);
        restored
            .change_permissions(permissions(&["partner:read"]))
            .unwrap();
    }

    #[test]
    fn the_shared_account_keeps_its_own_message_beside_a_shareholder_account_permission() {
        assert_eq!(
            invalid_field(new_key(
                "ERP",
                &["shared_account:use", "shareholder_account:read"]
            )),
            (
                "permissions",
                "Chaves de integração não usam conta de outra companhia.".to_string()
            )
        );
    }

    #[test]
    fn can_never_create_update_or_delete_partner_payment_accounts() {
        for permission in [
            "partner_payment_account:create",
            "partner_payment_account:update",
            "partner_payment_account:delete",
        ] {
            assert_eq!(
                invalid_field(new_key("ERP", &["partner:read", permission])),
                (
                    "permissions",
                    "Uma chave de integração não pode cadastrar, alterar nem remover contas para pagamento dos parceiros.".to_string()
                ),
                "{permission}"
            );
        }
    }

    #[test]
    fn can_never_carry_a_camera_or_camera_recording_permission() {
        for permission in [
            "camera:read",
            "camera:create",
            "camera:update",
            "camera:delete",
            "camera:watch",
            "camera_recording:read",
            "camera_recording:delete",
        ] {
            assert_eq!(
                invalid_field(new_key("ERP", &["partner:read", permission])),
                (
                    "permissions",
                    "Chaves de integração não acessam câmeras nem gravações.".to_string()
                ),
                "{permission}"
            );
        }
    }

    #[test]
    fn change_permissions_refuses_a_camera_permission_and_keeps_the_old_ones() {
        let mut key = new_key("ERP", &["partner:read"]).unwrap();

        for permission in ["camera:read", "camera_recording:read"] {
            match key.change_permissions(permissions(&["partner:read", permission])) {
                Err(DomainError::Invalid { field, message }) => {
                    assert_eq!(field, "permissions", "{permission}");
                    assert_eq!(
                        message, "Chaves de integração não acessam câmeras nem gravações.",
                        "{permission}"
                    );
                }
                other => panic!("{permission} should be invalid, got {other:?}"),
            }
        }
        assert_eq!(key.permissions(), &permissions(&["partner:read"]));
    }

    #[test]
    fn can_never_carry_the_manual_ticket_permission() {
        assert_eq!(
            invalid_field(new_key("ERP", &["ticket:create", "manual_ticket:create"])),
            (
                "permissions",
                "Chaves de integração não criam ticket manual.".to_string()
            )
        );
    }

    #[test]
    fn change_permissions_refuses_the_manual_ticket_permission_and_keeps_the_old_ones() {
        let mut key = new_key("ERP", &["ticket:create"]).unwrap();

        match key.change_permissions(permissions(&["ticket:create", "manual_ticket:create"])) {
            Err(DomainError::Invalid { field, message }) => {
                assert_eq!(field, "permissions");
                assert_eq!(message, "Chaves de integração não criam ticket manual.");
            }
            other => panic!("should be invalid, got {other:?}"),
        }
        assert_eq!(key.permissions(), &permissions(&["ticket:create"]));
    }

    #[test]
    fn can_never_carry_a_bank_statement_permission() {
        for permission in ["bank_statement:create", "bank_statement:reconcile"] {
            assert_eq!(
                invalid_field(new_key("ERP", &["partner:read", permission])),
                (
                    "permissions",
                    "Chaves de integração não enviam nem conciliam extratos.".to_string()
                ),
                "{permission}"
            );
        }
    }

    #[test]
    fn change_permissions_refuses_a_bank_statement_permission_and_keeps_the_old_ones() {
        let mut key = new_key("ERP", &["partner:read"]).unwrap();

        match key.change_permissions(permissions(&["partner:read", "bank_statement:reconcile"])) {
            Err(DomainError::Invalid { field, message }) => {
                assert_eq!(field, "permissions");
                assert_eq!(
                    message,
                    "Chaves de integração não enviam nem conciliam extratos."
                );
            }
            other => panic!("should be invalid, got {other:?}"),
        }
        assert_eq!(key.permissions(), &permissions(&["partner:read"]));
    }

    #[test]
    fn may_carry_a_permission_whose_resource_only_starts_like_camera() {
        let key = new_key("ERP", &["cameraman:read"]).unwrap();

        assert_eq!(key.permissions(), &permissions(&["cameraman:read"]));
    }

    #[test]
    fn may_read_partner_payment_accounts() {
        let key = new_key("ERP", &["partner_payment_account:read"]).unwrap();

        assert_eq!(
            key.permissions(),
            &permissions(&["partner_payment_account:read"])
        );
    }

    #[test]
    fn change_permissions_refuses_a_partner_payment_account_write_and_keeps_the_old_ones() {
        let mut key = new_key("ERP", &["partner:read"]).unwrap();

        assert!(
            key.change_permissions(permissions(&[
                "partner:read",
                "partner_payment_account:update"
            ]))
            .is_err()
        );
        assert_eq!(key.permissions(), &permissions(&["partner:read"]));
    }

    #[test]
    fn a_stored_key_with_a_camera_permission_is_still_restored() {
        let key = new_key("ERP", &["partner:read"]).unwrap();
        let held = permissions(&["partner:read", "camera:read", "camera_recording:read"]);

        let restored = IntegrationKey::restore(IntegrationKeyRecord {
            id: key.id(),
            company_id: key.company_id(),
            name: key.name().to_string(),
            secret_hash: key.secret_hash().clone(),
            last_four: key.last_four().to_string(),
            permissions: held.clone(),
            created_by: key.created_by(),
            created_at: key.created_at(),
            revoked_at: None,
        })
        .unwrap();

        assert_eq!(restored.permissions(), &held);
    }

    #[test]
    fn a_stored_key_with_a_partner_payment_account_write_is_still_restored() {
        let key = new_key("ERP", &["partner:read"]).unwrap();

        let restored = IntegrationKey::restore(IntegrationKeyRecord {
            id: key.id(),
            company_id: key.company_id(),
            name: key.name().to_string(),
            secret_hash: key.secret_hash().clone(),
            last_four: key.last_four().to_string(),
            permissions: permissions(&["partner:read", "partner_payment_account:create"]),
            created_by: key.created_by(),
            created_at: key.created_at(),
            revoked_at: None,
        })
        .unwrap();

        assert_eq!(
            restored.permissions(),
            &permissions(&["partner:read", "partner_payment_account:create"])
        );
    }

    #[test]
    fn rejects_an_empty_name_a_control_character_and_more_than_200_characters() {
        assert_eq!(
            invalid_field(new_key("  ", &["ticket:create"])),
            ("name", "Informe o nome.".to_string())
        );
        assert_eq!(
            invalid_field(new_key("Bal\nança", &["ticket:create"])),
            ("name", "O nome tem caracteres inválidos.".to_string())
        );
        assert_eq!(
            invalid_field(new_key(&"a".repeat(201), &["ticket:create"])),
            (
                "name",
                "O nome deve ter no máximo 200 caracteres.".to_string()
            )
        );
        assert!(new_key(&"ã".repeat(200), &["ticket:create"]).is_ok());
    }

    #[test]
    fn change_permissions_keeps_the_old_ones_when_invalid() {
        let mut key = new_key("Balança", &["ticket:create"]).unwrap();

        assert!(key.change_permissions(BTreeSet::new()).is_err());
        assert!(
            key.change_permissions(permissions(&["integration_key:read"]))
                .is_err()
        );
        assert_eq!(key.permissions(), &permissions(&["ticket:create"]));

        key.change_permissions(permissions(&["partner:read"]))
            .unwrap();
        assert_eq!(key.permissions(), &permissions(&["partner:read"]));
    }

    #[test]
    fn rename_keeps_the_old_name_when_invalid_and_trims_a_valid_one() {
        let mut key = new_key("Balança", &["ticket:create"]).unwrap();

        assert!(key.rename("  ").is_err());
        assert!(key.rename("Bal\tança").is_err());
        assert!(key.rename(&"a".repeat(201)).is_err());
        assert_eq!(key.name(), "Balança");

        key.rename("  ERP ").unwrap();
        assert_eq!(key.name(), "ERP");
    }

    #[test]
    fn revoking_keeps_the_first_time() {
        let mut key = new_key("Balança", &["ticket:create"]).unwrap();
        let first = Utc::now();
        key.revoke(first);

        key.revoke(first + chrono::TimeDelta::minutes(1));

        assert_eq!(key.revoked_at(), Some(first));
    }

    #[test]
    fn restore_keeps_every_field() {
        let mut key = new_key("Balança", &["ticket:create", "partner:read"]).unwrap();
        key.revoke(Utc::now());

        let restored = IntegrationKey::restore(IntegrationKeyRecord {
            id: key.id(),
            company_id: key.company_id(),
            name: key.name().to_string(),
            secret_hash: key.secret_hash().clone(),
            last_four: key.last_four().to_string(),
            permissions: key.permissions().clone(),
            created_by: key.created_by(),
            created_at: key.created_at(),
            revoked_at: key.revoked_at(),
        })
        .unwrap();

        assert_eq!(restored, key);
    }
}
