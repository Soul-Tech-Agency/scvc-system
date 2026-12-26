mod fonts;
#[cfg(feature = "typeset-testing")]
pub mod testing;
mod world;

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, HashMap};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use chrono::{DateTime, Datelike, FixedOffset, Timelike};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use typst::diag::{Severity, SourceDiagnostic};
use typst::foundations::{Array, Bytes, Datetime, Dict, Label, Selector, Smart, Str, Value};
use typst::introspection::{Introspector, MetadataElem};
use typst::utils::PicoStr;
use typst::{WorldExt, comemo};
use typst_layout::PagedDocument;
use typst_pdf::{PdfOptions, Timestamp};
use typst_svg::SvgOptions;
use uuid::Uuid;

pub use fonts::{FAMILY, FontSet, LIBERATION_NOTICE, NOTICE, covers, first_uncovered};

use world::SandboxWorld;

use crate::print_image::{PrintFormat, StoredImage};

pub const DEFAULT_CONCURRENCY: usize = 2;
pub const COMPILE_CAP: Duration = Duration::from_secs(3);
pub const EVICT_MAX_AGE: usize = 3;
pub const MAX_INPUT_BYTES: usize = 1024 * 1024;
pub const MAX_FILES: usize = 11;
pub const MAX_FILE_BYTES: usize = 6 * 1024 * 1024;

/// The one line where a program that draws files may use the engine's `image`.
pub const FILE_LINE: &str = r#"#let picture(file, width, height) = image(file.data, format: if file.png { "png" } else { "jpg" }, width: width, height: height, fit: "stretch")"#;

