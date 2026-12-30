//! Word and Excel (ADR 0054 D5): both are ZIP files, told apart and checked by their content.
//! The check proves the type, not that the file is harmless: it is only ever downloaded, except by
//! the payroll import, which reads an Excel's cells under limits of its own.

use std::collections::HashSet;
use std::io::{Cursor, Read};

use bytes::{Bytes, BytesMut};
use futures_util::StreamExt;
use roxmltree::Document as Xml;
use tokio::sync::{Semaphore, SemaphorePermit};
use zip::ZipArchive;

use super::zip_directory::{declared_directory, read_u16, read_u32};
use super::{MediaType, StagedFile, UploadPurpose};
use crate::error::{DomainError, RepositoryError, UseCaseError};
use crate::nfe::depth;

pub const MAX_ENTRIES: u64 = 2_000;
pub const MAX_CENTRAL_DIRECTORY_BYTES: u64 = 1024 * 1024;
const MAX_CONTENT_TYPES_BYTES: u64 = 1024 * 1024;
const FILES_AT_ONCE: usize = 2;

const LOCAL_SIGNATURE: u32 = 0x0403_4b50;
const LOCAL_BYTES: usize = 30;
const CENTRAL_SIGNATURE: u32 = 0x0201_4b50;
const CENTRAL_BYTES: usize = 46;
const END_BYTES: usize = 22;
const ENCRYPTED: u16 = 1 | 1 << 6 | 1 << 13;
const STREAMED: u16 = 1 << 3;
const STORED: u16 = 0;
const DEFLATED: u16 = 8;

const CONTENT_TYPES: &str = "[content_types].xml";
const WORD: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml";
const EXCEL: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml";
const ACTIVE_CONTENT: [&str; 4] = ["macroenabled", "vbaproject", "macrosheet", "activex"];

/// A staged file whole in memory, with its type: a ZIP is told apart as Word or Excel, and anything
/// else in it is refused with the purpose's text.
pub async fn read_record_file(
    purpose: UploadPurpose,
    staged: &mut StagedFile,
) -> Result<(MediaType, Bytes), UseCaseError> {
    if staged.media_type != MediaType::Zip {
        return Ok((staged.media_type, read(purpose, staged).await?));
    }
    let turn = office_turn().await?;
    let bytes = read(purpose, staged).await?;
    let media = office_type(&turn, bytes.clone()).await?;
    Ok((media.ok_or_else(|| refused(purpose))?, bytes))
}

fn refused(purpose: UploadPurpose) -> DomainError {
    DomainError::Invalid {
        field: "file",
        message: purpose.refused_message().to_string(),
    }
}

async fn read(purpose: UploadPurpose, staged: &mut StagedFile) -> Result<Bytes, UseCaseError> {
    let limit = purpose.max_bytes();
    let mut bytes = BytesMut::new();
    while let Some(chunk) = staged.body.next().await {
        bytes.extend_from_slice(&chunk?);
        if bytes.len() as u64 > limit {
            return Err(refused(purpose).into());
        }
    }
    Ok(bytes.freeze())
}

static FILES: Semaphore = Semaphore::const_new(FILES_AT_ONCE);

/// Held while a file is read whole into memory and checked: at most two in the process.
pub struct OfficeTurn(#[allow(dead_code)] SemaphorePermit<'static>);

pub async fn office_turn() -> Result<OfficeTurn, UseCaseError> {
    let permit = FILES
        .acquire()
        .await
        .map_err(|error| RepositoryError::Unexpected(Box::new(error)))?;
    Ok(OfficeTurn(permit))
}

/// `Docx` or `Xlsx`, or `None` for any other archive, one with macros or a hostile one.
pub async fn office_type(
    _turn: &OfficeTurn,
    file: Bytes,
) -> Result<Option<MediaType>, UseCaseError> {
    Ok(tokio::task::spawn_blocking(move || read_type(&file))
        .await
        .map_err(|error| RepositoryError::Unexpected(Box::new(error)))?)
}

fn read_type(bytes: &[u8]) -> Option<MediaType> {
    let content_types = content_types_entry(bytes)?;
    let mut archive = ZipArchive::new(Cursor::new(bytes)).ok()?;
    let entry = archive.by_index(content_types).ok()?;
    if !entry.name().ok()?.eq_ignore_ascii_case(CONTENT_TYPES) {
        return None;
    }
    let mut xml = Vec::new();
    entry
        .take(MAX_CONTENT_TYPES_BYTES + 1)
        .read_to_end(&mut xml)
        .ok()?;
    if xml.len() as u64 > MAX_CONTENT_TYPES_BYTES {
        return None;
    }
    main_type(&xml)
}

/// Walks the central directory and each local header, and answers the place of
/// `[Content_Types].xml`. The names are compared here because the `zip` crate merges repeated
/// ones, and would never show a second `[Content_Types].xml`.
fn content_types_entry(bytes: &[u8]) -> Option<usize> {
    let declared = declared_directory(bytes)?;
    if declared.zip64
        || declared.entries > MAX_ENTRIES
        || declared.central_directory_bytes > MAX_CENTRAL_DIRECTORY_BYTES
        || declared.end_record.checked_add(END_BYTES)? != bytes.len()
        || read_u32(bytes, declared.end_record + 4)? != 0
    {
        return None;
    }
    let directory = usize::try_from(read_u32(bytes, declared.end_record + 16)?).ok()?;
    let size = usize::try_from(declared.central_directory_bytes).ok()?;
    if directory.checked_add(size)? != declared.end_record {
        return None;
    }
    let mut names = HashSet::new();
    let mut content_types = None;
    let mut first_file = usize::MAX;
    let mut at = directory;
    while at < declared.end_record {
        let entry = central_entry(bytes, at)?;
        check_local(bytes, &entry, directory)?;
        first_file = first_file.min(entry.local);
        let name = canonical_name(entry.name)?;
        if name == CONTENT_TYPES {
            content_types = Some(names.len());
        }
        if !names.insert(name) {
            return None;
        }
        at = entry.end;
    }
    let whole = at == declared.end_record && names.len() as u64 == declared.entries;
    if whole && first_file == 0 {
        content_types
    } else {
        None
    }
}

struct Entry<'a> {
    name: &'a [u8],
    flags: u16,
    method: u16,
    crc: u32,
    compressed: u32,
    uncompressed: u32,
    local: usize,
    end: usize,
}

