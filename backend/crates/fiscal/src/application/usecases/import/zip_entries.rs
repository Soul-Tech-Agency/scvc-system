use std::borrow::Cow;
use std::fmt;
use std::io::{Cursor, ErrorKind, Read};

use shared_kernel::storage::{MediaKind, MediaPolicy, MediaType, OriginalName};
use zip::{CompressionMethod, ZipArchive};

pub const MAX_ENTRIES: usize = 100;
pub const MAX_CENTRAL_DIRECTORY_BYTES: u64 = 64 * 1024;
pub const MAX_TOTAL_BYTES: u64 = 50 * 1024 * 1024;
pub const MAX_XML_BYTES: u64 = 1024 * 1024;
pub const MAX_PDF_BYTES: u64 = 5 * 1024 * 1024;
pub const MAX_RATIO: u64 = 200;

const EOCD_SIGNATURE: u32 = 0x0605_4b50;
const EOCD_BYTES: usize = 22;
const MAX_COMMENT_BYTES: usize = 65_535;
const ZIP64_LOCATOR_SIGNATURE: u32 = 0x0706_4b50;
const ZIP64_LOCATOR_BYTES: usize = 20;
const ZIP64_EOCD_SIGNATURE: u32 = 0x0606_4b50;
const ZIP64_EOCD_BYTES: usize = 56;
const COUNT_SENTINEL: u64 = 0xFFFF;
const SIZE_SENTINEL: u64 = 0xFFFF_FFFF;
const CHUNK_BYTES: usize = 64 * 1024;
const SNIFF_BYTES: usize = 4 * 1024;

