use std::io::Write;

use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use super::*;
use crate::application::import::csv;
use crate::application::import::read_table;
use crate::enterprise::value_objects::kinds::ImportFormat;

const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const RELATIONS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PACKAGE: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const WORKBOOK_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml";

const PLAIN: usize = 0;
const MONTH: usize = 1;
const MONEY: usize = 2;
const PERCENT: usize = 3;
const WHOLE: usize = 4;
const CUSTOM_MONEY: usize = 5;
const CPF: usize = 6;
const HOURS: usize = 7;
pub(crate) const CODE: usize = 8;
const THOUSANDTHS: usize = 9;
pub(crate) const LITERAL_CODE: usize = 10;

pub(crate) struct Book {
    pub(crate) workbook: String,
    relations: String,
    styles: String,
    strings: String,
    pub(crate) sheet: String,
    content_type: &'static str,
}

impl Book {
    fn new(rows: &str) -> Self {
        let relation = |id: &str, kind: &str, target: &str| {
            format!("<Relationship Id=\"{id}\" Type=\"{RELATIONS}/{kind}\" Target=\"{target}\"/>")
        };
        Self {
            workbook: format!(
                "<workbook xmlns=\"{MAIN}\" xmlns:r=\"{RELATIONS}\" xmlns:a=\"urn:a\" xmlns:b=\"urn:b\" xmlns:c=\"urn:c\" xmlns:d=\"urn:d\"><workbookPr/><sheets>\
                 <sheet name=\"Antiga\" sheetId=\"1\" state=\"hidden\" r:id=\"rId9\"/>\
                 <sheet name=\"Folha\" sheetId=\"2\" r:id=\"rId1\"/></sheets></workbook>"
            ),
            relations: format!(
                "<Relationships xmlns=\"{PACKAGE}\">{}{}{}</Relationships>",
                relation("rId1", "worksheet", "worksheets/sheet1.xml"),
                relation("rId2", "styles", "/xl/styles.xml"),
                relation("rId3", "sharedStrings", "sharedStrings.xml"),
            ),
            styles: format!(
                "<styleSheet xmlns=\"{MAIN}\"><numFmts count=\"7\">\
                 <numFmt numFmtId=\"164\" formatCode=\"[$-416]mmm/yy;@\"/>\
                 <numFmt numFmtId=\"165\" formatCode=\"_-&quot;R$ dy&quot;\\ * #,##0.00_-;-0\"/>\
                 <numFmt numFmtId=\"166\" formatCode=\"000\\.000\\.000\\-00\"/>\
                 <numFmt numFmtId=\"167\" formatCode=\"[h]:mm\"/>\
                 <numFmt numFmtId=\"168\" formatCode=\"0000\"/>\
                 <numFmt numFmtId=\"169\" formatCode=\"0.000\"/>\
                 <numFmt numFmtId=\"170\" formatCode=\"&quot;00&quot;0\"/></numFmts>\
                 <cellStyleXfs><xf numFmtId=\"14\"/></cellStyleXfs><cellXfs>\
                 <xf numFmtId=\"0\"/><xf numFmtId=\"164\"/><xf numFmtId=\"4\"/><xf numFmtId=\"9\"/>\
                 <xf numFmtId=\"1\"/><xf numFmtId=\"165\"/><xf numFmtId=\"166\"/>\
                 <xf numFmtId=\"167\"/><xf numFmtId=\"168\"/><xf numFmtId=\"169\"/><xf numFmtId=\"170\"/></cellXfs></styleSheet>"
            ),
            strings: format!(
                "<sst xmlns=\"{MAIN}\"><si><t>cpf</t></si>\
                 <si><r><t>Trator</t></r><r><t>ista</t></r><rPh sb=\"0\" eb=\"1\"><t>x</t></rPh></si></sst>"
            ),
            sheet: format!("<worksheet xmlns=\"{MAIN}\"><sheetData>{rows}</sheetData></worksheet>"),
            content_type: WORKBOOK_TYPE,
        }
    }

