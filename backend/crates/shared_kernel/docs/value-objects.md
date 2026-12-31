# Value objects

Enums are stored and serialized as the snake_case text listed for each one: `#[serde(rename_all = "snake_case")]`, plus `as_str()` and `FromStr` (an unknown value is `DomainError::Invalid`) for the database. `Channel::WhatsApp` also needs `#[serde(rename = "whatsapp")]`, because `snake_case` would turn it into `whats_app`. Each enum also has `ALL` (every variant) and `Display` (the stored text), and with the `http` feature derives `ToSchema`, so modules can use it in their OpenAPI types.

## Document

CPF or CNPJ. Input may come masked; the value is kept without punctuation, in uppercase, always as text (`VARCHAR(14)`), never as a number. After normalization, 11 characters means CPF and 14 means CNPJ.

- CPF: 11 digits, check digits by modulo 11.
- CNPJ: 14 characters. The first 12 accept digits and letters (alphanumeric CNPJ, issued since 2026-07-31), and the last 2 (check digits) are always digits. Numeric and alphanumeric CNPJs coexist.
- CNPJ check digits: each character's value is its ASCII code minus 48 (`'0'` = 0, `'9'` = 9, `'A'` = 17, `'Z'` = 42). Modulo 11 with weights `5,4,3,2,9,8,7,6,5,4,3,2` for the first digit and `6,5,4,3,2,9,8,7,6,5,4,3,2` for the second, which includes the first digit. Remainder 0 or 1 → digit 0; otherwise, 11 − remainder.
- Reject sequences of a single repeated character (`00000000000000`, `11111111111`), which pass the calculation.
- Required tests: `12ABC34501DE35` (valid alphanumeric CNPJ), `11222333000181` (valid numeric CNPJ), `52998224725` (valid CPF), and the same three with the last digit changed (invalid).
- `root()`: the whole CPF, or the first 8 characters of a CNPJ (matriz and filiais share them). Documents with the same root belong to the same owner.
- `kind()` returns a `DocumentKind`: `Cpf` or `Cnpj`.

## The others

