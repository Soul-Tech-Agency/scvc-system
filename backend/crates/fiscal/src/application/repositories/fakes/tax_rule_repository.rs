use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::paginate;
use crate::application::repositories::traits::tax_rule_repository::{
    TaxRuleFilter, TaxRuleRepository,
};
use crate::enterprise::entities::tax_rule::{TaxRule, TaxRuleScope};
use crate::enterprise::value_objects::destination::Destination;
use crate::enterprise::value_objects::fiscal_operation::FiscalOperation;

#[derive(Default)]
pub struct FakeTaxRuleRepository {
    rules: Mutex<Vec<TaxRule>>,
    actions: Mutex<Vec<ActionPerformed>>,
}

impl FakeTaxRuleRepository {
    pub fn with(rules: Vec<TaxRule>) -> Self {
        Self {
            rules: Mutex::new(rules),
            ..Self::default()
        }
    }

    pub fn stored(&self, id: Uuid) -> Option<TaxRule> {
        self.all().into_iter().find(|rule| rule.id() == id)
    }

    pub fn actions(&self) -> Vec<ActionPerformed> {
        self.actions.lock().unwrap().clone()
    }

    fn all(&self) -> Vec<TaxRule> {
        self.rules.lock().unwrap().clone()
    }

    fn conflicts(stored: &TaxRule, other: &TaxRule) -> bool {
        stored.id() != other.id()
            && stored.company_id() == other.company_id()
            && !stored.is_removed()
            && !other.is_removed()
            && (stored.name() == other.name() || stored.scope() == other.scope())
    }
}

#[async_trait]
impl TaxRuleRepository for FakeTaxRuleRepository {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<TaxRule>, RepositoryError> {
        Ok(self
            .all()
            .into_iter()
            .find(|rule| rule.company_id() == company_id && rule.id() == id && !rule.is_removed()))
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<TaxRule>, RepositoryError> {
        Ok(self
            .all()
            .into_iter()
            .filter(|rule| rule.company_id() == company_id && ids.contains(&rule.id()))
            .collect())
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &TaxRuleFilter,
        page: &PageRequest,
    ) -> Result<Page<TaxRule>, RepositoryError> {
        let mut rules: Vec<TaxRule> = self
            .all()
            .into_iter()
            .filter(|rule| rule.company_id() == company_id && !rule.is_removed())
            .filter(|rule| {
                filter
                    .operation
                    .is_none_or(|value| rule.scope().operation == value)
            })
            .filter(|rule| {
                filter
                    .profile_id
                    .is_none_or(|value| rule.scope().profile_id == value)
            })
            .filter(|rule| {
                filter
                    .destination
                    .is_none_or(|value| rule.scope().destination == value)
            })
            .filter(|rule| {
                filter
                    .ncm
                    .as_ref()
                    .is_none_or(|value| rule.scope().ncm.as_ref() == Some(value))
            })
            .collect();
        rules.sort_by_key(|rule| std::cmp::Reverse((rule.created_at(), rule.id())));
        Ok(paginate(rules, page))
    }

    async fn of_scope(
        &self,
        company_id: Uuid,
        operation: FiscalOperation,
        profile_id: Uuid,
        destination: Destination,
    ) -> Result<Vec<TaxRule>, RepositoryError> {
        Ok(self
            .all()
            .into_iter()
            .filter(|rule| {
                rule.company_id() == company_id
                    && !rule.is_removed()
                    && rule.scope().operation == operation
                    && rule.scope().profile_id == profile_id
                    && rule.scope().destination == destination
            })
            .collect())
    }

    async fn name_taken(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        Ok(self.all().iter().any(|rule| {
            rule.company_id() == company_id
                && !rule.is_removed()
                && rule.name() == name
                && Some(rule.id()) != except
        }))
    }

    async fn scope_taken(
        &self,
        company_id: Uuid,
        scope: &TaxRuleScope,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        Ok(self.all().iter().any(|rule| {
            rule.company_id() == company_id
                && !rule.is_removed()
                && rule.scope() == scope
                && Some(rule.id()) != except
        }))
    }

    async fn register(
        &self,
        rule: &TaxRule,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut rules = self.rules.lock().unwrap();
        if rules
            .iter()
            .any(|stored| stored.id() == rule.id() || Self::conflicts(stored, rule))
        {
            return Err(RepositoryError::Conflict("fiscal.tax_rules".to_string()));
        }
        rules.push(rule.clone());
        drop(rules);
        self.actions.lock().unwrap().push(action.clone());
        Ok(())
    }

    async fn save(&self, rule: &TaxRule, action: &ActionPerformed) -> Result<(), RepositoryError> {
        let mut rules = self.rules.lock().unwrap();
        let Some(index) = rules.iter().position(|stored| {
            stored.id() == rule.id() && stored.company_id() == rule.company_id()
        }) else {
            return Err(RepositoryError::Conflict("fiscal.tax_rules".to_string()));
        };
        if rules.iter().any(|stored| Self::conflicts(stored, rule)) {
            return Err(RepositoryError::Conflict("fiscal.tax_rules".to_string()));
        }
        rules[index] = rule.clone();
        drop(rules);
        self.actions.lock().unwrap().push(action.clone());
        Ok(())
    }
}
