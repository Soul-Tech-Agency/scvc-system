use std::sync::Mutex;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::paginate;
use crate::application::repositories::traits::tax_rule_repository::{
    LAST_VERSION_CONFLICT, RULE_GONE, TaxRuleFilter, TaxRuleRepository, VERSION_DATE_CONFLICT,
    VERSION_GONE, VERSION_IN_USE_CONFLICT, VERSION_STALE_CONFLICT, VersionChange, VersionEdit,
};
use crate::enterprise::entities::tax_rule::{
    TaxRule, TaxRuleRecord, TaxRuleScope, TaxRuleVersion, in_force, next_change,
};
use crate::enterprise::value_objects::destination::Destination;
use crate::enterprise::value_objects::fiscal_operation::FiscalOperation;

#[derive(Default)]
pub struct FakeTaxRuleRepository {
    rules: Mutex<Vec<TaxRule>>,
    versions: Mutex<Vec<TaxRuleVersion>>,
    used: Mutex<Vec<Uuid>>,
    actions: Mutex<Vec<ActionPerformed>>,
}

impl FakeTaxRuleRepository {
    pub fn with(rules: Vec<TaxRule>) -> Self {
        let versions = rules
            .iter()
            .filter_map(|rule| rule.version().cloned())
            .collect();
        Self {
            rules: Mutex::new(rules),
            versions: Mutex::new(versions),
            ..Self::default()
        }
    }

    pub fn stored(&self, id: Uuid) -> Option<TaxRule> {
        self.all().into_iter().find(|rule| rule.id() == id)
    }

    pub fn stored_versions(&self, rule_id: Uuid) -> Vec<TaxRuleVersion> {
        self.versions
            .lock()
            .unwrap()
            .iter()
            .filter(|version| version.rule_id() == rule_id)
            .cloned()
            .collect()
    }

    pub fn use_version(&self, version_id: Uuid) {
        self.used.lock().unwrap().push(version_id);
    }

    pub fn actions(&self) -> Vec<ActionPerformed> {
        self.actions.lock().unwrap().clone()
    }

    fn all(&self) -> Vec<TaxRule> {
        self.rules.lock().unwrap().clone()
    }

    fn at(&self, rule: TaxRule, on: NaiveDate) -> TaxRule {
        let versions = self.stored_versions(rule.id());
        TaxRule::restore(TaxRuleRecord {
            id: rule.id(),
            company_id: rule.company_id(),
            name: rule.name().to_string(),
            scope: rule.scope().clone(),
            revision: rule.revision(),
            version: in_force(&versions, on).cloned(),
            next_change_on: next_change(&versions, on),
            created_at: rule.created_at(),
            deleted_at: rule.deleted_at(),
        })
        .unwrap()
    }

    pub fn bump_revision(&self, rule_id: Uuid) {
        self.bump(rule_id);
    }

    pub fn with_versions(self, extra: Vec<TaxRuleVersion>) -> Self {
        self.versions.lock().unwrap().extend(extra);
        self
    }

    fn bump(&self, rule_id: Uuid) {
        let mut rules = self.rules.lock().unwrap();
        if let Some(index) = rules.iter().position(|rule| rule.id() == rule_id) {
            let rule = &rules[index];
            let bumped = TaxRule::restore(TaxRuleRecord {
                id: rule.id(),
                company_id: rule.company_id(),
                name: rule.name().to_string(),
                scope: rule.scope().clone(),
                revision: rule.revision() + 1,
                version: rule.version().cloned(),
                next_change_on: rule.next_change_on(),
                created_at: rule.created_at(),
                deleted_at: rule.deleted_at(),
            })
            .unwrap();
            rules[index] = bumped;
        }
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
        on: NaiveDate,
    ) -> Result<Option<TaxRule>, RepositoryError> {
        Ok(self
            .all()
            .into_iter()
            .find(|rule| rule.company_id() == company_id && rule.id() == id && !rule.is_removed())
            .map(|rule| self.at(rule, on)))
    }

    async fn find_any(
        &self,
        company_id: Uuid,
        id: Uuid,
        on: NaiveDate,
    ) -> Result<Option<TaxRule>, RepositoryError> {
        Ok(self
            .all()
            .into_iter()
            .find(|rule| rule.company_id() == company_id && rule.id() == id)
            .map(|rule| self.at(rule, on)))
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
        on: NaiveDate,
    ) -> Result<Vec<TaxRule>, RepositoryError> {
        Ok(self
            .all()
            .into_iter()
            .filter(|rule| rule.company_id() == company_id && ids.contains(&rule.id()))
            .map(|rule| self.at(rule, on))
            .collect())
    }

    async fn find_with_version(
        &self,
        company_id: Uuid,
        version_id: Uuid,
    ) -> Result<Option<TaxRule>, RepositoryError> {
        let version = self
            .versions
            .lock()
            .unwrap()
            .iter()
            .find(|version| version.id() == version_id && version.company_id() == company_id)
            .cloned();
        let Some(version) = version else {
            return Ok(None);
        };
        Ok(self.stored(version.rule_id()).map(|rule| {
            TaxRule::restore(TaxRuleRecord {
                id: rule.id(),
                company_id: rule.company_id(),
                name: rule.name().to_string(),
                scope: rule.scope().clone(),
                revision: rule.revision(),
                version: Some(version),
                next_change_on: None,
                created_at: rule.created_at(),
                deleted_at: rule.deleted_at(),
            })
            .unwrap()
        }))
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &TaxRuleFilter,
        page: &PageRequest,
        on: NaiveDate,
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
        let rules = rules.into_iter().map(|rule| self.at(rule, on)).collect();
        Ok(paginate(rules, page))
    }

