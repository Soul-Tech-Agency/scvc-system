use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use futures_util::StreamExt;
use serde_json::Value;
use sha2::{Digest, Sha256};
use shared_kernel::events::{ActionPerformed, CompanyExportReady, EventEnvelope};
use shared_kernel::export::{ExportContent, ExportEntry, StoredCheck};
use shared_kernel::{Actor, Caller, DomainError, RepositoryError, UseCaseError};
use tokio::sync::mpsc;
use tracing::Instrument;
use uuid::Uuid;

use super::archive::{Archive, Command, Halt, unexpected};
use super::{ENTITY, expire_file, file_state, require_system};
use crate::application::ports::company_data_source::{CompanyDataSource, FIRST_PAGE};
use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::repositories::traits::company_export_repository::CompanyExportRepository;
use crate::enterprise::entities::company_export::CompanyExport;
use crate::enterprise::value_objects::company_export::export_file::ExportFile;
use crate::enterprise::value_objects::company_export::readme::Readme;
use crate::enterprise::value_objects::company_export::refusal::{MAX_ROWS, Refusal};
use shared_kernel::storage::FileStorage;

const ACTION: &str = "data_export.company_export.build";
const ALERT_EVERY_ATTEMPTS: i32 = 10;
/// What `last_error` holds while a build runs, with how many in a row did not end, this one too.
const INTERRUPTED: &str = "build/interrupted:";
const MAX_INTERRUPTED: u32 = 5;
pub const PORT_TIMEOUT: Duration = Duration::from_secs(5 * 60);
pub const MAX_PAGES: u32 = 100_000;

enum Step {
    Directory,
    Source(&'static str),
    Archive,
    Storage,
}

enum Cause {
    Error(UseCaseError),
    Timeout,
    TooManyPages,
    DuplicatePath,
    MissingFile,
    FileMismatch,
    UncheckedFile,
}

enum Failure {
    At { step: Step, cause: Cause },
    Refused(Refusal),
}

impl Failure {
    fn new(step: Step, error: UseCaseError) -> Self {
        Self::of(step, Cause::Error(error))
    }

    fn of(step: Step, cause: Cause) -> Self {
        Self::At { step, cause }
    }

    fn key(&self) -> String {
        let (step, cause) = match self {
            Failure::At { step, cause } => (step, cause),
            Failure::Refused(refusal) => return refusal.key(),
        };
        let step = match step {
            Step::Directory => "directory".to_string(),
            Step::Source(folder) => format!("source:{folder}"),
            Step::Archive => "archive".to_string(),
            Step::Storage => "storage".to_string(),
        };
        let kind = match cause {
            Cause::Error(error) => kind_of(error),
            Cause::Timeout => "timeout".to_string(),
            Cause::TooManyPages => "too_many_pages".to_string(),
            Cause::DuplicatePath => "duplicate_path".to_string(),
            Cause::MissingFile => "missing_file".to_string(),
            Cause::FileMismatch => "file_mismatch".to_string(),
            Cause::UncheckedFile => "unchecked_file".to_string(),
        };
        format!("{step}/{kind}")
    }
}

enum Stop {
    Closed,
    Failed(Failure),
}

pub struct BuildCompanyExportsRequest;

pub struct BuildCompanyExportsResponse {
    pub data: Vec<CompanyExport>,
}

pub struct BuildCompanyExportsUseCase {
    company_export_repository: Arc<dyn CompanyExportRepository>,
    company_directory: Arc<dyn CompanyDirectory>,
    company_data_sources: Vec<Arc<dyn CompanyDataSource>>,
    file_storage: Arc<dyn FileStorage>,
    port_timeout: Duration,
    max_pages: u32,
}

impl BuildCompanyExportsUseCase {
    pub fn new(
        company_export_repository: Arc<dyn CompanyExportRepository>,
        company_directory: Arc<dyn CompanyDirectory>,
        company_data_sources: Vec<Arc<dyn CompanyDataSource>>,
        file_storage: Arc<dyn FileStorage>,
    ) -> Self {
        Self {
            company_export_repository,
            company_directory,
            company_data_sources,
            file_storage,
            port_timeout: PORT_TIMEOUT,
            max_pages: MAX_PAGES,
        }
    }

    #[cfg(test)]
    fn with_limits(mut self, port_timeout: Duration, max_pages: u32) -> Self {
        self.port_timeout = port_timeout;
        self.max_pages = max_pages;
        self
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        _request: BuildCompanyExportsRequest,
    ) -> Result<BuildCompanyExportsResponse, UseCaseError> {
        require_system(caller)?;

        let now = Utc::now();
        let exports = self
            .company_export_repository
            .list_due_for_build(now)
            .await?;
        let mut built = Vec::with_capacity(exports.len());
        for export in exports
            .into_iter()
            .filter(|export| export.is_due_for_build_at(now))
        {
            let export_id = export.id();
            let span = tracing::info_span!(
                "company_export",
                export_id = %export_id,
                request_id = ?caller.request_id()
            );
            match self.build(caller, export).instrument(span.clone()).await {
                Ok(export) => built.push(export),
                Err(error) => span.in_scope(|| {
                    tracing::error!(
                        export_id = %export_id,
                        error = %error,
                        "the company export could not be saved; the next run tries again"
                    );
                }),
            }
        }

        Ok(BuildCompanyExportsResponse { data: built })
    }

    async fn build(
        &self,
        caller: &Caller,
        mut export: CompanyExport,
    ) -> Result<CompanyExport, UseCaseError> {
        let actor = Actor::system(caller.request_id(), export.company_id());
        let before = file_state(&export);

        let interrupted = interrupted_builds(&export);
        let written = if interrupted >= MAX_INTERRUPTED {
            Err(Failure::Refused(Refusal::Interrupted))
        } else {
            self.record_attempt(&export, interrupted).await?;
            self.write(&export).await
        };
        let (file, ready_at) = match written {
            Ok(written) => written,
            Err(failure) => {
                self.record_failure(&actor, &mut export, before, &failure)
                    .await?;
                return Ok(export);
            }
        };

        export.mark_ready(file, ready_at)?;
        let expires_at = export.expires_at().unwrap_or(ready_at);
        let action = ActionPerformed::new(&actor, ACTION, ENTITY, export.id())
            .before(before)
            .after(file_state(&export))
            .subject_ids([export.requested_by()]);
        let ready = EventEnvelope::new(
            &actor,
            &CompanyExportReady {
                export_id: export.id(),
                company_id: export.company_id(),
                company_name: export.company_name().to_string(),
                requested_by: export.requested_by(),
                owner_ids: export.owner_ids().to_vec(),
                expires_at,
                owners_can_download: !export.other_downloader_ids().is_empty(),
            },
        );
        self.company_export_repository
            .save_ready(&export, &action, &[ready])
            .await?;
        tracing::info!(
            size_bytes = export.file().map(ExportFile::size_bytes),
            "company export ready"
        );

        match self
            .company_export_repository
            .find_of_downloader(export.requested_by(), export.id())
            .await
        {
            Ok(Some(stored)) => export = stored,
            Ok(None) => {}
            Err(error) => tracing::error!(
                export_id = %export.id(),
                error = %error,
                "the ready export could not be read again; the expiry job checks who can download it"
            ),
        }

        if export.has_no_downloaders() {
            let expired = expire_file(
                &actor,
                self.company_export_repository.as_ref(),
                self.file_storage.as_ref(),
                &mut export,
            )
            .await;
            if let Err(error) = expired {
                tracing::error!(
                    export_id = %export.id(),
                    error = %error,
                    "the export nobody can download anymore could not be expired; the expiry job tries again"
                );
            }
        }

        Ok(export)
    }

    /// Saved before anything is read: a build that does not end counts, and waits, like one that
    /// fails.
    async fn record_attempt(
        &self,
        export: &CompanyExport,
        interrupted: u32,
    ) -> Result<(), UseCaseError> {
        if interrupted > 0 {
            tracing::warn!(
                export_id = %export.id(),
                attempts = export.attempts(),
                interrupted,
                "the last build of the company export did not end; it is tried again"
            );
        }
        let mut attempt = export.clone();
        attempt.record_failure(&format!("{INTERRUPTED}{}", interrupted + 1), Utc::now())?;
        self.company_export_repository
            .save_failure(&attempt, None)
            .await?;
        Ok(())
    }

    async fn record_failure(
        &self,
        actor: &Actor,
        export: &mut CompanyExport,
        before: Value,
        failure: &Failure,
    ) -> Result<(), UseCaseError> {
        let key = failure.key();
        let new_error = export.record_failure(&key, Utc::now())?;
        let (attempts, next_attempt_at) = (export.attempts(), export.next_attempt_at());
        if export.refusal().is_some() {
            tracing::error!(
                export_id = %export.id(),
                attempts,
                last_error = %key,
                "company export refused; it is not tried again"
            );
        } else if alarms(attempts) {
            tracing::error!(
                export_id = %export.id(),
                attempts,
                last_error = %key,
                next_attempt_at = ?next_attempt_at,
                "company export keeps failing; it will be tried again"
            );
        } else {
            tracing::warn!(
                export_id = %export.id(),
                attempts,
                last_error = %key,
                next_attempt_at = ?next_attempt_at,
                "company export failed; it will be tried again"
            );
        }

        let action = new_error.then(|| {
            ActionPerformed::new(actor, ACTION, ENTITY, export.id())
                .before(before)
                .after(file_state(export))
                .subject_ids([export.requested_by()])
        });
        self.company_export_repository
            .save_failure(export, action.as_ref())
            .await?;
        Ok(())
    }

