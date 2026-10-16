use std::borrow::Cow;

use chrono::{DateTime, NaiveDate, Utc};
use chrono_tz::America::Sao_Paulo;
use rust_decimal::Decimal;
use uuid::Uuid;

use super::ExportEntry;
use crate::error::DomainError;

const BOM: &str = "\u{feff}";
const SEPARATOR: u8 = b';';
const LINE_END: &[u8] = b"\r\n";
const QUOTE: char = '"';
const FORMULA_STARTS: [char; 6] = ['=', '+', '-', '@', '\t', '\r'];
const FORMULA_GUARD: char = '\'';

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CsvField<'a>(Cow<'a, str>);

impl<'a> CsvField<'a> {
    pub fn empty() -> Self {
        Self(Cow::Borrowed(""))
    }

    pub fn text(value: impl Into<Cow<'a, str>>) -> Self {
        let value = value.into();

        if value.starts_with(FORMULA_STARTS) {
            return Self(Cow::Owned(format!("{FORMULA_GUARD}{value}")));
        }

        Self(value)
    }

    pub fn uuid(value: Uuid) -> Self {
        Self(Cow::Owned(value.hyphenated().to_string()))
    }

    pub fn integer(value: i64) -> Self {
        Self(Cow::Owned(value.to_string()))
    }

    pub fn money(cents: i64) -> Self {
        Self(Cow::Owned(fixed_point(cents, 2, false)))
    }

    pub fn quantity(value: i64, decimals: u8) -> Self {
        Self(Cow::Owned(fixed_point(value, decimals, true)))
    }

    pub fn decimal(value: Decimal) -> Self {
        Self(Cow::Owned(value.normalize().to_string().replace('.', ",")))
    }

    pub fn date(value: NaiveDate) -> Self {
        Self(Cow::Owned(value.format("%d/%m/%Y").to_string()))
    }

    pub fn date_time(value: DateTime<Utc>) -> Self {
        Self(Cow::Owned(
            value
                .with_timezone(&Sao_Paulo)
                .format("%d/%m/%Y %H:%M")
                .to_string(),
        ))
    }

    pub fn date_time_seconds(value: DateTime<Utc>) -> Self {
        Self(Cow::Owned(
            value
                .with_timezone(&Sao_Paulo)
                .format("%d/%m/%Y %H:%M:%S")
                .to_string(),
        ))
    }

