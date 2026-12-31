use chrono::{DateTime, TimeDelta, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::company_export::export_file::ExportFile;
use crate::enterprise::value_objects::company_export::export_status::ExportStatus;
use crate::enterprise::value_objects::company_export::refusal::Refusal;

pub const RETENTION_DAYS: i64 = 30;
pub const FIRST_RETRY_MINUTES: i64 = 1;
pub const MAX_RETRY_MINUTES: i64 = 60;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Retry {
    last_error: String,
    next_attempt_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Stage {
    Building {
        retry: Option<Retry>,
    },
    Ready {
        file: ExportFile,
        ready_at: DateTime<Utc>,
        expires_at: DateTime<Utc>,
    },
    Expired {
        ready_at: DateTime<Utc>,
        expires_at: DateTime<Utc>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompanyExport {
    id: Uuid,
    company_id: Uuid,
    purge_request_id: Uuid,
    company_name: String,
    requested_by: Uuid,
    owner_ids: Vec<Uuid>,
    other_downloader_ids: Vec<Uuid>,
    attempts: i32,
    stage: Stage,
    requester_purged_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
}

pub struct NewCompanyExport {
    pub company_id: Uuid,
    pub purge_request_id: Uuid,
    pub company_name: String,
    pub requested_by: Uuid,
    pub owner_ids: Vec<Uuid>,
}

pub struct CompanyExportRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub purge_request_id: Uuid,
    pub company_name: String,
    pub requested_by: Uuid,
    pub owner_ids: Vec<Uuid>,
    pub other_downloader_ids: Vec<Uuid>,
    pub status: ExportStatus,
    pub attempts: i32,
    pub last_error: Option<String>,
    pub next_attempt_at: Option<DateTime<Utc>>,
    pub file: Option<ExportFile>,
    pub ready_at: Option<DateTime<Utc>>,
    pub expires_at: Option<DateTime<Utc>>,
    pub requester_purged_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

pub fn retry_delay(attempts: i32) -> TimeDelta {
    let doublings = u32::try_from(attempts.saturating_sub(1))
        .unwrap_or(0)
        .min(16);
    TimeDelta::minutes(
        FIRST_RETRY_MINUTES
            .saturating_mul(1_i64 << doublings)
            .min(MAX_RETRY_MINUTES),
    )
}

impl CompanyExport {
    pub fn new(fields: NewCompanyExport) -> Result<Self, DomainError> {
        let mut other_downloader_ids = Vec::new();
        for owner_id in &fields.owner_ids {
            if *owner_id != fields.requested_by && !other_downloader_ids.contains(owner_id) {
                other_downloader_ids.push(*owner_id);
            }
        }
        Ok(Self {
            id: Uuid::now_v7(),
            company_id: fields.company_id,
            purge_request_id: fields.purge_request_id,
            company_name: company_name(fields.company_name)?,
            requested_by: fields.requested_by,
            owner_ids: fields.owner_ids,
            other_downloader_ids,
            attempts: 0,
            stage: Stage::Building { retry: None },
            requester_purged_at: None,
            created_at: shared_kernel::now(),
        })
    }

    pub fn restore(record: CompanyExportRecord) -> Result<Self, DomainError> {
        if record.attempts < 0 {
            return Err(DomainError::Invalid {
                field: "attempts",
                message: "O número de tentativas da exportação é inválido.".to_string(),
            });
        }
        let retry = match (record.last_error, record.next_attempt_at) {
            (None, None) => None,
            (Some(last_error), Some(next_attempt_at)) if !last_error.trim().is_empty() => {
                Some(Retry {
                    last_error,
                    next_attempt_at,
                })
            }
            _ => return Err(mismatch()),
        };
        let stage = match (
            record.status,
            record.file,
            record.ready_at,
            record.expires_at,
            retry,
        ) {
            (ExportStatus::Building, None, None, None, retry)
                if retry.is_some() == (record.attempts > 0) =>
            {
                Stage::Building { retry }
            }
            (ExportStatus::Ready, Some(file), Some(ready_at), Some(expires_at), None) => {
                Stage::Ready {
                    file,
                    ready_at,
                    expires_at,
                }
            }
            (ExportStatus::Expired, None, Some(ready_at), Some(expires_at), None) => {
                Stage::Expired {
                    ready_at,
                    expires_at,
                }
            }
            _ => return Err(mismatch()),
        };

        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            purge_request_id: record.purge_request_id,
            company_name: company_name(record.company_name)?,
            requested_by: record.requested_by,
            owner_ids: record.owner_ids,
            other_downloader_ids: record.other_downloader_ids,
            attempts: record.attempts,
            stage,
            requester_purged_at: record.requester_purged_at,
            created_at: record.created_at,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn purge_request_id(&self) -> Uuid {
        self.purge_request_id
    }

    pub fn company_name(&self) -> &str {
        &self.company_name
    }

    pub fn requested_by(&self) -> Uuid {
        self.requested_by
    }

    pub fn owner_ids(&self) -> &[Uuid] {
        &self.owner_ids
    }

    pub fn other_downloader_ids(&self) -> &[Uuid] {
        &self.other_downloader_ids
    }

    pub fn status(&self) -> ExportStatus {
        match self.stage {
            Stage::Building { .. } => ExportStatus::Building,
            Stage::Ready { .. } => ExportStatus::Ready,
            Stage::Expired { .. } => ExportStatus::Expired,
        }
    }

    pub fn attempts(&self) -> i32 {
        self.attempts
    }

    pub fn last_error(&self) -> Option<&str> {
        match &self.stage {
            Stage::Building { retry: Some(retry) } => Some(&retry.last_error),
            _ => None,
        }
    }

    pub fn refusal(&self) -> Option<Refusal> {
        self.last_error().and_then(Refusal::of)
    }

    pub fn next_attempt_at(&self) -> Option<DateTime<Utc>> {
        match &self.stage {
            Stage::Building { retry: Some(retry) } => Some(retry.next_attempt_at),
            _ => None,
        }
    }

    pub fn file(&self) -> Option<&ExportFile> {
        match &self.stage {
            Stage::Ready { file, .. } => Some(file),
            _ => None,
        }
    }

    pub fn ready_at(&self) -> Option<DateTime<Utc>> {
        match self.stage {
            Stage::Building { .. } => None,
            Stage::Ready { ready_at, .. } | Stage::Expired { ready_at, .. } => Some(ready_at),
        }
    }

    pub fn expires_at(&self) -> Option<DateTime<Utc>> {
        match self.stage {
            Stage::Building { .. } => None,
            Stage::Ready { expires_at, .. } | Stage::Expired { expires_at, .. } => Some(expires_at),
        }
    }

    #[cfg(test)]
    pub fn requester_purged_at(&self) -> Option<DateTime<Utc>> {
        self.requester_purged_at
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn storage_key(&self) -> String {
        ExportFile::key_of(self.id)
    }

    pub fn is_downloadable_by(&self, user_id: Uuid, now: DateTime<Utc>) -> bool {
        let has_access = if user_id == self.requested_by {
            self.requester_purged_at.is_none()
        } else {
            self.other_downloader_ids.contains(&user_id)
        };
        has_access && matches!(self.stage, Stage::Ready { expires_at, .. } if now < expires_at)
    }

    pub fn has_no_downloaders(&self) -> bool {
        self.requester_purged_at.is_some() && self.other_downloader_ids.is_empty()
    }

    pub fn is_due_for_expiry_at(&self, now: DateTime<Utc>) -> bool {
        matches!(self.stage, Stage::Ready { expires_at, .. }
            if expires_at <= now || self.has_no_downloaders())
    }

    pub fn is_due_for_build_at(&self, now: DateTime<Utc>) -> bool {
        match &self.stage {
            Stage::Building { retry } => {
                self.refusal().is_none()
                    && retry
                        .as_ref()
                        .is_none_or(|retry| retry.next_attempt_at <= now)
            }
            _ => false,
        }
    }

    pub fn seen_at(self, now: DateTime<Utc>) -> Self {
        match self.stage {
            Stage::Ready {
                ready_at,
                expires_at,
                ..
            } if expires_at <= now => Self {
                stage: Stage::Expired {
                    ready_at,
                    expires_at,
                },
                ..self
            },
            _ => self,
        }
    }

    pub fn mark_ready(
        &mut self,
        file: ExportFile,
        ready_at: DateTime<Utc>,
    ) -> Result<(), DomainError> {
        if !matches!(self.stage, Stage::Building { .. }) {
            return Err(not_building());
        }
        let expires_at = ready_at + TimeDelta::days(RETENTION_DAYS);
        self.stage = Stage::Ready {
            file,
            ready_at,
            expires_at,
        };
        Ok(())
    }

    pub fn record_failure(&mut self, error: &str, at: DateTime<Utc>) -> Result<bool, DomainError> {
        let Stage::Building { retry } = &mut self.stage else {
            return Err(not_building());
        };
        if error.trim().is_empty() {
            return Err(DomainError::Invalid {
                field: "last_error",
                message: "O erro da exportação é obrigatório.".to_string(),
            });
        }
        let changed = retry.as_ref().is_none_or(|retry| retry.last_error != error);
        self.attempts = self.attempts.saturating_add(1);
        *retry = Some(Retry {
            last_error: error.to_string(),
            next_attempt_at: at + retry_delay(self.attempts),
        });
        Ok(changed)
    }

    pub fn expire(&mut self) -> Result<(), DomainError> {
        let Stage::Ready {
            ready_at,
            expires_at,
            ..
        } = self.stage
        else {
            return Err(DomainError::Rule {
                code: "export_not_ready",
                message: "A exportação não está pronta.".to_string(),
            });
        };
        self.stage = Stage::Expired {
            ready_at,
            expires_at,
        };
        Ok(())
    }

    pub fn mark_user_purged(&mut self, user_id: Uuid, at: DateTime<Utc>) {
        if self.status() == ExportStatus::Expired {
            return;
        }
        if user_id == self.requested_by {
            self.requester_purged_at = self.requester_purged_at.or(Some(at));
        }
        self.other_downloader_ids
            .retain(|downloader_id| *downloader_id != user_id);
    }
}

fn company_name(value: String) -> Result<String, DomainError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(DomainError::Invalid {
            field: "company_name",
            message: "O nome da companhia é obrigatório.".to_string(),
        });
    }
    Ok(if trimmed.len() == value.len() {
        value
    } else {
        trimmed.to_string()
    })
}

fn mismatch() -> DomainError {
    DomainError::Invalid {
        field: "status",
        message: "A situação da exportação não combina com os seus dados.".to_string(),
    }
}

fn not_building() -> DomainError {
    DomainError::Rule {
        code: "export_not_building",
        message: "A exportação não está mais em preparo.".to_string(),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    const SHA256: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";

    pub fn building() -> CompanyExport {
        building_with_owners(&[Uuid::now_v7()])
    }

    pub fn building_with_owners(owner_ids: &[Uuid]) -> CompanyExport {
        CompanyExport::new(NewCompanyExport {
            company_id: Uuid::now_v7(),
            purge_request_id: Uuid::now_v7(),
            company_name: "Fazenda Santa Rita".to_string(),
            requested_by: owner_ids[0],
            owner_ids: owner_ids.to_vec(),
        })
        .unwrap()
    }

    pub fn file_of(export: &CompanyExport) -> ExportFile {
        ExportFile::new(
            export.storage_key(),
            "Fazenda-Santa-Rita-11222333000181-2026-10-15.zip",
            2048,
            SHA256,
        )
        .unwrap()
    }

    pub fn ready_at(ready_at: DateTime<Utc>) -> CompanyExport {
        ready_with_owners(&[Uuid::now_v7()], ready_at)
    }

    pub fn ready_with_owners(owner_ids: &[Uuid], ready_at: DateTime<Utc>) -> CompanyExport {
        let mut export = building_with_owners(owner_ids);
        let file = file_of(&export);
        export.mark_ready(file, ready_at).unwrap();
        export
    }

    pub fn record(export: &CompanyExport) -> CompanyExportRecord {
        CompanyExportRecord {
            id: export.id(),
            company_id: export.company_id(),
            purge_request_id: export.purge_request_id(),
            company_name: export.company_name().to_string(),
            requested_by: export.requested_by(),
            owner_ids: export.owner_ids().to_vec(),
            other_downloader_ids: export.other_downloader_ids().to_vec(),
            status: export.status(),
            attempts: export.attempts(),
            last_error: export.last_error().map(str::to_string),
            next_attempt_at: export.next_attempt_at(),
            file: export.file().cloned(),
            ready_at: export.ready_at(),
            expires_at: export.expires_at(),
            requester_purged_at: export.requester_purged_at(),
            created_at: export.created_at(),
        }
    }

    #[test]
    fn a_new_export_is_building_with_no_attempts_and_no_file() {
        let (company_id, purge_request_id, requested_by, owner) = (
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
        );

        let export = CompanyExport::new(NewCompanyExport {
            company_id,
            purge_request_id,
            company_name: " Fazenda Santa Rita ".to_string(),
            requested_by,
            owner_ids: vec![requested_by, owner],
        })
        .unwrap();

        assert_eq!(export.company_id(), company_id);
        assert_eq!(export.purge_request_id(), purge_request_id);
        assert_eq!(export.company_name(), "Fazenda Santa Rita");
        assert_eq!(export.requested_by(), requested_by);
        assert_eq!(export.owner_ids(), [requested_by, owner]);
        assert_eq!(export.status(), ExportStatus::Building);
        assert_eq!(export.attempts(), 0);
        assert_eq!(export.file(), None);
        assert_eq!(export.ready_at(), None);
        assert_eq!(export.expires_at(), None);
        assert_eq!(export.requester_purged_at(), None);
    }

    #[test]
    fn rejects_a_blank_company_name() {
        let result = CompanyExport::new(NewCompanyExport {
            company_id: Uuid::now_v7(),
            purge_request_id: Uuid::now_v7(),
            company_name: "   ".to_string(),
            requested_by: Uuid::now_v7(),
            owner_ids: Vec::new(),
        });

        assert!(matches!(
            result,
            Err(DomainError::Invalid {
                field: "company_name",
                ..
            })
        ));
    }

    #[test]
    fn its_storage_key_is_its_id_in_the_company_exports_folder() {
        let export = building();

        assert_eq!(
            export.storage_key(),
            format!("company-exports/{}.zip", export.id())
        );
    }

    #[test]
    fn ready_keeps_the_file_and_expires_30_days_after_ready_at() {
        let mut export = building();
        let file = file_of(&export);
        let ready_at = Utc::now();

        export.mark_ready(file.clone(), ready_at).unwrap();

        assert_eq!(export.status(), ExportStatus::Ready);
        assert_eq!(export.file(), Some(&file));
        assert_eq!(export.ready_at(), Some(ready_at));
        assert_eq!(export.expires_at(), Some(ready_at + TimeDelta::days(30)));
    }

    #[test]
    fn only_a_building_export_becomes_ready() {
        let mut export = ready_at(Utc::now());
        let file = file_of(&export);

        assert!(matches!(
            export.mark_ready(file, Utc::now()),
            Err(DomainError::Rule {
                code: "export_not_building",
                ..
            })
        ));
    }

    #[test]
    fn a_failure_counts_one_more_attempt_and_keeps_it_building() {
        let mut export = building();

        export
            .record_failure("storage/gateway:file_storage", Utc::now())
            .unwrap();
        export
            .record_failure("storage/gateway:file_storage", Utc::now())
            .unwrap();

        assert_eq!(export.attempts(), 2);
        assert_eq!(export.status(), ExportStatus::Building);
        assert_eq!(export.last_error(), Some("storage/gateway:file_storage"));
    }

    #[test]
    fn the_wait_after_a_failure_starts_at_one_minute_and_doubles_up_to_one_hour() {
        let mut export = building();
        let at = Utc::now();

        let waits: Vec<i64> = (0..9)
            .map(|_| {
                export
                    .record_failure("source:fiscal/unexpected", at)
                    .unwrap();
                (export.next_attempt_at().unwrap() - at).num_minutes()
            })
            .collect();

        assert_eq!(waits, [1, 2, 4, 8, 16, 32, 60, 60, 60]);
    }

    #[test]
    fn the_wait_stays_at_one_hour_however_many_failures_there_are() {
        assert_eq!(retry_delay(i32::MAX), TimeDelta::minutes(60));
        assert_eq!(retry_delay(0), TimeDelta::minutes(1));
    }

    #[test]
    fn a_failure_is_new_on_the_first_time_and_when_the_error_changes() {
        let mut export = building();
        let at = Utc::now();

        let news = [
            export
                .record_failure("source:fiscal/unexpected", at)
                .unwrap(),
            export
                .record_failure("source:fiscal/unexpected", at)
                .unwrap(),
            export
                .record_failure("storage/gateway:file_storage", at)
                .unwrap(),
            export
                .record_failure("storage/gateway:file_storage", at)
                .unwrap(),
            export
                .record_failure("source:fiscal/unexpected", at)
                .unwrap(),
        ];

        assert_eq!(news, [true, false, true, false, true]);
    }

    #[test]
    fn a_failed_export_is_due_for_build_only_once_its_wait_passes() {
        let now = Utc::now();
        let mut export = building();
        assert!(export.is_due_for_build_at(now));

        export
            .record_failure("directory/not_found:company", now)
            .unwrap();

        assert!(!export.is_due_for_build_at(now));
        assert!(!export.is_due_for_build_at(now + TimeDelta::seconds(59)));
        assert!(export.is_due_for_build_at(now + TimeDelta::minutes(1)));
        assert!(!ready_at(now).is_due_for_build_at(now));
    }

    #[test]
    fn a_refused_export_is_never_due_for_build() {
        let now = Utc::now();
        for refusal in Refusal::ALL {
            let mut export = building();
            export.record_failure(&refusal.key(), now).unwrap();

            assert_eq!(export.refusal(), Some(refusal));
            assert_eq!(export.status(), ExportStatus::Building);
            assert!(!export.is_due_for_build_at(now + TimeDelta::days(365)));
        }
    }

    #[test]
    fn a_failure_and_the_refusal_of_another_ceiling_are_tried_again() {
        let now = Utc::now();
        for error in ["source:fiscal/unexpected", "refused_at_1/too_large"] {
            let mut export = building();
            export.record_failure(error, now).unwrap();

            assert_eq!(export.refusal(), None);
            assert!(export.is_due_for_build_at(now + TimeDelta::minutes(1)));
        }
    }

    #[test]
    fn rejects_a_blank_error() {
        let mut export = building();

        assert!(matches!(
            export.record_failure(" ", Utc::now()),
            Err(DomainError::Invalid {
                field: "last_error",
                ..
            })
        ));
        assert_eq!(export.attempts(), 0);
    }

    #[test]
    fn a_ready_export_keeps_its_attempts_but_no_longer_waits() {
        let mut export = building();
        export
            .record_failure("storage/gateway:file_storage", Utc::now())
            .unwrap();
        let file = file_of(&export);

        export.mark_ready(file, Utc::now()).unwrap();

        assert_eq!(export.attempts(), 1);
        assert_eq!(export.last_error(), None);
        assert_eq!(export.next_attempt_at(), None);
    }

    #[test]
    fn only_a_building_export_records_a_failure() {
        let mut export = ready_at(Utc::now());

        assert!(matches!(
            export.record_failure("archive/unexpected", Utc::now()),
            Err(DomainError::Rule {
                code: "export_not_building",
                ..
            })
        ));
    }

    #[test]
    fn expiring_removes_the_file_and_keeps_its_dates() {
        let ready_at_time = Utc::now() - TimeDelta::days(31);
        let mut export = ready_at(ready_at_time);

        export.expire().unwrap();

        assert_eq!(export.status(), ExportStatus::Expired);
        assert_eq!(export.file(), None);
        assert_eq!(export.ready_at(), Some(ready_at_time));
        assert_eq!(
            export.expires_at(),
            Some(ready_at_time + TimeDelta::days(30))
        );
    }

    #[test]
    fn only_a_ready_export_expires() {
        for mut export in [building(), {
            let mut expired = ready_at(Utc::now());
            expired.expire().unwrap();
            expired
        }] {
            assert!(matches!(
                export.expire(),
                Err(DomainError::Rule {
                    code: "export_not_ready",
                    ..
                })
            ));
        }
    }

    #[test]
    fn is_downloadable_only_while_ready_and_before_it_expires() {
        let now = Utc::now();
        let ready = ready_at(now - TimeDelta::days(29));
        let past = ready_at(now - TimeDelta::days(30));

        let waiting = building();

        assert!(ready.is_downloadable_by(ready.requested_by(), now));
        assert!(!past.is_downloadable_by(past.requested_by(), now));
        assert!(!waiting.is_downloadable_by(waiting.requested_by(), now));
    }

    #[test]
    fn is_not_downloadable_once_its_requester_is_purged() {
        let now = Utc::now();
        let mut export = ready_at(now);

        export.mark_user_purged(export.requested_by(), now);

        assert!(!export.is_downloadable_by(export.requested_by(), now));
        assert!(export.is_due_for_expiry_at(now));
    }

    #[test]
    fn every_owner_downloads_it_until_its_30_days_pass_and_nobody_else_does() {
        let (requester, owner, stranger) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let export = ready_with_owners(&[requester, owner, owner], Utc::now());
        let expires_at = export.expires_at().unwrap();
        let last_moment = expires_at - TimeDelta::microseconds(1);

        assert_eq!(export.other_downloader_ids(), [owner]);
        for user_id in [requester, owner] {
            assert!(export.is_downloadable_by(user_id, last_moment));
            assert!(!export.is_downloadable_by(user_id, expires_at));
        }
        assert!(!export.is_downloadable_by(stranger, last_moment));
    }

    #[test]
    fn a_purged_owner_loses_only_his_access_and_the_last_one_leaves_it_due_for_expiry() {
        let now = Utc::now();
        let owners = [Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7()];

        for order in [[0, 1, 2], [2, 0, 1], [1, 2, 0]] {
            let mut export = ready_with_owners(&owners, now);
            for (purged, index) in order.into_iter().enumerate() {
                assert!(!export.has_no_downloaders());
                assert!(!export.is_due_for_expiry_at(now));

                export.mark_user_purged(owners[index], now);

                for (position, index) in order.into_iter().enumerate() {
                    assert_eq!(
                        export.is_downloadable_by(owners[index], now),
                        position > purged
                    );
                }
            }
            assert!(export.has_no_downloaders());
            assert!(export.is_due_for_expiry_at(now));
            assert_eq!(export.owner_ids(), owners);
        }
    }

    #[test]
    fn purging_someone_without_access_changes_nothing() {
        let mut export = ready_with_owners(&[Uuid::now_v7(), Uuid::now_v7()], Utc::now());
        let before = export.clone();

        export.mark_user_purged(Uuid::now_v7(), Utc::now());

        assert_eq!(export, before);
    }

    #[test]
    fn is_due_for_expiry_once_its_30_days_pass() {
        let now = Utc::now();

        assert!(ready_at(now - TimeDelta::days(30)).is_due_for_expiry_at(now));
        assert!(!ready_at(now - TimeDelta::days(29)).is_due_for_expiry_at(now));
        assert!(!building().is_due_for_expiry_at(now));
    }

    #[test]
    fn a_ready_export_reads_as_expired_from_exactly_its_expires_at() {
        let export = ready_at(Utc::now() - TimeDelta::days(31));
        let expires_at = export.expires_at().unwrap();

        let read = export.clone().seen_at(expires_at);

        assert_eq!(read.status(), ExportStatus::Expired);
        assert_eq!(read.file(), None);
        assert_eq!(read.ready_at(), export.ready_at());
        assert_eq!(read.expires_at(), Some(expires_at));
        assert_eq!(read.attempts(), export.attempts());
    }

    #[test]
    fn a_ready_export_reads_as_ready_until_just_before_its_expires_at() {
        let export = ready_at(Utc::now());
        let expires_at = export.expires_at().unwrap();

        let read = export
            .clone()
            .seen_at(expires_at - TimeDelta::microseconds(1));

        assert_eq!(read, export);
    }

    #[test]
    fn reading_leaves_a_building_or_expired_export_as_it_is() {
        let now = Utc::now();
        let mut expired = ready_at(now - TimeDelta::days(31));
        expired.expire().unwrap();

        for export in [building(), expired] {
            assert_eq!(export.clone().seen_at(now), export);
        }
    }

    #[test]
    fn reading_keeps_the_retry_data_of_a_building_export() {
        let now = Utc::now();
        let mut export = building();
        export
            .record_failure("storage/gateway:file_storage", now)
            .unwrap();

        let read = export.clone().seen_at(now + TimeDelta::days(60));

        assert_eq!(read, export);
        assert_eq!(read.last_error(), Some("storage/gateway:file_storage"));
        assert_eq!(read.next_attempt_at(), export.next_attempt_at());
    }

    #[test]
    fn a_ready_export_read_as_expired_is_the_one_the_expiry_job_saves() {
        let now = Utc::now();
        let mut stored = building();
        stored.record_failure("archive/timeout", now).unwrap();
        stored.record_failure("archive/timeout", now).unwrap();
        stored
            .mark_ready(file_of(&stored), now - TimeDelta::days(31))
            .unwrap();
        stored.mark_user_purged(stored.requested_by(), now - TimeDelta::days(1));
        let mut saved_by_the_job = stored.clone();
        saved_by_the_job.expire().unwrap();

        let read = stored.clone().seen_at(now);

        assert_eq!(read, saved_by_the_job);
        assert_eq!(read.attempts(), 2);
        assert_eq!(read.requester_purged_at(), stored.requester_purged_at());
        assert_eq!(read.last_error(), None);
        assert_eq!(read.next_attempt_at(), None);
        assert_eq!(read.company_name(), stored.company_name());
        assert_eq!(read.owner_ids(), stored.owner_ids());
        assert_eq!(read.created_at(), stored.created_at());
    }

    #[test]
    fn a_ready_export_read_as_expired_is_not_downloadable_and_cannot_expire_again() {
        let export = ready_at(Utc::now() - TimeDelta::days(31));
        let now = Utc::now();

        let mut read = export.seen_at(now);

        assert!(!read.is_downloadable_by(read.requested_by(), now));
        assert!(matches!(
            read.expire(),
            Err(DomainError::Rule {
                code: "export_not_ready",
                ..
            })
        ));
    }

    #[test]
    fn a_ready_export_of_a_purged_requester_is_due_for_expiry_at_once() {
        let now = Utc::now();
        let mut export = ready_at(now);

        export.mark_user_purged(export.requested_by(), now);

        assert!(export.is_due_for_expiry_at(now));
    }

    #[test]
    fn marking_the_requester_purged_keeps_the_first_time_and_skips_an_expired_export() {
        let first = Utc::now() - TimeDelta::hours(1);
        let mut export = building();
        export.mark_user_purged(export.requested_by(), first);
        export.mark_user_purged(export.requested_by(), Utc::now());
        let mut expired = ready_at(Utc::now());
        expired.expire().unwrap();

        expired.mark_user_purged(expired.requested_by(), Utc::now());

        assert_eq!(export.requester_purged_at(), Some(first));
        assert_eq!(expired.requester_purged_at(), None);
    }

    #[test]
    fn restores_every_status_with_its_data() {
        let mut expired = ready_at(Utc::now());
        expired.expire().unwrap();
        let mut purged = building();
        purged.mark_user_purged(purged.requested_by(), Utc::now());
        purged
            .record_failure("archive/unexpected", Utc::now())
            .unwrap();

        for export in [building(), ready_at(Utc::now()), expired, purged] {
            assert_eq!(CompanyExport::restore(record(&export)).unwrap(), export);
        }
    }

    #[test]
    fn restore_rejects_a_status_that_does_not_match_its_data() {
        let ready = ready_at(Utc::now());
        let mut without_file = record(&ready);
        without_file.file = None;
        let mut building_with_dates = record(&building());
        building_with_dates.ready_at = Some(Utc::now());
        building_with_dates.expires_at = Some(Utc::now());
        let mut expired_with_file = record(&ready);
        expired_with_file.status = ExportStatus::Expired;
        let mut ready_waiting = record(&ready);
        ready_waiting.last_error = Some("archive/unexpected".to_string());
        ready_waiting.next_attempt_at = Some(Utc::now());
        let mut half_retry = record(&building());
        half_retry.attempts = 1;
        half_retry.last_error = Some("archive/unexpected".to_string());
        let mut failed_without_retry = record(&building());
        failed_without_retry.attempts = 1;

        for record in [
            without_file,
            building_with_dates,
            expired_with_file,
            ready_waiting,
            half_retry,
            failed_without_retry,
        ] {
            assert!(matches!(
                CompanyExport::restore(record),
                Err(DomainError::Invalid {
                    field: "status",
                    ..
                })
            ));
        }
    }

    #[test]
    fn restore_rejects_negative_attempts() {
        let mut record = record(&building());
        record.attempts = -1;

        assert!(matches!(
            CompanyExport::restore(record),
            Err(DomainError::Invalid {
                field: "attempts",
                ..
            })
        ));
    }

    #[test]
    fn restore_rejects_a_blank_last_error() {
        let mut record = record(&building());
        record.attempts = 1;
        record.last_error = Some("  ".to_string());
        record.next_attempt_at = Some(Utc::now());

        assert!(matches!(
            CompanyExport::restore(record),
            Err(DomainError::Invalid {
                field: "status",
                ..
            })
        ));
    }

    #[test]
    fn restore_rejects_a_blank_company_name() {
        let mut record = record(&building());
        record.company_name = " ".to_string();

        assert!(matches!(
            CompanyExport::restore(record),
            Err(DomainError::Invalid {
                field: "company_name",
                ..
            })
        ));
    }

    #[test]
    fn the_rule_errors_carry_the_texts_the_doc_fixes() {
        let mut ready = ready_at(Utc::now());
        let mut waiting = building();

        let not_building = ready.record_failure("archive/unexpected", Utc::now());
        let not_ready = waiting.expire();

        match not_building {
            Err(DomainError::Rule { code, message }) => {
                assert_eq!(code, "export_not_building");
                assert_eq!(message, "A exportação não está mais em preparo.");
            }
            other => panic!("expected export_not_building, got {other:?}"),
        }
        match not_ready {
            Err(DomainError::Rule { code, message }) => {
                assert_eq!(code, "export_not_ready");
                assert_eq!(message, "A exportação não está pronta.");
            }
            other => panic!("expected export_not_ready, got {other:?}"),
        }
    }

    #[test]
    fn a_failed_attempt_changes_nothing_when_the_export_is_not_building() {
        let mut ready = ready_at(Utc::now());
        let before = ready.clone();

        let _ = ready.record_failure("archive/unexpected", Utc::now());
        let _ = ready.mark_ready(file_of(&before), Utc::now());

        assert_eq!(ready, before);
    }

    #[test]
    fn a_building_export_of_a_purged_requester_is_not_due_for_expiry() {
        let now = Utc::now();
        let mut export = building();
        export.mark_user_purged(export.requested_by(), now);

        assert!(!export.is_due_for_expiry_at(now + TimeDelta::days(60)));
        assert!(export.is_due_for_build_at(now));
    }

    #[test]
    fn an_expired_export_is_neither_downloadable_nor_due_for_anything() {
        let now = Utc::now();
        let mut export = ready_at(now - TimeDelta::days(31));
        export.expire().unwrap();

        assert!(!export.is_downloadable_by(export.requested_by(), now));
        assert!(!export.is_due_for_expiry_at(now));
        assert!(!export.is_due_for_build_at(now));
        assert_eq!(export.last_error(), None);
        assert_eq!(export.next_attempt_at(), None);
    }

    #[test]
    fn the_first_failure_and_a_new_error_keep_the_wait_growing_from_the_failure_time() {
        let mut export = building();
        let first = Utc::now();
        let later = first + TimeDelta::minutes(30);

        export
            .record_failure("source:fiscal/unexpected", first)
            .unwrap();
        export
            .record_failure("storage/gateway:file_storage", later)
            .unwrap();

        assert_eq!(export.attempts(), 2);
        assert_eq!(
            export.next_attempt_at(),
            Some(later + TimeDelta::minutes(2))
        );
    }
}
