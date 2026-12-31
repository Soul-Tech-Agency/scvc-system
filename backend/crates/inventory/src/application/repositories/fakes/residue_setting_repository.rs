use std::sync::Mutex;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use uuid::Uuid;

use crate::application::repositories::traits::residue_setting_repository::{
    ResidueReport, ResidueSettingChange, ResidueSettingRepository,
};
use crate::enterprise::entities::residue_setting::ResidueSetting;

#[derive(Default)]
pub struct FakeResidueSettingRepository {
    settings: Mutex<Vec<(Uuid, ResidueSetting)>>,
    changed_meanwhile: Mutex<bool>,
    actions: Mutex<Vec<ActionPerformed>>,
    reports: Vec<(Uuid, NaiveDate, NaiveDate, ResidueReport)>,
}

impl FakeResidueSettingRepository {
    pub fn with(self, company_id: Uuid, grain_id: Uuid, residue_id: Option<Uuid>) -> Self {
        self.settings
            .lock()
            .unwrap()
            .push((company_id, ResidueSetting::restore(grain_id, residue_id)));
        self
    }

    pub fn with_report(
        mut self,
        company_id: Uuid,
        (from, to): (NaiveDate, NaiveDate),
        report: ResidueReport,
    ) -> Self {
        self.reports.push((company_id, from, to, report));
        self
    }

    pub fn changed_meanwhile(self) -> Self {
        *self.changed_meanwhile.lock().unwrap() = true;
        self
    }

    pub fn residue_of(&self, company_id: Uuid, grain_id: Uuid) -> Option<Uuid> {
        self.settings
            .lock()
            .unwrap()
            .iter()
            .find(|(company, setting)| {
                *company == company_id && setting.grain_product_id() == grain_id
            })
            .and_then(|(_, setting)| setting.residue_product_id())
    }

    pub fn actions(&self) -> Vec<ActionPerformed> {
        self.actions.lock().unwrap().clone()
    }
}

#[async_trait]
impl ResidueSettingRepository for FakeResidueSettingRepository {
    async fn list(&self, company_id: Uuid) -> Result<Vec<ResidueSetting>, RepositoryError> {
        Ok(self
            .settings
            .lock()
            .unwrap()
            .iter()
            .filter(|(company, _)| *company == company_id)
            .map(|(_, setting)| *setting)
            .collect())
    }

    async fn report(
        &self,
        company_id: Uuid,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<ResidueReport, RepositoryError> {
        Ok(self
            .reports
            .iter()
            .find(|report| (report.0, report.1, report.2) == (company_id, from, to))
            .map(|report| report.3.clone())
            .unwrap_or_default())
    }

    async fn save(
        &self,
        company_id: Uuid,
        changes: &[ResidueSettingChange],
        actions: &[ActionPerformed],
    ) -> Result<(), RepositoryError> {
        if *self.changed_meanwhile.lock().unwrap() {
            return Err(RepositoryError::Conflict("inventory.products".to_string()));
        }
        let mut settings = self.settings.lock().unwrap();
        let unchanged = changes.iter().all(|change| {
            settings.iter().any(|(company, setting)| {
                *company == company_id
                    && setting.grain_product_id() == change.setting.grain_product_id()
                    && setting.residue_product_id() == change.expected_residue_product_id
            })
        });
        if !unchanged {
            return Err(RepositoryError::Conflict("inventory.products".to_string()));
        }
        for change in changes {
            for (company, setting) in settings.iter_mut() {
                if *company == company_id
                    && setting.grain_product_id() == change.setting.grain_product_id()
                {
                    *setting = change.setting;
                }
            }
        }
        drop(settings);
        self.actions.lock().unwrap().extend_from_slice(actions);
        Ok(())
    }
}
