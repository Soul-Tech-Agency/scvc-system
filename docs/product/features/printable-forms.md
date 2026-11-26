# Printable forms (formulários para imprimir): first template "Ficha de Aplicação"

**Status:** specified, waiting for the user's approval with ADR 0035 · **Backlog:** #87 · **Modules:** new `printable_forms` (ADR 0035 D3); reads through ports from `farming` (talhões), `staff` + `party` (employees' names), `inventory` (products); kernel File storage (#33) for the stored PDFs; `shared_kernel` (`typeset`, ADR 0035 D1); `app`; `data_export`; `audit`; frontend · **Company kinds:** the module serves `Farm` and `GrainMerchant`; the Ficha de Aplicação is `Farm` only

**Source:** the user's request and adjustments, 2026-11-26 (`inbox/specs/ficha-aplicacao/request.md`). **Design:** ADR 0035 (`docs/adr/0035-printable-forms.md`, proposed), its contract `docs/adr/0035-printable-forms.openapi.yaml`, and the measured reference layout `docs/adr/0035-printable-forms-reference-layout.txt`. **Reference files:** [`printable-forms/ficha-aplicacao-talhao-a.pdf`](printable-forms/ficha-aplicacao-talhao-a.pdf) (filled), [`printable-forms/ficha-aplicacao-tratorista.pdf`](printable-forms/ficha-aplicacao-tratorista.pdf) (blank), [`printable-forms/logo-scvc.png`](printable-forms/logo-scvc.png).

No module doc holds these rules yet: `printable_forms` is a new module. Its `CLAUDE.md` and topic files are written from this spec and ADR 0035 once the user approves both; until then each AC cites the ADR section or the existing module doc it relies on.

## Problem

- On a farm, whoever plans a spraying (the agronomist, the manager, the owner) writes a paper Ficha de Aplicação for the tractor operator: talhão, operator, alqueires per tank (Q/bomba), the good hours to spray, and each product with its dose per alqueire and how much goes in each tank (L. BOMBA). The L. BOMBA is computed by hand (dose × Q/bomba, with ml → L and g → kg), which is where mistakes happen: 150 ml × 7,5 alq written as 112,5 ml instead of 1,125 L puts ten times less product in the tank.
- The paper comes back to the office signed, and today nothing matches it to what was planned: there is no number and no copy.
- The field team still needs the blank form to fill by hand when the office isn't involved.

## What exists in this lineage (checked 2026-11-26)

| Need | What exists | Consequence for this feature |
|---|---|---|
| Talhões | `farming` `Field` (with its `Property`), `Farm` only, removable (`backend/crates/farming/docs/fields-and-plantings.md`) | the Talhão picker lists the company's talhões not removed, through a port (ADR 0035 D3) |
| Operators (tratoristas) | `staff` `Employee` with a free-text `job_title` ("Função"); the name lives in `party` as a partner of type `Funcionário` (`backend/crates/staff/CLAUDE.md`) | no "tratorista" role exists: the picker lists every current employee (Q-PO-6) |
| Insumos/defensivos | `inventory` `Product` with `ProductCategory` (`Agrochemical`, `Fertilizer`, `Biological`, `SoilAmendment`, …) and `MeasurementUnit` `Kilogram` / `Liter` / `Unit` (`backend/crates/inventory/docs/products-and-harvests.md`) | the Produto picker lists products not removed outside `Grain` (the same filter as a field application); the product's unit narrows the dose units (AC-14) |
| Dose and Q/bomba arithmetic | `farming` applications: `dose_per_area`, `area_per_pump_m2`, `dose_per_pump` (`backend/crates/farming/docs/applications.md`) | the Ficha is a paper instruction, not an application: it moves no stock and its values are typed decimals with units, not the stock's smallest unit. Its typed values (`field_id`, `product_id`, dose with unit) are what a future "lançar a aplicação a partir da ficha" needs (AC-40) |
| File storage | kernel `FileStorage` (#33), PDFs as `Document` (20 MB), served only through the API as `attachment` (`backend/crates/shared_kernel/docs/file-storage.md`) | the issued PDF is stored under `printable_forms/<company_id>/<id>` and the reprint serves it (adjustment 1) |
| Number sequences | contracts: `NNN/AAAA` per kind and year, suggested and editable (`backend/crates/finance/docs/contracts.md`, Contract number) | not reused: the form number is set by the system only, never typed, continuous (no year), gap-free (ADR 0035 D4) |
| PDFs made by the backend | only `fiscal`'s DANFE | the engine is new (ADR 0035 D1) |

## User stories

- **US-1** As a farm manager, I want to fill the Ficha de Aplicação on screen and see the page as it will print, so that the sheet I hand to the operator is legible and right.
- **US-2** As a farm manager, I want the L. BOMBA computed from the dose and the Q/bomba, with ml → L and g → kg, so that no tank gets the wrong amount by a mistake in the arithmetic.
- **US-3** As a farm manager, I want to type a tratorista or a product that isn't registered, so that missing master data never stops me from printing the sheet.
- **US-4** As a farm manager, I want each issued sheet numbered and kept, so that I can match the signed paper that comes back and reprint the very same sheet.
- **US-5** As a farm manager, I want to duplicate an issued sheet for another talhão, so that I don't type the same products and doses again.
- **US-6** As a field worker, I want the blank Ficha to print, so that I can fill it by hand when there is no one at the office.
- **US-7** As an owner, I want to choose who can issue and who can only read and reprint, so that the sheets follow the farm's responsibilities.
- **US-8** As an owner, I want the issued sheets in the company's export and gone with the company's purge, so that the farm keeps its records and the platform keeps nothing after it leaves.

## Slices

As ADR 0035's slices: 1 schema (DBA), 2 engine + template, 3 issue and read (backend), 4 screens (designer, frontend), 5 security. The user gets value at the end of slice 4; the blank print (AC-30) may ship first in slice 4 if the screens of issue are late.

## Acceptance criteria

Texts users read are in pt-BR. "The reference" is the measured layout of the reference PDFs. Ana is a member of Fazenda Boa Vista (a `Farm`); Fazenda Boa Vista has the talhão "A", the employee Jeferson, and the products Disperse (`Liter`), Ubifol Zn + Multimicros (`Kilogram`), Galil (`Liter`), Miravis Pro (`Liter`).

### Templates and who sees them

- **AC-1** Given Ana in Fazenda Boa Vista with `printable_form:read`, when she opens "Fichas e formulários", then "Ficha de Aplicação" is listed (`GET /printable-forms/templates`) (ADR 0035 D2, Company kinds; D10).
- **AC-2** Given a member of a `GrainMerchant` company, then "Ficha de Aplicação" is not listed and every route of the template (`/printable-forms/templates/ficha_aplicacao/...`) answers 404 `not_found`; the menu entry is hidden when the company's kind sees no template (ADR 0035 D2, D10).
- **AC-3** Given a member without `printable_form:read`, then the menu entry is hidden and the routes answer 403; with read but without `printable_form:issue`, the list, blank print, issued list, form, and reprint work, and "Nova ficha", "Duplicar", the option lists, and the preview don't (hidden on screen, 403 on the API). Owners have both. An integration key gets 403 on every route (ADR 0035 D10, Q-5 of the ADR).

### Filling the form

- **AC-4** Given Ana with `printable_form:issue` opens "Nova ficha de aplicação", then the screen shows every field of the reference, all optional, and a live preview of the A4 page beside (below, on a phone) that updates about 400 ms after she stops typing; the preview prints the number as `Nº ____` and takes no number (ADR 0035 D6).
- **AC-5** **Talhão** is chosen from the company's talhões not removed, searched by name ignoring case and accents (`GET .../options/field?q=`); the option shows the talhão's name and, when two talhões share it, the propriedade ("A — Fazenda Boa Vista"); the page prints what the option shows. Whether a talhão may be typed as free text is the ADR's Q-2 (default: select only) (ADR 0035 D3).
- **AC-6** **Tratorista** is chosen from the company's current employees by name, or typed as free text: with no match, the list offers "Usar “{texto}” sem cadastro"; the typed name is printed as typed (trimmed, inner spaces collapsed). A typed name equal to an employee's name (ignoring case and accents) is kept as free text, not matched silently (adjustment 3; ADR 0035 D3).
- **AC-7** **Produto**, per row, is chosen from the company's products not removed outside `Grain`, or typed as free text the same way as the Tratorista ("Usar “{texto}” sem cadastro") (adjustment 3).
- **AC-8** **Q/Bomba** takes a decimal with a decimal comma, greater than 0, at most 2 decimals, at most 999,99, and prints as "{valor} alq" ("10 alq", "7,5 alq"). "alq" is only the label of the farm's own alqueire: the L. BOMBA is dose per alqueire × alqueires per bomba, so no area conversion happens. Out of range: "Informe os alqueires por bomba entre 0,01 e 999,99." (ADR 0035 D2, D9).
- **AC-9** **D.i, Hora início, D.f, Hora término** are optional and normally left blank to be written in the field. A date may be in the future (the sheet is made before the spraying). D.f before D.i: "A data final não pode ser antes da inicial." With D.i = D.f, Hora término before Hora início: "A hora de término não pode ser antes da hora de início." Dates print `dd/mm/aaaa`, hours `HH:MM`.
- **AC-10** **Horários bons para aplicar:** Manhã, Tarde, Noite, each "das HH:MM às HH:MM", each side optional; a side left empty prints the blank line with the ":" guide, as the blank reference does; "às" earlier than "das" is accepted (a Noite slot from 19:00 to 05:00 crosses midnight). The note "Ideal: temp. abaixo de 30 °C · umidade acima de 55% · vento de 3 a 10 km/h" is printed text of the layout, not a field (ADR 0035 D2).
- **AC-11** **Produtos:** up to 13 rows, the rows of the page. The screen starts with one row and "Adicionar produto" until 13; a 14th is not offered and the API answers 422 `invalid` on `items` ("A ficha tem no máximo 13 produtos."). Empty rows are dropped before issuing, and the filled rows print from the top in the order typed. A row with a dose or an L. BOMBA and no product: "Informe o produto." on that row. A product with no dose is accepted (the doses are written by hand). The same registered product twice: "Este produto já está na ficha." (as in a field application); two free-text products may repeat.
- **AC-12** **OBS:** free text, optional, several lines, up to 600 characters; the box of the reference holds what fits at its font size (AC-28).
- **AC-13** **Text limits** (characters, after trimming), checked on screen as she types and by the API (422 `invalid`, "O texto passa do espaço da ficha."): Tratorista 40, Produto 45, OBS 600, Talhão as printed 40. Control characters are refused ("O texto tem caracteres que não podem ser impressos."). These limits are the first filter; the measured fit of each cell decides (AC-28) (ADR 0035 D2, D5).

### Doses and units

- **AC-14** **L. ALQ** (dose per alqueire) takes an amount (decimal comma, greater than 0, at most 3 decimals, at most 9.999) and a unit among ml, L, g, kg. For a registered product the units follow its `MeasurementUnit`: `Liter` → ml or L, `Kilogram` → g or kg, and the unit starts as ml or g; a free-text product offers the four. A `Unit` product (units, e.g. sachês) offers the four until Q-PO-2 is decided. Out of range: "Informe a dose entre 0,001 e 9.999."; a unit outside the product's: "Este produto é medido em {litros|quilos}: use {ml ou L|g ou kg}." (ADR 0035 D9).
- **AC-15** **L. BOMBA is computed** as L. ALQ × Q/Bomba, in the dose's family (volume ml/L, mass g/kg), by the server, at preview and again at issue (a value computed by the client is ignored) (ADR 0035 D6, D9):
  1. convert the dose to ml or g (L × 1.000, kg × 1.000);
  2. multiply by Q/Bomba, exactly;
  3. round half up to 1 decimal of ml or g (default of Q-PO-1);
  4. at 1.000 ml or g or more, show in L or kg (÷ 1.000, so up to 3 decimals, exact to the ml or g); below, in ml or g;
  5. no trailing zeros, decimal comma, thousands with a dot.
- **AC-16** The vectors, which the backend tests and the screen's display tests use (these override ADR 0035 D9's table where they differ):

| L. ALQ | Q/Bomba | L. BOMBA | Case |
|---|---|---|---|
| 100 ml | 10 | 1 L | the reference |
| 600 g | 10 | 6 kg | the reference |
| 1,7 L | 10 | 17 L | the reference |
| 1 L | 10 | 10 L | the reference (Galil) |
| 500 ml | 10 | 5 L | the reference |
| 200 ml | 10 | 2 L | the reference |
| 400 ml | 10 | 4 L | the reference |
| 6 L | 10 | 60 L | the sheet's own example (Off Road) |
| 50 ml | 10 | 500 ml | stays in ml |
| 1 L | 0,5 | 500 ml | normalized down |
| 0,25 kg | 3 | 750 g | normalized down |
| 150 ml | 7,5 | 1,125 L | exact to the ml (with Q-PO-1 (b): 1,13 L) |
| 33,3 ml | 3 | 99,9 ml | one decimal of ml |
| 12,345 ml | 2 | 24,7 ml | rounded half up to 0,1 ml (24,69) |
| 99,996 ml | 10 | 1 L | 999,96 rounds to 1.000,0 ml, so it goes up to L |
| 999 ml | 1 | 999 ml | the edge below L |
| 1.000 ml | 1 | 1 L | the edge |
| 2,5 kg | 999,99 | 2.499,975 kg | thousands with a dot |
| 0,001 ml | 0,01 | (refused) | rounds to 0: "A quantidade na bomba fica menor que 0,1. Confira a dose e o Q/Bomba." |
| 100 ml | (empty) | (empty) | no Q/Bomba: the cell prints blank |
| (empty) | 10 | (empty) | no dose: the cell prints blank |

- **AC-17** **Q/Bomba empty:** every computed L. BOMBA is empty and prints blank (the operator writes it); typed L. BOMBA values (AC-18) still print. Changing Q/Bomba recomputes every row not overridden.
- **AC-18** **Override:** Ana may type the L. BOMBA of a row (amount as in AC-14, unit in the same family as the row's dose, or any of the four when the dose is empty); it prints as typed, formatted as AC-15 step 5 but **not** normalized ("1.500 ml" typed stays "1.500 ml"). The screen marks the cell "Alterado à mão" with "Voltar ao cálculo", which clears it; a typed value equal to the computed one is still kept as typed. The paper shows no mark: on paper, every filled value is the same blue ink. A unit of the other family: "Use a mesma medida da dose ({ml ou L|g ou kg})." (ADR 0035 D9).
- **AC-19** **Mixed units across rows** are independent: in one sheet, Disperse 100 ml → 1 L, Ubifol 600 g → 6 kg, Miravis Pro 1,7 L → 17 L, as the reference.
- **AC-20** **pt-BR input:** "1,7", "1.000" and "1.000,5" are read as 1,7, 1000 and 1000,5; a dot followed by other than three digits ("1.7") is "Use vírgula para os decimais." The API receives canonical decimal strings (ADR 0035 D9).

### Issuing, numbering, the page

- **AC-21** Given the Talhão A values of the reference (Talhão A, Jeferson, 10 alq, Manhã 06:00–10:00, Tarde 15:00–19:00, Noite empty, the 7 products), when Ana clicks "Emitir ficha", then the form is saved with the company, template, version, values, Ana as issuer, and the time; it gets the company's next number for this template; the PDF is stored; and the screen offers "Imprimir" and "Baixar PDF" (ADR 0035 D4, D10).
- **AC-22** **The page matches the reference:** A4, one page, the SCVC logo, the green palette, the same texts, fonts, and positions (±1 pt per text run, ADR 0035 D7), every filled value in dark blue ink (RGB 26, 58, 138) and every printed label in the form's colors; the PDF embeds its fonts and opens identically on another computer (adjustment of the request; ADR 0035 D2, D7).
- **AC-23** **The number** is printed top right, below the title "FICHA DE APLICAÇÃO", as `Nº 0001`: 4 digits with leading zeros, more digits from 10.000 on (`Nº 10000`). It is sequential per company and template: Fazenda Boa Vista's first Ficha is `Nº 0001`, the next `Nº 0002`; another farm starts its own at `Nº 0001`; a future template has its own sequence; a new version of the Ficha continues the same sequence (adjustment 2; ADR 0035 D4). The number is never typed or changed by a user.
- **AC-24** **No gaps:** an issue refused (invalid, overflow, a storage failure, a stale version) takes no number; two issues at the same moment get two consecutive numbers; a double click (the same `request_id`) issues one form and answers it twice (ADR 0035 D10).
- **AC-25** **The values printed are the values of the moment:** the talhão's, the employee's, and the product's names are printed and kept as they were at issue; renaming or removing them later changes neither the stored PDF nor the form's values on screen (ADR 0035 D3).
- **AC-26** A registered talhão, employee, or product id the company doesn't have (another company's, or removed meanwhile) is refused on that field: "Escolha um talhão cadastrado.", "Este funcionário não está mais na empresa. Escolha outro ou digite o nome.", "Este produto não está mais cadastrado. Escolha outro ou digite o nome." (ADR 0035 D3).
- **AC-27** **Stale template version:** given a new version of the Ficha was deployed while Ana was filling, then the issue answers 409 `template_version_changed`, "O modelo da ficha foi atualizado. Confira a prévia e emita de novo.", the screen reloads the form keeping what carries over, and nothing is issued (ADR 0035 D10).
- **AC-28** **Always one page; overflow flagged:** given a value that doesn't fit its cell at the reference's font size (a product name of 45 wide letters, an OBS with too many lines), then the preview marks that cell in the form ("Não cabe na ficha. Encurte o texto.") and in the preview, and "Emitir ficha" stays disabled with "A ficha não cabe em uma página. Encurte os campos marcados."; the API answers 422 `form_overflow` with the fields; nothing is stored, no number taken, the PDF never spills to a second page. A registered name too long for its cell (a talhão named with 60 characters) is flagged the same way; what the user can do then depends on the ADR's Q-3 (ADR 0035 D5).
- **AC-29** A blank form (nothing filled) can be issued: it gets a number and is stored like any other (useful to hand a numbered blank sheet). "Emitir ficha" on a blank form asks "Emitir a ficha sem nenhum campo preenchido?" first.

### Blank print

- **AC-30** Given Ana with `printable_form:read`, when she clicks "Imprimir em branco", then the blank Ficha opens to print, identical to the blank reference (the ":" guides of the hours, 13 empty product rows, the signatures), with the number line as the ADR's Q-1 decides (default `Nº ____`); it is not saved, takes no number, and is not audited (ADR 0035 D6, D10).

### Issued forms: list, reprint, duplicate, immutability

- **AC-31** "Fichas emitidas" lists the company's issued Fichas, newest first, 20 per page: number, talhão, tratorista, number of products, issued at (`dd/mm/aaaa HH:MM`, Brasília), and who issued it; filtered by number, by period, and by text (talhão or tratorista, ignoring case and accents) (ADR 0035 D10).
- **AC-32** Opening an issued Ficha shows its values read-only, its number, issuer, time, and "Duplicada da Nº {n}" when it came from a duplicate, with "Reimprimir", "Baixar PDF", and "Duplicar".
- **AC-33** **Reprint serves the stored file:** the PDF downloaded or printed months later is byte-identical (same SHA-256) to the one issued, even after a new version of the template or an upgrade of the engine; it is never rendered again (adjustment 1; ADR 0035 D4). The file is named `ficha-aplicacao-0001.pdf`.
- **AC-34** **Immutable:** an issued Ficha has no edit, no delete, and no cancel, on screen or in the API; a correction is a new Ficha (usually by "Duplicar"), with its own number, and the wrong one stays listed (ADR 0035 D4). Marking a Ficha as replaced is Q-PO-5.
- **AC-35** **Duplicate:** "Duplicar" opens "Nova ficha de aplicação" filled from the source, for the newest version of the template: Tratorista, Q/Bomba, the Horários bons, the products with their doses and overrides, and OBS carry over; **Talhão, D.i, Hora início, D.f, and Hora término are cleared** (default of Q-PO-3). Nothing is saved until "Emitir ficha"; the new Ficha records which one it came from (ADR 0035 D10).
- **AC-36** **Duplicate with master data gone:** a tratorista or product of the source no longer registered (employee terminated or removed, product removed) carries over as free text with the name printed on the source, and the screen tells "{n} itens viraram texto livre porque não estão mais cadastrados."; a value the newest version no longer has is dropped and listed ("Não veio da ficha original: {campos}.").

### Permissions, audit, personal data, export, purge

- **AC-37** **Permissions:** `printable_form:read` (templates, blank print, the issued list, an issued Ficha, its PDF) and `printable_form:issue` (option lists, preview, issue, duplicate), granted on the member's screen like any other, in a "Fichas e formulários" group. The option lists answer only `{ id, label }`: a member who issues Fichas sees employees' names in the Tratorista list without `employee:read`, and nothing else of them (ADR 0035 D3, D10).
- **AC-38** **Audit:** each issue writes one change record ("Ficha de aplicação Nº 0001 emitida") with the template, version, number, and the form's id, never the values (the Tratorista's name and OBS stay out of the audit). Blank prints, previews, and reprints are not audited (ADR 0035 D11).
- **AC-39** **Personal data:** the Tratorista's name (an employee's or a typed one) and OBS are personal data (`backend/docs/gateways-and-audit.md`, personal fields); they live only in the form's values and in its stored PDF, readable only with `printable_form:read` in the company; logs never carry them; they are kept as long as the form (Q-PO-7).
- **AC-40** **Link point, not built:** nothing posts into the stock or the plantio's cost from a Ficha. The issued form keeps typed values (the talhão's id, each product's id, the dose with its unit) so a later "Lançar aplicação a partir da ficha" in `farming` can read it by id and keep the link on its side (ADR 0035 D4).
- **AC-41** **Export:** the company's data export has `formularios/fichas_emitidas.csv` (id, template, version, number, issued at, issuer id, duplicated from, values as JSON) and, with Q-PO-4 (a), each stored PDF in `formularios/fichas_emitidas/` named `ficha-aplicacao-0001.pdf` (ADR 0035 D11).
- **AC-42** **Purge:** on the company's purge, every stored PDF of the company under `printable_forms/<company_id>/` and every issued form and counter are deleted (ADR 0035 D11).

