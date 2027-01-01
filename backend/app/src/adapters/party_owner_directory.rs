use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use shared_kernel::value_objects::{
    CompanyKind, DocumentKind, IMPLIED_PERMISSIONS, effective_codes,
};
use sqlx::PgPool;
use uuid::Uuid;

/// `finance::OwnerDirectory` over `party` (ADR 0025 Decision 1, Delta 1 M-1): read live at each use.
pub struct PartyOwnerDirectory {
    pool: PgPool,
}

impl PartyOwnerDirectory {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn owners(&self, company_id: Uuid) -> Result<HashSet<Uuid>, UseCaseError> {
        Ok(party::find_member_contacts(&self.pool, company_id)
            .await?
            .into_iter()
            .filter(|member| member.owner)
            .map(|member| member.user_id)
            .collect())
    }
}

#[async_trait]
impl finance::OwnerDirectory for PartyOwnerDirectory {
    async fn is_owner(&self, company_id: Uuid, user_id: Uuid) -> Result<bool, UseCaseError> {
        Ok(party::find_membership(&self.pool, company_id, user_id)
            .await?
            .is_some_and(|membership| membership.owner))
    }

    async fn allows(
        &self,
        company_id: Uuid,
        user_id: Uuid,
        permission: &str,
    ) -> Result<bool, UseCaseError> {
        Ok(party::find_membership(&self.pool, company_id, user_id)
            .await?
            .is_some_and(|membership| {
                let granted: Vec<&String> = membership.permissions.iter().collect();
                membership.owner
                    || effective_codes(&granted, IMPLIED_PERMISSIONS).contains(permission)
            }))
    }

    async fn companies_open_to(
        &self,
        user_id: Uuid,
        permission: &str,
    ) -> Result<Vec<Uuid>, UseCaseError> {
        let mut open = Vec::new();
        for company in party::find_assistant_companies(&self.pool, user_id).await? {
            if finance::OwnerDirectory::allows(self, company.company_id, user_id, permission)
                .await?
            {
                open.push(company.company_id);
            }
        }
        Ok(open)
    }

    async fn share_an_owner(&self, one: Uuid, other: Uuid) -> Result<bool, UseCaseError> {
        if one == other {
            return Ok(false);
        }
        let first = self.owners(one).await?;
        if first.is_empty() {
            return Ok(false);
        }
        Ok(!first.is_disjoint(&self.owners(other).await?))
    }

    async fn company_names(&self, ids: &[Uuid]) -> Result<HashMap<Uuid, String>, UseCaseError> {
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        Ok(party::find_companies(&self.pool, ids)
            .await?
            .into_iter()
            .map(|company| (company.id, company.name))
            .collect())
    }

