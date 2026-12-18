use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::{CallerKind, Page, PageRequest, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::PartyAuthActorDirectory;

/// `fiscal::TaxRuleHistory` over `audit::entity_changes`: the tax rule's change records of the
/// company, named through `audit::ActorDirectory`.
pub struct AuditTaxRuleHistory {
    pool: PgPool,
    actors: PartyAuthActorDirectory,
}

impl AuditTaxRuleHistory {
    pub fn new(pool: PgPool) -> Self {
        Self {
            actors: PartyAuthActorDirectory::new(pool.clone()),
            pool,
        }
    }
}

#[async_trait]
impl fiscal::TaxRuleHistory for AuditTaxRuleHistory {
    async fn changes(
        &self,
        company_id: Uuid,
        rule_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<fiscal::TaxRuleChange>, UseCaseError> {
        let changes = audit::entity_changes(
            &self.pool,
            company_id,
            fiscal::TAX_RULE_HISTORY_ENTITY,
            rule_id,
            fiscal::TAX_RULE_HISTORY_ACTION_PREFIX,
            page,
        )
        .await
        .map_err(|error| UseCaseError::Gateway {
            service: "audit",
            source: Box::new(error),
        })?;

        let mut user_ids: Vec<Uuid> = changes
            .items
            .iter()
            .filter_map(|change| match change.actor {
                CallerKind::User(id) => Some(id),
                _ => None,
            })
            .collect();
        user_ids.sort_unstable();
        user_ids.dedup();
        let names: HashMap<Uuid, String> = if user_ids.is_empty() {
            HashMap::new()
        } else {
            audit::ActorDirectory::user_names(&self.actors, &user_ids).await?
        };

        Ok(Page {
            items: changes
                .items
                .into_iter()
                .map(|change| fiscal::TaxRuleChange {
                    actor_name: match change.actor {
                        CallerKind::User(id) => names.get(&id).cloned(),
                        _ => None,
                    },
                    action: change.action,
                    by_assistant: change.by_assistant,
                    before: change.before,
                    after: change.after,
                    at: change.at,
                })
                .collect(),
            total: changes.total,
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::{TimeDelta, Utc};
    use fiscal::TaxRuleHistory as _;
    use serde_json::json;

    use super::*;
    use crate::adapters::testing::sign_up;

    struct Seed {
        company_id: Uuid,
        rule_id: Uuid,
        action: &'static str,
        actor: CallerKind,
        assistant: bool,
        seconds_ago: i64,
    }

    async fn ready(pool: &PgPool) {
        audit::migrate(pool).await.unwrap();
        party::migrate(pool).await.unwrap();
        auth::migrate(pool).await.unwrap();
        audit::ensure_partitions(pool.clone(), None).await.unwrap();
    }

    async fn seed(pool: &PgPool, seed: Seed) {
        let (kind, actor_id) = match seed.actor {
            CallerKind::User(id) => ("user", Some(id)),
            CallerKind::Integration(id) => ("integration", Some(id)),
            CallerKind::System => ("system", None),
            CallerKind::Anonymous => ("anonymous", None),
        };
        sqlx::query(
            "INSERT INTO audit.change_records
               (id, request_id, company_id, actor_kind, actor_id, action, entity, entity_id,
                before, after, personal_fields, subject_ids, assistant_connection_id, occurred_at)
             VALUES ($1, NULL, $2, $3, $4, $5, 'tax_rule', $6, $7, $8, '{}', '{}', $9, $10)",
        )
        .bind(Uuid::now_v7())
        .bind(seed.company_id)
        .bind(kind)
        .bind(actor_id)
        .bind(seed.action)
        .bind(seed.rule_id)
        .bind(json!({ "cfop": "5102" }))
        .bind(json!({ "cfop": "5101" }))
        .bind(seed.assistant.then(Uuid::now_v7))
        .bind(Utc::now() - TimeDelta::seconds(seed.seconds_ago))
        .execute(pool)
        .await
        .unwrap();
    }

    fn page(page: u32, per_page: u32) -> PageRequest {
        PageRequest::new(Some(page), Some(per_page)).unwrap()
    }

    fn change(company_id: Uuid, rule_id: Uuid, action: &'static str, seconds_ago: i64) -> Seed {
        Seed {
            company_id,
            rule_id,
            action,
            actor: CallerKind::System,
            assistant: false,
            seconds_ago,
        }
    }

    #[sqlx::test]
    async fn names_the_user_and_leaves_keys_and_the_system_unnamed(pool: PgPool) {
        ready(&pool).await;
        let user = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let (company_id, rule_id) = (Uuid::now_v7(), Uuid::now_v7());
        seed(
            &pool,
            Seed {
                actor: CallerKind::User(user),
                assistant: true,
                ..change(company_id, rule_id, "fiscal.tax_rule.register", 30)
            },
        )
        .await;
        seed(
            &pool,
            Seed {
                actor: CallerKind::Integration(Uuid::now_v7()),
                ..change(company_id, rule_id, "fiscal.tax_rule.update", 20)
            },
        )
        .await;
        seed(
            &pool,
            change(company_id, rule_id, "fiscal.tax_rule.update", 10),
        )
        .await;

        let history = AuditTaxRuleHistory::new(pool)
            .changes(company_id, rule_id, &page(1, 20))
            .await
            .unwrap();

        assert_eq!(history.total, 3);
        let named: Vec<_> = history
            .items
            .iter()
            .map(|change| (change.actor_name.as_deref(), change.by_assistant))
            .collect();
        assert_eq!(
            named,
            [(None, false), (None, false), (Some("Pessoa"), true)]
        );
        assert_eq!(history.items[2].action, "fiscal.tax_rule.register");
        assert_eq!(history.items[2].before, Some(json!({ "cfop": "5102" })));
        assert_eq!(history.items[2].after, Some(json!({ "cfop": "5101" })));
    }

    #[sqlx::test]
    async fn leaves_out_another_company_record_under_the_same_rule_id(pool: PgPool) {
        ready(&pool).await;
        let (company_id, rule_id) = (Uuid::now_v7(), Uuid::now_v7());
        seed(
            &pool,
            change(Uuid::now_v7(), rule_id, "fiscal.tax_rule.update", 10),
        )
        .await;

        let history = AuditTaxRuleHistory::new(pool)
            .changes(company_id, rule_id, &page(1, 20))
            .await
            .unwrap();

        assert_eq!(
            history,
            Page {
                items: Vec::new(),
                total: 0
            }
        );
    }

    #[sqlx::test]
    async fn pages_the_history_newest_first(pool: PgPool) {
        ready(&pool).await;
        let (company_id, rule_id) = (Uuid::now_v7(), Uuid::now_v7());
        seed(
            &pool,
            change(company_id, rule_id, "fiscal.tax_rule.register", 30),
        )
        .await;
        seed(
            &pool,
            change(company_id, rule_id, "fiscal.tax_rule.update", 20),
        )
        .await;
        seed(
            &pool,
            change(company_id, rule_id, "fiscal.tax_rule.remove", 10),
        )
        .await;
        let history = AuditTaxRuleHistory::new(pool);

        let first = history
            .changes(company_id, rule_id, &page(1, 2))
            .await
            .unwrap();
        let second = history
            .changes(company_id, rule_id, &page(2, 2))
            .await
            .unwrap();

        let actions = |page: &Page<fiscal::TaxRuleChange>| {
            page.items
                .iter()
                .map(|change| change.action.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!((first.total, second.total), (3, 3));
        assert_eq!(
            actions(&first),
            ["fiscal.tax_rule.remove", "fiscal.tax_rule.update"]
        );
        assert_eq!(actions(&second), ["fiscal.tax_rule.register"]);
    }

    #[sqlx::test]
    async fn matches_only_the_tax_rule_actions(pool: PgPool) {
        ready(&pool).await;
        let (company_id, rule_id) = (Uuid::now_v7(), Uuid::now_v7());
        for action in [
            "fiscal.tax_rule_version.register",
            "fiscal.taxXrule.update",
            "fiscal.tax_rules.update",
            "fiscal.invoice.update",
            "fiscal.tax_rule.update",
        ] {
            seed(&pool, change(company_id, rule_id, action, 10)).await;
        }

        let history = AuditTaxRuleHistory::new(pool)
            .changes(company_id, rule_id, &page(1, 20))
            .await
            .unwrap();

        assert_eq!(history.total, 1);
        assert_eq!(history.items[0].action, "fiscal.tax_rule.update");
    }

    #[sqlx::test]
    async fn a_failed_audit_read_is_a_gateway_error(pool: PgPool) {
        let history = AuditTaxRuleHistory::new(pool);

        let error = history
            .changes(Uuid::now_v7(), Uuid::now_v7(), &page(1, 20))
            .await
            .unwrap_err();

        assert!(matches!(
            error,
            UseCaseError::Gateway {
                service: "audit",
                ..
            }
        ));
    }
}
