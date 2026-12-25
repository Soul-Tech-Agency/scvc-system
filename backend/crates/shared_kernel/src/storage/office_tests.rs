use std::io::Write;
use std::time::{Duration, Instant};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use super::*;

const DOCM: &str = "application/vnd.ms-word.document.macroEnabled.main+xml";
const XLSM: &str = "application/vnd.ms-excel.sheet.macroEnabled.main+xml";

fn types(rows: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
         <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
         {rows}</Types>"
    )
}

fn part(name: &str, content_type: &str) -> String {
    format!("<Override PartName=\"{name}\" ContentType=\"{content_type}\"/>")
}

fn archive(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, content) in files {
        writer.start_file(*name, options).unwrap();
        writer.write_all(content).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

fn office(rows: &str, others: &[&str]) -> Vec<u8> {
    let types = types(rows);
    let mut files: Vec<(&str, &[u8])> = vec![("[Content_Types].xml", types.as_bytes())];
    files.extend(others.iter().map(|name| (*name, b"<x/>".as_slice())));
    archive(&files)
}

fn docx() -> Vec<u8> {
    office(&part("/word/document.xml", WORD), &["word/document.xml"])
}

fn positions(bytes: &[u8], signature: u32) -> Vec<usize> {
    let signature = signature.to_le_bytes();
    bytes
        .windows(4)
        .enumerate()
        .filter(|(_, window)| *window == signature)
        .map(|(at, _)| at)
        .collect()
}

fn patch(bytes: &mut [u8], at: usize, value: &[u8]) {
    bytes[at..at + value.len()].copy_from_slice(value);
}

fn renamed(mut bytes: Vec<u8>, from: &str, to: &str) -> Vec<u8> {
    assert_eq!(from.len(), to.len());
    while let Some(at) = bytes
        .windows(from.len())
        .position(|window| window == from.as_bytes())
    {
        patch(&mut bytes, at, to.as_bytes());
    }
    bytes
}

#[tokio::test]
async fn word_and_excel_are_told_by_their_content() {
    let turn = office_turn().await.unwrap();
    for (rows, expected) in [
        (part("/word/document.xml", WORD), Some(MediaType::Docx)),
        (part("/xl/workbook.xml", EXCEL), Some(MediaType::Xlsx)),
        (
            format!("<Default Extension=\"xml\" ContentType=\"{EXCEL}\"/>"),
            Some(MediaType::Xlsx),
        ),
        (
            part("/word/document.xml", &WORD.to_uppercase()),
            Some(MediaType::Docx),
        ),
        (part("/x.xml", "application/xml"), None),
    ] {
        let file = Bytes::from(office(&rows, &["word/document.xml"]));

        assert_eq!(office_type(&turn, file).await.unwrap(), expected, "{rows}");
    }
}

#[test]
fn a_file_with_macros_is_refused_whatever_its_parts_are_called() {
    let plain = part("/word/document.xml", WORD);
    for rows in [
        part("/word/document.xml", DOCM),
        part("/xl/workbook.xml", XLSM),
        format!(
            "{plain}{}",
            part("/word/notas.bin", "application/vnd.ms-office.vbaProject")
        ),
        format!(
            "{plain}<Default Extension=\"bin\" ContentType=\"application/VND.MS-OFFICE.VBAPROJECT\"/>"
        ),
        format!(
            "{plain}{}",
            part("/a.xml", "application/vnd.ms-excel.&#x6D;acrosheet+xml")
        ),
        format!(
            "{plain}{}",
            part("/a.xml", "application/vnd.ms-office.activeX+xml")
        ),
        format!("{plain}{plain}"),
        format!("{plain}{}", part("/xl/workbook.xml", EXCEL)),
    ] {
        assert_eq!(
            read_type(&office(&rows, &["word/document.xml"])),
            None,
            "{rows}"
        );
    }
}

#[test]
fn a_repeated_or_an_escaping_name_is_refused() {
    let good = types(&part("/word/document.xml", WORD));
    let bad = types(&part("/word/document.xml", DOCM));
    for (first, second) in [(&good, &bad), (&bad, &good)] {
        let twice = archive(&[
            ("[Content_Types].xml", first.as_bytes()),
            ("[Content_Types].xmX", second.as_bytes()),
        ]);
        assert_eq!(
            read_type(&renamed(
                twice,
                "[Content_Types].xmX",
                "[Content_Types].xml"
            )),
            None
        );
        let by_case = archive(&[
            ("[Content_Types].xml", first.as_bytes()),
            ("[content_types].XML", second.as_bytes()),
        ]);
        assert_eq!(read_type(&by_case), None);
    }
    let row = part("/word/document.xml", WORD);
    assert!(read_type(&office(&row, &["aaaaaa"])).is_some());
    for name in ["../aaa", "/aaaaa", "a/../a", "..\\aaa", "C:/aaa"] {
        let file = renamed(office(&row, &["aaaaaa"]), "aaaaaa", name);
        assert_eq!(read_type(&file), None, "{name}");
    }
}

#[test]
fn a_file_cut_padded_or_whose_headers_disagree_is_refused() {
    let whole = docx();
    assert_eq!(read_type(&whole), Some(MediaType::Docx));
    let central = positions(&whole, CENTRAL_SIGNATURE)[0];
    let end = whole.len() - END_BYTES;
    let with = |at: usize, value: &[u8]| {
        let mut bytes = whole.clone();
        patch(&mut bytes, at, value);
        bytes
    };
    let mut encrypted = with(6, &[1, 0]);
    patch(&mut encrypted, central + 8, &[1, 0]);
    for (name, bytes) in [
        ("empty", Vec::new()),
        ("data before", [b"x".as_slice(), &whole].concat()),
        ("data after", [whole.as_slice(), b"x"].concat()),
        ("no end record", whole[..end].to_vec()),
        ("cut at the start", whole[1..].to_vec()),
        ("encrypted", encrypted),
        ("local method", with(8, &[0, 0])),
        ("local flags", with(6, &[0, 8])),
        ("local name", with(LOCAL_BYTES, b"x")),
        ("local checksum", with(14, &[0; 4])),
        ("local size", with(22, &[1, 0, 0, 0])),
        ("method", with(central + 10, &[99, 0])),
        ("more entries than there are", with(end + 8, &[9, 0, 9, 0])),
        ("fewer entries than there are", with(end + 8, &[1, 0, 1, 0])),
        ("directory's place", with(end + 16, &[0; 4])),
        ("ZIP64 sentinels", with(end + 8, &[0xFF; 12])),
    ] {
        assert_eq!(read_type(&bytes), None, "{name}");
    }
}

#[test]
fn a_zip64_file_is_refused() {
    let whole = docx();
    let end = whole.len() - END_BYTES;
    let mut bytes = whole[..end].to_vec();
    let mut record = vec![0; 56];
    patch(&mut record, 0, &0x0606_4b50_u32.to_le_bytes());
    patch(&mut record, 24, &2_u64.to_le_bytes());
    let mut locator = vec![0; 20];
    patch(&mut locator, 0, &0x0706_4b50_u32.to_le_bytes());
    patch(&mut locator, 8, &(end as u64).to_le_bytes());
    bytes.extend(record);
    bytes.extend(locator);
    bytes.extend(&whole[end..]);

    assert!(declared_directory(&bytes).unwrap().zip64);
    assert_eq!(read_type(&bytes), None);
}

#[test]
fn more_entries_than_the_cap_are_refused() {
    let names: Vec<String> = (0..MAX_ENTRIES).map(|index| format!("a{index}")).collect();
    let mut others: Vec<&str> = names.iter().map(String::as_str).collect();
    let row = part("/word/document.xml", WORD);

    assert_eq!(read_type(&office(&row, &others)), None);
    others.pop();
    assert_eq!(read_type(&office(&row, &others)), Some(MediaType::Docx));
}

#[test]
fn a_list_of_types_that_expands_past_the_cap_is_refused_without_expanding_it() {
    let row = part("/word/document.xml", WORD);
    let huge = types(&format!("{row}{}", " ".repeat(64 * 1024 * 1024)));
    let mut file = archive(&[("[Content_Types].xml", huge.as_bytes())]);
    drop(huge);
    assert!(file.len() < 1024 * 1024);
    let started = Instant::now();

    assert_eq!(read_type(&file), None);
    let central = positions(&file, CENTRAL_SIGNATURE)[0];
    patch(&mut file, 22, &100_u32.to_le_bytes());
    patch(&mut file, central + 24, &100_u32.to_le_bytes());
    assert_eq!(read_type(&file), None);

    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn a_list_of_types_with_a_dtd_or_not_in_utf_8_is_refused() {
    let good = types(&part("/word/document.xml", WORD));
    let dtd = good.replacen("<Types", "<!DOCTYPE Types [<!ENTITY a \"b\">]><Types", 1);
    let utf16: Vec<u8> = good.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let deep = types(&format!("{}{}", "<a>".repeat(100), "</a>".repeat(100)));

    assert!(main_type(good.as_bytes()).is_some());
    for refused in [dtd.as_bytes(), &utf16, deep.as_bytes(), b""] {
        assert_eq!(main_type(refused), None);
    }
}