    pub(crate) fn file(&self) -> Vec<u8> {
        let types = format!(
            "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Override PartName=\"/xl/workbook.xml\" ContentType=\"{}\"/></Types>",
            self.content_type
        );
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, content) in [
            ("[Content_Types].xml", &types),
            ("xl/workbook.xml", &self.workbook),
            ("xl/_rels/workbook.xml.rels", &self.relations),
            ("xl/styles.xml", &self.styles),
            ("xl/sharedStrings.xml", &self.strings),
            ("xl/worksheets/sheet1.xml", &self.sheet),
        ] {
            writer
                .start_file(name, SimpleFileOptions::default())
                .unwrap();
            writer.write_all(content.as_bytes()).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }
}

pub(crate) fn number(value: &str, style: usize) -> String {
    format!("<c s=\"{style}\"><v>{value}</v></c>")
}

fn text(value: &str) -> String {
    format!("<c t=\"inlineStr\"><is><t>{value}</t></is></c>")
}

/// The template's CSV as Excel would keep it: the month a date, and CPF, code and money numbers.
pub(crate) fn book_from_csv(content: &str) -> Book {
    let table = csv::parse(content.as_bytes()).unwrap();
    let mut rows = format!(
        "<row>{}</row>",
        table
            .header
            .iter()
            .map(|name| text(name))
            .collect::<String>()
    );
    for (_, values) in &table.rows {
        let cells: String = values
            .iter()
            .enumerate()
            .map(|(column, value)| match column {
                _ if value.is_empty() => "<c/>".to_string(),
                0 => {
                    let (month, year) = value.split_once('/').unwrap();
                    let first =
                        NaiveDate::from_ymd_opt(year.parse().unwrap(), month.parse().unwrap(), 1)
                            .unwrap();
                    let start = NaiveDate::from_ymd_opt(1899, 12, 30).unwrap();
                    number(&(first - start).num_days().to_string(), MONTH)
                }
                1 | 3 | 4 => text(value),
                2 | 7 => number(value.trim_start_matches('0'), PLAIN),
                _ => number(&value.replace('.', "").replace(',', "."), PLAIN),
            })
            .collect();
        rows.push_str(&format!("<row>{cells}</row>"));
    }
    Book::new(&rows)
}

pub(crate) fn from_csv(content: &str) -> Vec<u8> {
    book_from_csv(content).file()
}

fn first_row(cells: &str) -> Result<Vec<String>, Problem> {
    let rows = format!("<row r=\"1\">{}</row><row r=\"4\">{cells}</row>", text("a"));
    parse(&Book::new(&rows).file()).map(|table| {
        assert_eq!(table.rows[0].0, 4);
        table.rows[0].1.clone()
    })
}

fn value(cell: &str) -> String {
    first_row(cell).unwrap().remove(0)
}

fn says_to_save_in_excel_or_send_a_csv(problem: &Problem) -> bool {
    problem
        .message
        .contains("Abra o arquivo no Excel do computador, ")
        && problem
            .message
            .ends_with("salve e envie de novo, ou envie a folha em CSV.")
}

#[test]
fn numbers_come_with_a_decimal_comma_and_without_binary_noise() {
    for (raw, style, expected) in [
        ("2900", PLAIN, "2900"),
        ("30.125", PLAIN, "30,125"),
        ("3708.3700000000003", PLAIN, "3708,37"),
        ("1.5E-2", PLAIN, "0,015"),
        ("-0", PLAIN, "0"),
        ("296.6696", PLAIN, "296,6696"),
        ("296.6696", MONEY, "296,67"),
        ("1.005", MONEY, "1,01"),
        ("-1.005", CUSTOM_MONEY, "-1,01"),
        ("2900.5", WHOLE, "2900,5"),
        ("296.6696", WHOLE, "296,6696"),
        ("30.12549", THOUSANDTHS, "30,125"),
        ("180", THOUSANDTHS, "180"),
        ("52998224725", CPF, "52998224725"),
        ("0.3", PERCENT, "30%"),
    ] {
        assert_eq!(value(&number(raw, style)), expected, "{raw} {style}");
    }
}

#[test]
fn a_date_cell_is_its_month_in_both_calendars() {
    assert_eq!(value(&number("46296", MONTH)), "10/2026");
    assert_eq!(value(&number("46310.75", MONTH)), "10/2026");
    assert_eq!(
        value("<c t=\"d\"><v>2026-10-01T00:00:00</v></c>"),
        "10/2026"
    );
    let rows = format!(
        "<row>{}</row><row>{}</row>",
        text("a"),
        number("44834", MONTH)
    );
    let mut book = Book::new(&rows);
    book.workbook = book
        .workbook
        .replace("<workbookPr/>", "<workbookPr date1904=\"1\"/>");
    assert_eq!(parse(&book.file()).unwrap().rows[0].1, ["10/2026"]);
}

