use std::sync::LazyLock;

use typst::diag::{FileError, FileResult};
use typst::foundations::{Bytes, Datetime, Dict, Duration};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};

use super::fonts::{FAMILY, Fonts};

const MAIN_PATH: &str = "/main.typ";

static MAIN: LazyLock<Option<FileId>> = LazyLock::new(|| {
    VirtualPath::new(MAIN_PATH)
        .ok()
        .map(|path| RootedPath::new(VirtualRoot::Project, path).intern())
});

pub(super) fn prelude() -> String {
    format!("#set text(font: \"{FAMILY}\", lang: \"pt\", region: \"BR\", hyphenate: false)\n")
}

pub(super) struct SandboxWorld {
    library: LazyHash<Library>,
    main: FileId,
    source: Source,
    fonts: &'static Fonts,
}

impl SandboxWorld {
    pub(super) fn new(program: &str, fonts: &'static Fonts, inputs: Dict) -> Option<Self> {
        let main = (*MAIN)?;
        let library = Library::builder().with_inputs(inputs).build();
        Some(Self {
            library: LazyHash::new(library),
            main,
            source: Source::new(main, format!("{}{program}", prelude())),
            fonts,
        })
    }

    pub(super) fn source_text(&self) -> &Source {
        &self.source
    }
}

impl World for SandboxWorld {
    fn library(&self) -> &LazyHash<Library> {
        &self.library
    }

    fn book(&self) -> &LazyHash<FontBook> {
        &self.fonts.book
    }

    fn main(&self) -> FileId {
        self.main
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.main {
            Ok(self.source.clone())
        } else {
            Err(FileError::AccessDenied)
        }
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        if id == self.main {
            Ok(Bytes::from_string(self.source.text().to_string()))
        } else {
            Err(FileError::AccessDenied)
        }
    }

    fn font(&self, index: usize) -> Option<Font> {
        self.fonts.faces.get(index).cloned()
    }

    fn today(&self, _offset: Option<Duration>) -> Option<Datetime> {
        None
    }
}