    async fn farms_by_cpf(
        &self,
        company_id: Uuid,
        partner_ids: &[Uuid],
        farm_ids: &[Uuid],
    ) -> Result<Vec<finance::FarmByCpf>, UseCaseError> {
        if farm_ids.is_empty() {
            return Ok(Vec::new());
        }
        let farms = party::find_companies(&self.pool, farm_ids).await?;
        let partners = party::find_partner_documents(&self.pool, company_id, partner_ids).await?;
        Ok(farms
            .into_iter()
            .filter(|farm| farm.kind == CompanyKind::Farm)
            .map(|farm| {
                let same: Vec<Uuid> = partners
                    .iter()
                    .filter(|partner| {
                        farm.document.kind() == DocumentKind::Cpf
                            && partner.document.as_ref() == Some(&farm.document)
                    })
                    .map(|partner| partner.id)
                    .collect();
                finance::FarmByCpf {
                    company_id: farm.id,
                    name: farm.name,
                    partner_id: match same[..] {
                        [only] => Some(only),
                        _ => None,
                    },
                }
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use finance::OwnerDirectory;

    use super::*;
    use crate::adapters::testing::{
        add_member, company_of, partner_of, partner_without_document_of, sign_up,
    };

    #[sqlx::test]
    async fn a_farm_is_the_partners_only_by_the_same_whole_cpf(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let grain = company_of(&pool, ana, "11.222.333/0001-81").await;
        let third = company_of(&pool, ana, "11.444.777/0001-61").await;
        let company = async |name: &str, document: &str, kind: &str| -> Uuid {
            sqlx::query_scalar(
                "INSERT INTO party.companies (id, name, document, kind, version, created_at)
                 VALUES (gen_random_uuid(), $1, $2, $3, 0, now()) RETURNING id",
            )
            .bind(name)
            .bind(document)
            .bind(kind)
            .fetch_one(&pool)
            .await
            .unwrap()
        };
        let his = company("Fazenda Um", "11144477735", "farm").await;
        let by_cnpj = company("Fazenda Dois", "11222333000262", "farm").await;
        let of_nobody = company("João da Silva", "52998224725", "farm").await;
        let joao = partner_of(&pool, ana, grain, "João da Silva", "111.444.777-35").await;
        let by_root = partner_of(&pool, ana, grain, "Fazenda Dois", "11.222.333/0002-62").await;
        let blank =
            partner_without_document_of(&pool, ana, grain, "João da Silva", &["producer"]).await;
        let elsewhere = partner_of(&pool, ana, third, "João", "529.982.247-25").await;
        let directory = PartyOwnerDirectory::new(pool.clone());
        let partners = [joao, by_root, blank, elsewhere];
        let farms = [his, by_cnpj, of_nobody, grain, Uuid::now_v7()];
        let read = async || {
            let mut found: Vec<(Uuid, Option<Uuid>)> = directory
                .farms_by_cpf(grain, &partners, &farms)
                .await
                .unwrap()
                .into_iter()
                .map(|farm| (farm.company_id, farm.partner_id))
                .collect();
            found.sort();
            found
        };

        let mut expected = vec![(his, Some(joao)), (by_cnpj, None), (of_nobody, None)];
        expected.sort();
        assert_eq!(read().await, expected);

        sqlx::query("UPDATE party.companies SET deleted_at = now() WHERE id = $1")
            .bind(his)
            .execute(&pool)
            .await
            .unwrap();
        expected.retain(|(company_id, _)| *company_id != his);
        assert_eq!(read().await, expected);
    }

    #[sqlx::test]
    async fn who_was_given_the_bills_without_the_pay_there_has_neither_yet(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let carla = sign_up(&pool, "carla@example.com", "+5514977777777", "11144477735").await;
        let rita = sign_up(&pool, "rita@example.com", "+5514988888888", "39053344705").await;
        let company_id = company_of(&pool, ana, "11.222.333/0001-81").await;
        for (email, code) in [
            ("carla@example.com", "title_without_salary:read"),
            ("rita@example.com", "title:read"),
        ] {
            add_member(&pool, ana, company_id, email, &[code]).await;
        }
        let directory = PartyOwnerDirectory::new(pool);

        for (user_id, permission, allowed) in [
            (carla, "title:read", false),
            (carla, "salary:read", false),
            (rita, "title:read", true),
            (rita, "salary:read", true),
        ] {
            assert_eq!(
                directory
                    .allows(company_id, user_id, permission)
                    .await
                    .unwrap(),
                allowed,
                "{permission}"
            );
        }
    }

    #[sqlx::test]
    async fn the_companies_open_to_a_user_are_those_where_he_may_do_it_now(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let carla = sign_up(&pool, "carla@example.com", "+5514977777777", "11144477735").await;
        let owned = company_of(&pool, ana, "11.222.333/0001-81").await;
        let removed = company_of(&pool, ana, "11.222.333/0002-62").await;
        let allowed = company_of(&pool, carla, "11.444.777/0001-61").await;
        let without = company_of(&pool, carla, "11.444.777/0002-42").await;
        for (company_id, code) in [(allowed, "title:read"), (without, "contract:read")] {
            add_member(&pool, carla, company_id, "ana@example.com", &[code]).await;
        }
        let directory = PartyOwnerDirectory::new(pool.clone());
        let read = async |user_id: Uuid| {
            let mut open = directory
                .companies_open_to(user_id, "title:read")
                .await
                .unwrap();
            open.sort();
            open
        };

        let mut expected = vec![owned, removed, allowed];
        expected.sort();
        assert_eq!(read(ana).await, expected);
        assert!(read(Uuid::now_v7()).await.is_empty());

        sqlx::query("UPDATE party.companies SET deleted_at = now() WHERE id = $1")
            .bind(removed)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(
            "UPDATE party.members SET deleted_at = now() WHERE company_id = $1 AND user_id = $2",
        )
        .bind(allowed)
        .bind(ana)
        .execute(&pool)
        .await
        .unwrap();
        assert_eq!(read(ana).await, [owned]);
    }

    #[sqlx::test]
    async fn answers_ownership_and_shared_owners_live_from_party(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let carla = sign_up(&pool, "carla@example.com", "+5514977777777", "11144477735").await;
        let grain = company_of(&pool, ana, "11.222.333/0001-81").await;
        let farm = company_of(&pool, ana, "11.222.333/0002-62").await;
        let third = company_of(&pool, carla, "11.444.777/0001-61").await;
        add_member(&pool, carla, third, "ana@example.com", &["title:read"]).await;
        let directory = PartyOwnerDirectory::new(pool.clone());

        assert!(directory.is_owner(farm, ana).await.unwrap());
        assert!(!directory.is_owner(third, ana).await.unwrap());
        assert!(!directory.is_owner(Uuid::now_v7(), ana).await.unwrap());
        for (company_id, permission, allowed) in [
            (farm, "settlement:create", true),
            (third, "title:read", true),
            (third, "settlement:create", false),
            (Uuid::now_v7(), "title:read", false),
        ] {
            assert_eq!(
                directory.allows(company_id, ana, permission).await.unwrap(),
                allowed,
                "{permission}"
            );
        }
        assert!(directory.share_an_owner(grain, farm).await.unwrap());
        assert!(!directory.share_an_owner(grain, third).await.unwrap());
        assert!(!directory.share_an_owner(grain, grain).await.unwrap());
        assert_eq!(
            directory.company_names(&[farm, third]).await.unwrap().len(),
            2
        );

        sqlx::query("UPDATE party.companies SET deleted_at = now() WHERE id = $1")
            .bind(farm)
            .execute(&pool)
            .await
            .unwrap();

        assert!(!directory.share_an_owner(grain, farm).await.unwrap());
        assert!(!directory.is_owner(farm, ana).await.unwrap());
        assert!(
            !directory
                .company_names(&[farm])
                .await
                .unwrap()
                .contains_key(&farm)
        );
    }
}
