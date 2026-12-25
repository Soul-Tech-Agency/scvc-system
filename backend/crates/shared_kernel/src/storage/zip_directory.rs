//! The end record of a ZIP, read before any library opens the archive, so each consumer refuses
//! what it declares (entries, size of the central directory, ZIP64) without allocating for it.

pub const EOCD_SIGNATURE: u32 = 0x0605_4b50;
pub const EOCD_BYTES: usize = 22;
pub const MAX_COMMENT_BYTES: usize = 65_535;
pub const ZIP64_LOCATOR_SIGNATURE: u32 = 0x0706_4b50;
pub const ZIP64_LOCATOR_BYTES: usize = 20;
pub const ZIP64_EOCD_SIGNATURE: u32 = 0x0606_4b50;
pub const ZIP64_EOCD_BYTES: usize = 56;
pub const COUNT_SENTINEL: u64 = 0xFFFF;
pub const SIZE_SENTINEL: u64 = 0xFFFF_FFFF;

/// What the archive says of its central directory; nothing here is proven.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeclaredDirectory {
    pub entries: u64,
    pub central_directory_bytes: u64,
    /// Where the end record starts.
    pub end_record: usize,
    pub zip64: bool,
}

/// `None` when there is no end record, or its ZIP64 part can't be read.
pub fn declared_directory(bytes: &[u8]) -> Option<DeclaredDirectory> {
    let end_record = find_eocd(bytes)?;
    let count = |offset: usize| read_u16(bytes, end_record.checked_add(offset)?).map(u64::from);
    let classic = DeclaredDirectory {
        entries: count(8)?.max(count(10)?),
        central_directory_bytes: read_u32(bytes, end_record.checked_add(12)?).map(u64::from)?,
        end_record,
        zip64: false,
    };
    let Some(locator) = end_record
        .checked_sub(ZIP64_LOCATOR_BYTES)
        .filter(|&locator| read_u32(bytes, locator) == Some(ZIP64_LOCATOR_SIGNATURE))
    else {
        return Some(classic);
    };
    let record = usize::try_from(read_u64(bytes, locator.checked_add(8)?)?).ok()?;
    if record.checked_add(ZIP64_EOCD_BYTES)? > locator
        || read_u32(bytes, record) != Some(ZIP64_EOCD_SIGNATURE)
    {
        return None;
    }
    let field = |offset: usize| read_u64(bytes, record.checked_add(offset)?);
    Some(DeclaredDirectory {
        entries: field(24)?
            .max(field(32)?)
            .max(unless_sentinel(classic.entries, COUNT_SENTINEL)),
        central_directory_bytes: field(40)?.max(unless_sentinel(
            classic.central_directory_bytes,
            SIZE_SENTINEL,
        )),
        end_record,
        zip64: true,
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

fn read_array<const N: usize>(bytes: &[u8], at: usize) -> Option<[u8; N]> {
    bytes.get(at..at.checked_add(N)?)?.try_into().ok()
}

pub(super) fn read_u16(bytes: &[u8], at: usize) -> Option<u16> {
    read_array(bytes, at).map(u16::from_le_bytes)
}

pub(super) fn read_u32(bytes: &[u8], at: usize) -> Option<u32> {
    read_array(bytes, at).map(u32::from_le_bytes)
}

fn read_u64(bytes: &[u8], at: usize) -> Option<u64> {
    read_array(bytes, at).map(u64::from_le_bytes)
}