const ENTRY_POLICY: MediaPolicy = MediaPolicy {
    kinds: &[MediaKind::Document, MediaKind::Archive],
    refused_message: "unsupported_media",
    max_bytes: None,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryMedia {
    Xml,
    Pdf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZipRefusal {
    TooManyEntries,
    TooLarge,
    Encrypted,
    Method,
    Timeout,
    Invalid,
}

impl ZipRefusal {
    pub fn code(self) -> &'static str {
        match self {
            Self::TooManyEntries => "zip_too_many_entries",
            Self::TooLarge => "zip_too_large",
            Self::Encrypted => "zip_encrypted",
            Self::Method => "zip_method",
            Self::Timeout => "zip_timeout",
            Self::Invalid => "zip_invalid",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryRefusal {
    Nested,
    TooLarge,
    UnsupportedMedia,
}

impl EntryRefusal {
    pub fn code(self) -> &'static str {
        match self {
            Self::Nested => "zip_nested",
            Self::TooLarge => "zip_entry_too_large",
            Self::UnsupportedMedia => "unsupported_media",
        }
    }
}

pub enum Entry {
    Accepted {
        name: Option<OriginalName>,
        media: EntryMedia,
        bytes: Vec<u8>,
    },
    Refused {
        name: Option<OriginalName>,
        refusal: EntryRefusal,
    },
}

impl fmt::Debug for Entry {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Accepted { name, media, bytes } => formatter
                .debug_struct("Accepted")
                .field("name", name)
                .field("media", media)
                .field("len", &bytes.len())
                .finish(),
            Self::Refused { name, refusal } => formatter
                .debug_struct("Refused")
                .field("name", name)
                .field("refusal", refusal)
                .finish(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub remaining_files: usize,
}

pub fn expand(
    bytes: &[u8],
    limits: &Limits,
    out_of_time: &mut dyn FnMut() -> bool,
) -> Result<Vec<Entry>, ZipRefusal> {
    check_declared_directory(bytes)?;
    let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(|_| ZipRefusal::Invalid)?;
    if archive.len() > MAX_ENTRIES {
        return Err(ZipRefusal::TooManyEntries);
    }
    let planned = plan_entries(&archive, limits)?;
    let mut total_read = 0_u64;
    let mut entries = Vec::with_capacity(planned.len());
    for row in planned {
        if out_of_time() {
            return Err(ZipRefusal::Timeout);
        }
        let file = archive
            .by_index(row.index)
            .map_err(|_| ZipRefusal::Invalid)?;
        let ratio_limit = if row.stored {
            u64::MAX
        } else {
            row.compressed_size.max(1).saturating_mul(MAX_RATIO)
        };
        let outcome = read_entry(file, ratio_limit, &mut total_read, out_of_time)?;
        let name = OriginalName::new(&row.name);
        entries.push(match outcome {
            Ok((media, bytes)) => Entry::Accepted { name, media, bytes },
            Err(refusal) => Entry::Refused { name, refusal },
        });
    }
    Ok(entries)
}

struct DeclaredDirectory {
    entries: u64,
    central_directory_bytes: u64,
}

struct PlannedEntry {
    index: usize,
    name: String,
    compressed_size: u64,
    stored: bool,
}

type EntryOutcome = Result<(EntryMedia, Vec<u8>), EntryRefusal>;

fn check_declared_directory(bytes: &[u8]) -> Result<(), ZipRefusal> {
    let directory = declared_directory(bytes)?;
    if directory.entries > MAX_ENTRIES as u64 {
        return Err(ZipRefusal::TooManyEntries);
    }
    if directory.central_directory_bytes > MAX_CENTRAL_DIRECTORY_BYTES {
        return Err(ZipRefusal::TooLarge);
    }
    Ok(())
}

fn declared_directory(bytes: &[u8]) -> Result<DeclaredDirectory, ZipRefusal> {
    let eocd = find_eocd(bytes).ok_or(ZipRefusal::Invalid)?;
    let field = |offset: usize, width: usize| {
        let at = eocd.checked_add(offset).ok_or(ZipRefusal::Invalid)?;
        let value = match width {
            2 => read_u16(bytes, at).map(u64::from),
            _ => read_u32(bytes, at).map(u64::from),
        };
        value.ok_or(ZipRefusal::Invalid)
    };
    let classic = DeclaredDirectory {
        entries: field(8, 2)?.max(field(10, 2)?),
        central_directory_bytes: field(12, 4)?,
    };
    let Some(zip64) = zip64_directory(bytes, eocd)? else {
        return Ok(classic);
    };
    Ok(DeclaredDirectory {
        entries: zip64
            .entries
            .max(unless_sentinel(classic.entries, COUNT_SENTINEL)),
        central_directory_bytes: zip64.central_directory_bytes.max(unless_sentinel(
            classic.central_directory_bytes,
            SIZE_SENTINEL,
        )),
    })
}

fn unless_sentinel(value: u64, sentinel: u64) -> u64 {
    if value == sentinel { 0 } else { value }
}

fn find_eocd(bytes: &[u8]) -> Option<usize> {
    let highest = bytes.len().checked_sub(EOCD_BYTES)?;
    let lowest = bytes
        .len()
        .saturating_sub(EOCD_BYTES.saturating_add(MAX_COMMENT_BYTES));
    (lowest..=highest)
        .rev()
        .find(|&position| read_u32(bytes, position) == Some(EOCD_SIGNATURE))
}

fn zip64_directory(bytes: &[u8], eocd: usize) -> Result<Option<DeclaredDirectory>, ZipRefusal> {
    let Some(locator) = eocd.checked_sub(ZIP64_LOCATOR_BYTES) else {
        return Ok(None);
    };
    if read_u32(bytes, locator) != Some(ZIP64_LOCATOR_SIGNATURE) {
        return Ok(None);
    }
    let offset = read_u64(bytes, locator.saturating_add(8)).ok_or(ZipRefusal::Invalid)?;
    let record = usize::try_from(offset).map_err(|_| ZipRefusal::Invalid)?;
    let record_end = record
        .checked_add(ZIP64_EOCD_BYTES)
        .ok_or(ZipRefusal::Invalid)?;
    if record_end > locator || read_u32(bytes, record) != Some(ZIP64_EOCD_SIGNATURE) {
        return Err(ZipRefusal::Invalid);
    }
    let field = |offset: usize| read_u64(bytes, record + offset).ok_or(ZipRefusal::Invalid);
    Ok(Some(DeclaredDirectory {
        entries: field(24)?.max(field(32)?),
        central_directory_bytes: field(40)?,
    }))
}

fn read_array<const N: usize>(bytes: &[u8], at: usize) -> Option<[u8; N]> {
    bytes.get(at..at.checked_add(N)?)?.try_into().ok()
}

fn read_u16(bytes: &[u8], at: usize) -> Option<u16> {
    read_array(bytes, at).map(u16::from_le_bytes)
}

fn read_u32(bytes: &[u8], at: usize) -> Option<u32> {
    read_array(bytes, at).map(u32::from_le_bytes)
}

fn read_u64(bytes: &[u8], at: usize) -> Option<u64> {
    read_array(bytes, at).map(u64::from_le_bytes)
}

fn plan_entries(
    archive: &ZipArchive<Cursor<&[u8]>>,
    limits: &Limits,
) -> Result<Vec<PlannedEntry>, ZipRefusal> {
    let mut declared_total = 0_u64;
    let mut planned = Vec::new();
    for index in 0..archive.len() {
        let entry = archive
            .by_index_data(index)
            .map_err(|_| ZipRefusal::Invalid)?;
        if entry.encrypted() {
            return Err(ZipRefusal::Encrypted);
        }
        let method = entry.compression();
        if !matches!(
            method,
            CompressionMethod::Stored | CompressionMethod::Deflated
        ) {
            return Err(ZipRefusal::Method);
        }
        declared_total = declared_total
            .checked_add(entry.size())
            .ok_or(ZipRefusal::TooLarge)?;
        if declared_total > MAX_TOTAL_BYTES {
            return Err(ZipRefusal::TooLarge);
        }
        let name = entry.name().map_or_else(
            |_| String::from_utf8_lossy(entry.name_raw()).into_owned(),
            Cow::into_owned,
        );
        if entry.is_dir() || is_skipped(&name) {
            continue;
        }
        planned.push(PlannedEntry {
            index,
            name,
            compressed_size: entry.compressed_size(),
            stored: method == CompressionMethod::Stored,
        });
    }
    if planned.len() > limits.remaining_files {
        return Err(ZipRefusal::TooManyEntries);
    }
    Ok(planned)
}

fn is_skipped(name: &str) -> bool {
    let last_segment = name.rsplit(['/', '\\']).next().unwrap_or(name);
    name.starts_with("__MACOSX/")
        || last_segment.starts_with('.')
        || last_segment.eq_ignore_ascii_case("Thumbs.db")
}

fn cap_for(media: Option<EntryMedia>) -> u64 {
    match media {
        Some(EntryMedia::Xml) => MAX_XML_BYTES,
        Some(EntryMedia::Pdf) | None => MAX_PDF_BYTES,
    }
}

fn read_entry(
    reader: impl Read,
    ratio_limit: u64,
    total_read: &mut u64,
    out_of_time: &mut dyn FnMut() -> bool,
) -> Result<EntryOutcome, ZipRefusal> {
    let mut limited = reader.take(MAX_PDF_BYTES.saturating_add(1));
    let mut chunk = vec![0_u8; CHUNK_BYTES];
    let mut buffer = Vec::new();
    let mut media = None;
    loop {
        if out_of_time() {
            return Err(ZipRefusal::Timeout);
        }
        let room = cap_for(media)
            .saturating_add(1)
            .saturating_sub(buffer.len() as u64);
        let wanted = usize::try_from(room)
            .unwrap_or(CHUNK_BYTES)
            .min(CHUNK_BYTES);
        let window = chunk.get_mut(..wanted).ok_or(ZipRefusal::Invalid)?;
        let read = match limited.read(window) {
            Ok(read) => read,
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(_) => return Err(ZipRefusal::Invalid),
        };
        buffer.extend_from_slice(window.get(..read).ok_or(ZipRefusal::Invalid)?);
        *total_read = total_read.saturating_add(read as u64);
        if *total_read > MAX_TOTAL_BYTES {
            return Err(ZipRefusal::TooLarge);
        }
        let held = buffer.len() as u64;
        if held > ratio_limit {
            return Ok(Err(EntryRefusal::TooLarge));
        }
        let finished = read == 0;
        if media.is_none() && (finished || buffer.len() >= SNIFF_BYTES) {
            match sniff(&buffer) {
                Ok(sniffed) => media = Some(sniffed),
                Err(refusal) => return Ok(Err(refusal)),
            }
        }
        if held > cap_for(media) {
            return Ok(Err(EntryRefusal::TooLarge));
        }
        if finished {
            return Ok(media
                .map(|media| (media, buffer))
                .ok_or(EntryRefusal::UnsupportedMedia));
        }
    }
}

fn sniff(bytes: &[u8]) -> Result<EntryMedia, EntryRefusal> {
    match MediaType::sniff_for(bytes, &ENTRY_POLICY) {
        Ok(MediaType::Xml) => Ok(EntryMedia::Xml),
        Ok(MediaType::Pdf) => Ok(EntryMedia::Pdf),
        Ok(MediaType::Zip) => Err(EntryRefusal::Nested),
        _ => Err(EntryRefusal::UnsupportedMedia),
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write, repeat};

    use zip::write::SimpleFileOptions;
    use zip::{CompressionMethod, ZipWriter};

    use super::*;

    const LOCAL_SIGNATURE: u32 = 0x0403_4b50;
    const CENTRAL_SIGNATURE: u32 = 0x0201_4b50;
    const UTF8_FLAG: u16 = 0x0800;

    struct Raw {
        name: String,
        method: u16,
        flags: u16,
        data: Vec<u8>,
        crc: u32,
        compressed: u32,
        uncompressed: u32,
    }

    impl Raw {
        fn stored(name: &str, content: &[u8]) -> Self {
            Self {
                name: name.to_string(),
                method: 0,
                flags: UTF8_FLAG,
                data: content.to_vec(),
                crc: crc32(content),
                compressed: len32(content),
                uncompressed: len32(content),
            }
        }

        fn deflated(name: &str, content: &[u8]) -> Self {
            let data = deflate(content);
            Self {
                name: name.to_string(),
                method: 8,
                flags: UTF8_FLAG,
                crc: crc32(content),
                compressed: len32(&data),
                uncompressed: len32(content),
                data,
            }
        }

        fn method(mut self, method: u16) -> Self {
            self.method = method;
            self
        }

        fn flags(mut self, flags: u16) -> Self {
            self.flags = flags;
            self
        }

        fn declared_uncompressed(mut self, size: u32) -> Self {
            self.uncompressed = size;
            self
        }
    }

    struct Layout {
        central: Vec<(usize, String)>,
        zip64_count: Option<u64>,
    }

    fn len32(bytes: &[u8]) -> u32 {
        u32::try_from(bytes.len()).unwrap()
    }

    fn crc32(bytes: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFF_u32;
        for byte in bytes {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                let mask = (crc & 1).wrapping_neg();
                crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
            }
        }
        !crc
    }

    fn deflate(content: &[u8]) -> Vec<u8> {
        let archive = writer_zip(&[("payload", content, CompressionMethod::Deflated)]);
        let mut reader = ZipArchive::new(Cursor::new(archive)).unwrap();
        let mut raw = reader.by_index_raw(0).unwrap();
        let mut data = Vec::new();
        raw.read_to_end(&mut data).unwrap();
        data
    }

    fn writer_zip(files: &[(&str, &[u8], CompressionMethod)]) -> Vec<u8> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, content, method) in files {
            let options = SimpleFileOptions::default().compression_method(*method);
            if name.ends_with('/') {
                writer.add_directory(*name, options).unwrap();
            } else {
                writer.start_file(*name, options).unwrap();
                writer.write_all(content).unwrap();
            }
        }
        writer.finish().unwrap().into_inner()
    }

    fn put16(out: &mut Vec<u8>, value: u16) {
        out.extend_from_slice(&value.to_le_bytes());
    }

    fn put32(out: &mut Vec<u8>, value: u32) {
        out.extend_from_slice(&value.to_le_bytes());
    }

    fn put64(out: &mut Vec<u8>, value: u64) {
        out.extend_from_slice(&value.to_le_bytes());
    }

    fn eocd(count: u16, directory_bytes: u32, directory_offset: u32) -> Vec<u8> {
        let mut out = Vec::new();
        put32(&mut out, EOCD_SIGNATURE);
        put16(&mut out, 0);
        put16(&mut out, 0);
        put16(&mut out, count);
        put16(&mut out, count);
        put32(&mut out, directory_bytes);
        put32(&mut out, directory_offset);
        put16(&mut out, 0);
        out
    }

    fn build(entries: &[Raw]) -> Vec<u8> {
        let central = entries
            .iter()
            .enumerate()
            .map(|(index, entry)| (index, entry.name.clone()))
            .collect();
        build_with(
            entries,
            &Layout {
                central,
                zip64_count: None,
            },
        )
    }

    fn build_with(entries: &[Raw], layout: &Layout) -> Vec<u8> {
        let mut out = Vec::new();
        let mut offsets = Vec::new();
        for entry in entries {
            offsets.push(len32(&out));
            put32(&mut out, LOCAL_SIGNATURE);
            put16(&mut out, 20);
            put16(&mut out, entry.flags);
            put16(&mut out, entry.method);
            put16(&mut out, 0);
            put16(&mut out, 0x21);
            put32(&mut out, entry.crc);
            put32(&mut out, entry.compressed);
            put32(&mut out, entry.uncompressed);
            put16(&mut out, u16::try_from(entry.name.len()).unwrap());
            put16(&mut out, 0);
            out.extend_from_slice(entry.name.as_bytes());
            out.extend_from_slice(&entry.data);
        }
        let directory_offset = len32(&out);
        for (target, name) in &layout.central {
            let entry = &entries[*target];
            put32(&mut out, CENTRAL_SIGNATURE);
            put16(&mut out, 20);
            put16(&mut out, 20);
            put16(&mut out, entry.flags);
            put16(&mut out, entry.method);
            put16(&mut out, 0);
            put16(&mut out, 0x21);
            put32(&mut out, entry.crc);
            put32(&mut out, entry.compressed);
            put32(&mut out, entry.uncompressed);
            put16(&mut out, u16::try_from(name.len()).unwrap());
            put16(&mut out, 0);
            put16(&mut out, 0);
            put16(&mut out, 0);
            put16(&mut out, 0);
            put32(&mut out, 0);
            put32(&mut out, offsets[*target]);
            out.extend_from_slice(name.as_bytes());
        }
        let directory_bytes = len32(&out) - directory_offset;
        let count = layout.central.len();
        match layout.zip64_count {
            None => out.extend(eocd(
                u16::try_from(count).unwrap(),
                directory_bytes,
                directory_offset,
            )),
            Some(declared) => {
                let record = out.len() as u64;
                put32(&mut out, ZIP64_EOCD_SIGNATURE);
                put64(&mut out, 44);
                put16(&mut out, 45);
                put16(&mut out, 45);
                put32(&mut out, 0);
                put32(&mut out, 0);
                put64(&mut out, declared);
                put64(&mut out, declared);
                put64(&mut out, u64::from(directory_bytes));
                put64(&mut out, u64::from(directory_offset));
                put32(&mut out, ZIP64_LOCATOR_SIGNATURE);
                put32(&mut out, 0);
                put64(&mut out, record);
                put32(&mut out, 1);
                out.extend(eocd(0xFFFF, 0xFFFF_FFFF, 0xFFFF_FFFF));
            }
        }
        out
    }

    fn noise(len: usize) -> Vec<u8> {
        let mut state = 0x9E37_79B9_7F4A_7C15_u64;
        (0..len)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                state.to_le_bytes()[0]
            })
            .collect()
    }

    fn xml_of(len: usize) -> Vec<u8> {
        let mut content = b"<?xml version=\"1.0\"?><a>".to_vec();
        content.resize(len - 4, b' ');
        content.extend_from_slice(b"</a>");
        content
    }

    fn pdf_of(len: usize) -> Vec<u8> {
        let mut content = b"%PDF-1.7\n".to_vec();
        content.resize(len, b'0');
        content
    }

    fn run(bytes: &[u8]) -> Result<Vec<Entry>, ZipRefusal> {
        run_with(bytes, MAX_ENTRIES)
    }

    fn run_with(bytes: &[u8], remaining_files: usize) -> Result<Vec<Entry>, ZipRefusal> {
        expand(bytes, &Limits { remaining_files }, &mut || false)
    }

    fn name_of(entry: &Entry) -> Option<&str> {
        match entry {
            Entry::Accepted { name, .. } | Entry::Refused { name, .. } => {
                name.as_ref().map(OriginalName::as_str)
            }
        }
    }

    fn refusal_of(entry: &Entry) -> Option<EntryRefusal> {
        match entry {
            Entry::Refused { refusal, .. } => Some(*refusal),
            Entry::Accepted { .. } => None,
        }
    }

    fn media_of(entry: &Entry) -> Option<EntryMedia> {
        match entry {
            Entry::Accepted { media, .. } => Some(*media),
            Entry::Refused { .. } => None,
        }
    }

    fn single_refusal(bytes: &[u8]) -> EntryRefusal {
        let entries = run(bytes).unwrap();
        assert_eq!(entries.len(), 1);
        refusal_of(&entries[0]).unwrap()
    }

    struct Counting<R> {
        inner: R,
        pulled: u64,
    }

    impl<R: Read> Read for Counting<R> {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            let read = self.inner.read(buffer)?;
            self.pulled += read as u64;
            Ok(read)
        }
    }

    #[test]
    fn refusal_codes_match_the_contract() {
        assert_eq!(ZipRefusal::TooManyEntries.code(), "zip_too_many_entries");
        assert_eq!(ZipRefusal::TooLarge.code(), "zip_too_large");
        assert_eq!(ZipRefusal::Encrypted.code(), "zip_encrypted");
        assert_eq!(ZipRefusal::Method.code(), "zip_method");
        assert_eq!(ZipRefusal::Timeout.code(), "zip_timeout");
        assert_eq!(ZipRefusal::Invalid.code(), "zip_invalid");
        assert_eq!(EntryRefusal::Nested.code(), "zip_nested");
        assert_eq!(EntryRefusal::TooLarge.code(), "zip_entry_too_large");
        assert_eq!(EntryRefusal::UnsupportedMedia.code(), "unsupported_media");
    }

    #[test]
    fn a_normal_zip_with_two_xmls_and_a_pdf_is_expanded_and_noise_entries_are_skipped() {
        let xml = xml_of(300);
        let pdf = pdf_of(500);
        let archive = writer_zip(&[
            ("notas/", b"", CompressionMethod::Stored),
            ("notas/a.xml", &xml, CompressionMethod::Deflated),
            ("b.xml", &xml, CompressionMethod::Stored),
            ("danfe.pdf", &pdf, CompressionMethod::Deflated),
            ("__MACOSX/x.xml", &xml, CompressionMethod::Stored),
            (".hidden.xml", &xml, CompressionMethod::Stored),
            ("notas/.DS_Store", &xml, CompressionMethod::Stored),
            ("notas/THUMBS.DB", &xml, CompressionMethod::Stored),
        ]);

        let entries = run_with(&archive, 3).unwrap();

        let summary: Vec<_> = entries
            .iter()
            .map(|entry| (name_of(entry), media_of(entry)))
            .collect();
        assert_eq!(
            summary,
            vec![
                (Some("a.xml"), Some(EntryMedia::Xml)),
                (Some("b.xml"), Some(EntryMedia::Xml)),
                (Some("danfe.pdf"), Some(EntryMedia::Pdf)),
            ]
        );
        let Entry::Accepted { bytes, .. } = &entries[2] else {
            panic!("expected the pdf to be accepted");
        };
        assert_eq!(bytes, &pdf);
    }

    #[test]
    fn a_declared_count_above_100_is_refused_before_the_archive_opens() {
        for count in [101, 0xFFFF] {
            let mut bytes = b"not a real archive body".to_vec();
            bytes.extend(eocd(count, 46, 0));

            assert_eq!(run(&bytes).unwrap_err(), ZipRefusal::TooManyEntries);
        }
    }

    #[test]
    fn an_archive_with_101_real_entries_is_refused() {
        let xml = xml_of(64);
        let names: Vec<String> = (0..101).map(|index| format!("{index}.xml")).collect();
        let files: Vec<_> = names
            .iter()
            .map(|name| (name.as_str(), xml.as_slice(), CompressionMethod::Stored))
            .collect();

        assert_eq!(
            run(&writer_zip(&files)).unwrap_err(),
            ZipRefusal::TooManyEntries
        );
    }

    #[test]
    fn a_declared_central_directory_above_64_kib_is_refused() {
        let mut bytes = vec![0_u8; 128];
        bytes.extend(eocd(1, 64 * 1024 + 1, 0));

        assert_eq!(run(&bytes).unwrap_err(), ZipRefusal::TooLarge);
    }

    #[test]
    fn a_zip64_end_record_declaring_a_huge_count_is_refused() {
        let entries = [Raw::stored("a.xml", &xml_of(64))];
        for declared in [101, 1 << 40, u64::MAX] {
            let bytes = build_with(
                &entries,
                &Layout {
                    central: vec![(0, "a.xml".to_string())],
                    zip64_count: Some(declared),
                },
            );

            assert_eq!(run(&bytes).unwrap_err(), ZipRefusal::TooManyEntries);
        }
    }

    #[test]
    fn a_zip64_locator_pointing_outside_the_archive_is_invalid() {
        let mut bytes = Vec::new();
        put32(&mut bytes, ZIP64_LOCATOR_SIGNATURE);
        put32(&mut bytes, 0);
        put64(&mut bytes, u64::MAX - 10);
        put32(&mut bytes, 1);
        bytes.extend(eocd(0xFFFF, 0xFFFF_FFFF, 0xFFFF_FFFF));

        assert_eq!(run(&bytes).unwrap_err(), ZipRefusal::Invalid);
    }

    #[test]
    fn a_zip64_archive_with_sane_values_still_expands() {
        let xml = xml_of(200);
        let bytes = build_with(
            &[
                Raw::stored("a.xml", &xml),
                Raw::deflated("b.pdf", &pdf_of(900)),
            ],
            &Layout {
                central: vec![(0, "a.xml".to_string()), (1, "b.pdf".to_string())],
                zip64_count: Some(2),
            },
        );

        let entries = run(&bytes).unwrap();

        let medias: Vec<_> = entries.iter().map(media_of).collect();
        assert_eq!(medias, vec![Some(EntryMedia::Xml), Some(EntryMedia::Pdf)]);
    }

    #[test]
    fn headers_that_understate_the_uncompressed_size_never_yield_an_accepted_entry() {
        let mut content = b"%PDF-1.7\n".to_vec();
        content.extend(noise(6 * 1024 * 1024));
        let lying = Raw::deflated("big.pdf", &content).declared_uncompressed(100);
        let also_lying = Raw::deflated("other.pdf", &content).declared_uncompressed(100);

        let outcome = run(&build(&[lying, also_lying]));

        match outcome {
            Err(ZipRefusal::Invalid | ZipRefusal::TooLarge) => {}
            Err(other) => panic!("unexpected refusal {other:?}"),
            Ok(entries) => assert!(
                entries
                    .iter()
                    .all(|entry| refusal_of(entry) == Some(EntryRefusal::TooLarge))
            ),
        }
    }

    #[test]
    fn reading_an_endless_stream_never_pulls_more_than_the_cap_plus_one() {
        let cases: [(&[u8], u64); 2] = [(b"%PDF-1.7\n", MAX_PDF_BYTES), (b"<?xml ", MAX_XML_BYTES)];
        for (prefix, cap) in cases {
            let mut reader = Counting {
                inner: prefix.chain(repeat(b' ')),
                pulled: 0,
            };
            let mut total = 0;

            let outcome = read_entry(&mut reader, u64::MAX, &mut total, &mut || false).unwrap();

            assert_eq!(outcome.unwrap_err(), EntryRefusal::TooLarge);
            assert_eq!(reader.pulled, cap + 1);
            assert_eq!(total, cap + 1);
        }
    }

    #[test]
    fn a_compression_ratio_above_200_to_1_is_refused() {
        let content = xml_of(1000 * 1024);
        let bomb = Raw::deflated("nota.xml", &content);
        assert!(u64::from(bomb.compressed) * MAX_RATIO < content.len() as u64);

        assert_eq!(single_refusal(&build(&[bomb])), EntryRefusal::TooLarge);
    }

    #[test]
    fn a_ratio_bomb_stops_reading_early() {
        let mut reader = Counting {
            inner: b"<?xml ".chain(repeat(b' ')),
            pulled: 0,
        };
        let mut total = 0;

        let outcome = read_entry(&mut reader, 1000, &mut total, &mut || false).unwrap();

        assert_eq!(outcome.unwrap_err(), EntryRefusal::TooLarge);
        assert!(reader.pulled <= 2 * CHUNK_BYTES as u64);
    }

    #[test]
    fn an_xml_over_1_mib_and_a_pdf_over_5_mib_are_refused() {
        let xml_limit = usize::try_from(MAX_XML_BYTES).unwrap();
        let pdf_limit = usize::try_from(MAX_PDF_BYTES).unwrap();
        let bytes = build(&[
            Raw::stored("big.xml", &xml_of(xml_limit + 1)),
            Raw::stored("big.pdf", &pdf_of(pdf_limit + 1)),
        ]);

        let refusals: Vec<_> = run(&bytes).unwrap().iter().map(refusal_of).collect();

        assert_eq!(
            refusals,
            vec![Some(EntryRefusal::TooLarge), Some(EntryRefusal::TooLarge)]
        );
    }

    #[test]
    fn an_xml_and_a_pdf_exactly_at_their_limits_are_accepted() {
        let xml_limit = usize::try_from(MAX_XML_BYTES).unwrap();
        let pdf_limit = usize::try_from(MAX_PDF_BYTES).unwrap();
        let bytes = build(&[
            Raw::stored("max.xml", &xml_of(xml_limit)),
            Raw::stored("max.pdf", &pdf_of(pdf_limit)),
        ]);

        let entries = run(&bytes).unwrap();

        let medias: Vec<_> = entries.iter().map(media_of).collect();
        assert_eq!(medias, vec![Some(EntryMedia::Xml), Some(EntryMedia::Pdf)]);
        let lengths: Vec<_> = entries
            .iter()
            .map(|entry| match entry {
                Entry::Accepted { bytes, .. } => bytes.len(),
                Entry::Refused { .. } => 0,
            })
            .collect();
        assert_eq!(lengths, vec![xml_limit, pdf_limit]);
    }

    #[test]
    fn a_declared_total_above_50_mib_is_refused() {
        let half = u32::try_from(MAX_TOTAL_BYTES / 2).unwrap();
        let bytes = build(&[
            Raw::stored("a.xml", &xml_of(64)).declared_uncompressed(half),
            Raw::stored("b.xml", &xml_of(64)).declared_uncompressed(half + 1),
        ]);

        assert_eq!(run(&bytes).unwrap_err(), ZipRefusal::TooLarge);
    }

    #[test]
    fn the_running_total_of_bytes_read_is_capped_at_50_mib() {
        let content = xml_of(100);
        let mut total = MAX_TOTAL_BYTES - 10;

        let outcome = read_entry(content.as_slice(), u64::MAX, &mut total, &mut || false);

        assert_eq!(outcome.unwrap_err(), ZipRefusal::TooLarge);
    }

    #[test]
    fn overlapping_central_records_pointing_at_one_local_header_do_not_panic() {
        let bytes = build_with(
            &[Raw::stored("a.xml", &xml_of(64))],
            &Layout {
                central: vec![(0, "a.xml".to_string()), (0, "b.xml".to_string())],
                zip64_count: None,
            },
        );

        match run(&bytes) {
            Ok(entries) => assert!(entries.len() <= 2),
            Err(refusal) => assert_eq!(refusal, ZipRefusal::Invalid),
        }
    }

    #[test]
    fn an_encrypted_entry_is_refused() {
        let encrypted = Raw::stored("a.xml", &xml_of(64)).flags(UTF8_FLAG | 1);

        assert_eq!(
            run(&build(&[encrypted])).unwrap_err(),
            ZipRefusal::Encrypted
        );
    }

    #[test]
    fn bzip2_and_lzma_entries_are_refused_by_method() {
        for method in [12, 14] {
            let entry = Raw::stored("a.xml", &xml_of(64)).method(method);

            assert_eq!(run(&build(&[entry])).unwrap_err(), ZipRefusal::Method);
        }
    }

    #[test]
    fn a_nested_zip_is_refused_as_nested() {
        let inner = writer_zip(&[("a.xml", &xml_of(64), CompressionMethod::Stored)]);
        let outer = writer_zip(&[("inner.zip", &inner, CompressionMethod::Deflated)]);

        assert_eq!(single_refusal(&outer), EntryRefusal::Nested);
    }

    #[test]
    fn hostile_names_keep_only_the_cleaned_last_segment() {
        let xml = xml_of(64);
        let bytes = build(&[
            Raw::stored("../evil.xml", &xml),
            Raw::stored("/abs/evil.xml", &xml),
            Raw::stored("C:\\evil.xml", &xml),
            Raw::stored("pasta/no\u{7}ta\u{202E}.xml", &xml),
        ]);

        let entries = run(&bytes).unwrap();

        let summary: Vec<_> = entries
            .iter()
            .map(|entry| (name_of(entry), media_of(entry)))
            .collect();
        let accepted = |name| (Some(name), Some(EntryMedia::Xml));
        assert_eq!(
            summary,
            vec![
                accepted("evil.xml"),
                accepted("evil.xml"),
                accepted("evil.xml"),
                accepted("nota.xml"),
            ]
        );
    }

    #[test]
    fn unsupported_media_is_refused() {
        let bytes = build(&[
            Raw::stored("foto.png", b"\x89PNG\r\n\x1a\n0000000000000000"),
            Raw::stored("leia.txt", b"just some plain text"),
            Raw::stored("vazio.xml", b""),
            Raw::deflated("ruido.xml", &noise(10_000)),
        ]);

        let refusals: Vec<_> = run(&bytes).unwrap().iter().map(refusal_of).collect();

        assert_eq!(refusals, vec![Some(EntryRefusal::UnsupportedMedia); 4]);
    }

    #[test]
    fn a_corrupt_deflate_stream_is_invalid() {
        let mut corrupt = Raw::deflated("a.xml", &xml_of(5000));
        corrupt.data.iter_mut().for_each(|byte| *byte = 0xFF);

        assert_eq!(run(&build(&[corrupt])).unwrap_err(), ZipRefusal::Invalid);
    }

    #[test]
    fn a_crc_mismatch_is_invalid() {
        let mut tampered = Raw::stored("a.xml", &xml_of(64));
        tampered.crc ^= 1;

        assert_eq!(run(&build(&[tampered])).unwrap_err(), ZipRefusal::Invalid);
    }

    #[test]
    fn a_time_budget_that_runs_out_stops_the_expansion() {
        let xml = xml_of(300 * 1024);
        let archive = writer_zip(&[
            ("a.xml", &xml, CompressionMethod::Stored),
            ("b.xml", &xml, CompressionMethod::Stored),
        ]);
        for allowed in [0, 1, 3, 7] {
            let mut calls = 0;
            let mut slow_entry_hook = || {
                calls += 1;
                calls > allowed
            };

            let outcome = expand(
                &archive,
                &Limits {
                    remaining_files: MAX_ENTRIES,
                },
                &mut slow_entry_hook,
            );

            assert_eq!(outcome.unwrap_err(), ZipRefusal::Timeout);
        }
    }

    #[test]
    fn fewer_remaining_files_than_entries_is_refused() {
        let xml = xml_of(64);
        let archive = writer_zip(&[
            ("a.xml", &xml, CompressionMethod::Stored),
            ("b.xml", &xml, CompressionMethod::Stored),
        ]);

        assert_eq!(
            run_with(&archive, 1).unwrap_err(),
            ZipRefusal::TooManyEntries
        );
        assert_eq!(run_with(&archive, 2).unwrap().len(), 2);
    }

    #[test]
    fn garbage_truncated_and_empty_inputs_are_invalid() {
        let archive = writer_zip(&[("a.xml", &xml_of(2000), CompressionMethod::Stored)]);
        let mut chopped_body = archive.clone();
        chopped_body.drain(10..400);

        for bytes in [
            Vec::new(),
            vec![0_u8; 21],
            noise(5000),
            archive[..archive.len() / 2].to_vec(),
            archive[..archive.len() - 5].to_vec(),
            chopped_body,
        ] {
            assert_eq!(run(&bytes).unwrap_err(), ZipRefusal::Invalid);
        }
    }

    #[test]
    fn the_debug_output_of_an_entry_never_contains_its_bytes() {
        let entry = Entry::Accepted {
            name: OriginalName::new("a.xml"),
            media: EntryMedia::Xml,
            bytes: b"<?xml secret-content".to_vec(),
        };

        let printed = format!("{entry:?}");

        assert!(!printed.contains("secret"));
        assert!(!printed.contains("60, 63"));
        assert!(printed.contains("len: 20"));
    }
}