#[test]
fn texts_formulas_and_booleans_are_read_and_nothing_is_run() {
    assert_eq!(value("<c t=\"s\"><v>1</v></c>"), "Tratorista");
    assert_eq!(value(&text("=1+1")), "=1+1");
    assert_eq!(value(&text("@cmd &amp; x")), "@cmd & x");
    assert_eq!(value("<c t=\"b\"><v>1</v></c>"), "VERDADEIRO");
    assert_eq!(value("<c><f>1+1</f><v>7</v></c>"), "7");
    assert_eq!(value("<c t=\"str\"><f>A1</f><v>mensal</v></c>"), "mensal");
}

#[test]
fn a_formula_without_result_and_an_excel_error_point_to_their_cell() {
    for (cell, code) in [
        ("<c r=\"AB4\"><f>SUM(A1)</f></c>", "formula_without_value"),
        (
            "<c r=\"AB4\"><f>SUM(A1)</f><v></v></c>",
            "formula_without_value",
        ),
        ("<c r=\"AB4\" t=\"e\"><v>#REF!</v></c>", "cell_error"),
    ] {
        let problem = first_row(cell).unwrap_err();
        assert_eq!((problem.code.as_str(), problem.row), (code, Some(4)));
        assert!(
            problem.message.starts_with("Célula AB4: "),
            "{}",
            problem.message
        );
        assert_eq!(
            says_to_save_in_excel_or_send_a_csv(&problem),
            code == "formula_without_value",
            "{}",
            problem.message
        );
    }
}

#[test]
fn a_formula_whose_saved_result_may_be_old_is_refused() {
    let read = |calculation: &str, cell: &str| {
        let mut book = Book::new(&format!("<row>{}</row><row>{cell}</row>", text("a")));
        book.workbook = book.workbook.replace(
            "</workbook>",
            &format!("<calcPr calcId=\"1\"{calculation}/></workbook>"),
        );
        parse(&book.file())
    };
    let formula = "<c r=\"A2\"><f>SUM(B1:B9)</f><v>0</v></c>";

    for calculation in [
        " fullCalcOnLoad=\"1\"",
        " fullCalcOnLoad=\"true\"",
        " calcMode=\"manual\"",
        " calcCompleted=\"0\"",
    ] {
        let problem = read(calculation, formula).unwrap_err();
        assert_eq!(
            (problem.code.as_str(), problem.row),
            ("formula_outdated", Some(2)),
            "{calculation}"
        );
        assert!(problem.message.starts_with("Célula A2: "));
        assert!(
            says_to_save_in_excel_or_send_a_csv(&problem),
            "{}",
            problem.message
        );
        assert!(read(calculation, "<c><v>7</v></c>").is_ok());
    }
    for calculation in ["", " calcMode=\"auto\" fullCalcOnLoad=\"0\""] {
        assert!(read(calculation, formula).is_ok(), "{calculation}");
    }
}

#[test]
fn a_time_cell_is_refused_and_never_read_as_days() {
    let problem = first_row(&number("7.5", HOURS)).unwrap_err();
    assert_eq!((problem.code.as_str(), problem.row), ("time_cell", Some(4)));
    assert!(problem.message.starts_with("Célula A4: "));
    assert_eq!(
        first_row(&format!("<c s=\"{HOURS}\"/>{}", text("x"))).unwrap()[1],
        "x"
    );

    for code in [
        "[h]:mm",
        "[hh]:mm:ss",
        "[m]",
        "[ss]",
        "h:mm",
        "h:mm AM/PM",
        "mm:ss.0",
        "0;[h]:mm",
    ] {
        assert_eq!(format_of(code), Format::Time, "{code}");
    }
    for id in [18, 19, 20, 21, 45, 46, 47] {
        assert_eq!(built_in_format(id), Format::Time, "{id}");
    }
    for code in ["dd/mm/yyyy hh:mm", "mmm/yy", "mmmm"] {
        assert_eq!(format_of(code), Format::Date, "{code}");
    }
    for code in [
        "#,##0.00\" hs\"",
        "[Red]#,##0.00",
        "[$R$-416] #,##0.00;[Red]-0.00",
    ] {
        assert!(
            matches!(format_of(code), Format::Number { decimals: 2, .. }),
            "{code}"
        );
    }
    assert_eq!(format_of("General"), Format::General);
}

