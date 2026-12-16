# Data export (feature `export`)

What every module's `export_company` query needs to hand its files to `data_export`, written in the Format of `crates/data_export/docs/contents-and-format.md`.

```rust
pub enum ExportContent {
    Bytes(Vec<u8>),
    Stored { key: String },
}

pub struct ExportEntry {
    path: String,
    content: ExportContent,
}

impl ExportEntry {
    pub fn new(path: impl Into<String>, bytes: Vec<u8>) -> Result<Self, DomainError>;
    pub fn stored(path: impl Into<String>, key: impl Into<String>) -> Result<Self, DomainError>;
    pub fn stored_checked(
        path: impl Into<String>,
        key: impl Into<String>,
        size_bytes: u64,
        sha256: impl Into<String>,
    ) -> Result<Self, DomainError>;
    pub fn stored_check(&self) -> Option<&StoredCheck>;
    pub fn path(&self) -> &str;
    pub fn content(&self) -> &ExportContent;
    pub fn into_content(self) -> (String, ExportContent);
    pub fn bytes(&self) -> &[u8];
    pub fn into_parts(self) -> (String, Vec<u8>);
}

pub struct CsvField<'a>(Cow<'a, str>);

impl<'a> CsvField<'a> {
    pub fn empty() -> Self;
    pub fn text(value: impl Into<Cow<'a, str>>) -> Self;
    pub fn uuid(value: Uuid) -> Self;
    pub fn integer(value: i64) -> Self;
    pub fn money(cents: i64) -> Self;
    pub fn quantity(value: i64, decimals: u8) -> Self;
    pub fn decimal(value: Decimal) -> Self;
    pub fn date(value: NaiveDate) -> Self;
    pub fn date_time(value: DateTime<Utc>) -> Self;
    pub fn date_time_seconds(value: DateTime<Utc>) -> Self;
    pub fn boolean(value: bool) -> Self;
    pub fn as_str(&self) -> &str;
}

pub struct CsvWriter<const N: usize> { .. }

impl<const N: usize> CsvWriter<N> {
    pub fn new(header: [&str; N]) -> Self;
    pub fn row(&mut self, fields: [CsvField<'_>; N]);
    pub fn finish(self, path: impl Into<String>) -> Result<ExportEntry, DomainError>;
}
```

- `ExportEntry` is one file inside the .zip: its path, with the module's folder (`balanca/tickets.csv`, `fiscal/notas/emitidas/<access_key>.xml`), and its bytes. The path is relative, with `/` between folders; an empty path, a leading `/`, an empty, `.`, or `..` segment, a `\`, a `:`, or a control character is `DomainError::Invalid` on `path` ("O caminho do arquivo da exportação é inválido."). Its `Debug` shows the path and the size, never the bytes. Files that aren't CSV (the notes' XML and PDF) go into an `ExportEntry` exactly as stored.
- A file kept in the platform's bucket (a photo, a video) goes as `ExportEntry::stored(path, key)`: the entry holds only its key (`<module>/<company_id>/<file_id>`, see `docs/file-storage.md`; any other key is `invalid` on `key`, "A chave do arquivo da exportação é inválida."), and `data_export` streams the object from `FileStorage` into the .zip, so no module reads it into memory. The path follows the same rules. `data_export` also refuses a key of another company than the export's (`source:<folder>/invalid:key`), without reading it. `bytes()` and `into_parts()` give a CSV's or a note's bytes, and nothing for a stored entry; `data_export` reads each entry with `into_content()`.
- `ExportEntry::stored_checked(path, key, size_bytes, sha256)` is a stored entry that carries the size and the lowercase hex SHA-256 recorded when the file was kept (any other digest is `invalid` on `sha256`). `data_export` hashes the object while it streams it, and an object longer or shorter than `size_bytes`, or with another digest, fails the build with `source:<folder>/file_mismatch` and an `export_file_mismatch` error log naming the export and the file id (never the company). Use it whenever the module recorded the digest. A key under `fiscal/` is accepted only this way: a plain `stored` entry with a `fiscal/` key fails the build with `source:<folder>/unchecked_file`, unread (ADR 0018, Amendment 1 M6).
- `CsvWriter::new` writes the UTF-8 BOM and the header line (in pt-BR); each `row` takes exactly one field per column, checked by the compiler, and a writer needs at least one column. Fields are separated by `;` and each line ends with CRLF (RFC 4180). A value with `;`, `"`, CR, or LF is quoted with `"`, doubling its `"`; the header is quoted the same way. In a file of one column, an empty value is written as `""`, so its row isn't read as a blank line.
- `CsvField` turns each value into its text. Only `text` is guarded against formulas: the other constructors write numbers, dates, ids, and fixed words, never guarded (a negative amount stays `-0,50`).

| Constructor | For | Example |
|---|---|---|
| `empty()`, `CsvField::default()` | no value; an `Option` is `value.map(CsvField::uuid).unwrap_or_default()` | (an empty field) |
| `text` | text as stored, and enum values already turned into the pt-BR words users read (`Entrada`, `Saída`, `A prazo`); a value that starts with `=`, `+`, `-`, `@`, a tab, or a carriage return gets a `'` in front, so a spreadsheet never runs it as a formula (OWASP CSV injection) | `Saída`, `'=SOMA(A1)` |
| `uuid` | ids and the ids they point to, lowercase with hyphens | `0192f1c2-7a3b-7c4d-8e5f-60718293a4b5` |
| `integer` | counts and whole numbers (weights in whole kilograms) | `18000` |
| `money` | money kept in cents: reais with two decimals after a comma, no thousands separator | `1234,56`, `-0,50` |
| `quantity(value, decimals)` | an integer kept in the smallest unit, shown in the product's unit: `decimals` is 3 for grams to kg, milliliters to L, and thousandths to a `FractionalUnit` unit (#144), 0 for whole units; trailing zeros are dropped | `18000,5`, `18000`, `0,001` |
| `decimal` | percentages and measured values kept as `rust_decimal`, with a comma and no trailing zeros | `3,125`, `18` |
| `date` | a business date (`NaiveDate`) | `07/03/2026` |
| `date_time` | a time, in Brasília (`America/Sao_Paulo`) | `15/10/2026 10:05` |
| `date_time_seconds` | a time with its seconds, in Brasília, where the seconds matter (audit's `occurred_at`) | `15/10/2026 10:05:59` |
| `boolean` | yes or no, as users read it | `Sim`, `Não` |
