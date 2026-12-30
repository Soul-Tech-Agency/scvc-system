use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{Attempt, CLAIMED, Stored};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::store::{FakeStore, conflict, paginate};
use crate::application::repositories::traits::time_punch_repository::{
    OWN_CHANGES_MAX, OwnAdjustment, PUNCHES_CHANGED, PunchFilter, TimePunchRepository, ValidSpan,
};
use crate::enterprise::entities::time_punch::TimePunch;
use crate::enterprise::entities::time_punch_adjustment::TimePunchAdjustment;
use crate::enterprise::value_objects::month::Month;

impl FakeStore {
    pub(super) fn is_user_of(&self, employee_id: Uuid, user_id: Uuid) -> bool {
        self.employees()
            .iter()
            .any(|employee| employee.id() == employee_id && employee.user_id() == Some(user_id))
    }

    fn adjusted(&self, punch_id: Uuid) -> bool {
        self.adjustments().iter().any(|adjustment| {
            adjustment.punch_id() == punch_id && adjustment.kind().marks_adjusted()
        })
    }

    fn guard(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
        closed_months: Option<&[Month]>,
    ) -> Result<(), RepositoryError> {
        if !self.employee_is_live(company_id, employee_id) {
            return Err(conflict("staff.employees"));
        }
        if closed_months.is_some_and(|months| {
            let mut expected = months.to_vec();
            expected.sort();
            expected != self.open_months(employee_id)
        }) {
            return Err(conflict("staff.time_sheet_closings"));
        }
        Ok(())
    }
}

fn sorted(mut punches: Vec<TimePunch>) -> Vec<TimePunch> {
    punches.sort_by_key(|punch| (punch.punched_at(), punch.id()));
    punches
}

fn chain_start(sorted_punches: &[TimePunch], from: DateTime<Utc>) -> Option<DateTime<Utc>> {
    let valid: Vec<DateTime<Utc>> = sorted_punches
        .iter()
        .filter(|punch| !punch.disregarded() && punch.punched_at() < from)
        .map(TimePunch::punched_at)
        .collect();
    valid
        .iter()
        .enumerate()
        .filter(|(index, at)| *index == 0 || **at - valid[*index - 1] > chrono::Duration::hours(24))
        .map(|(_, at)| *at)
        .max()
}

#[async_trait]
impl TimePunchRepository for FakeStore {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<TimePunch>, RepositoryError> {
        Ok(self
            .punch(id)
            .filter(|punch| punch.company_id() == company_id))
    }

    async fn has_punches(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
    ) -> Result<bool, RepositoryError> {
        Ok(self
            .punches()
            .iter()
            .any(|punch| punch.company_id() == company_id && punch.employee_id() == employee_id))
    }

    async fn valid_span(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
    ) -> Result<Option<ValidSpan>, RepositoryError> {
        let times: Vec<DateTime<Utc>> = self
            .punches()
            .iter()
            .filter(|punch| {
                punch.company_id() == company_id
                    && punch.employee_id() == employee_id
                    && !punch.disregarded()
            })
            .map(TimePunch::punched_at)
            .collect();
        Ok(times
            .iter()
            .min()
            .zip(times.iter().max())
            .map(|(first, last)| ValidSpan {
                first: *first,
                last: *last,
            }))
    }

    async fn last_valid(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
    ) -> Result<Option<Uuid>, RepositoryError> {
        Ok(self
            .punches()
            .iter()
            .filter(|punch| {
                punch.company_id() == company_id
                    && punch.employee_id() == employee_id
                    && !punch.disregarded()
            })
            .max_by_key(|punch| (punch.punched_at(), punch.id()))
            .map(TimePunch::id))
    }

    async fn oldest_role_to_check(
        &self,
        company_id: Uuid,
    ) -> Result<Option<DateTime<Utc>>, RepositoryError> {
        Ok(self
            .punches()
            .iter()
            .filter(|punch| punch.company_id() == company_id && !punch.disregarded())
            .filter(|punch| punch.role_to_check())
            .filter(|punch| self.employee_is_live(company_id, punch.employee_id()))
            .map(TimePunch::punched_at)
            .min())
    }

    async fn for_pairing(
        &self,
        company_id: Uuid,
        employee_ids: &[Uuid],
        from: DateTime<Utc>,
        to: Option<DateTime<Utc>>,
    ) -> Result<Vec<TimePunch>, RepositoryError> {
        let of_company: Vec<TimePunch> = self
            .punches()
            .into_iter()
            .filter(|punch| {
                punch.company_id() == company_id && employee_ids.contains(&punch.employee_id())
            })
            .collect();
        let mut loaded = Vec::new();
        for employee_id in employee_ids {
            let own = sorted(
                of_company
                    .iter()
                    .filter(|punch| punch.employee_id() == *employee_id)
                    .cloned()
                    .collect(),
            );
            let start = chain_start(&own, from).unwrap_or(from);
            loaded.extend(own.into_iter().filter(|punch| {
                punch.punched_at() >= start && to.is_none_or(|to| punch.punched_at() < to)
            }));
        }
        Ok(sorted(loaded))
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &PunchFilter,
        page: &PageRequest,
    ) -> Result<Page<TimePunch>, RepositoryError> {
        let punches = sorted(
            self.punches()
                .into_iter()
                .filter(|punch| punch.company_id() == company_id)
                .filter(|punch| {
                    filter
                        .employee_id
                        .is_none_or(|id| punch.employee_id() == id)
                })
                .filter(|punch| filter.from.is_none_or(|from| punch.punched_at() >= from))
                .filter(|punch| filter.to.is_none_or(|to| punch.punched_at() < to))
                .filter(|punch| {
                    filter
                        .adjusted
                        .is_none_or(|adjusted| self.adjusted(punch.id()) == adjusted)
                })
                .collect(),
        );
        Ok(paginate(punches, page))
    }