#[test]
fn a_number_that_the_cell_shows_with_leading_zeros_is_marked() {
    let rows = format!(
        "<row>{}</row><row>{}{}{}{}{}</row>",
        text("a"),
        number("12", CODE),
        number("1234", CODE),
        number("12", WHOLE),
        text("0012"),
        number("1234", LITERAL_CODE)
    );
    let table = parse(&Book::new(&rows).file()).unwrap();

    assert_eq!(table.rows[0].1, ["12", "1234", "12", "0012", "1234"]);
    assert_eq!(table.lost_zeros, HashSet::from([(2, 0), (2, 4)]));

    let zeros = |code: &str| match format_of(code) {
        Format::Number { zeros, .. } => zeros,
        _ => 0,
    };
    for code in [
        "\"00\"0",
        "\\00",
        "\\0\\0#",
        "*00",
        "\"00\"General",
        "[$-416]\"0\"0;-0",
    ] {
        assert_eq!(zeros(code), usize::MAX, "{code}");
    }
    for code in ["0\" un.\"", "\\-0", "_00", "0;\"0\""] {
        assert_eq!(zeros(code), 1, "{code}");
    }
    assert_eq!(
        format_of("\"0\"0.00"),
        Format::Number {
            decimals: 2,
            zeros: usize::MAX
        }
    );
}

#[test]
fn hidden_rows_and_other_visible_sheets_are_told() {
    let rows = "<row hidden=\"1\"><c><v>1</v></c></row><row hidden=\"1\"><c><v>2</v></c></row>\
                <row hidden=\"true\"><c><v>3</v></c></row><row hidden=\"1\"><c/></row><row><c><v>4</v></c></row>";
    let mut book = Book::new(rows);
    assert_eq!(
        parse(&Book::new("<row><c><v>1</v></c></row>").file())
            .unwrap()
            .warnings,
        []
    );
    book.workbook = book.workbook.replace(
        "</sheets>",
        "<sheet name=\"Outra\" sheetId=\"3\" r:id=\"rId8\"/></sheets>",
    );

    let table = parse(&book.file()).unwrap();

    assert_eq!(table.rows.len(), 3);
    let told: Vec<(&str, bool)> = table
        .warnings
        .iter()
        .map(|warning| (warning.code.as_str(), warning.is_error()))
        .collect();
    assert_eq!(
        told,
        [("other_sheets_ignored", false), ("hidden_rows_read", false)]
    );
    assert!(table.warnings[0].message.ends_with("de fora: 1."));
    assert!(table.warnings[1].message.contains("lidas: 2."));
}

#[test]
fn empty_cells_and_rows_are_skipped_and_the_places_kept() {
    let rows = "<row r=\"2\"><c r=\"A2\" t=\"s\"><v>0</v></c><c r=\"C2\" t=\"inlineStr\"><is><t> valor </t></is></c></row>\
        <row r=\"3\"><c r=\"A3\" s=\"2\"/></row>\
        <row r=\"7\"><c r=\"C7\"><v>5</v></c><c r=\"ZZ7\" s=\"2\"/></row>";
    let table = parse(&Book::new(rows).file()).unwrap();

    assert_eq!(table.header, ["cpf", "", "valor"]);
    assert_eq!(
        table.rows,
        [(7, vec![String::new(), String::new(), "5".to_string()])]
    );
    assert_eq!((table.encoding, table.separator), (None, None));
    assert_eq!(parse(&Book::new("").file()).unwrap_err().code, "file_empty");
}

#[test]
fn the_limits_of_the_text_file_hold() {
    let rows = |count: usize| "<row><c><v>1</v></c></row>".repeat(count);

    assert!(parse(&Book::new(&rows(MAX_IMPORT_ROWS + 1)).file()).is_ok());
    assert_eq!(
        parse(&Book::new(&rows(MAX_IMPORT_ROWS + 2)).file())
            .unwrap_err()
            .code,
        "too_many_rows"
    );
    assert!(first_row("<c r=\"BL4\"><v>1</v></c>").is_ok());
    assert_eq!(
        first_row("<c r=\"BM4\"><v>1</v></c>").unwrap_err().code,
        "too_many_columns"
    );
}