    pub fn boolean(value: bool) -> Self {
        Self(Cow::Borrowed(if value { "Sim" } else { "Não" }))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

pub struct CsvWriter<const N: usize> {
    buffer: Vec<u8>,
}

impl<const N: usize> CsvWriter<N> {
    pub fn new(header: [&str; N]) -> Self {
        const { assert!(N > 0, "a CSV file needs at least one column") };

        let mut writer = Self {
            buffer: BOM.as_bytes().to_vec(),
        };
        writer.write_line(header);
        writer
    }

    pub fn row(&mut self, fields: [CsvField<'_>; N]) {
        self.write_line(fields.each_ref().map(CsvField::as_str));
    }

    pub fn finish(self, path: impl Into<String>) -> Result<ExportEntry, DomainError> {
        ExportEntry::new(path, self.buffer)
    }

    fn write_line(&mut self, values: [&str; N]) {
        for (index, value) in values.into_iter().enumerate() {
            if index > 0 {
                self.buffer.push(SEPARATOR);
            }
            self.write_value(value);
        }
        self.buffer.extend_from_slice(LINE_END);
    }

    fn write_value(&mut self, value: &str) {
        let alone_and_empty = N == 1 && value.is_empty();

        if !alone_and_empty && !value.contains([';', QUOTE, '\n', '\r']) {
            self.buffer.extend_from_slice(value.as_bytes());
            return;
        }

        self.buffer.push(b'"');
        self.buffer
            .extend_from_slice(value.replace(QUOTE, "\"\"").as_bytes());
        self.buffer.push(b'"');
    }
}

fn fixed_point(value: i64, decimals: u8, trim_trailing_zeros: bool) -> String {
    let decimals = usize::from(decimals);
    let digits = format!("{:0>width$}", value.unsigned_abs(), width = decimals + 1);
    let (whole, fraction) = digits.split_at(digits.len() - decimals);
    let fraction = if trim_trailing_zeros {
        fraction.trim_end_matches('0')
    } else {
        fraction
    };
    let sign = if value < 0 { "-" } else { "" };

    if fraction.is_empty() {
        format!("{sign}{whole}")
    } else {
        format!("{sign}{whole},{fraction}")
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use chrono::TimeZone;

    use super::*;

    fn decimal(text: &str) -> Decimal {
        Decimal::from_str(text).unwrap()
    }

    fn at(year: i32, month: u32, day: u32, hour: u32, minute: u32, second: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(year, month, day, hour, minute, second)
            .unwrap()
    }

    fn written<const N: usize>(header: [&str; N], rows: Vec<[CsvField<'_>; N]>) -> String {
        let mut writer = CsvWriter::new(header);
        for row in rows {
            writer.row(row);
        }
        let (_, bytes) = writer.finish("teste.csv").unwrap().into_parts();
        String::from_utf8(bytes).unwrap()
    }

    #[test]
    fn starts_with_the_utf8_byte_order_mark() {
        let mut writer = CsvWriter::new(["Nome"]);
        writer.row([CsvField::text("Soja")]);

        let (_, bytes) = writer.finish("estoque/produtos.csv").unwrap().into_parts();

        assert_eq!(&bytes[..3], [0xEF, 0xBB, 0xBF]);
    }

    #[test]
    fn writes_the_header_and_each_row_separated_by_semicolons_ending_in_crlf() {
        let csv = written(
            ["Id", "Nome", "Ativo"],
            vec![
                [
                    CsvField::integer(1),
                    CsvField::text("Soja"),
                    CsvField::boolean(true),
                ],
                [
                    CsvField::integer(2),
                    CsvField::text("Milho"),
                    CsvField::boolean(false),
                ],
            ],
        );

        assert_eq!(
            csv,
            "\u{feff}Id;Nome;Ativo\r\n1;Soja;Sim\r\n2;Milho;Não\r\n"
        );
    }

    #[test]
    fn a_file_without_rows_has_only_the_header() {
        let csv = written(["Id", "Nome"], Vec::new());

        assert_eq!(csv, "\u{feff}Id;Nome\r\n");
    }

    #[test]
    fn keeps_accents_and_symbols_in_utf8() {
        let csv = written(
            ["Data da 2ª pesagem", "Direção"],
            vec![[CsvField::text("Saída"), CsvField::text("Ação São João")]],
        );

        assert_eq!(
            csv,
            "\u{feff}Data da 2ª pesagem;Direção\r\nSaída;Ação São João\r\n"
        );
    }

    #[test]
    fn leaves_a_plain_value_unquoted_even_with_commas_and_spaces() {
        let csv = written(
            ["Nome"],
            vec![[CsvField::text(" Fazenda Santa Rita, lote 2 ")]],
        );

        assert_eq!(csv, "\u{feff}Nome\r\n Fazenda Santa Rita, lote 2 \r\n");
    }

    #[test]
    fn quotes_a_value_with_a_semicolon() {
        let csv = written(
            ["Nome", "Id"],
            vec![[CsvField::text("Silva; Filhos"), CsvField::integer(1)]],
        );

        assert_eq!(csv, "\u{feff}Nome;Id\r\n\"Silva; Filhos\";1\r\n");
    }

    #[test]
    fn quotes_a_value_with_a_double_quote_and_doubles_it() {
        let csv = written(["Nome"], vec![[CsvField::text("Armazém \"Boa Safra\"")]]);

        assert_eq!(csv, "\u{feff}Nome\r\n\"Armazém \"\"Boa Safra\"\"\"\r\n");
    }

    #[test]
    fn quotes_a_value_with_a_line_break() {
        let csv = written(
            ["Observação", "Id"],
            vec![
                [CsvField::text("linha 1\nlinha 2"), CsvField::integer(1)],
                [CsvField::text("linha 1\r\nlinha 2"), CsvField::integer(2)],
                [CsvField::text("fim\r"), CsvField::integer(3)],
            ],
        );

        assert_eq!(
            csv,
            "\u{feff}Observação;Id\r\n\"linha 1\nlinha 2\";1\r\n\"linha 1\r\nlinha 2\";2\r\n\"fim\r\";3\r\n"
        );
    }

    #[test]
    fn quotes_a_header_like_any_value() {
        let csv = written(["Peso; kg", "Id"], Vec::new());

        assert_eq!(csv, "\u{feff}\"Peso; kg\";Id\r\n");
    }

    #[test]
    fn an_absent_value_is_an_empty_field() {
        let owner: Option<Uuid> = None;
        let csv = written(
            ["Id", "Dono", "Nota"],
            vec![[
                CsvField::integer(7),
                owner.map(CsvField::uuid).unwrap_or_default(),
                CsvField::empty(),
            ]],
        );

        assert_eq!(csv, "\u{feff}Id;Dono;Nota\r\n7;;\r\n");
    }

    #[test]
    fn an_empty_value_alone_in_its_row_is_quoted_so_the_row_is_kept() {
        let csv = written(["Nota"], vec![[CsvField::empty()], [CsvField::text("ok")]]);

        assert_eq!(csv, "\u{feff}Nota\r\n\"\"\r\nok\r\n");
    }

    #[test]
    fn money_has_two_decimals_after_a_comma_and_no_thousands_separator() {
        assert_eq!(CsvField::money(123_456).as_str(), "1234,56");
        assert_eq!(CsvField::money(123_456_789_012).as_str(), "1234567890,12");
        assert_eq!(CsvField::money(100).as_str(), "1,00");
        assert_eq!(CsvField::money(5).as_str(), "0,05");
        assert_eq!(CsvField::money(0).as_str(), "0,00");
    }

    #[test]
    fn money_keeps_the_sign_of_a_negative_amount() {
        assert_eq!(CsvField::money(-123_456).as_str(), "-1234,56");
        assert_eq!(CsvField::money(-50).as_str(), "-0,50");
    }

    #[test]
    fn money_handles_the_largest_amounts() {
        assert_eq!(CsvField::money(i64::MAX).as_str(), "92233720368547758,07");
        assert_eq!(CsvField::money(i64::MIN).as_str(), "-92233720368547758,08");
    }

    #[test]
    fn a_quantity_in_thousandths_is_shown_in_its_unit_without_trailing_zeros() {
        assert_eq!(CsvField::quantity(18_000_500, 3).as_str(), "18000,5");
        assert_eq!(CsvField::quantity(18_000_000, 3).as_str(), "18000");
        assert_eq!(CsvField::quantity(1_234, 3).as_str(), "1,234");
        assert_eq!(CsvField::quantity(1, 3).as_str(), "0,001");
        assert_eq!(CsvField::quantity(0, 3).as_str(), "0");
    }

    #[test]
    fn a_quantity_keeps_its_sign() {
        assert_eq!(CsvField::quantity(-2_500, 3).as_str(), "-2,5");
        assert_eq!(CsvField::quantity(-1, 3).as_str(), "-0,001");
    }

    #[test]
    fn a_quantity_in_whole_units_has_no_comma() {
        assert_eq!(CsvField::quantity(42, 0).as_str(), "42");
        assert_eq!(CsvField::quantity(-42, 0).as_str(), "-42");
        assert_eq!(CsvField::quantity(0, 0).as_str(), "0");
    }

    #[test]
    fn a_quantity_handles_the_largest_values() {
        assert_eq!(
            CsvField::quantity(i64::MIN, 3).as_str(),
            "-9223372036854775,808"
        );
        assert_eq!(
            CsvField::quantity(i64::MAX, 19).as_str(),
            "0,9223372036854775807"
        );
    }

    #[test]
    fn a_decimal_uses_a_comma_without_trailing_zeros() {
        assert_eq!(CsvField::decimal(decimal("18.000")).as_str(), "18");
        assert_eq!(CsvField::decimal(decimal("3.125")).as_str(), "3,125");
        assert_eq!(CsvField::decimal(decimal("0.500")).as_str(), "0,5");
        assert_eq!(CsvField::decimal(decimal("100")).as_str(), "100");
        assert_eq!(CsvField::decimal(decimal("-1.50")).as_str(), "-1,5");
        assert_eq!(CsvField::decimal(decimal("0.000")).as_str(), "0");
        assert_eq!(CsvField::decimal(decimal("-0.000")).as_str(), "0");
    }

    #[test]
    fn an_integer_is_written_as_is() {
        assert_eq!(CsvField::integer(18_000).as_str(), "18000");
        assert_eq!(CsvField::integer(-3).as_str(), "-3");
    }

    #[test]
    fn a_date_is_day_month_year() {
        let date = NaiveDate::from_ymd_opt(2026, 3, 7).unwrap();

        assert_eq!(CsvField::date(date).as_str(), "07/03/2026");
    }

    #[test]
    fn a_time_is_in_brasilia_with_hours_and_minutes() {
        assert_eq!(
            CsvField::date_time(at(2026, 10, 15, 13, 5, 59)).as_str(),
            "15/10/2026 10:05"
        );
    }

    #[test]
    fn a_time_after_21h_in_brasilia_stays_on_the_brasilia_day() {
        assert_eq!(
            CsvField::date_time(at(2026, 1, 1, 2, 30, 0)).as_str(),
            "31/12/2025 23:30"
        );
    }

    #[test]
    fn a_time_during_old_daylight_saving_follows_the_rules_of_its_date() {
        assert_eq!(
            CsvField::date_time(at(2018, 12, 1, 12, 0, 0)).as_str(),
            "01/12/2018 10:00"
        );
    }

    #[test]
    fn a_time_with_seconds_is_in_brasilia_with_hours_minutes_and_seconds() {
        assert_eq!(
            CsvField::date_time_seconds(at(2026, 10, 15, 13, 5, 59)).as_str(),
            "15/10/2026 10:05:59"
        );
        assert_eq!(
            CsvField::date_time_seconds(at(2026, 10, 15, 13, 5, 0)).as_str(),
            "15/10/2026 10:05:00"
        );
    }

    #[test]
    fn a_time_with_seconds_after_21h_in_brasilia_stays_on_the_brasilia_day() {
        assert_eq!(
            CsvField::date_time_seconds(at(2026, 1, 1, 2, 30, 7)).as_str(),
            "31/12/2025 23:30:07"
        );
    }

    #[test]
    fn a_time_with_seconds_during_old_daylight_saving_follows_the_rules_of_its_date() {
        assert_eq!(
            CsvField::date_time_seconds(at(2018, 12, 1, 12, 0, 1)).as_str(),
            "01/12/2018 10:00:01"
        );
    }

    #[test]
    fn a_boolean_is_sim_or_nao() {
        assert_eq!(CsvField::boolean(true).as_str(), "Sim");
        assert_eq!(CsvField::boolean(false).as_str(), "Não");
    }

    #[test]
    fn a_uuid_is_lowercase_and_hyphenated() {
        let id = Uuid::from_str("0192F1C2-7A3B-7C4D-8E5F-60718293A4B5").unwrap();

        assert_eq!(
            CsvField::uuid(id).as_str(),
            "0192f1c2-7a3b-7c4d-8e5f-60718293a4b5"
        );
    }

    #[test]
    fn text_is_kept_as_given() {
        let owned = String::from("Cerealista");

        assert_eq!(CsvField::text(&owned).as_str(), "Cerealista");
        assert_eq!(CsvField::text(owned.clone()).as_str(), "Cerealista");
        assert_eq!(CsvField::text("  ").as_str(), "  ");
    }

    #[test]
    fn text_starting_with_an_equals_sign_gets_a_quote_in_front() {
        assert_eq!(
            CsvField::text("=HYPERLINK(\"x\")").as_str(),
            "'=HYPERLINK(\"x\")"
        );
    }

    #[test]
    fn text_starting_with_a_plus_sign_gets_a_quote_in_front() {
        assert_eq!(CsvField::text("+5514999999999").as_str(), "'+5514999999999");
    }

    #[test]
    fn text_starting_with_a_minus_sign_gets_a_quote_in_front() {
        assert_eq!(CsvField::text("-1+1").as_str(), "'-1+1");
    }

    #[test]
    fn text_starting_with_an_at_sign_gets_a_quote_in_front() {
        assert_eq!(CsvField::text("@SUM(A1)").as_str(), "'@SUM(A1)");
    }

    #[test]
    fn text_starting_with_a_tab_gets_a_quote_in_front() {
        assert_eq!(CsvField::text("\t=1").as_str(), "'\t=1");
    }

    #[test]
    fn text_starting_with_a_carriage_return_gets_a_quote_in_front() {
        assert_eq!(CsvField::text("\r=1").as_str(), "'\r=1");
    }

    #[test]
    fn owned_text_is_guarded_too() {
        assert_eq!(CsvField::text(String::from("=1+1")).as_str(), "'=1+1");
    }

    #[test]
    fn text_that_does_not_start_like_a_formula_stays_as_it_is() {
        for value in [
            "Soja",
            "",
            " =1",
            "a=b",
            "Silva - Filhos",
            "1+1",
            "maria@example.com",
            "'citação'",
            "\n=1",
            "Ação",
        ] {
            assert_eq!(CsvField::text(value).as_str(), value);
        }
    }

    #[test]
    fn numeric_fields_are_never_guarded() {
        assert_eq!(CsvField::money(-50).as_str(), "-0,50");
        assert_eq!(CsvField::quantity(-2_500, 3).as_str(), "-2,5");
        assert_eq!(CsvField::decimal(decimal("-1.5")).as_str(), "-1,5");
        assert_eq!(CsvField::integer(-3).as_str(), "-3");
    }

    #[test]
    fn a_guarded_value_is_still_quoted_when_it_needs_to_be() {
        let csv = written(
            ["Nome", "Id"],
            vec![
                [CsvField::text("=1;2"), CsvField::integer(1)],
                [CsvField::text("\rfim"), CsvField::integer(2)],
            ],
        );

        assert_eq!(csv, "\u{feff}Nome;Id\r\n\"'=1;2\";1\r\n\"'\rfim\";2\r\n");
    }

    #[test]
    fn the_default_field_is_empty() {
        assert_eq!(CsvField::default(), CsvField::empty());
        assert_eq!(CsvField::empty().as_str(), "");
    }

    #[test]
    fn finish_returns_the_entry_at_its_path() {
        let mut writer = CsvWriter::new(["Id"]);
        writer.row([CsvField::integer(1)]);

        let entry = writer.finish("estoque/saldos.csv").unwrap();

        assert_eq!(entry.path(), "estoque/saldos.csv");
        assert_eq!(entry.bytes(), "\u{feff}Id\r\n1\r\n".as_bytes());
    }

    #[test]
    fn finish_rejects_an_invalid_path() {
        let writer = CsvWriter::new(["Id"]);

        assert!(matches!(
            writer.finish("../saldos.csv"),
            Err(DomainError::Invalid { field: "path", .. })
        ));
    }
}