    async fn write(&self, export: &CompanyExport) -> Result<(ExportFile, DateTime<Utc>), Failure> {
        let started_at = Utc::now();
        let document = tokio::time::timeout(
            self.port_timeout,
            self.company_directory.document(export.company_id()),
        )
        .await
        .map_err(|_| Failure::of(Step::Directory, Cause::Timeout))?
        .map_err(|error| Failure::new(Step::Directory, error))?
        .ok_or_else(|| Failure::new(Step::Directory, UseCaseError::NotFound("company")))?;
        let rows = self.count_rows(export.company_id()).await?;
        if rows > MAX_ROWS {
            tracing::warn!(rows, "the company has more rows than one export takes");
            return Err(Failure::Refused(Refusal::TooLarge));
        }
        let key = export.storage_key();

        let archive = Archive::start(started_at);
        let (fed, uploaded) = tokio::join!(
            self.feed(export, &document, started_at, archive.entries),
            self.file_storage.put(&key, archive.body),
        );
        let written = archive
            .writer
            .await
            .map_err(|_| Failure::new(Step::Archive, unexpected("the archive writer stopped")))?;

        let written = match (fed, written, uploaded) {
            (Err(Stop::Failed(failure)), _, _) => return Err(failure),
            (_, Err(Halt::Failed(error)), _) => return Err(Failure::new(Step::Archive, error)),
            (_, _, Err(error)) => return Err(Failure::new(Step::Storage, error)),
            (Ok(()), Ok(written), Ok(())) => written,
            _ => {
                return Err(Failure::new(
                    Step::Archive,
                    unexpected("the archive was interrupted"),
                ));
            }
        };

        let ready_at = Utc::now();
        let size_bytes = i64::try_from(written.size_bytes)
            .map_err(|_| Failure::new(Step::Archive, unexpected("the archive is too large")))?;
        let file = ExportFile::new(
            key,
            ExportFile::name_for(export.company_name(), &document, ready_at),
            size_bytes,
            written.sha256,
        )
        .map_err(|error| Failure::new(Step::Archive, error.into()))?;
        Ok((file, ready_at))
    }

    async fn count_rows(&self, company_id: Uuid) -> Result<i64, Failure> {
        let mut rows: i64 = 0;
        for source in &self.company_data_sources {
            let failed = |cause| Failure::of(Step::Source(source.folder()), cause);
            let counted = tokio::time::timeout(self.port_timeout, source.count_rows(company_id))
                .await
                .map_err(|_| failed(Cause::Timeout))?
                .map_err(|error| failed(Cause::Error(error)))?;
            rows = rows.saturating_add(counted);
        }
        Ok(rows)
    }

    async fn feed(
        &self,
        export: &CompanyExport,
        document: &str,
        started_at: DateTime<Utc>,
        entries: mpsc::Sender<Command>,
    ) -> Result<(), Stop> {
        let mut folders: Vec<&'static str> = Vec::new();
        let mut paths: HashSet<String> = HashSet::new();
        for source in &self.company_data_sources {
            let folder = source.folder();
            let failed = |cause| Stop::Failed(Failure::of(Step::Source(folder), cause));
            let mut page = FIRST_PAGE;
            loop {
                let batch = tokio::time::timeout(
                    self.port_timeout,
                    source.files(export.company_id(), page),
                )
                .await
                .map_err(|_| failed(Cause::Timeout))?
                .map_err(|error| failed(Cause::Error(error)))?;
                for entry in batch.entries {
                    if !is_in(&entry, folder) {
                        return Err(failed(Cause::Error(outside_folder())));
                    }
                    if !paths.insert(entry.path().to_lowercase()) {
                        return Err(failed(Cause::DuplicatePath));
                    }
                    if !folders.contains(&folder) {
                        folders.push(folder);
                    }
                    if let ExportContent::Stored { key } = entry.content() {
                        if key.split('/').nth(1) != Some(export.company_id().to_string().as_str()) {
                            return Err(failed(Cause::Error(other_company_key())));
                        }
                        let key = key.clone();
                        let check = entry.stored_check().cloned();
                        if check.is_none() && key.starts_with(CHECKED_PREFIX) {
                            return Err(failed(Cause::UncheckedFile));
                        }
                        let (path, _) = entry.into_content();
                        let stored = Stored {
                            export_id: export.id(),
                            key: &key,
                            check: check.as_ref(),
                        };
                        self.stream_stored(path, stored, &entries, folder).await?;
                        continue;
                    }
                    entries
                        .send(Command::Entry(entry))
                        .await
                        .map_err(|_| Stop::Closed)?;
                }
                if !batch.has_more {
                    break;
                }
                if page >= self.max_pages {
                    return Err(failed(Cause::TooManyPages));
                }
                page += 1;
            }
        }

        let readme = Readme::new(export.company_name(), document, started_at, &folders);
        let readme = ExportEntry::new(Readme::PATH, readme.into_bytes())
            .map_err(|error| Stop::Failed(Failure::new(Step::Archive, error.into())))?;
        entries
            .send(Command::Entry(readme))
            .await
            .map_err(|_| Stop::Closed)?;
        entries
            .send(Command::Finish)
            .await
            .map_err(|_| Stop::Closed)?;
        Ok(())
    }
}

const CHECKED_PREFIX: &str = "fiscal/";

struct Stored<'a> {
    export_id: Uuid,
    key: &'a str,
    check: Option<&'a StoredCheck>,
}

impl BuildCompanyExportsUseCase {
    async fn stream_stored(
        &self,
        path: String,
        stored: Stored<'_>,
        entries: &mpsc::Sender<Command>,
        folder: &'static str,
    ) -> Result<(), Stop> {
        let failed = |cause| Stop::Failed(Failure::of(Step::Source(folder), cause));
        let mismatch = || {
            tracing::error!(
                export_id = %stored.export_id,
                folder,
                file_id = stored.key.rsplit('/').next().unwrap_or_default(),
                code = "export_file_mismatch",
                "a stored file of the company export differs from its recorded size or SHA-256; the build fails"
            );
            failed(Cause::FileMismatch)
        };
        let file = self
            .file_storage
            .get(stored.key)
            .await
            .map_err(|error| failed(Cause::Error(error)))?
            .ok_or_else(|| failed(Cause::MissingFile))?;
        entries
            .send(Command::File {
                path,
                size_bytes: file.size_bytes,
            })
            .await
            .map_err(|_| Stop::Closed)?;
        let mut body = file.body;
        let mut hasher = Sha256::new();
        let mut read: u64 = 0;
        while let Some(chunk) = body.next().await {
            let chunk = chunk.map_err(|error| failed(Cause::Error(error)))?;
            read += chunk.len() as u64;
            if let Some(check) = stored.check {
                if read > check.size_bytes {
                    return Err(mismatch());
                }
                hasher.update(&chunk);
            }
            entries
                .send(Command::Chunk(chunk))
                .await
                .map_err(|_| Stop::Closed)?;
        }
        if let Some(check) = stored.check
            && (read != check.size_bytes || hex::encode(hasher.finalize()) != check.sha256)
        {
            return Err(mismatch());
        }
        Ok(())
    }
}

fn other_company_key() -> UseCaseError {
    UseCaseError::Domain(DomainError::Invalid {
        field: "key",
        message: "A chave do arquivo da exportação é inválida.".to_string(),
    })
}

/// How many builds in a row did not end, up to the last one.
fn interrupted_builds(export: &CompanyExport) -> u32 {
    export
        .last_error()
        .and_then(|error| error.strip_prefix(INTERRUPTED))
        .and_then(|count| count.parse().ok())
        .unwrap_or(0)
}

fn alarms(attempts: i32) -> bool {
    attempts > 0 && attempts % ALERT_EVERY_ATTEMPTS == 0
}

fn kind_of(error: &UseCaseError) -> String {
    match error {
        UseCaseError::Domain(DomainError::Invalid { field, .. }) => format!("invalid:{field}"),
        UseCaseError::Domain(DomainError::Rule { code, .. }) => format!("rule:{code}"),
        UseCaseError::Repository(RepositoryError::Conflict(_)) => "conflict".to_string(),
        UseCaseError::Repository(RepositoryError::Unexpected(_)) => "unexpected".to_string(),
        UseCaseError::PeriodClosed { .. }
        | UseCaseError::Repository(RepositoryError::PeriodClosed { .. }) => {
            "rule:period_closed".to_string()
        }
        UseCaseError::Unauthenticated => "unauthenticated".to_string(),
        UseCaseError::Forbidden(permission) => format!("forbidden:{permission}"),
        UseCaseError::ForbiddenBecause { permission, .. } => format!("forbidden:{permission}"),
        UseCaseError::FieldRule { code, field, .. } => format!("rule:{code}:{field}"),
        UseCaseError::StockShortfall { code, field, .. } => format!("rule:{code}:{field}"),
        UseCaseError::AtIndex { index, error } => format!("item:{index}:{}", kind_of(error)),
        UseCaseError::Refused { code, .. } | UseCaseError::CloseRefused { code, .. } => {
            format!("rule:{code}")
        }
        UseCaseError::Detailed(detailed) => format!("rule:{}", detailed.code),
        UseCaseError::NotFound(entity) => format!("not_found:{entity}"),
        UseCaseError::Conflict { code, .. } => format!("conflict:{code}"),
        UseCaseError::RateLimited { code, .. } => format!("rate_limited:{code}"),
        UseCaseError::Gateway { service, .. } => format!("gateway:{service}"),
    }
}

fn is_in(entry: &ExportEntry, folder: &str) -> bool {
    entry
        .path()
        .strip_prefix(folder)
        .is_some_and(|rest| rest.len() > 1 && rest.starts_with('/'))
}