const FORBIDDEN_NAMES: [&str; 8] = [
    "eval",
    "plugin",
    "bibliography",
    "cite",
    "read",
    "image",
    "xml",
    "yaml",
];
const FORBIDDEN_KEYWORDS: [&str; 2] = ["include", "#import"];
const FORBIDDEN_RAW_OPTIONS: [&str; 2] = ["syntaxes", "theme"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Program {
    name: &'static str,
    source: &'static str,
    fonts: FontSet,
    draws_files: bool,
}

impl Program {
    pub const fn new(name: &'static str, source: &'static str) -> Self {
        Self {
            name,
            source,
            fonts: FontSet::DejaVuSans,
            draws_files: false,
        }
    }

    pub const fn with_fonts(self, fonts: FontSet) -> Self {
        Self { fonts, ..self }
    }

    /// The permission to draw the job's files, through `FILE_LINE` only.
    pub const fn drawing_files(self) -> Self {
        Self {
            draws_files: true,
            ..self
        }
    }

    pub fn name(&self) -> &'static str {
        self.name
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PdfMeta {
    pub ident: String,
    pub timestamp: DateTime<FixedOffset>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Job {
    pub program: Program,
    pub inputs: BTreeMap<String, Vec<u8>>,
    pub files: Vec<StoredImage>,
    pub svg_pages: usize,
    pub pdf: Option<PdfMeta>,
    pub pdf_page_limit: Option<usize>,
    pub metadata_label: Option<&'static str>,
}

impl Job {
    pub fn new(program: Program) -> Self {
        Self {
            program,
            inputs: BTreeMap::new(),
            files: Vec::new(),
            svg_pages: 0,
            pdf: None,
            pdf_page_limit: None,
            metadata_label: None,
        }
    }

    pub fn input(mut self, name: impl Into<String>, bytes: Vec<u8>) -> Self {
        self.inputs.insert(name.into(), bytes);
        self
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Rendered {
    pub page_count: usize,
    pub svg_pages: Vec<String>,
    pub pdf: Option<Vec<u8>>,
    pub metadata: Vec<serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TypesetError {
    #[error("no render slot became free in time")]
    Busy,
    #[error("the compile passed its time cap and was abandoned")]
    Abandoned,
    #[error("the program failed to compile ({errors} errors, first at program line {line:?})")]
    Compile { errors: usize, line: Option<usize> },
    #[error("the PDF export failed")]
    Pdf,
    #[error("the metadata could not be read")]
    Metadata,
    #[error("the PDF timestamp is out of range")]
    Timestamp,
    #[error("the render panicked")]
    Panicked,
    #[error("the sandbox could not be built")]
    Sandbox,
    #[error("the inputs or the files pass their limits")]
    TooLarge,
    #[error("the render thread pool could not be built")]
    Pool,
    #[error("a page could not be encoded as PNG")]
    Png,
}

type Companies = Arc<Mutex<HashMap<Uuid, Arc<Semaphore>>>>;

#[derive(Clone)]
pub struct Typesetter {
    slots: Arc<Semaphore>,
    companies: Companies,
    pool: Arc<rayon::ThreadPool>,
    compile_cap: Duration,
}

pub struct RenderPermit {
    company_id: Uuid,
    _kept: Option<Box<dyn Send + Sync>>,
    _slot: OwnedSemaphorePermit,
    _company: CompanyPermit,
}

impl RenderPermit {
    /// Keeps something until the compile really ends, even when nobody waits for it any more.
    pub fn keeping(self, kept: impl Send + Sync + 'static) -> Self {
        Self {
            _kept: Some(Box::new(kept)),
            ..self
        }
    }
}

struct CompanyPermit {
    company_id: Uuid,
    permit: Option<OwnedSemaphorePermit>,
    companies: Companies,
}

impl Drop for CompanyPermit {
    fn drop(&mut self) {
        let mut companies = self
            .companies
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        drop(self.permit.take());
        forget_idle(&mut companies, self.company_id);
    }
}

fn forget_idle(companies: &mut HashMap<Uuid, Arc<Semaphore>>, company_id: Uuid) {
    if companies
        .get(&company_id)
        .is_some_and(|semaphore| Arc::strong_count(semaphore) == 1)
    {
        companies.remove(&company_id);
    }
}

impl Typesetter {
    pub fn new(concurrency: usize) -> Result<Self, TypesetError> {
        let concurrency = concurrency.max(1);
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(concurrency)
            .thread_name(|index| format!("typeset-{index}"))
            .build()
            .map_err(|_| TypesetError::Pool)?;
        Ok(Self {
            slots: Arc::new(Semaphore::new(concurrency)),
            companies: Arc::new(Mutex::new(HashMap::new())),
            pool: Arc::new(pool),
            compile_cap: COMPILE_CAP,
        })
    }

    pub fn with_compile_cap(mut self, cap: Duration) -> Self {
        self.compile_cap = cap;
        self
    }

    pub fn available_slots(&self) -> usize {
        self.slots.available_permits()
    }

    pub async fn permit(
        &self,
        company_id: Uuid,
        wait: Duration,
    ) -> Result<RenderPermit, TypesetError> {
        let company = {
            let mut companies = self
                .companies
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            Arc::clone(
                companies
                    .entry(company_id)
                    .or_insert_with(|| Arc::new(Semaphore::new(1))),
            )
        };
        let slots = Arc::clone(&self.slots);
        let acquired = tokio::time::timeout(wait, async move {
            let company = company.acquire_owned().await.ok()?;
            let slot = slots.acquire_owned().await.ok()?;
            Some((company, slot))
        })
        .await;
        match acquired {
            Ok(Some((company, slot))) => Ok(RenderPermit {
                company_id,
                _slot: slot,
                _company: CompanyPermit {
                    company_id,
                    permit: Some(company),
                    companies: Arc::clone(&self.companies),
                },
                _kept: None,
            }),
            _ => {
                let mut companies = self
                    .companies
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                forget_idle(&mut companies, company_id);
                Err(TypesetError::Busy)
            }
        }
    }

    pub async fn render(&self, permit: RenderPermit, job: Job) -> Result<Rendered, TypesetError> {
        let size = job
            .inputs
            .values()
            .try_fold(0usize, |total, bytes| total.checked_add(bytes.len()));
        if size.is_none_or(|size| size > MAX_INPUT_BYTES) {
            return Err(TypesetError::TooLarge);
        }
        let file_bytes: usize = job.files.iter().map(StoredImage::len).sum();
        if job.files.len() > MAX_FILES || file_bytes > MAX_FILE_BYTES {
            return Err(TypesetError::TooLarge);
        }
        let program = job.program.name();
        self.run(permit, program, move || {
            let rendered = compile(&job);
            if !job.files.is_empty() {
                comemo::evict(0);
            }
            rendered
        })
        .await
    }

    async fn run<T, F>(
        &self,
        permit: RenderPermit,
        program: &'static str,
        work: F,
    ) -> Result<T, TypesetError>
    where
        T: Send + 'static,
        F: FnOnce() -> Result<T, TypesetError> + Send + 'static,
    {
        let company_id = permit.company_id;
        let pool = Arc::clone(&self.pool);
        let task = tokio::task::spawn_blocking(move || {
            let held = permit;
            let outcome = catch_unwind(AssertUnwindSafe(|| pool.install(work)));
            comemo::evict(EVICT_MAX_AGE);
            drop(held);
            outcome
        });
        match tokio::time::timeout(self.compile_cap, task).await {
            Err(_) => {
                tracing::warn!(
                    program,
                    %company_id,
                    "typeset compile abandoned at the cap; its slot stays held until it ends"
                );
                Err(TypesetError::Abandoned)
            }
            Ok(Err(_)) | Ok(Ok(Err(_))) => {
                tracing::error!(program, %company_id, "typeset render panicked");
                Err(TypesetError::Panicked)
            }
            Ok(Ok(Ok(result))) => result,
        }
    }
}

fn file_input(file: &StoredImage) -> Value {
    let fields: Dict = [
        (
            Str::from("data"),
            Value::Bytes(Bytes::new(file.bytes().clone())),
        ),
        (
            Str::from("png"),
            Value::Bool(file.format() == PrintFormat::Png),
        ),
    ]
    .into_iter()
    .collect();
    Value::Dict(fields)
}

fn compile_document(job: &Job) -> Result<PagedDocument, TypesetError> {
    if !job.files.is_empty() && !job.program.draws_files {
        return Err(TypesetError::Sandbox);
    }
    let mut inputs: Dict = job
        .inputs
        .iter()
        .map(|(name, bytes)| {
            (
                Str::from(name.as_str()),
                Value::Bytes(Bytes::new(bytes.clone())),
            )
        })
        .collect();
    if job.program.draws_files {
        let files: Array = job.files.iter().map(file_input).collect();
        inputs.insert(Str::from("files"), Value::Array(files));
    }
    let world = SandboxWorld::new(job.program.source, job.program.fonts.fonts(), inputs)
        .ok_or(TypesetError::Sandbox)?;
    let document: PagedDocument = typst::compile(&world)
        .output
        .map_err(|errors| compile_error(&world, &errors))?;
    Ok(document)
}

fn compile(job: &Job) -> Result<Rendered, TypesetError> {
    let document = compile_document(job)?;
    let page_count = document.pages().len();
    let svg_pages = document
        .pages()
        .iter()
        .take(job.svg_pages)
        .map(|page| typst_svg::svg(page, &SvgOptions::default()))
        .collect();
    let within_limit = job.pdf_page_limit.is_none_or(|limit| page_count <= limit);
    let pdf = match (&job.pdf, within_limit) {
        (Some(meta), true) => Some(pdf(&document, meta)?),
        _ => None,
    };
    let metadata = match job.metadata_label {
        Some(label) => metadata(&document, label)?,
        None => Vec::new(),
    };
    Ok(Rendered {
        page_count,
        svg_pages,
        pdf,
        metadata,
    })
}

fn compile_error(world: &SandboxWorld, errors: &[SourceDiagnostic]) -> TypesetError {
    let first = errors
        .iter()
        .find(|diagnostic| diagnostic.severity == Severity::Error);
    let line = first
        .and_then(|diagnostic| world.range(diagnostic.span))
        .and_then(|range| world.source_text().lines().byte_to_line(range.start))
        .and_then(|line| line.checked_sub(world::prelude().lines().count()))
        .map(|line| line + 1);
    TypesetError::Compile {
        errors: errors.len(),
        line,
    }
}

fn pdf(document: &PagedDocument, meta: &PdfMeta) -> Result<Vec<u8>, TypesetError> {
    let local = meta.timestamp;
    let datetime = Datetime::from_ymd_hms(
        local.year(),
        u8::try_from(local.month()).map_err(|_| TypesetError::Timestamp)?,
        u8::try_from(local.day()).map_err(|_| TypesetError::Timestamp)?,
        u8::try_from(local.hour()).map_err(|_| TypesetError::Timestamp)?,
        u8::try_from(local.minute()).map_err(|_| TypesetError::Timestamp)?,
        u8::try_from(local.second()).map_err(|_| TypesetError::Timestamp)?,
    )
    .ok_or(TypesetError::Timestamp)?;
    let timestamp = Timestamp::new_local(datetime, local.offset().local_minus_utc() / 60)
        .ok_or(TypesetError::Timestamp)?;
    let options = PdfOptions {
        ident: Smart::Custom(meta.ident.clone()),
        timestamp: Some(timestamp),
        ..PdfOptions::default()
    };
    typst_pdf::pdf(document, &options).map_err(|_| TypesetError::Pdf)
}

fn metadata(document: &PagedDocument, label: &str) -> Result<Vec<serde_json::Value>, TypesetError> {
    let label = Label::new(PicoStr::intern(label)).ok_or(TypesetError::Metadata)?;
    document
        .introspector()
        .query(&Selector::Label(label))
        .iter()
        .filter_map(|content| content.to_packed::<MetadataElem>())
        .map(|element| serde_json::to_value(&element.value).map_err(|_| TypesetError::Metadata))
        .collect()
}

pub fn program_hazards(program: &Program) -> Vec<&'static str> {
    let drawing = program.draws_files.then(|| {
        let mut lines: Vec<&str> = program.source.lines().collect();
        if let Some(line) = lines.iter().position(|line| *line == FILE_LINE) {
            lines.remove(line);
        }
        lines.join("\n")
    });
    let source = drawing.as_deref().unwrap_or(program.source);
    let mut hazards: Vec<&'static str> = FORBIDDEN_NAMES
        .iter()
        .copied()
        .filter(|name| uses_word(source, name))
        .chain(
            FORBIDDEN_KEYWORDS
                .iter()
                .copied()
                .filter(|keyword| source.contains(keyword)),
        )
        .collect();
    if source.contains("raw(")
        && FORBIDDEN_RAW_OPTIONS
            .iter()
            .any(|option| source.contains(option))
    {
        hazards.push("raw(");
    }
    hazards
}

fn uses_word(source: &str, word: &str) -> bool {
    let is_identifier =
        |character: char| character.is_alphanumeric() || character == '_' || character == '-';
    source.match_indices(word).any(|(start, _)| {
        let before = source[..start].chars().next_back();
        let after = source[start + word.len()..].chars().next();
        !before.is_some_and(is_identifier) && !after.is_some_and(is_identifier)
    })
}

pub fn assert_program_is_safe(program: &Program) {
    let hazards = program_hazards(program);
    assert!(
        hazards.is_empty(),
        "the typeset program {} uses {hazards:?}",
        program.name()
    );
}
