use chrono::{DateTime, SubsecRound, Utc};
use shared_kernel::DomainError;
use shared_kernel::value_objects::Permission;
use uuid::Uuid;

const KEY_RESOURCE: &str = "integration_key";
const LAST_FOUR_LENGTH: usize = 4;
const NAME_MAX_LENGTH: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntegrationKey {
    id: Uuid,
    company_id: Uuid,
    name: String,
    secret_hash: String,
    last_four: String,
    permissions: Vec<Permission>,
    created_by: Uuid,
    created_at: DateTime<Utc>,
    revoked_at: Option<DateTime<Utc>>,
}

pub struct IntegrationKeyFields {
    pub id: Uuid,
    pub company_id: Uuid,
    pub name: String,
    pub secret_hash: String,
    pub last_four: String,
    pub permissions: Vec<Permission>,
    pub created_by: Uuid,
    pub created_at: DateTime<Utc>,
    pub revoked_at: Option<DateTime<Utc>>,
}

impl IntegrationKey {
    pub fn new(
        company_id: Uuid,
        name: &str,
        secret_hash: String,
        last_four: String,
        permissions: Vec<Permission>,
        created_by: Uuid,
        now: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        let now = now.trunc_subsecs(6);
        Self::restore(IntegrationKeyFields {
            id: Uuid::now_v7(),
            company_id,
            name: new_name(name)?,
            secret_hash,
            last_four,
            permissions,
            created_by,
            created_at: now,
            revoked_at: None,
        })
    }

    pub fn restore(fields: IntegrationKeyFields) -> Result<Self, DomainError> {
        if fields.secret_hash.is_empty() {
            return Err(DomainError::invalid("secret_hash", "Chave inválida."));
        }
        if fields.last_four.chars().count() != LAST_FOUR_LENGTH {
            return Err(DomainError::invalid("last_four", "Chave inválida."));
        }
        Ok(Self {
            id: fields.id,
            company_id: fields.company_id,
            name: valid_name(&fields.name)?,
            secret_hash: fields.secret_hash,
            last_four: fields.last_four,
            permissions: valid_permissions(fields.permissions)?,
            created_by: fields.created_by,
            created_at: fields.created_at,
            revoked_at: fields.revoked_at,
        })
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

    pub fn secret_hash(&self) -> &str {
        &self.secret_hash
    }

    pub fn last_four(&self) -> &str {
        &self.last_four
    }

    pub fn permissions(&self) -> &[Permission] {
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

    pub fn rename(&mut self, name: &str) -> Result<(), DomainError> {
        self.name = new_name(name)?;
        Ok(())
    }

    pub fn change_permissions(&mut self, permissions: Vec<Permission>) -> Result<(), DomainError> {
        self.permissions = valid_permissions(permissions)?;
        Ok(())
    }

    pub fn revoke(&mut self, now: DateTime<Utc>) {
        if self.revoked_at.is_none() {
            self.revoked_at = Some(now.trunc_subsecs(6));
        }
    }
}

fn new_name(name: &str) -> Result<String, DomainError> {
    let name = valid_name(name)?;
    if name.chars().count() > NAME_MAX_LENGTH {
        return Err(DomainError::invalid(
            "name",
            "O nome pode ter até 100 caracteres.",
        ));
    }
    Ok(name)
}

fn valid_name(name: &str) -> Result<String, DomainError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(DomainError::invalid("name", "Informe o nome."));
    }
    Ok(name.to_string())
}

