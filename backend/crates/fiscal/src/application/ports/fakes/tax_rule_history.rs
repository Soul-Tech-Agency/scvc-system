use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{Page, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::ports::tax_rule_history::{TaxRuleChange, TaxRuleHistory};

#[derive(Default)]
pub struct FakeTaxRuleHistory {
    changes: Vec<(Uuid, Uuid, TaxRuleChange)>,
    asked: Mutex<Vec<(Uuid, Uuid)>>,
}

impl FakeTaxRuleHistory {
    pub fn with(mut self, company_id: Uuid, rule_id: Uuid, change: TaxRuleChange) -> Self {
        self.changes.push((company_id, rule_id, change));
        self
    }

    pub fn asked(&self) -> Vec<(Uuid, Uuid)> {
        self.asked.lock().unwrap().clone()
    }
}

#[async_trait]
impl TaxRuleHistory for FakeTaxRuleHistory {
    async fn changes(
        &self,
        company_id: Uuid,
        rule_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<TaxRuleChange>, UseCaseError> {
        self.asked.lock().unwrap().push((company_id, rule_id));
        let mut items: Vec<TaxRuleChange> = self
            .changes
            .iter()
            .filter(|(company, rule, _)| *company == company_id && *rule == rule_id)
            .map(|(_, _, change)| change.clone())
            .collect();
        items.sort_by_key(|change| std::cmp::Reverse(change.at));
        let total = items.len() as i64;
        let items = items
            .into_iter()
            .skip(usize::try_from(page.offset()).unwrap_or(0))
            .take(usize::try_from(page.limit()).unwrap_or(0))
            .collect();
        Ok(Page { items, total })
    }
}