### Errors (pt-BR)

| Code | Status | Message | When |
|---|---|---|---|
| `invalid` | 422 | the field's message (AC-8 to AC-20, AC-26) | a value outside the rules, with `field` |
| `form_overflow` | 422 | A ficha não cabe em uma página. Encurte os campos marcados. | AC-28, with the fields |
| `template_version_changed` | 409 | O modelo da ficha foi atualizado. Confira a prévia e emita de novo. | AC-27 |
| `render_busy` | 503 | A prévia está ocupada. Tente de novo em instantes. | a preview waited too long (ADR 0035 D6); the screen keeps the last preview and tries again on the next change |
| `not_found` | 404 | | an unknown template, a template the company's kind doesn't see, another company's form |

## Out of scope

- A visual (drag-and-drop) template editor; templates are made by the team, one version per folder (ADR 0035 D2).
- Posting the application into the stock or the plantio's cost from a Ficha (link point only, AC-40).
- Digital or electronic signatures; marking a Ficha as returned signed ("Recebido na entrega" stays on paper).
- Other templates (POPs, cadastro de produtor, checklists, #67's contract print): each comes as its own item reusing the engine.
- The assistant (MCP) operations (the ADR's Q-5).
- Editing or canceling an issued Ficha.

## Notes for the team

- **Designer:** whether the number `Nº 0001` is printed in the blue ink (a value the system filled) or in the form's colors (part of the sheet's identity) is a layout call; the reference has no number. The overflow flag and "Alterado à mão" need states on the form's cells.
- The screen shows the L. BOMBA from the preview's computed values (ADR 0035 D6); no arithmetic is duplicated in TypeScript.
- A Ficha is not an application: a farm can print a Ficha for a talhão with no plantio in the current safra.

## Open questions

The ADR's Q-1 (number line on the blank), Q-2 (Talhão free text), Q-3 (a value too long for its cell), Q-4 (engine), and Q-5 (assistant) are asked with the ADR; they are not repeated here.

- **Q-PO-1. L. BOMBA precision.** (a) **Recommended:** exact to 0,1 ml/g, L/kg up to 3 decimals ("1,125 L"): a measuring jug is marked in ml, and 1,13 L puts 5 ml more than planned; (b) 2 decimals in the unit shown ("1,13 L", the ADR's default): shorter, rounds up to 5 ml/g per tank.
- **Q-PO-2. Products measured in units** (`Unit`, e.g. sachês, doses). (a) **Recommended:** add "un" as a fifth unit, only for those products, multiplied without conversion ("2 un × 10 alq = 20 un"); (b) leave the four units only and let the user type the dose in the OBS.
- **Q-PO-3. What "Duplicar" clears.** (a) **Recommended:** Talhão, D.i, D.f, Hora início, Hora término cleared; Tratorista, Q/Bomba, Horários bons, products, doses, overrides, OBS kept (the usual case: same mix, next talhão, same day); (b) also clear the Horários bons and the Tratorista; (c) clear only the Talhão.
- **Q-PO-4. Stored PDFs in the company's export.** (a) **Recommended:** yes, every issued Ficha's PDF, besides the CSV: the PDF is the record that went to the field, and the export is what the farm keeps when it leaves; (b) only the CSV (smaller export).
- **Q-PO-5. A corrected Ficha.** (a) **Recommended:** nothing more in this slice: the new Ficha shows "Duplicada da Nº {n}", and the wrong one stays as it is; (b) when issuing from a duplicate, an option "Substitui a Nº {n}" that marks the old one "Substituída pela Nº {m}" on the list and screen (the stored PDF never changes).
- **Q-PO-6. Who appears in the Tratorista list.** (a) **Recommended:** every current employee of the company (there is no "tratorista" role; the function is free text), with free text for anyone else; (b) only employees whose function contains "tratorista" or "operador" (fragile: free text).
- **Q-PO-7. Names on issued Fichas after the person leaves.** An issued Ficha keeps the Tratorista's name in its values and its PDF. (a) **Recommended:** kept as long as the Ficha (it is the company's record of who applied an agrochemical, the same reasoning that keeps punches when an employee's partner is purged), deleted only with the company's purge; the employee's own purge changes nothing on issued Fichas; (b) on the employee's partner purge, his name is replaced in the values by "[removido]" (the stored PDF would then disagree with the record, or would have to be deleted).
- **Q-PO-8. Starting number.** A farm may already use numbered paper pads. (a) **Recommended:** every company starts at `Nº 0001`, never set by hand (simplest, no gaps by construction); (b) the owner may set the first number once, before the first Ficha is issued.