/// As Excel writes them: each data bar declares a namespace in its rule and another at the end.
#[test]
fn a_sheet_with_many_data_bars_is_read() {
    let extension = |uri: &str, inside: &str| {
        format!(
            "<extLst><ext xmlns:x14=\"http://schemas.microsoft.com/office/spreadsheetml/2009/9/main\" uri=\"{uri}\">{inside}</ext></extLst>"
        )
    };
    let rule = format!(
        "<conditionalFormatting sqref=\"A1\"><cfRule type=\"dataBar\" priority=\"1\">{}</cfRule></conditionalFormatting>",
        extension(
            "{B025F937-C7B1-47D3-B67F-A62EFF666E3E}",
            "<x14:id>1</x14:id>"
        )
    );
    let bar = "<x14:conditionalFormatting xmlns:xm=\"http://schemas.microsoft.com/office/excel/2006/main\"><xm:sqref>A1</xm:sqref></x14:conditionalFormatting>";
    let bars = format!(
        "{}{}</worksheet>",
        rule.repeat(120),
        extension("{78C0D931-6437-407d-A8EE-F0AAD7539E65}", &bar.repeat(120))
    );
    let mut book = Book::new("<row><c><v>1</v></c></row>");
    book.sheet = book.sheet.replace("</worksheet>", &bars);

    assert_eq!(parse(&book.file()).unwrap().header, ["1"]);
}

#[test]
fn a_sheet_that_expands_past_its_limits_or_is_malformed_is_unreadable() {
    let code = |book: Book| parse(&book.file()).unwrap_err().code;
    let cell = "<c t=\"s\"><v>0</v></c>";

    let mut bomb = Book::new("");
    bomb.sheet.push_str(&" ".repeat(MAX_PART_BYTES as usize));
    assert!(bomb.file().len() < 1024 * 1024);
    assert_eq!(code(bomb), "file_unreadable");

    for filler in ["<!---->", "<?a?>"] {
        let mut nodes = Book::new("<row><c><v>1</v></c></row>");
        nodes.sheet.push_str(&filler.repeat(MAX_NODES as usize));
        assert!(nodes.sheet.len() < MAX_PART_BYTES as usize);
        assert_eq!(code(nodes), "file_unreadable");
    }

    for repeated in ["x", " "] {
        let mut shared = Book::new(&format!("<row>{}</row>", cell.repeat(6)));
        shared.strings = format!(
            "<sst xmlns=\"{MAIN}\"><si><t>{}</t></si></sst>",
            repeated.repeat(1024 * 1024)
        );
        assert_eq!(code(shared), "file_unreadable");
    }

    let mut entity = Book::new(&format!("<row>{cell}</row>"));
    entity.strings = format!(
        "<!DOCTYPE sst [<!ENTITY a SYSTEM \"file:///etc/hosts\">]>{}",
        entity.strings
    );
    assert_eq!(code(entity), "file_unreadable");

    for rows in [
        "<row r=\"2\"><c><v>1</v></c></row><row r=\"2\"/>",
        "<row r=\"0\"/>",
        "<row><c r=\"B1\"><v>1</v></c><c r=\"A1\"><v>2</v></c></row>",
        "<row><c r=\"1\"><v>1</v></c></row>",
        "<row><c t=\"s\"><v>99</v></c></row>",
        "<row><c><v>NaN</v></c></row>",
        "<row><c><v>1</v></row>",
    ] {
        assert_eq!(code(Book::new(rows)), "file_unreadable", "{rows}");
    }
}

#[tokio::test]
async fn a_file_with_macros_or_that_is_no_spreadsheet_never_reaches_the_reader() {
    let rows = "<row><c><v>1</v></c></row>";
    let good = Book::new(rows).file();
    let mut macros = Book::new(rows);
    macros.content_type = "application/vnd.ms-excel.sheet.macroEnabled.main+xml";

    assert!(read_table(ImportFormat::Xlsx, &good).await.unwrap().is_ok());
    for bytes in [macros.file(), b"PK\x03\x04rest".to_vec(), Vec::new()] {
        let problem = read_table(ImportFormat::Xlsx, &bytes)
            .await
            .unwrap()
            .unwrap_err();
        assert_eq!(problem.code, "file_unreadable");
    }
}