fn valid_permissions(mut permissions: Vec<Permission>) -> Result<Vec<Permission>, DomainError> {
    if permissions.is_empty() {
        return Err(DomainError::invalid(
            "permissions",
            "Escolha pelo menos uma permissão.",
        ));
    }
    if permissions
        .iter()
        .any(|permission| permission.resource() == KEY_RESOURCE)
    {
        return Err(DomainError::invalid(
            "permissions",
            "Uma chave de integração não pode gerenciar chaves de integração.",
        ));
    }
    permissions.sort();
    permissions.dedup();
    Ok(permissions)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CATALOG: &[&str] = &["partner:read", "partner:create", "integration_key:read"];

    fn permission(value: &str) -> Permission {
        Permission::new(value, CATALOG).unwrap()
    }

    fn key(name: &str, permissions: Vec<Permission>) -> Result<IntegrationKey, DomainError> {
        IntegrationKey::new(
            Uuid::now_v7(),
            name,
            "hash".into(),
            "abcd".into(),
            permissions,
            Uuid::now_v7(),
            Utc::now(),
        )
    }

    #[test]
    fn new_key_trims_the_name_and_is_not_revoked() {
        let key = key("  Automação da balança ", vec![permission("partner:read")]).unwrap();

        assert_eq!(key.name(), "Automação da balança");
        assert_eq!(key.revoked_at(), None);
    }

    #[test]
    fn rejects_empty_name() {
        assert!(matches!(
            key("   ", vec![permission("partner:read")]),
            Err(DomainError::Invalid { field: "name", .. })
        ));
    }

    #[test]
    fn rejects_key_without_permissions() {
        assert!(matches!(
            key("Balança", vec![]),
            Err(DomainError::Invalid {
                field: "permissions",
                ..
            })
        ));
    }

    #[test]
    fn rejects_integration_key_permissions() {
        assert!(matches!(
            key(
                "Balança",
                vec![
                    permission("partner:read"),
                    permission("integration_key:read")
                ]
            ),
            Err(DomainError::Invalid {
                field: "permissions",
                ..
            })
        ));
    }

    #[test]
    fn sorts_and_deduplicates_permissions() {
        let key = key(
            "Balança",
            vec![
                permission("partner:read"),
                permission("partner:create"),
                permission("partner:read"),
            ],
        )
        .unwrap();

        assert_eq!(
            key.permissions(),
            &[permission("partner:create"), permission("partner:read")]
        );
    }

    #[test]
    fn rejects_last_four_with_wrong_length() {
        let result = IntegrationKey::new(
            Uuid::now_v7(),
            "Balança",
            "hash".into(),
            "abc".into(),
            vec![permission("partner:read")],
            Uuid::now_v7(),
            Utc::now(),
        );

        assert!(matches!(
            result,
            Err(DomainError::Invalid {
                field: "last_four",
                ..
            })
        ));
    }

    #[test]
    fn rejects_a_name_longer_than_100_characters_on_new_and_rename() {
        let longest = "ç".repeat(100);
        let mut stored = key(&format!(" {longest} "), vec![permission("partner:read")]).unwrap();

        assert_eq!(stored.name(), longest);
        assert!(matches!(
            key(&"a".repeat(101), vec![permission("partner:read")]),
            Err(DomainError::Invalid { field: "name", .. })
        ));
        assert!(matches!(
            stored.rename(&"a".repeat(101)),
            Err(DomainError::Invalid { field: "name", .. })
        ));
        assert_eq!(stored.name(), longest);
    }

    #[test]
    fn restore_accepts_a_longer_name_already_stored() {
        let key = IntegrationKey::restore(IntegrationKeyFields {
            id: Uuid::now_v7(),
            company_id: Uuid::now_v7(),
            name: "a".repeat(150),
            secret_hash: "hash".into(),
            last_four: "abcd".into(),
            permissions: vec![permission("partner:read")],
            created_by: Uuid::now_v7(),
            created_at: Utc::now(),
            revoked_at: None,
        })
        .unwrap();

        assert_eq!(key.name().chars().count(), 150);
    }

    #[test]
    fn rename_validates_the_name() {
        let mut key = key("Balança", vec![permission("partner:read")]).unwrap();

        assert!(key.rename(" ").is_err());
        assert!(key.rename("Balança 2").is_ok());
        assert_eq!(key.name(), "Balança 2");
    }

    #[test]
    fn change_permissions_validates_them() {
        let mut key = key("Balança", vec![permission("partner:read")]).unwrap();

        assert!(key.change_permissions(vec![]).is_err());
        assert!(
            key.change_permissions(vec![permission("integration_key:read")])
                .is_err()
        );
        assert!(
            key.change_permissions(vec![permission("partner:create")])
                .is_ok()
        );
        assert_eq!(key.permissions(), &[permission("partner:create")]);
    }

    #[test]
    fn revoke_keeps_the_first_time() {
        let now = Utc::now().trunc_subsecs(6);
        let mut key = key("Balança", vec![permission("partner:read")]).unwrap();

        key.revoke(now);
        key.revoke(now + chrono::Duration::minutes(1));

        assert_eq!(key.revoked_at(), Some(now));
    }
}