    async fn of_scope(
        &self,
        company_id: Uuid,
        operation: FiscalOperation,
        profile_id: Uuid,
        destination: Destination,
        on: NaiveDate,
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
            .map(|rule| self.at(rule, on))
            .filter(|rule| rule.version().is_some())
            .collect())
    }

    async fn versions(
        &self,
        company_id: Uuid,
        rule_id: Uuid,
    ) -> Result<Vec<TaxRuleVersion>, RepositoryError> {
        let mut versions: Vec<TaxRuleVersion> = self
            .stored_versions(rule_id)
            .into_iter()
            .filter(|version| version.company_id() == company_id && version.deleted_at().is_none())
            .collect();
        versions.sort_by_key(|version| (version.valid_from(), version.id()));
        Ok(versions)
    }

    async fn version(
        &self,
        company_id: Uuid,
        rule_id: Uuid,
        version_id: Uuid,
    ) -> Result<Option<TaxRuleVersion>, RepositoryError> {
        Ok(self.stored_versions(rule_id).into_iter().find(|version| {
            version.company_id() == company_id
                && version.id() == version_id
                && version.deleted_at().is_none()
        }))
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
        if let Some(version) = rule.version() {
            self.versions.lock().unwrap().push(version.clone());
        }
        self.actions.lock().unwrap().push(action.clone());
        Ok(())
    }

    async fn save(
        &self,
        rule: &TaxRule,
        version: Option<VersionEdit<'_>>,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        if let Some(stored) = self
            .rules
            .lock()
            .unwrap()
            .iter()
            .find(|stored| stored.id() == rule.id() && stored.company_id() == rule.company_id())
        {
            if stored.is_removed() {
                return Err(RepositoryError::Conflict(RULE_GONE.to_string()));
            }
            if stored.revision() != rule.revision() {
                return Err(RepositoryError::Conflict("fiscal.tax_rules".to_string()));
            }
        }
        if let Some(VersionEdit {
            before,
            after: version,
        }) = version
        {
            let mut versions = self.versions.lock().unwrap();
            let Some(current) = versions.iter().find(|stored| {
                stored.id() == before.id()
                    && stored.rule_id() == before.rule_id()
                    && stored.company_id() == before.company_id()
                    && stored.deleted_at().is_none()
            }) else {
                return Err(RepositoryError::Conflict(VERSION_GONE.to_string()));
            };
            if current != before {
                return Err(RepositoryError::Conflict(
                    VERSION_STALE_CONFLICT.to_string(),
                ));
            }
            if self.used.lock().unwrap().contains(&version.id()) {
                return Err(RepositoryError::Conflict(
                    VERSION_IN_USE_CONFLICT.to_string(),
                ));
            }
            if let Some(index) = versions
                .iter()
                .position(|stored| stored.id() == version.id())
            {
                versions[index] = version.clone();
            }
        }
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
        self.bump(rule.id());
        self.actions.lock().unwrap().push(action.clone());
        Ok(())
    }

    async fn change_version(
        &self,
        change: VersionChange<'_>,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let target = change.target();
        if !self.rules.lock().unwrap().iter().any(|stored| {
            stored.id() == target.rule_id()
                && stored.company_id() == target.company_id()
                && !stored.is_removed()
        }) {
            return Err(RepositoryError::Conflict(RULE_GONE.to_string()));
        }
        let mut versions = self.versions.lock().unwrap();
        let live = |stored: &TaxRuleVersion| {
            stored.rule_id() == target.rule_id() && stored.deleted_at().is_none()
        };
        if let VersionChange::Update { before, .. } | VersionChange::Remove { before, .. } = change
        {
            let Some(current) = versions.iter().find(|stored| {
                live(stored)
                    && stored.id() == before.id()
                    && stored.company_id() == before.company_id()
            }) else {
                return Err(RepositoryError::Conflict(VERSION_GONE.to_string()));
            };
            if current != before {
                return Err(RepositoryError::Conflict(
                    VERSION_STALE_CONFLICT.to_string(),
                ));
            }
        }
        match change {
            VersionChange::Register(version) => {
                if versions
                    .iter()
                    .any(|stored| live(stored) && stored.valid_from() == version.valid_from())
                {
                    return Err(RepositoryError::Conflict(VERSION_DATE_CONFLICT.to_string()));
                }
                versions.push(version.clone());
            }
            VersionChange::Update { after: version, .. } => {
                if self.used.lock().unwrap().contains(&version.id()) {
                    return Err(RepositoryError::Conflict(
                        VERSION_IN_USE_CONFLICT.to_string(),
                    ));
                }
                if versions.iter().any(|stored| {
                    live(stored)
                        && stored.id() != version.id()
                        && stored.valid_from() == version.valid_from()
                }) {
                    return Err(RepositoryError::Conflict(VERSION_DATE_CONFLICT.to_string()));
                }
                if let Some(index) = versions
                    .iter()
                    .position(|stored| stored.id() == version.id())
                {
                    versions[index] = version.clone();
                }
            }
            VersionChange::Remove { after: version, .. } => {
                if self.used.lock().unwrap().contains(&version.id()) {
                    return Err(RepositoryError::Conflict(
                        VERSION_IN_USE_CONFLICT.to_string(),
                    ));
                }
                if versions.iter().filter(|stored| live(stored)).count() <= 1 {
                    return Err(RepositoryError::Conflict(LAST_VERSION_CONFLICT.to_string()));
                }
                if let Some(index) = versions
                    .iter()
                    .position(|stored| stored.id() == version.id())
                {
                    versions[index] = version.clone();
                }
            }
        }
        drop(versions);
        self.bump(target.rule_id());
        self.actions.lock().unwrap().push(action.clone());
        Ok(())
    }
}