- `Phone`: kept in E.164 (`+5514999999999`). Input may come masked; a Brazilian number without a country code gets `+55`.
- `Email`: kept in lowercase, trimmed, with a simple format check; whitespace and control characters (such as NUL) are rejected.
- `Permission`: `resource:action`, where the action is `create`, `read`, `update`, or `delete`, or one of the exceptions recorded in `backend/docs/authorization.md`: `use`, `watch`, `post`, `printable_forms`' `manage` and `issue` (ADR 0035 D12), and `negotiate` (`price:negotiate`, #97). `Permission::new(value, catalog: &[&str])` also requires it to be in the catalog `app` builds from every module's `PERMISSIONS`. `value_objects::permission::PAYROLL_READ` (`payroll:read`, also re-exported as `value_objects::PAYROLL_READ`) is the "Folha" permission of ADR 0016 Decision 9, checked as `actor.is_owner() || actor.has(PAYROLL_READ)`; the payroll module that exports it in its `PERMISSIONS` makes it grantable, and until then only owners pass.
- `Channel`: `Email` or `WhatsApp` (`email` / `whatsapp`). SMS isn't used for now.
- `LoginCodePurpose`: `SignUp`, `Login`, `ContactChange`, or `CompanyPurge` (`sign_up` / `login` / `contact_change` / `company_purge`).
- `TicketStockKind`: `Entry` or `Exit` (`entry` / `exit`).
- `capped_money(field, cents)`: the project-wide money cap on typed input (see Money in `backend/docs/http.md`). It returns the cents when their absolute value is at most `MONEY_CAP_CENTS` (`10^13`, R$ 100.000.000.000,00) and `DomainError::Invalid` on `field` otherwise ("Informe um valor de até R$ 100.000.000.000,00."). Usecases call it on each money field a request carries, never on values read back from the database, computed, or imported from a document (an NF-e XML).
- `Address`: `street`, `number`, `complement` (optional), `district`, `city`, `city_code` (the IBGE code, 7 digits), `state` (one of the 27 UFs, two uppercase letters), and `zip` (the CEP, 8 digits, kept without the mask). Used by `party` (partners) and `fiscal` (the issuer). Built with `Address::new(AddressFields { .. })`, a struct with the same fields (`complement: Option<String>`); text fields (`street`, `number`, `complement`, `district`, `city`) are trimmed, a blank complement becomes `None`, and each field has a getter. A text field with a control character (such as a line break or NUL) or above 200 characters is `DomainError::Invalid` on that field ("A rua tem caracteres inválidos.", "A rua deve ter no máximo 200 caracteres."); the 200-character limit is a technical guard, to be confirmed with the user.
- `MovementKind`: `Entry`, `Exit`, `Transfer`, `Adjustment`, `Loss`, or `Reversal` (`entry` / `exit` / `transfer` / `adjustment` / `loss` / `reversal`). Used by `inventory` (its movements) and `finance` (reading `MovementRegistered`).
- `TransferPurpose`: `Purchase`, `Sale`, `Correction`, or `DebtWaived` (`purchase` / `sale` / `correction` / `debt_waived`; `DebtWaived` only from the grain-debt waive use case, ADR 0046 D2.2): why a transfer inside a company changes the stock's owner. Used by `inventory` (its transfers) and `finance` (reading `MovementRegistered`).
- `CompanyKind`: `Farm` or `GrainMerchant` (`farm` / `grain_merchant`; Fazenda / Cerealista): the kind of business a company is. Used by `party` (a company's kind) and by every module's `COMPANY_KINDS` (see Company kinds in `backend/docs/authorization.md`).
- `PartnerType`: used by `party` (a partner's types) and `weighing` (a participant's role in a ticket). Adding a type means adding a variant and, in every module that stores it, a migration that updates the `CHECK` constraint on its columns.

| Variant | Stored as | Business term (pt-BR) |
|---|---|---|
| `Customer` | `customer` | Cliente |
| `Producer` | `producer` | Produtor |
| `Carrier` | `carrier` | Transportadora |
| `GrainMerchant` | `grain_merchant` | Cerealista |
| `Driver` | `driver` | Motorista |
| `Broker` | `broker` | Corretor |
| `Employee` | `employee` | Funcionário |
| `Supplier` | `supplier` | Fornecedor |

`Broker` was added later: its migrations add `broker` to the `CHECK` on `party.partners.types` and on `weighing`'s `partner_type` columns (`weighing.participant_aliases`, `weighing.ticket_participants`), which only widens them. A broker is found among the partners and named on contracts (`finance`, see `crates/finance/docs/brokerage.md`); scales have no broker role.

`Employee` was added the same way, with the same migrations (widening only). An employee is a partner of this type: his employment record and time clock live in `staff` (`crates/staff/docs/employees.md`), his pay in `finance` (`crates/finance/docs/employee-payments.md`); scales have no employee role.

`Supplier` was added the same way, with the same migrations (widening only): a store or company the company buys from (an input purchase's supplier, a payable's partner in `finance`); scales have no supplier role. Nothing requires it: an input purchase or a payable still takes a partner of any type, so suppliers registered before under another type keep working.

## Text and retention

- `text::normalize_for_search(input)`: NFD, lowercase, combining marks removed, only letters, digits and whitespace kept, spaces collapsed and trimmed. It is `party`'s `NormalizedName` rule, which delegates to it, and the rule for every search column the app computes (ADR 0016, `original_name_search`). The result never holds `%` or `_`, so a `LIKE '%' || $q || '%'` needs no escaping.
- `text::harvest_text(name)`: a harvest inside a sentence, "safra Soja 2025/26", or the name alone when it already starts with the word ("Safra 25/26"). For every message that names a harvest.
- `text::without_hidden(input)`: every control (`Cc`), format (`Cf`), line separator (`Zl`) and paragraph separator (`Zp`) character removed (`text::is_hidden`), then NFC (so the result is always NFC, even when a hidden character sat between a letter and its accent), with no trimming. `OriginalName` cleans with it, and so do `finance`'s OFX texts and its typed texts' hidden-character check.
- `retention` (ADR 0018 Amendment 2, L8; shared with ADR 0016): `FISCAL_DOCUMENT_YEARS = 5` and `COUNTING`, a `Counting` of `FromNextJanuaryFirst` (the current setting, user decision U-1 (b), CTN art. 173 I: kept until 31 December of the document's year + 5) or `FromDocumentDate` (kept until `document_date + 5 years`, a 29 February ending on 28 February). Switching is changing `COUNTING`.
  - `retained_until(document_date)` is the date shown ("Guardada até {data}").
  - `purgeable_through(today_brasilia)` is the latest document date that may be purged today; a document is purgeable exactly when `retained_until(date) < today`, which a test checks for both countings over 20 years. SQL never computes the period: a job passes this date as a parameter (`WHERE document_date <= $1`).
  - `retained_until_by` and `purgeable_through_by` take the counting explicitly.