fn length(bytes: &[u8], at: usize) -> Option<usize> {
    read_u16(bytes, at).map(usize::from)
}

fn central_entry(bytes: &[u8], at: usize) -> Option<Entry<'_>> {
    if read_u32(bytes, at)? != CENTRAL_SIGNATURE {
        return None;
    }
    let name_start = at.checked_add(CENTRAL_BYTES)?;
    let name_end = name_start.checked_add(length(bytes, at + 28)?)?;
    let entry = Entry {
        name: bytes.get(name_start..name_end)?,
        flags: read_u16(bytes, at + 8)?,
        method: read_u16(bytes, at + 10)?,
        crc: read_u32(bytes, at + 16)?,
        compressed: read_u32(bytes, at + 20)?,
        uncompressed: read_u32(bytes, at + 24)?,
        local: usize::try_from(read_u32(bytes, at + 42)?).ok()?,
        end: name_end
            .checked_add(length(bytes, at + 30)?)?
            .checked_add(length(bytes, at + 32)?)?,
    };
    let readable = entry.flags & ENCRYPTED == 0 && matches!(entry.method, STORED | DEFLATED);
    readable.then_some(entry)
}

/// The local header says the same as the central one, and the data ends before the directory.
fn check_local(bytes: &[u8], entry: &Entry<'_>, directory: usize) -> Option<()> {
    let at = entry.local;
    if read_u32(bytes, at)? != LOCAL_SIGNATURE {
        return None;
    }
    let name_start = at.checked_add(LOCAL_BYTES)?;
    let name_end = name_start.checked_add(length(bytes, at + 26)?)?;
    let data_end = name_end
        .checked_add(length(bytes, at + 28)?)?
        .checked_add(usize::try_from(entry.compressed).ok()?)?;
    let agrees = bytes.get(name_start..name_end)? == entry.name
        && read_u16(bytes, at + 6)? == entry.flags
        && read_u16(bytes, at + 8)? == entry.method;
    let sizes = entry.flags & STREAMED != 0
        || (read_u32(bytes, at + 14)? == entry.crc
            && read_u32(bytes, at + 18)? == entry.compressed
            && read_u32(bytes, at + 22)? == entry.uncompressed);
    (agrees && sizes && data_end <= directory).then_some(())
}

fn canonical_name(name: &[u8]) -> Option<String> {
    let name = String::from_utf8_lossy(name)
        .replace('\\', "/")
        .to_lowercase();
    let refused = name.is_empty()
        || name.starts_with('/')
        || name.contains([':', '\0'])
        || name.split('/').any(|segment| segment == "..");
    (!refused).then_some(name)
}

fn main_type(xml: &[u8]) -> Option<MediaType> {
    if !depth::within_limits(xml) {
        return None;
    }
    let text = std::str::from_utf8(xml).ok()?;
    let document = Xml::parse(text.trim_start_matches('\u{feff}')).ok()?;
    let mut main = None;
    for attribute in document
        .descendants()
        .flat_map(|node| node.attributes())
        .filter(|attribute| attribute.name().eq_ignore_ascii_case("ContentType"))
    {
        let content_type = attribute.value().trim().to_lowercase();
        if ACTIVE_CONTENT
            .iter()
            .any(|active| content_type.contains(active))
        {
            return None;
        }
        let found = match content_type.as_str() {
            WORD => MediaType::Docx,
            EXCEL => MediaType::Xlsx,
            _ => continue,
        };
        if main.replace(found).is_some() {
            return None;
        }
    }
    main
}

#[cfg(test)]
#[path = "office_tests.rs"]
mod tests;