fn outside_folder() -> UseCaseError {
    UseCaseError::Domain(DomainError::Invalid {
        field: "path",
        message: "O caminho do arquivo da exportação é inválido.".to_string(),
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::io::{Cursor, Read};
    use std::sync::atomic::{AtomicUsize, Ordering};

    use async_trait::async_trait;
    use chrono::TimeDelta;
    use sha2::{Digest, Sha256};
    use shared_kernel::CallerKind;
    use shared_kernel::events::InboxEntry;
    use tokio::sync::Semaphore;
    use uuid::Uuid;
    use zip::{CompressionMethod, ZipArchive};

    use super::*;
    use crate::application::ports::company_data_source::ExportBatch;
    use crate::application::ports::fakes::company_data_source::FakeCompanyDataSource;
    use crate::application::ports::fakes::company_directory::FakeCompanyDirectory;
    use crate::application::repositories::fakes::company_export_repository::FakeCompanyExportRepository;
    use crate::application::usecases::company_export::expire::{
        ExpireCompanyExportsRequest, ExpireCompanyExportsUseCase,
    };
    use crate::application::usecases::company_export::fixtures::not_system;
    use crate::enterprise::entities::company_export::NewCompanyExport;
    use crate::enterprise::entities::company_export::tests::{building, building_with_owners};
    use crate::enterprise::value_objects::company_export::export_status::ExportStatus;
    use shared_kernel::storage::InMemoryFileStorage;
    use shared_kernel::storage::{ByteStream, StoredFile};

    mod captured {
        use std::fmt::{self, Write};
        use std::sync::{Arc, Mutex};

        use tracing::field::{Field, Visit};
        use tracing::span::{Attributes, Id, Record};
        use tracing::{Event, Level, Metadata, Subscriber};

        #[derive(Clone, Default)]
        pub struct Logs(Arc<Mutex<Vec<(Level, String)>>>);

        impl Logs {
            pub fn events(&self) -> Vec<(Level, String)> {
                self.0.lock().unwrap().clone()
            }
        }

        struct Fields<'a>(&'a mut String);

        impl Visit for Fields<'_> {
            fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
                let _ = write!(self.0, "{}={:?};", field.name(), value);
            }
        }

        impl Subscriber for Logs {
            fn enabled(&self, _: &Metadata<'_>) -> bool {
                true
            }

            fn new_span(&self, _: &Attributes<'_>) -> Id {
                Id::from_u64(1)
            }

            fn record(&self, _: &Id, _: &Record<'_>) {}

            fn record_follows_from(&self, _: &Id, _: &Id) {}

            fn event(&self, event: &Event<'_>) {
                let mut fields = String::new();
                event.record(&mut Fields(&mut fields));
                self.0
                    .lock()
                    .unwrap()
                    .push((*event.metadata().level(), fields));
            }

            fn enter(&self, _: &Id) {}

            fn exit(&self, _: &Id) {}
        }
    }

    const DOCUMENT: &str = "11222333000181";
    const TICKETS: &str = "\u{feff}Id;Data da 2ª pesagem;Peso líquido (kg);Observação\r\n0192f1c2-7a3b-7c4d-8e5f-60718293a4b5;15/10/2026 10:05;18000,5;Soja úmida\r\n";
    const MEMBERS: &str = "\u{feff}Id;Nome;E-mail;Telefone\r\n0192f1c2-7a3b-7c4d-8e5f-60718293a4b6;Ana;ana@example.com;+5514999999999\r\n";

    struct Setup {
        repository: Arc<FakeCompanyExportRepository>,
        directory: Arc<FakeCompanyDirectory>,
        storage: Arc<InMemoryFileStorage>,
        sources: Vec<Arc<FakeCompanyDataSource>>,
    }

    impl Setup {
        fn new(exports: Vec<CompanyExport>) -> Self {
            let directory = FakeCompanyDirectory::default();
            for export in &exports {
                directory.add(export.company_id(), DOCUMENT);
            }
            Self {
                repository: Arc::new(FakeCompanyExportRepository::with(exports)),
                directory: Arc::new(directory),
                storage: Arc::new(InMemoryFileStorage::default()),
                sources: modules(),
            }
        }

        fn usecase(&self) -> BuildCompanyExportsUseCase {
            BuildCompanyExportsUseCase::new(
                self.repository.clone(),
                self.directory.clone(),
                self.sources
                    .iter()
                    .map(|source| source.clone() as Arc<dyn CompanyDataSource>)
                    .collect(),
                self.storage.clone(),
            )
        }

        async fn run(&self) -> Vec<CompanyExport> {
            self.usecase()
                .handle(&Caller::system(None), BuildCompanyExportsRequest)
                .await
                .unwrap()
                .data
        }

        fn zip_of(&self, export: &CompanyExport) -> BTreeMap<String, (CompressionMethod, Vec<u8>)> {
            let bytes = self.storage.object(&export.storage_key()).unwrap();
            let mut zip = ZipArchive::new(Cursor::new(bytes)).unwrap();
            (0..zip.len())
                .map(|index| {
                    let mut file = zip.by_index(index).unwrap();
                    let mut content = Vec::new();
                    file.read_to_end(&mut content).unwrap();
                    (
                        file.name().unwrap().to_string(),
                        (file.compression(), content),
                    )
                })
                .collect()
        }
    }

    fn modules() -> Vec<Arc<FakeCompanyDataSource>> {
        vec![
            Arc::new(FakeCompanyDataSource::new(
                "companhia",
                &[
                    ("companhia/companhia.csv", b"\xef\xbb\xbfId;Nome\r\n"),
                    ("companhia/membros.csv", MEMBERS.as_bytes()),
                ],
            )),
            Arc::new(FakeCompanyDataSource::new(
                "estoque",
                &[("estoque/produtos.csv", b"\xef\xbb\xbfId;Nome\r\n")],
            )),
            Arc::new(FakeCompanyDataSource::new(
                "balanca",
                &[("balanca/tickets.csv", TICKETS.as_bytes())],
            )),
            Arc::new(FakeCompanyDataSource::new(
                "financeiro",
                &[(
                    "financeiro/titulos.csv",
                    b"\xef\xbb\xbfId;Valor\r\n1;1234,56\r\n",
                )],
            )),
            Arc::new(FakeCompanyDataSource::paged(
                "fiscal",
                &[
                    &[
                        ("fiscal/notas.csv", b"\xef\xbb\xbfId;Chave\r\n"),
                        ("fiscal/notas/emitidas/3526.xml", b"<nfeProc>1</nfeProc>"),
                    ],
                    &[("fiscal/notas/emitidas/3526.pdf", b"%PDF-1.4 danfe")],
                ],
            )),
            Arc::new(FakeCompanyDataSource::new(
                "auditoria",
                &[("auditoria/registros.csv", b"\xef\xbb\xbfId;Quando\r\n")],
            )),
        ]
    }

    #[tokio::test]
    async fn the_zip_has_the_readme_and_each_module_files_in_its_folder() {
        let export = building();
        let setup = Setup::new(vec![export.clone()]);

        setup.run().await;

        let zip = setup.zip_of(&export);
        assert_eq!(
            zip.keys().map(String::as_str).collect::<Vec<_>>(),
            [
                "LEIA-ME.txt",
                "auditoria/registros.csv",
                "balanca/tickets.csv",
                "companhia/companhia.csv",
                "companhia/membros.csv",
                "estoque/produtos.csv",
                "financeiro/titulos.csv",
                "fiscal/notas.csv",
                "fiscal/notas/emitidas/3526.pdf",
                "fiscal/notas/emitidas/3526.xml",
            ]
        );
        assert!(
            zip.values()
                .all(|(method, _)| *method == CompressionMethod::Deflated)
        );
        assert_eq!(
            zip["fiscal/notas/emitidas/3526.xml"].1,
            b"<nfeProc>1</nfeProc>"
        );
        assert_eq!(zip["fiscal/notas/emitidas/3526.pdf"].1, b"%PDF-1.4 danfe");
        assert_eq!(zip["companhia/membros.csv"].1, MEMBERS.as_bytes());
    }

    #[tokio::test]
    async fn each_csv_goes_into_the_zip_exactly_as_its_module_wrote_it() {
        let export = building();
        let setup = Setup::new(vec![export.clone()]);

        setup.run().await;

        let tickets = &setup.zip_of(&export)["balanca/tickets.csv"].1;
        assert_eq!(tickets, TICKETS.as_bytes());
        assert!(tickets.starts_with(&[0xEF, 0xBB, 0xBF]));
        let text = String::from_utf8(tickets.clone()).unwrap();
        assert!(text.contains("Data da 2ª pesagem;Peso líquido (kg)"));
        assert!(text.contains(";18000,5;Soja úmida\r\n"));
    }

    #[tokio::test]
    async fn the_readme_names_the_company_and_describes_the_folders_present() {
        let export = building();
        let setup = Setup::new(vec![export.clone()]);

        setup.run().await;

        let readme = &setup.zip_of(&export)["LEIA-ME.txt"].1;
        let text = String::from_utf8(readme.clone()).unwrap();
        assert!(text.contains("Companhia: Fazenda Santa Rita"));
        assert!(text.contains(&format!("CPF/CNPJ: {DOCUMENT}")));
        assert!(text.contains("balanca/: balanças, tickets"));
        assert!(text.contains("fiscal/: o perfil fiscal"));
        assert!(text.contains("obrigação legal da companhia"));
    }

    #[tokio::test]
    async fn a_company_without_scale_data_has_no_scale_folder() {
        let export = building();
        let mut setup = Setup::new(vec![export.clone()]);
        setup.sources[2] = Arc::new(FakeCompanyDataSource::new("balanca", &[]));

        setup.run().await;

        let zip = setup.zip_of(&export);
        assert!(zip.keys().all(|path| !path.starts_with("balanca/")));
        let readme = String::from_utf8(zip["LEIA-ME.txt"].1.clone()).unwrap();
        assert!(!readme.contains("balanca/"));
    }

    #[tokio::test]
    async fn reads_every_page_of_a_module_in_order() {
        let export = building();
        let setup = Setup::new(vec![export.clone()]);

        setup.run().await;

        assert_eq!(
            setup.sources[4].calls(),
            [(export.company_id(), 1), (export.company_id(), 2)]
        );
        assert_eq!(setup.sources[0].calls(), [(export.company_id(), 1)]);
    }

    #[tokio::test]
    async fn marks_the_export_ready_with_the_size_sha256_and_name_of_the_stored_zip() {
        let export = building();
        let setup = Setup::new(vec![export.clone()]);
        let started = Utc::now();

        let built = setup.run().await;

        let ready = setup.repository.find(export.id()).unwrap();
        assert_eq!(built, std::slice::from_ref(&ready));
        assert_eq!(ready.status(), ExportStatus::Ready);
        let stored = setup.storage.object(&export.storage_key()).unwrap();
        let file = ready.file().unwrap();
        assert_eq!(file.key(), format!("company-exports/{}.zip", export.id()));
        assert_eq!(file.size_bytes(), stored.len() as i64);
        assert_eq!(file.sha256(), hex::encode(Sha256::digest(&stored)));
        let ready_at = ready.ready_at().unwrap();
        assert!(ready_at >= started);
        assert_eq!(ready.expires_at(), Some(ready_at + TimeDelta::days(30)));
        assert_eq!(
            file.name(),
            ExportFile::name_for("Fazenda Santa Rita", DOCUMENT, ready_at)
        );
        assert!(
            file.name()
                .starts_with("Fazenda-Santa-Rita-11222333000181-")
        );
    }

    #[tokio::test]
    async fn publishes_company_export_ready_with_the_owners_and_the_expiry() {
        let export = building();
        let setup = Setup::new(vec![export.clone()]);

        setup.run().await;

        let ready = setup.repository.find(export.id()).unwrap();
        let events = setup.repository.events();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].event_type, "CompanyExportReady");
        assert_eq!(events[0].actor, CallerKind::System);
        let payload: CompanyExportReady = events[0].decode().unwrap();
        assert_eq!(
            payload,
            CompanyExportReady {
                export_id: export.id(),
                company_id: export.company_id(),
                company_name: "Fazenda Santa Rita".to_string(),
                requested_by: export.requested_by(),
                owner_ids: export.owner_ids().to_vec(),
                expires_at: ready.expires_at().unwrap(),
                owners_can_download: false,
            }
        );
    }

    #[tokio::test]
    async fn records_the_build_with_the_status_size_and_sha256_but_never_the_data() {
        let export = building();
        let setup = Setup::new(vec![export.clone()]);

        setup.run().await;

        let actions = setup.repository.actions();
        assert_eq!(actions.len(), 1);
        let action = &actions[0];
        assert_eq!(action.action, "data_export.company_export.build");
        assert_eq!(action.entity, "company_export");
        assert_eq!(action.entity_id, export.id());
        assert_eq!(action.company_id, Some(export.company_id()));
        assert_eq!(action.before.as_ref().unwrap()["status"], "building");
        let after = action.after.as_ref().unwrap();
        assert_eq!(after["status"], "ready");
        assert!(after["size_bytes"].as_i64().unwrap() > 0);
        assert_eq!(after["sha256"].as_str().unwrap().len(), 64);
        let text = serde_json::to_string(action).unwrap();
        assert!(!text.contains(DOCUMENT));
        assert!(!text.contains("ana@example.com"));
        assert!(!text.contains("company-exports/"));
    }

    #[tokio::test]
    async fn a_module_failure_publishes_nothing_counts_an_attempt_and_stores_no_file() {
        let export = building();
        let setup = Setup::new(vec![export.clone()]);
        setup.sources[3].fail(true);

        let built = setup.run().await;

        let failed = setup.repository.find(export.id()).unwrap();
        assert_eq!(built, std::slice::from_ref(&failed));
        assert_eq!(failed.status(), ExportStatus::Building);
        assert_eq!(failed.attempts(), 1);
        assert!(setup.repository.events().is_empty());
        assert!(setup.storage.keys().is_empty());
        assert_eq!(setup.storage.aborted(), [export.storage_key()]);
        assert_eq!(failed.last_error(), Some("source:financeiro/unexpected"));
        let actions = setup.repository.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].before.as_ref().unwrap()["attempts"], 0);
        let after = actions[0].after.as_ref().unwrap();
        assert_eq!(after["attempts"], 1);
        assert_eq!(after["status"], "building");
        assert_eq!(after["last_error"], "source:financeiro/unexpected");
        assert!(after["next_attempt_at"].is_string());
    }

    #[tokio::test]
    async fn a_failed_export_waits_one_minute_before_the_next_try() {
        let export = building();
        let setup = Setup::new(vec![export.clone()]);
        setup.sources[0].fail(true);
        let started = Utc::now();
        setup.run().await;

        let again = setup.run().await;

        assert!(again.is_empty());
        assert_eq!(setup.sources[0].calls().len(), 1);
        let waiting = setup.repository.find(export.id()).unwrap();
        let wait = waiting.next_attempt_at().unwrap() - started;
        assert!(wait >= TimeDelta::minutes(1) && wait < TimeDelta::minutes(2));
    }

    #[tokio::test]
    async fn each_failure_doubles_the_wait_up_to_one_hour() {
        let export = building();
        let setup = Setup::new(vec![export.clone()]);
        setup.sources[0].fail(true);

        let mut waits = Vec::new();
        for _ in 0..8 {
            setup.repository.let_the_waits_pass();
            let before = Utc::now();
            setup.run().await;
            let waiting = setup.repository.find(export.id()).unwrap();
            waits.push((waiting.next_attempt_at().unwrap() - before).num_minutes());
        }

        assert_eq!(waits, [1, 2, 4, 8, 16, 32, 60, 60]);
    }

    #[tokio::test]
    async fn records_the_failure_only_the_first_time_and_when_the_error_changes() {
        let export = building();
        let setup = Setup::new(vec![export.clone()]);
        setup.sources[3].fail(true);
        for _ in 0..3 {
            setup.run().await;
            setup.repository.let_the_waits_pass();
        }
        setup.sources[3].fail(false);
        setup.sources[1].fail(true);
        for _ in 0..2 {
            setup.run().await;
            setup.repository.let_the_waits_pass();
        }

        let actions = setup.repository.actions();
        assert_eq!(setup.repository.find(export.id()).unwrap().attempts(), 5);
        assert_eq!(actions.len(), 2);
        assert_eq!(
            actions[0].after.as_ref().unwrap()["last_error"],
            "source:financeiro/unexpected"
        );
        assert_eq!(actions[1].before.as_ref().unwrap()["attempts"], 3);
        assert_eq!(
            actions[1].before.as_ref().unwrap()["last_error"],
            "source:financeiro/unexpected"
        );
        assert_eq!(
            actions[1].after.as_ref().unwrap()["last_error"],
            "source:estoque/unexpected"
        );
        assert_eq!(actions[1].after.as_ref().unwrap()["attempts"], 4);
    }

    #[tokio::test]
    async fn the_error_of_a_failure_names_its_step_and_its_kind_only() {
        let (directory, storage, folder, duplicate) =
            (building(), building(), building(), building());
        let mut setup = Setup::new(vec![directory.clone()]);
        setup.directory = Arc::new(FakeCompanyDirectory::default());
        setup.run().await;
        let setup_storage = Setup::new(vec![storage.clone()]);
        setup_storage.storage.fail_puts(true);
        setup_storage.run().await;
        let mut setup_folder = Setup::new(vec![folder.clone()]);
        setup_folder.sources[1] = Arc::new(FakeCompanyDataSource::new(
            "estoque",
            &[("fiscal/notas.csv", b"a")],
        ));
        setup_folder.run().await;
        let mut setup_duplicate = Setup::new(vec![duplicate.clone()]);
        setup_duplicate.sources[1] = Arc::new(FakeCompanyDataSource::new(
            "estoque",
            &[("estoque/saldos.csv", b"a"), ("estoque/saldos.csv", b"b")],
        ));
        setup_duplicate.run().await;

        let last_error = |setup: &Setup, export: &CompanyExport| {
            setup
                .repository
                .find(export.id())
                .unwrap()
                .last_error()
                .unwrap()
                .to_string()
        };
        assert_eq!(
            last_error(&setup, &directory),
            "directory/not_found:company"
        );
        assert_eq!(
            last_error(&setup_storage, &storage),
            "storage/gateway:file_storage"
        );
        assert_eq!(
            last_error(&setup_folder, &folder),
            "source:estoque/invalid:path"
        );
        assert_eq!(
            last_error(&setup_duplicate, &duplicate),
            "source:estoque/duplicate_path"
        );
    }

    #[test]
    fn kind_of_names_a_rate_limit_by_its_code_and_never_by_its_message() {
        let error = UseCaseError::RateLimited {
            code: "too_many_attempts",
            message: "Muitas tentativas. Tente de novo mais tarde.".to_string(),
        };

        assert_eq!(kind_of(&error), "rate_limited:too_many_attempts");
    }

    #[tokio::test]
    async fn logs_a_warning_on_each_failure_and_an_error_on_every_tenth_in_a_row() {
        let logs = captured::Logs::default();
        let _guard = tracing::subscriber::set_default(logs.clone());
        let warm_up = Setup::new(vec![building()]);
        warm_up.sources[0].fail(true);
        warm_up.run().await;
        let export = building();
        let setup = Setup::new(vec![export.clone()]);
        setup.sources[0].fail(true);

        for _ in 0..20 {
            tracing::callsite::rebuild_interest_cache();
            setup.run().await;
            setup.repository.let_the_waits_pass();
        }

        let failures: Vec<(tracing::Level, String)> = logs
            .events()
            .into_iter()
            .filter(|(_, fields)| {
                fields.contains("company export")
                    && fields.contains(&format!("export_id={};", export.id()))
            })
            .collect();
        assert_eq!(failures.len(), 20);
        for (index, (level, fields)) in failures.iter().enumerate() {
            let attempts = index + 1;
            let expected = if attempts % 10 == 0 {
                tracing::Level::ERROR
            } else {
                tracing::Level::WARN
            };
            assert_eq!(*level, expected, "attempt {attempts}");
            assert!(fields.contains(&format!("export_id={};", export.id())));
            assert!(fields.contains(&format!("attempts={attempts};")));
            assert!(fields.contains("last_error=source:companhia/unexpected;"));
            assert!(!fields.contains(DOCUMENT));
            assert!(!fields.contains("Fazenda Santa Rita"));
        }
    }

    #[test]
    fn only_every_tenth_failure_in_a_row_alarms() {
        let alarming: Vec<i32> = (0..=30).filter(|attempts| alarms(*attempts)).collect();

        assert_eq!(alarming, [10, 20, 30]);
    }

    #[tokio::test]
    async fn a_failed_module_stops_the_modules_after_it() {
        let export = building();
        let setup = Setup::new(vec![export.clone()]);
        setup.sources[1].fail(true);

        setup.run().await;

        assert!(setup.sources[2].calls().is_empty());
        assert!(setup.sources[5].calls().is_empty());
    }

    #[tokio::test]
    async fn the_next_run_retries_a_failed_export() {
        let export = building();
        let setup = Setup::new(vec![export.clone()]);
        setup.sources[4].fail(true);
        setup.run().await;
        setup.repository.let_the_waits_pass();
        setup.run().await;
        setup.repository.let_the_waits_pass();
        setup.sources[4].fail(false);

        setup.run().await;

        let ready = setup.repository.find(export.id()).unwrap();
        assert_eq!(ready.status(), ExportStatus::Ready);
        assert_eq!(ready.attempts(), 2);
        assert_eq!(setup.repository.events().len(), 1);
        assert_eq!(setup.storage.keys(), [export.storage_key()]);
    }

    #[tokio::test]
    async fn a_storage_failure_publishes_nothing_and_counts_an_attempt() {
        let export = building();
        let setup = Setup::new(vec![export.clone()]);
        setup.storage.fail_puts(true);

        setup.run().await;

        let failed = setup.repository.find(export.id()).unwrap();
        assert_eq!(failed.status(), ExportStatus::Building);
        assert_eq!(failed.attempts(), 1);
        assert!(setup.repository.events().is_empty());
    }

    #[tokio::test]
    async fn a_file_outside_its_module_folder_fails_the_build() {
        let export = building();
        let mut setup = Setup::new(vec![export.clone()]);
        setup.sources[1] = Arc::new(FakeCompanyDataSource::new(
            "estoque",
            &[("LEIA-ME.txt", b"outro")],
        ));

        setup.run().await;

        let failed = setup.repository.find(export.id()).unwrap();
        assert_eq!(failed.status(), ExportStatus::Building);
        assert_eq!(failed.attempts(), 1);
        assert!(setup.storage.keys().is_empty());
    }

    #[tokio::test]
    async fn two_files_with_the_same_path_fail_the_build() {
        let export = building();
        let mut setup = Setup::new(vec![export.clone()]);
        setup.sources[1] = Arc::new(FakeCompanyDataSource::new(
            "estoque",
            &[("estoque/saldos.csv", b"a"), ("estoque/saldos.csv", b"b")],
        ));

        setup.run().await;

        assert_eq!(setup.repository.find(export.id()).unwrap().attempts(), 1);
        assert!(setup.storage.keys().is_empty());
    }

    #[tokio::test]
    async fn a_company_the_directory_does_not_know_fails_the_build() {
        let export = building();
        let setup = Setup {
            directory: Arc::new(FakeCompanyDirectory::default()),
            ..Setup::new(vec![export.clone()])
        };

        setup.run().await;

        let failed = setup.repository.find(export.id()).unwrap();
        assert_eq!(failed.status(), ExportStatus::Building);
        assert_eq!(failed.attempts(), 1);
        assert!(setup.sources[0].calls().is_empty());
    }

    #[tokio::test]
    async fn builds_the_oldest_first_and_a_failure_does_not_stop_the_others() {
        let (older, newer) = (building(), building());
        let setup = Setup::new(vec![newer.clone(), older.clone()]);
        let directory = FakeCompanyDirectory::with(newer.company_id(), DOCUMENT);
        let setup = Setup {
            directory: Arc::new(directory),
            ..setup
        };

        let built = setup.run().await;

        assert_eq!(
            built.iter().map(CompanyExport::id).collect::<Vec<_>>(),
            [older.id(), newer.id()]
        );
        assert_eq!(built[0].status(), ExportStatus::Building);
        assert_eq!(built[0].attempts(), 1);
        assert_eq!(built[1].status(), ExportStatus::Ready);
    }

    #[tokio::test]
    async fn only_building_exports_are_built() {
        let mut ready = building();
        let file = crate::enterprise::entities::company_export::tests::file_of(&ready);
        ready.mark_ready(file, Utc::now()).unwrap();
        let setup = Setup::new(vec![ready]);

        let built = setup.run().await;

        assert!(built.is_empty());
        assert!(setup.storage.keys().is_empty());
        assert!(setup.repository.actions().is_empty());
    }

    #[tokio::test]
    async fn the_export_of_a_purged_requester_is_expired_as_soon_as_it_is_ready() {
        let mut export = building();
        export.mark_user_purged(export.requested_by(), Utc::now());
        let setup = Setup::new(vec![export.clone()]);

        setup.run().await;

        let expired = setup.repository.find(export.id()).unwrap();
        assert_eq!(expired.status(), ExportStatus::Expired);
        assert_eq!(setup.repository.events().len(), 1);
        assert!(setup.storage.keys().is_empty());
        assert_eq!(setup.storage.deleted(), [export.storage_key()]);
        let actions: Vec<String> = setup
            .repository
            .actions()
            .into_iter()
            .map(|action| action.action)
            .collect();
        assert_eq!(
            actions,
            [
                "data_export.company_export.build",
                "data_export.company_export.expire"
            ]
        );
    }

    #[tokio::test]
    async fn the_export_of_a_purged_requester_stays_ready_for_the_other_owners() {
        let (requester, owner) = (Uuid::now_v7(), Uuid::now_v7());
        let mut export = building_with_owners(&[requester, owner]);
        export.mark_user_purged(requester, Utc::now());
        let setup = Setup::new(vec![export.clone()]);

        setup.run().await;

        let ready = setup.repository.find(export.id()).unwrap();
        assert!(ready.is_downloadable_by(owner, Utc::now()));
        assert!(!ready.is_downloadable_by(requester, Utc::now()));
        assert_eq!(setup.storage.keys(), [export.storage_key()]);
        let payload: CompanyExportReady = setup.repository.events()[0].decode().unwrap();
        assert!(payload.owners_can_download);
    }

    #[tokio::test]
    async fn when_the_file_of_a_purged_requester_cannot_be_deleted_it_stays_ready() {
        let mut export = building();
        export.mark_user_purged(export.requested_by(), Utc::now());
        let setup = Setup::new(vec![export.clone()]);
        setup.storage.fail_deletes(true);

        setup.run().await;

        let ready = setup.repository.find(export.id()).unwrap();
        assert_eq!(ready.status(), ExportStatus::Ready);
        assert!(ready.is_due_for_expiry_at(Utc::now()));
        assert_eq!(setup.repository.events().len(), 1);
    }

    #[tokio::test]
    async fn only_the_system_builds_exports() {
        let export = building();
        let setup = Setup::new(vec![export.clone()]);

        for caller in not_system() {
            let result = setup
                .usecase()
                .handle(&caller, BuildCompanyExportsRequest)
                .await;

            assert!(matches!(result, Err(UseCaseError::Forbidden("system"))));
        }
        assert!(setup.sources[0].calls().is_empty());
        assert_eq!(
            setup.repository.find(export.id()).unwrap().status(),
            ExportStatus::Building
        );
    }

    #[test]
    fn a_file_belongs_to_a_folder_only_below_it() {
        let entry = |path: &str| ExportEntry::new(path, Vec::new()).unwrap();

        assert!(is_in(&entry("fiscal/notas.csv"), "fiscal"));
        assert!(is_in(&entry("fiscal/notas/emitidas/1.xml"), "fiscal"));
        assert!(!is_in(&entry("fiscalizacao/notas.csv"), "fiscal"));
        assert!(!is_in(&entry("fiscal"), "fiscal"));
        assert!(!is_in(&entry("LEIA-ME.txt"), "fiscal"));
    }

    fn noise(len: usize, seed: u64) -> Vec<u8> {
        let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        (0..len)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                state.to_le_bytes()[3]
            })
            .collect()
    }

    struct PagedNoise {
        folder: &'static str,
        pages: u32,
        page_len: usize,
        served: AtomicUsize,
    }

    impl PagedNoise {
        fn new(folder: &'static str, pages: u32, page_len: usize) -> Self {
            Self {
                folder,
                pages,
                page_len,
                served: AtomicUsize::new(0),
            }
        }

        fn served(&self) -> usize {
            self.served.load(Ordering::SeqCst)
        }
    }

    #[async_trait]
    impl CompanyDataSource for PagedNoise {
        fn folder(&self) -> &'static str {
            self.folder
        }

        async fn files(&self, _company_id: Uuid, page: u32) -> Result<ExportBatch, UseCaseError> {
            self.served.fetch_add(1, Ordering::SeqCst);
            let entry = ExportEntry::new(
                format!("{}/nota-{page}.pdf", self.folder),
                noise(self.page_len, u64::from(page)),
            )?;
            Ok(ExportBatch {
                entries: vec![entry],
                has_more: page < self.pages,
            })
        }
    }

    struct StalledStorage {
        inner: InMemoryFileStorage,
        gate: Semaphore,
    }

    #[async_trait]
    impl FileStorage for StalledStorage {
        async fn put(&self, key: &str, body: ByteStream) -> Result<(), UseCaseError> {
            let _permit = self
                .gate
                .acquire()
                .await
                .map_err(|_| unexpected("the gate closed"))?;
            self.inner.put(key, body).await
        }

        async fn get(&self, key: &str) -> Result<Option<StoredFile>, UseCaseError> {
            self.inner.get(key).await
        }

        async fn delete(&self, key: &str) -> Result<(), UseCaseError> {
            self.inner.delete(key).await
        }

        async fn delete_prefix(&self, prefix: &str) -> Result<u64, UseCaseError> {
            self.inner.delete_prefix(prefix).await
        }
    }

    struct PerCompany;

    #[async_trait]
    impl CompanyDataSource for PerCompany {
        fn folder(&self) -> &'static str {
            "companhia"
        }

        async fn files(&self, company_id: Uuid, _page: u32) -> Result<ExportBatch, UseCaseError> {
            Ok(ExportBatch::last(vec![ExportEntry::new(
                "companhia/dados.csv",
                format!("company={company_id}").into_bytes(),
            )?]))
        }
    }

    fn named(company_name: &str) -> CompanyExport {
        CompanyExport::new(NewCompanyExport {
            company_id: Uuid::now_v7(),
            purge_request_id: Uuid::now_v7(),
            company_name: company_name.to_string(),
            requested_by: Uuid::now_v7(),
            owner_ids: Vec::new(),
        })
        .unwrap()
    }

    fn photo_key(company_id: Uuid) -> String {
        format!("tasks/{company_id}/{}", Uuid::now_v7())
    }

    fn with_stored(setup: &mut Setup, entries: Vec<ExportEntry>) {
        setup
            .sources
            .push(Arc::new(FakeCompanyDataSource::with_entries(
                "tarefas",
                vec![entries],
            )));
    }

    #[tokio::test]
    async fn stored_photos_and_videos_are_streamed_from_the_bucket_into_the_zip() {
        let export = building();
        let mut setup = Setup::new(vec![export.clone()]);
        let (photo, video) = (
            photo_key(export.company_id()),
            photo_key(export.company_id()),
        );
        let video_bytes: Vec<u8> = (0..3 * 1024 * 1024)
            .map(|index| (index % 251) as u8)
            .collect();
        setup.storage.insert(&photo, b"\xff\xd8\xffphoto");
        setup.storage.insert(&video, &video_bytes);
        with_stored(
            &mut setup,
            vec![
                ExportEntry::new("tarefas/tarefas.csv", b"Id\r\n".to_vec()).unwrap(),
                ExportEntry::stored("tarefas/fotos-e-videos/17-10-2026/1.jpg", &photo).unwrap(),
                ExportEntry::stored("tarefas/fotos-e-videos/17-10-2026/2.mp4", &video).unwrap(),
            ],
        );

        let ready = setup.run().await;

        assert_eq!(ready[0].status(), ExportStatus::Ready);
        let zip = setup.zip_of(&export);
        assert_eq!(
            zip["tarefas/fotos-e-videos/17-10-2026/1.jpg"].1,
            b"\xff\xd8\xffphoto"
        );
        assert_eq!(
            zip["tarefas/fotos-e-videos/17-10-2026/2.mp4"].1,
            video_bytes
        );
        assert!(zip.contains_key("tarefas/tarefas.csv"));
        assert!(setup.storage.object(&photo).is_some());
    }

    #[tokio::test]
    async fn a_stored_file_missing_from_the_bucket_fails_the_build_as_missing_file() {
        let export = building();
        let mut setup = Setup::new(vec![export.clone()]);
        with_stored(
            &mut setup,
            vec![
                ExportEntry::stored(
                    "tarefas/fotos-e-videos/1.jpg",
                    photo_key(export.company_id()),
                )
                .unwrap(),
            ],
        );

        setup.run().await;

        let failed = setup.repository.find(export.id()).unwrap();
        assert_eq!(failed.status(), ExportStatus::Building);
        assert_eq!(failed.last_error(), Some("source:tarefas/missing_file"));
        assert_eq!(setup.storage.aborted(), [export.storage_key()]);
        assert!(setup.storage.object(&export.storage_key()).is_none());
        assert!(setup.repository.events().is_empty());
    }

    fn checked(path: &str, key: &str, recorded: &[u8]) -> ExportEntry {
        ExportEntry::stored_checked(
            path,
            key,
            recorded.len() as u64,
            hex::encode(Sha256::digest(recorded)),
        )
        .unwrap()
    }

    #[tokio::test]
    async fn a_fiscal_stored_file_without_its_size_and_digest_fails_the_build_unread() {
        let export = building();
        let mut setup = Setup::new(vec![export.clone()]);
        let key = format!("fiscal/{}/{}", export.company_id(), Uuid::now_v7());
        setup.storage.insert(&key, b"<nfeProc/>");
        with_stored(
            &mut setup,
            vec![ExportEntry::stored("tarefas/nota.xml", &key).unwrap()],
        );

        setup.run().await;

        let failed = setup.repository.find(export.id()).unwrap();
        assert_eq!(failed.status(), ExportStatus::Building);
        assert_eq!(failed.last_error(), Some("source:tarefas/unchecked_file"));
        assert!(setup.storage.object(&export.storage_key()).is_none());
        assert!(setup.repository.events().is_empty());
    }

    #[tokio::test]
    async fn a_checked_stored_file_that_matches_its_size_and_digest_goes_into_the_zip() {
        let export = building();
        let mut setup = Setup::new(vec![export.clone()]);
        let key = photo_key(export.company_id());
        let bytes: Vec<u8> = (0..2 * 1024 * 1024)
            .map(|index| (index % 253) as u8)
            .collect();
        setup.storage.insert(&key, &bytes);
        with_stored(&mut setup, vec![checked("tarefas/nota.pdf", &key, &bytes)]);

        let ready = setup.run().await;

        assert_eq!(ready[0].status(), ExportStatus::Ready);
        assert_eq!(setup.zip_of(&export)["tarefas/nota.pdf"].1, bytes);
    }

    #[tokio::test]
    async fn a_tampered_longer_or_truncated_stored_file_fails_the_build_with_an_alert_by_id() {
        for (object, recorded) in [
            (&b"%PDF-1.7 adulterado"[..], &b"%PDF-1.7 verdadeiro"[..]),
            (&b"%PDF-1.7 e mais"[..], &b"%PDF-1.7"[..]),
            (&b"%PDF-1"[..], &b"%PDF-1.7"[..]),
        ] {
            let logs = captured::Logs::default();
            let _guard = tracing::subscriber::set_default(logs.clone());
            tracing::callsite::rebuild_interest_cache();
            let export = building();
            let mut setup = Setup::new(vec![export.clone()]);
            let key = photo_key(export.company_id());
            setup.storage.insert(&key, object);
            with_stored(
                &mut setup,
                vec![checked("tarefas/nota.pdf", &key, recorded)],
            );

            setup.run().await;

            let failed = setup.repository.find(export.id()).unwrap();
            assert_eq!(failed.status(), ExportStatus::Building);
            assert_eq!(failed.last_error(), Some("source:tarefas/file_mismatch"));
            assert_eq!(setup.storage.aborted(), [export.storage_key()]);
            assert!(setup.storage.object(&export.storage_key()).is_none());
            assert!(setup.repository.events().is_empty());
            let file_id = key.rsplit('/').next().unwrap();
            let alerts: Vec<String> = logs
                .events()
                .into_iter()
                .filter(|(level, fields)| {
                    *level == tracing::Level::ERROR && fields.contains("export_file_mismatch")
                })
                .map(|(_, fields)| fields)
                .collect();
            assert_eq!(alerts.len(), 1, "{object:?}");
            assert!(alerts[0].contains(&format!("export_id={};", export.id())));
            assert!(alerts[0].contains(file_id));
            assert!(!alerts[0].contains(&export.company_id().to_string()));
        }
    }

    #[tokio::test]
    async fn a_bucket_failure_while_reading_a_stored_file_fails_the_build_in_its_folder() {
        let export = building();
        let mut setup = Setup::new(vec![export.clone()]);
        let photo = photo_key(export.company_id());
        setup.storage.insert(&photo, b"photo");
        setup.storage.fail_gets(true);
        with_stored(
            &mut setup,
            vec![ExportEntry::stored("tarefas/fotos-e-videos/1.jpg", &photo).unwrap()],
        );

        setup.run().await;

        let failed = setup.repository.find(export.id()).unwrap();
        assert_eq!(
            failed.last_error(),
            Some("source:tarefas/gateway:file_storage")
        );
        assert!(setup.storage.object(&export.storage_key()).is_none());
    }

    #[tokio::test]
    async fn a_stored_file_of_another_company_fails_the_build_and_is_never_read() {
        let export = building();
        let mut setup = Setup::new(vec![export.clone()]);
        let other = photo_key(Uuid::now_v7());
        setup.storage.insert(&other, b"someone else's photo");
        with_stored(
            &mut setup,
            vec![ExportEntry::stored("tarefas/fotos-e-videos/1.jpg", &other).unwrap()],
        );

        setup.run().await;

        let failed = setup.repository.find(export.id()).unwrap();
        assert_eq!(failed.last_error(), Some("source:tarefas/invalid:key"));
        assert!(setup.storage.object(&export.storage_key()).is_none());
    }

    #[tokio::test]
    async fn a_large_export_in_many_pages_is_stored_whole_with_its_real_size_and_sha256() {
        let export = building();
        let setup = Setup::new(vec![export.clone()]);
        let notes = Arc::new(PagedNoise::new("fiscal", 3, 1024 * 1024));
        let usecase = BuildCompanyExportsUseCase::new(
            setup.repository.clone(),
            setup.directory.clone(),
            vec![
                setup.sources[0].clone() as Arc<dyn CompanyDataSource>,
                notes.clone() as Arc<dyn CompanyDataSource>,
            ],
            setup.storage.clone(),
        );

        usecase
            .handle(&Caller::system(None), BuildCompanyExportsRequest)
            .await
            .unwrap();

        let ready = setup.repository.find(export.id()).unwrap();
        assert_eq!(ready.status(), ExportStatus::Ready);
        assert_eq!(notes.served(), 3);
        let stored = setup.storage.object(&export.storage_key()).unwrap();
        assert!(stored.len() > 3 * 1024 * 1024);
        let file = ready.file().unwrap();
        assert_eq!(file.size_bytes(), stored.len() as i64);
        assert_eq!(file.sha256(), hex::encode(Sha256::digest(&stored)));
        let mut zip = ZipArchive::new(Cursor::new(stored)).unwrap();
        for page in 1..=3_u32 {
            let mut content = Vec::new();
            zip.by_name(&format!("fiscal/nota-{page}.pdf"))
                .unwrap()
                .read_to_end(&mut content)
                .unwrap();
            assert_eq!(content, noise(1024 * 1024, u64::from(page)));
        }
    }

    #[tokio::test]
    async fn a_storage_that_stops_reading_holds_the_source_back_instead_of_filling_the_memory() {
        const PAGES: u32 = 400;
        const MOST_IN_FLIGHT: usize = 200;
        let export = building();
        let setup = Setup::new(vec![export.clone()]);
        let notes = Arc::new(PagedNoise::new("fiscal", PAGES, 64 * 1024));
        let storage = Arc::new(StalledStorage {
            inner: InMemoryFileStorage::default(),
            gate: Semaphore::new(0),
        });
        let usecase = Arc::new(BuildCompanyExportsUseCase::new(
            setup.repository.clone(),
            setup.directory.clone(),
            vec![notes.clone() as Arc<dyn CompanyDataSource>],
            storage.clone(),
        ));
        let running = tokio::spawn({
            let usecase = usecase.clone();
            async move {
                usecase
                    .handle(&Caller::system(None), BuildCompanyExportsRequest)
                    .await
            }
        });

        let (mut last, mut still) = (0, 0);
        for _ in 0..1500 {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            let served = notes.served();
            still = if served == last { still + 1 } else { 0 };
            last = served;
            if still >= 25 {
                break;
            }
        }
        running.abort();

        assert!(last > 0, "the source was never asked");
        assert!(
            last < MOST_IN_FLIGHT,
            "{last} of {PAGES} pages were read while the storage read nothing"
        );
        assert_eq!(
            setup.repository.find(export.id()).unwrap().status(),
            ExportStatus::Building
        );
        assert!(storage.inner.keys().is_empty());
    }

    #[tokio::test]
    async fn an_empty_page_in_the_middle_of_a_module_is_fine() {
        let export = building();
        let mut setup = Setup::new(vec![export.clone()]);
        setup.sources[4] = Arc::new(FakeCompanyDataSource::paged(
            "fiscal",
            &[
                &[("fiscal/a.xml", b"<a/>")],
                &[],
                &[("fiscal/b.xml", b"<b/>")],
            ],
        ));

        setup.run().await;

        let zip = setup.zip_of(&export);
        assert_eq!(zip["fiscal/a.xml"].1, b"<a/>");
        assert_eq!(zip["fiscal/b.xml"].1, b"<b/>");
        assert_eq!(
            setup.sources[4].calls(),
            [
                (export.company_id(), 1),
                (export.company_id(), 2),
                (export.company_id(), 3)
            ]
        );
    }

    #[tokio::test]
    async fn a_failure_on_a_later_page_aborts_the_upload_and_stores_nothing() {
        let export = building();
        let setup = Setup::new(vec![export.clone()]);
        setup.sources[4].fail_from_page(2);

        setup.run().await;

        let failed = setup.repository.find(export.id()).unwrap();
        assert_eq!(failed.status(), ExportStatus::Building);
        assert_eq!(failed.last_error(), Some("source:fiscal/unexpected"));
        assert!(setup.storage.keys().is_empty());
        assert_eq!(setup.storage.aborted(), [export.storage_key()]);
        assert_eq!(
            setup.sources[4].calls(),
            [(export.company_id(), 1), (export.company_id(), 2)]
        );
        assert!(setup.sources[5].calls().is_empty());
        assert!(setup.repository.events().is_empty());
    }

    #[tokio::test]
    async fn a_path_repeated_on_another_page_fails_the_build_and_aborts_the_upload() {
        let export = building();
        let mut setup = Setup::new(vec![export.clone()]);
        setup.sources[4] = Arc::new(FakeCompanyDataSource::paged(
            "fiscal",
            &[&[("fiscal/a.xml", b"<a/>")], &[("fiscal/a.xml", b"<b/>")]],
        ));

        setup.run().await;

        let failed = setup.repository.find(export.id()).unwrap();
        assert_eq!(failed.last_error(), Some("source:fiscal/duplicate_path"));
        assert_eq!(setup.storage.aborted(), [export.storage_key()]);
        assert!(setup.storage.keys().is_empty());
        assert!(setup.repository.events().is_empty());
    }

    #[tokio::test]
    async fn a_file_outside_its_folder_aborts_the_upload_too() {
        let export = building();
        let mut setup = Setup::new(vec![export.clone()]);
        setup.sources[1] = Arc::new(FakeCompanyDataSource::new(
            "estoque",
            &[("companhia/membros.csv", b"outro")],
        ));

        setup.run().await;

        assert_eq!(setup.storage.aborted(), [export.storage_key()]);
        assert!(setup.storage.keys().is_empty());
    }

    #[tokio::test]
    async fn a_directory_failure_stops_before_any_module_or_upload() {
        let export = building();
        let setup = Setup::new(vec![export.clone()]);
        setup.directory.fail(true);

        setup.run().await;

        let failed = setup.repository.find(export.id()).unwrap();
        assert_eq!(failed.last_error(), Some("directory/unexpected"));
        assert_eq!(failed.attempts(), 1);
        assert!(setup.sources.iter().all(|source| source.calls().is_empty()));
        assert!(setup.storage.keys().is_empty());
        assert!(setup.storage.aborted().is_empty());
    }

    #[tokio::test]
    async fn the_readme_is_the_last_entry_and_shares_the_build_time_with_the_entries() {
        let export = building();
        let setup = Setup::new(vec![export.clone()]);

        setup.run().await;

        let bytes = setup.storage.object(&export.storage_key()).unwrap();
        let mut zip = ZipArchive::new(Cursor::new(bytes)).unwrap();
        let names: Vec<String> = (0..zip.len())
            .map(|index| zip.by_index(index).unwrap().name().unwrap().to_string())
            .collect();
        assert_eq!(names.last().map(String::as_str), Some("LEIA-ME.txt"));
        assert_eq!(
            names.iter().filter(|name| *name == "LEIA-ME.txt").count(),
            1
        );
        let modified = zip.by_index(0).unwrap().last_modified().unwrap();
        let mut readme = Vec::new();
        zip.by_name("LEIA-ME.txt")
            .unwrap()
            .read_to_end(&mut readme)
            .unwrap();
        assert!(readme.starts_with(&[0xEF, 0xBB, 0xBF]));
        let text = String::from_utf8(readme).unwrap();
        assert!(text.contains(&format!(
            "Exportado em: {:02}/{:02}/{} {:02}:{:02} (horário de Brasília)\r\n",
            modified.day(),
            modified.month(),
            modified.year(),
            modified.hour(),
            modified.minute()
        )));
    }

    #[tokio::test]
    async fn a_company_without_files_in_any_module_still_gets_the_readme() {
        let export = building();
        let mut setup = Setup::new(vec![export.clone()]);
        setup.sources = [
            "companhia",
            "estoque",
            "balanca",
            "financeiro",
            "fiscal",
            "auditoria",
        ]
        .into_iter()
        .map(|folder| Arc::new(FakeCompanyDataSource::new(folder, &[])))
        .collect();

        setup.run().await;

        let zip = setup.zip_of(&export);
        assert_eq!(
            zip.keys().map(String::as_str).collect::<Vec<_>>(),
            ["LEIA-ME.txt"]
        );
        assert_eq!(
            setup.repository.find(export.id()).unwrap().status(),
            ExportStatus::Ready
        );
    }

    struct PurgesTheRequesterWhileReading {
        repository: Arc<FakeCompanyExportRepository>,
        user_id: Uuid,
    }

    #[async_trait]
    impl CompanyDataSource for PurgesTheRequesterWhileReading {
        fn folder(&self) -> &'static str {
            "companhia"
        }

        async fn files(&self, _company_id: Uuid, _page: u32) -> Result<ExportBatch, UseCaseError> {
            self.repository
                .purge_user(
                    self.user_id,
                    &[],
                    Utc::now(),
                    &ActionPerformed::new(
                        &Caller::system(None),
                        "data_export.user_purged",
                        "user",
                        self.user_id,
                    ),
                    &InboxEntry {
                        event_id: Uuid::now_v7(),
                        subscriber: "data_export.UserPurged",
                    },
                )
                .await?;
            Ok(ExportBatch::last(vec![ExportEntry::new(
                "companhia/dados.csv",
                b"Id\r\n".to_vec(),
            )?]))
        }
    }

    #[tokio::test]
    async fn the_build_and_failure_actions_name_the_requester_as_the_subject_and_hold_no_personal_data()
     {
        let export = building();
        let setup = Setup::new(vec![export.clone()]);
        setup.sources[1].fail(true);
        setup.run().await;
        setup.sources[1].fail(false);
        setup.repository.let_the_waits_pass();
        setup.run().await;

        let actions = setup.repository.actions();

        assert_eq!(actions.len(), 2);
        for action in &actions {
            assert_eq!(action.action, "data_export.company_export.build");
            assert_eq!(action.subject_ids, [export.requested_by()]);
            assert!(action.personal_fields.is_empty());
            assert_eq!(action.actor, CallerKind::System);
            assert_eq!(action.company_id, Some(export.company_id()));
        }
    }

    #[tokio::test]
    async fn a_requester_purged_while_the_zip_is_built_loses_the_file_as_soon_as_it_is_ready() {
        let export = building();
        let setup = Setup::new(vec![export.clone()]);
        let usecase = BuildCompanyExportsUseCase::new(
            setup.repository.clone(),
            setup.directory.clone(),
            vec![Arc::new(PurgesTheRequesterWhileReading {
                repository: setup.repository.clone(),
                user_id: export.requested_by(),
            }) as Arc<dyn CompanyDataSource>],
            setup.storage.clone(),
        );

        let built = usecase
            .handle(&Caller::system(None), BuildCompanyExportsRequest)
            .await
            .unwrap()
            .data;

        let expired = setup.repository.find(export.id()).unwrap();
        assert_eq!(built, std::slice::from_ref(&expired));
        assert_eq!(expired.status(), ExportStatus::Expired);
        assert!(expired.requester_purged_at().is_some());
        assert_eq!(setup.repository.events().len(), 1);
        assert!(setup.storage.keys().is_empty());
        assert_eq!(setup.storage.deleted(), [export.storage_key()]);
        let left =
            ExpireCompanyExportsUseCase::new(setup.repository.clone(), setup.storage.clone())
                .handle(&Caller::system(None), ExpireCompanyExportsRequest)
                .await
                .unwrap();
        assert!(left.data.is_empty());
    }

    struct Endless;

    #[async_trait]
    impl CompanyDataSource for Endless {
        fn folder(&self) -> &'static str {
            "fiscal"
        }

        async fn files(&self, _company_id: Uuid, _page: u32) -> Result<ExportBatch, UseCaseError> {
            Ok(ExportBatch {
                entries: Vec::new(),
                has_more: true,
            })
        }
    }

    struct Silent;

    #[async_trait]
    impl CompanyDataSource for Silent {
        fn folder(&self) -> &'static str {
            "estoque"
        }

        async fn files(&self, _company_id: Uuid, _page: u32) -> Result<ExportBatch, UseCaseError> {
            std::future::pending().await
        }
    }

    struct SilentDirectory;

    #[async_trait]
    impl CompanyDirectory for SilentDirectory {
        async fn document(&self, _company_id: Uuid) -> Result<Option<String>, UseCaseError> {
            std::future::pending().await
        }
    }

    fn limited(
        setup: &Setup,
        directory: Arc<dyn CompanyDirectory>,
        sources: Vec<Arc<dyn CompanyDataSource>>,
        max_pages: u32,
    ) -> BuildCompanyExportsUseCase {
        BuildCompanyExportsUseCase::new(
            setup.repository.clone(),
            directory,
            sources,
            setup.storage.clone(),
        )
        .with_limits(Duration::from_millis(100), max_pages)
    }

    async fn run_with(usecase: BuildCompanyExportsUseCase) {
        usecase
            .handle(&Caller::system(None), BuildCompanyExportsRequest)
            .await
            .unwrap();
    }

    async fn interrupted_run(setup: &Setup) {
        let cut = tokio::time::timeout(
            Duration::from_millis(100),
            run_with(BuildCompanyExportsUseCase::new(
                setup.repository.clone(),
                setup.directory.clone(),
                vec![Arc::new(Silent)],
                setup.storage.clone(),
            )),
        )
        .await;
        assert!(cut.is_err());
    }

    #[tokio::test]
    async fn a_build_that_does_not_end_keeps_its_attempt_and_waits_like_a_failure() {
        let export = building();
        let setup = Setup::new(vec![export.clone()]);
        let started = Utc::now();

        interrupted_run(&setup).await;

        let waiting = setup.repository.find(export.id()).unwrap();
        assert_eq!(waiting.status(), ExportStatus::Building);
        assert_eq!(waiting.attempts(), 1);
        assert_eq!(waiting.last_error(), Some("build/interrupted:1"));
        let wait = waiting.next_attempt_at().unwrap() - started;
        assert!(wait >= TimeDelta::minutes(1) && wait < TimeDelta::minutes(2));
        assert!(setup.repository.actions().is_empty());
        assert!(setup.run().await.is_empty());
        assert!(setup.sources[0].calls().is_empty());
    }

    #[tokio::test]
    async fn the_build_after_one_that_did_not_end_makes_the_file_and_keeps_the_count() {
        let export = building();
        let setup = Setup::new(vec![export.clone()]);
        interrupted_run(&setup).await;
        setup.repository.let_the_waits_pass();

        setup.run().await;

        let ready = setup.repository.find(export.id()).unwrap();
        assert_eq!(ready.status(), ExportStatus::Ready);
        assert_eq!(ready.attempts(), 1);
        assert_eq!(ready.last_error(), None);
    }

    #[tokio::test]
    async fn after_five_builds_in_a_row_that_did_not_end_the_export_is_refused() {
        let export = building();
        let setup = Setup::new(vec![export.clone()]);
        for _ in 0..5 {
            interrupted_run(&setup).await;
            setup.repository.let_the_waits_pass();
        }

        setup.run().await;

        let refused = setup.repository.find(export.id()).unwrap();
        assert_eq!(refused.refusal(), Some(Refusal::Interrupted));
        assert_eq!(refused.attempts(), 6);
        assert!(setup.sources[0].calls().is_empty());
        assert_eq!(setup.repository.actions().len(), 1);
        setup.repository.let_the_waits_pass();
        assert!(setup.run().await.is_empty());
    }

    #[tokio::test]
    async fn a_failure_starts_the_count_of_the_builds_that_did_not_end_again() {
        let export = building();
        let setup = Setup::new(vec![export.clone()]);
        for _ in 0..4 {
            interrupted_run(&setup).await;
            setup.repository.let_the_waits_pass();
        }
        setup.sources[0].fail(true);
        setup.run().await;
        setup.repository.let_the_waits_pass();

        interrupted_run(&setup).await;

        let waiting = setup.repository.find(export.id()).unwrap();
        assert_eq!(waiting.attempts(), 6);
        assert_eq!(waiting.last_error(), Some("build/interrupted:1"));
    }

    #[tokio::test]
    async fn a_company_with_more_rows_than_the_ceiling_is_refused_and_nothing_is_built() {
        let export = building();
        let setup = Setup::new(vec![export.clone()]);
        setup.sources[0].hold_rows(MAX_ROWS);
        setup.sources[5].hold_rows(1);

        setup.run().await;

        let refused = setup.repository.find(export.id()).unwrap();
        assert_eq!(refused.status(), ExportStatus::Building);
        assert_eq!(refused.refusal(), Some(Refusal::TooLarge));
        assert!(setup.sources.iter().all(|source| source.calls().is_empty()));
        assert!(setup.storage.keys().is_empty() && setup.storage.aborted().is_empty());
        assert!(setup.repository.events().is_empty());
        let actions = setup.repository.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(
            actions[0].after.as_ref().unwrap()["last_error"],
            "refused_at_500000/too_large"
        );
        setup.repository.let_the_waits_pass();
        assert!(setup.run().await.is_empty());
        assert_eq!(setup.repository.find(export.id()).unwrap().attempts(), 1);
    }

    #[tokio::test]
    async fn a_company_with_exactly_the_ceiling_of_rows_is_built() {
        let export = building();
        let setup = Setup::new(vec![export.clone()]);
        setup.sources[0].hold_rows(MAX_ROWS);

        setup.run().await;

        let ready = setup.repository.find(export.id()).unwrap();
        assert_eq!(ready.status(), ExportStatus::Ready);
        assert_eq!(ready.attempts(), 0);
        assert_eq!(setup.zip_of(&export).len(), 10);
    }

    #[test]
    fn each_port_call_has_5_minutes_and_a_module_at_most_100000_pages() {
        assert_eq!(PORT_TIMEOUT, Duration::from_secs(300));
        assert_eq!(MAX_PAGES, 100_000);
    }

    #[tokio::test]
    async fn a_module_that_does_not_answer_in_time_fails_the_build_with_a_timeout() {
        let export = building();
        let setup = Setup::new(vec![export.clone()]);
        let started = std::time::Instant::now();

        run_with(limited(
            &setup,
            setup.directory.clone(),
            vec![
                setup.sources[0].clone() as Arc<dyn CompanyDataSource>,
                Arc::new(Silent),
            ],
            MAX_PAGES,
        ))
        .await;

        assert!(started.elapsed() < std::time::Duration::from_secs(5));
        let failed = setup.repository.find(export.id()).unwrap();
        assert_eq!(failed.status(), ExportStatus::Building);
        assert_eq!(failed.attempts(), 1);
        assert_eq!(failed.last_error(), Some("source:estoque/timeout"));
        assert!(failed.next_attempt_at().is_some());
        assert_eq!(setup.storage.aborted(), [export.storage_key()]);
        assert!(setup.storage.keys().is_empty());
        assert!(setup.repository.events().is_empty());
    }

    #[tokio::test]
    async fn a_directory_that_does_not_answer_in_time_fails_the_build_with_a_timeout() {
        let export = building();
        let setup = Setup::new(vec![export.clone()]);

        run_with(limited(
            &setup,
            Arc::new(SilentDirectory),
            vec![setup.sources[0].clone() as Arc<dyn CompanyDataSource>],
            MAX_PAGES,
        ))
        .await;

        let failed = setup.repository.find(export.id()).unwrap();
        assert_eq!(failed.last_error(), Some("directory/timeout"));
        assert!(setup.sources[0].calls().is_empty());
        assert!(setup.storage.aborted().is_empty());
    }

    #[tokio::test]
    async fn a_module_with_more_pages_than_the_limit_fails_the_build() {
        let export = building();
        let setup = Setup::new(vec![export.clone()]);

        run_with(limited(
            &setup,
            setup.directory.clone(),
            vec![Arc::new(Endless)],
            3,
        ))
        .await;

        let failed = setup.repository.find(export.id()).unwrap();
        assert_eq!(failed.last_error(), Some("source:fiscal/too_many_pages"));
        assert_eq!(setup.storage.aborted(), [export.storage_key()]);
        assert!(setup.repository.events().is_empty());
    }

    #[tokio::test]
    async fn a_module_with_exactly_the_page_limit_is_built() {
        let export = building();
        let mut setup = Setup::new(vec![export.clone()]);
        setup.sources[4] = Arc::new(FakeCompanyDataSource::paged(
            "fiscal",
            &[
                &[("fiscal/1.xml", b"<a/>")],
                &[("fiscal/2.xml", b"<b/>")],
                &[("fiscal/3.xml", b"<c/>")],
            ],
        ));

        run_with(limited(
            &setup,
            setup.directory.clone(),
            vec![setup.sources[4].clone() as Arc<dyn CompanyDataSource>],
            3,
        ))
        .await;

        assert_eq!(
            setup.repository.find(export.id()).unwrap().status(),
            ExportStatus::Ready
        );
    }

    #[tokio::test]
    async fn paths_that_differ_only_in_case_fail_the_build() {
        let export = building();
        let mut setup = Setup::new(vec![export.clone()]);
        setup.sources[1] = Arc::new(FakeCompanyDataSource::new(
            "estoque",
            &[("estoque/Saldos.csv", b"a"), ("estoque/saldos.CSV", b"b")],
        ));

        setup.run().await;

        let failed = setup.repository.find(export.id()).unwrap();
        assert_eq!(failed.last_error(), Some("source:estoque/duplicate_path"));
        assert_eq!(setup.storage.aborted(), [export.storage_key()]);
        assert!(setup.storage.keys().is_empty());
    }

    #[tokio::test]
    async fn a_repository_error_on_one_export_does_not_stop_the_others() {
        let (broken, healthy) = (building(), building());
        let setup = Setup::new(vec![broken.clone(), healthy.clone()]);
        setup.repository.fail_saves_of(broken.id());

        let built = setup.run().await;

        assert_eq!(
            built.iter().map(CompanyExport::id).collect::<Vec<_>>(),
            [healthy.id()]
        );
        assert_eq!(
            setup.repository.find(broken.id()).unwrap().status(),
            ExportStatus::Building
        );
        assert_eq!(
            setup.repository.find(healthy.id()).unwrap().status(),
            ExportStatus::Ready
        );
        assert_eq!(setup.repository.events().len(), 1);
    }

    #[tokio::test]
    async fn a_repository_error_while_saving_a_failure_does_not_stop_the_others() {
        let (broken, healthy) = (building(), building());
        let setup = Setup::new(vec![broken.clone(), healthy.clone()]);
        setup.repository.fail_saves_of(broken.id());
        setup.directory.fail(true);

        let built = setup.run().await;

        assert_eq!(
            built.iter().map(CompanyExport::id).collect::<Vec<_>>(),
            [healthy.id()]
        );
        assert_eq!(setup.repository.find(broken.id()).unwrap().attempts(), 0);
        assert_eq!(setup.repository.find(healthy.id()).unwrap().attempts(), 1);
    }

    #[tokio::test]
    async fn each_company_gets_only_its_own_files_document_and_name() {
        let (first, second) = (named("Cerealista São João"), named("Fazenda Santa Rita"));
        let setup = Setup::new(vec![first.clone(), second.clone()]);
        setup.directory.add(first.company_id(), "52998224725");
        setup.directory.add(second.company_id(), "11222333000181");
        let usecase = BuildCompanyExportsUseCase::new(
            setup.repository.clone(),
            setup.directory.clone(),
            vec![Arc::new(PerCompany) as Arc<dyn CompanyDataSource>],
            setup.storage.clone(),
        );

        usecase
            .handle(&Caller::system(None), BuildCompanyExportsRequest)
            .await
            .unwrap();

        for (export, document) in [(&first, "52998224725"), (&second, "11222333000181")] {
            let other = if export.id() == first.id() {
                &second
            } else {
                &first
            };
            let bytes = setup.storage.object(&export.storage_key()).unwrap();
            let mut archive = ZipArchive::new(Cursor::new(bytes)).unwrap();
            let mut data = String::new();
            archive
                .by_name("companhia/dados.csv")
                .unwrap()
                .read_to_string(&mut data)
                .unwrap();
            assert_eq!(data, format!("company={}", export.company_id()));
            let mut readme = String::new();
            archive
                .by_name("LEIA-ME.txt")
                .unwrap()
                .read_to_string(&mut readme)
                .unwrap();
            assert!(readme.contains(&format!("Companhia: {}\r\n", export.company_name())));
            assert!(readme.contains(&format!("CPF/CNPJ: {document}\r\n")));
            assert!(!readme.contains(other.company_name()));
            let name = setup
                .repository
                .find(export.id())
                .unwrap()
                .file()
                .unwrap()
                .name()
                .to_string();
            assert!(name.contains(document), "{name}");
        }
        let first_name = setup.repository.find(first.id()).unwrap();
        assert!(
            first_name
                .file()
                .unwrap()
                .name()
                .starts_with("Cerealista-Sao-Joao-52998224725-")
        );
        assert_eq!(setup.storage.keys().len(), 2);
    }
}