    async fn adjustments(
        &self,
        company_id: Uuid,
        punch_ids: &[Uuid],
    ) -> Result<Vec<TimePunchAdjustment>, RepositoryError> {
        let mut adjustments: Vec<TimePunchAdjustment> = FakeStore::adjustments(self)
            .into_iter()
            .filter(|adjustment| {
                adjustment.company_id() == company_id && punch_ids.contains(&adjustment.punch_id())
            })
            .collect();
        adjustments.sort_by_key(|adjustment| (adjustment.created_at(), adjustment.id()));
        Ok(adjustments)
    }

    async fn own_adjustments(
        &self,
        company_id: Uuid,
        since: DateTime<Utc>,
    ) -> Result<Vec<OwnAdjustment>, RepositoryError> {
        let punches = self.punches();
        let mut own: Vec<OwnAdjustment> = FakeStore::adjustments(self)
            .into_iter()
            .filter(|adjustment| {
                adjustment.company_id() == company_id && adjustment.created_at() >= since
            })
            .filter_map(|adjustment| {
                let punch = punches
                    .iter()
                    .find(|punch| punch.id() == adjustment.punch_id())?;
                self.is_user_of(punch.employee_id(), adjustment.adjusted_by())
                    .then(|| OwnAdjustment {
                        punched_at: punch.punched_at(),
                        adjustment,
                    })
            })
            .collect();
        own.sort_by_key(|own| {
            std::cmp::Reverse((own.adjustment.created_at(), own.adjustment.id()))
        });
        own.truncate(OWN_CHANGES_MAX);
        Ok(own)
    }

    async fn register(
        &self,
        punch: &TimePunch,
        adjustment: Option<&TimePunchAdjustment>,
        closed_months: Option<&[Month]>,
        last_punch: Option<Option<Uuid>>,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        self.guard(punch.company_id(), punch.employee_id(), closed_months)?;
        if let Some(expected) = last_punch
            && self
                .last_valid(punch.company_id(), punch.employee_id())
                .await?
                != expected
        {
            return Err(conflict(PUNCHES_CHANGED));
        }
        self.add_punch(punch.clone());
        if let Some(adjustment) = adjustment {
            self.add_adjustment(adjustment.clone());
        }
        self.record(action);
        Ok(())
    }

    async fn register_attempt(
        &self,
        punch: &TimePunch,
        adjustment: Option<&TimePunchAdjustment>,
        closed_months: Option<&[Month]>,
        last_punch: Option<Option<Uuid>>,
        action: &ActionPerformed,
        attempt: &Attempt,
    ) -> Result<(), RepositoryError> {
        if self.find_attempt(attempt).await?.is_some() {
            return Err(conflict(CLAIMED));
        }
        TimePunchRepository::register(self, punch, adjustment, closed_months, last_punch, action)
            .await?;
        self.attempts
            .lock()
            .unwrap()
            .push((attempt.clone(), punch.id()));
        Ok(())
    }

    async fn find_attempt(&self, attempt: &Attempt) -> Result<Option<Stored>, RepositoryError> {
        Ok(self
            .attempts
            .lock()
            .unwrap()
            .iter()
            .find(|(saved, _)| {
                (saved.company_id, saved.caller_id, saved.key)
                    == (attempt.company_id, attempt.caller_id, attempt.key)
            })
            .map(|(saved, record_id)| Stored {
                request_hash: saved.request_hash.clone(),
                record_id: *record_id,
            }))
    }

    async fn save(
        &self,
        punch: &TimePunch,
        adjustment: Option<&TimePunchAdjustment>,
        closed_months: &[Month],
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        self.guard(punch.company_id(), punch.employee_id(), Some(closed_months))?;
        let mut punches = self.punches.lock().unwrap();
        let Some(index) = punches.iter().position(|stored| {
            stored.id() == punch.id()
                && stored.company_id() == punch.company_id()
                && stored.version() == punch.version()
        }) else {
            return Err(conflict("staff.time_punches"));
        };
        let mut saved = punch.clone();
        saved.mark_saved();
        punches[index] = saved;
        drop(punches);
        if let Some(adjustment) = adjustment {
            self.add_adjustment(adjustment.clone());
        }
        self.record(action);
        Ok(())
    }
}
