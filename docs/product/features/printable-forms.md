# Printable forms (formulários para imprimir): the template builder

**Status:** specified (v2, scope change of 2026-11-26), waiting for the user's approval with ADR 0035 (being revised for the builder); DBA and backend on hold · **Backlog:** #87 · **Modules:** new `printable_forms`; reads through ports from `farming` (talhões), `staff` + `party` (current employees' names), `inventory` (insumos); kernel File storage (#33) for the logos and the stored PDFs; `shared_kernel` (`typeset`, the Typst engine); `app`; `data_export`; `audit`; frontend · **Company kinds:** `Farm` and `GrainMerchant` (Q-PO-12); the system list "Talhões" only on a `Farm`

**Source:** the user's request and adjustments (`inbox/specs/ficha-aplicacao/request.md`) and the user's scope change of 2026-11-26 (relayed by the Maestro), which replaces the "standard template" scope of v1 of this spec. **Design:** ADR 0035 (`docs/adr/0035-printable-forms.md`), revised in parallel on `agent/fa-arch`; its D1 (Typst embedded), D4 (issued-form record, stored PDF), D5 (one page, overflow) and D7 (determinism) still stand; its D2 (one template = one package in the repo) is replaced by templates built by the user. **Reference files:** [`printable-forms/ficha-aplicacao-talhao-a.pdf`](printable-forms/ficha-aplicacao-talhao-a.pdf) (filled), [`printable-forms/ficha-aplicacao-tratorista.pdf`](printable-forms/ficha-aplicacao-tratorista.pdf) (blank), [`printable-forms/logo-scvc.png`](printable-forms/logo-scvc.png); measured layout `docs/adr/0035-printable-forms-reference-layout.txt`.

No module doc holds these rules yet: `printable_forms` is a new module. Its `CLAUDE.md` and topic files are written from this spec and ADR 0035 once the user approves both.

## Decided by the user (2026-11-26)

| # | Decision |
|---|---|
| D-1 | Users build their own printable forms in the system, with a block-based builder (no free-form drag-and-drop). No pre-built template in this delivery; the Ficha de Aplicação as a standard template comes later. |
| D-2 | Engine: Typst embedded in the backend (ADR Q-4 (a)). |
| D-3 | Issued forms are immutable, numbered per company + template from `Nº 0001` (never set by hand, Q-PO-8 (a)), and the reprint serves the stored PDF. |
| D-4 | The blank print shows `Nº ____` (ADR Q-1 (a)). |
| D-5 | An issued form can be duplicated as a starting point. |
| D-6 | A4, one page; issuing is blocked while a field overflows its space (ADR Q-3 (a)). |
| D-7 | Editing a published template creates a new version; issued forms pin their version. |
| D-8 | Blocks: header (company logo, title, optional subtitle); field rows on a 1–3 column grid; section titles and static notes; table with configurable columns and row count, a column may be computed as another column × a numeric header field, with unit normalization; text box with configurable height; 1–4 signature lines with label and caption. |
| D-9 | Field types: text, number, number with unit (ml, L, g, kg, un, with normalization), date, time, time range ("das HH:MM às HH:MM"), list (fixed options), system list (talhões, current employees, insumos) with optional free text. `un` is a unit (Q-PO-2 settled). |
| D-10 | Live A4 preview while editing, with a visible warning when the layout passes one page. |
| D-11 | Templates belong to a company; the permission to create/edit templates is separate from the permission to fill/issue. |
| D-12 | Acceptance test: a user recreates the reference Ficha de Aplicação with the builder only, including the L. BOMBA computed column and the three signature lines, and the issued PDF matches the reference layout. |
| D-13 | Out of scope: free-form positioning, conditional fields, formulas beyond column × header field, linking issued forms to the lançamento da aplicação, the assistant (MCP) (ADR Q-5 (b) settled: out). |
| D-14 | ADR Q-2 (Talhão registered-only) becomes a per-field option of the system list; v1's Q-PO-3 (what duplicate clears) and Q-PO-6 (who is in the employee list) become generic behavior (AC-29, AC-12). |

## Problem

- Farms and grain merchants fill paper forms by hand: the spraying sheet for the tractor operator, POPs, checklists, cadastros. Each one is a Word file someone keeps, with arithmetic done by hand (the L. BOMBA of the Ficha de Aplicação: 150 ml × 7,5 alq written as 112,5 ml instead of 1,125 L puts ten times less product in the tank) and no number to match the signed paper that comes back.
- Building each form into the system as code would make every new form a development task. The user wants the office to build its own.

## What exists in this lineage (checked 2026-11-26)

| Need | What exists | Consequence |
|---|---|---|
| Talhões | `farming` `Field` with its `Property`, `Farm` only (`backend/crates/farming/docs/fields-and-plantings.md`) | the system list "Talhões" exists only on a `Farm` |
| Employees | `staff` `Employee` (current = not terminated), name in `party`; the function is free text (`backend/crates/staff/CLAUDE.md`) | "Funcionários atuais" lists every current employee; no role filter |
| Insumos | `inventory` `Product`, `ProductCategory`, `MeasurementUnit` `Kilogram` / `Liter` / `Unit` (`backend/crates/inventory/docs/products-and-harvests.md`) | "Insumos" lists products not removed outside `Grain`, as a field application does |
| Company logo | none: no company has a logo field | where the logo comes from is Q-PO-9 |
| File storage | kernel `FileStorage` (#33): photos and PDFs, served only through the API (`backend/crates/shared_kernel/docs/file-storage.md`) | keeps the template logos and the issued PDFs |
| Personal data in the audit | every name and every free text a user types is a personal field (`backend/docs/gateways-and-audit.md`) | the audit of templates and issued forms carries no labels, texts or values (AC-41) |

## Glossary (proposed)

| Business term (pt-BR) | Code name |
|---|---|
| Modelo de formulário | `FormTemplate` |
| Versão do modelo (rascunho, publicada) | `FormTemplateVersion` (`Draft`, `Published`) |
| Arquivar o modelo | `archive` |
| Bloco | `Block` (`Header`, `FieldRow`, `SectionTitle`, `StaticNote`, `Table`, `TextBox`, `Signatures`) |
| Campo | `Field` (`Text`, `Number`, `Quantity`, `Date`, `Time`, `TimeRange`, `Choice`, `SystemList`) |
| Lista do sistema (Talhões, Funcionários atuais, Insumos) | `SystemList` (`Fields`, `CurrentEmployees`, `Inputs`) |
| Coluna calculada | `computed` column |
| Formulário emitido | `IssuedForm` |
| Emitir; reimprimir; duplicar; imprimir em branco | `issue`; reprint; duplicate; blank print |

## User stories

- **US-1** As an office user with the builder permission, I want to build a form from blocks and see the A4 page while I build it, so that the office makes its own forms without a developer.
- **US-2** As an office user, I want a table column computed from another column and a header number, with ml → L and g → kg, so that the arithmetic on the sheet is never wrong.
- **US-3** As an office user, I want fields that pick talhões, employees, or insumos from the system, with free text when I allow it, so that names are right and missing master data doesn't stop me.
- **US-4** As an office user, I want to change a published form without changing the sheets already issued, so that every issued sheet stays what was handed out.
- **US-5** As a member who fills forms, I want to fill a published form, see the page, and print it numbered, so that the signed paper can be matched later.
- **US-6** As a member who fills forms, I want to reprint the very same sheet and duplicate a sheet as a starting point, so that I don't type it again.
- **US-7** As a field worker, I want the blank form to print, so that I can fill it by hand.
- **US-8** As an owner, I want to choose who builds forms and who only fills them, so that the forms follow the company's responsibilities.
- **US-9** As an owner, I want templates and issued sheets in the company's export and gone with its purge.

## Slices

| # | Slice | Delivers |
|---|---|---|
| 1 | Schema (DBA, after approval) | templates, versions, issued forms, counters |
| 2 | Engine + generic layout (backend) | `typeset`; the page built from a template's blocks; one-page and per-field overflow; the computed column; the golden test of the Ficha recreated (AC-45) |
| 3 | Builder API, issue and read (backend) | templates, versions, publish, archive, options, preview, issue, list, reprint, duplicate, blank |
| 4 | Screens (designer, frontend) | the builder with its preview; filling, issuing, the issued list |
| 5 | Security | the whole change |

## Acceptance criteria

Texts users read are in pt-BR. Ana is a member of Fazenda Boa Vista (a `Farm`) with the builder permission; Bruno is a member who only fills forms. Limits written "(Q-PO-n)" are the recommended values of that question and change with the user's answer.

### Templates, versions, and who sees them

- **AC-1** **Create:** Ana, with `printable_form_template:manage`, opens "Fichas e formulários" › "Modelos" › "Novo modelo", types the name (required, unique among the company's templates not archived, up to 60 characters; "Já existe um modelo com este nome."), and gets a template in **Rascunho** with one Header block (title = the name). A draft is saved as she edits (with the template's `version`; two people editing the same draft: the second save gets "Este rascunho foi alterado por outra pessoa. Recarregue para ver a versão atual.").
- **AC-2** **Publish:** "Publicar" turns the draft into version 1, **Publicada**, offered to fill. Publishing is refused when the blank page passes one page ("O modelo passa de uma página. Remova blocos ou diminua linhas antes de publicar.") or a block is incomplete (a computed column without its source, a list without options, a block over its limits), each with its message on the block.
- **AC-3** **Versions (D-7):** "Editar" on a published template opens a new draft copied from the newest published version; the published version stays the one offered to fill until the new draft is published as version 2. Published versions never change. Issued forms keep their version and their stored PDF. The number sequence is per template and continues across versions (`Nº 0007` on v1 is followed by `Nº 0008` on v2). "Descartar rascunho" deletes a draft that was never published, or the new draft of a published template, never a published version.
- **AC-4** **Archive:** "Arquivar" removes a template from the list offered to fill; its issued forms stay listed, reprintable, and duplicable only into a template not archived (AC-30). "Reativar" brings it back with its numbering. A template with issued forms is never deleted; a template never published can be deleted ("Excluir modelo").
- **AC-5** **Copy a template:** with Q-PO-13 (a), "Copiar modelo" creates a new draft with the same blocks, named "{nome} (cópia)", with its own numbering from `Nº 0001`.
- **AC-6** **Company:** a template belongs to the company it was created in; another company's template or issued form answers 404. Templates and the builder are offered on `Farm` and `GrainMerchant` companies (Q-PO-12 (a)).
- **AC-7** **Permissions (D-11):** `printable_form_template:manage` (create, edit, publish, archive, copy, delete a draft, upload the logo; includes reading templates and drafts); `printable_form:issue` (fill: option lists, preview, issue, duplicate); `printable_form:read` (the published templates, blank print, the issued list, an issued form and its PDF). Owners have all. Bruno with `issue` and `read` sees "Modelos" as the list of published templates to fill, never the builder; without `read`, the menu entry is hidden and the routes answer 403. An integration key gets 403 on every route (D-13).

### The builder: blocks

The page is A4 portrait, one column of blocks from top to bottom, in the reference's metrics by default (margins, fonts DejaVu Sans, label 10,5 pt bold, caption 6,5 pt, values 11 pt, the reference's green palette, filled values in dark blue ink RGB 26, 58, 138). Ana adds a block with "Adicionar bloco", moves it with "Subir"/"Descer" (and by keyboard), duplicates or removes it. There is no free positioning (D-13).

- **AC-8** **Header** (one, always first, cannot be removed or moved): the logo on the left (Q-PO-9), the title (required, up to 60 characters) and an optional subtitle (up to 120) on the right, and the number `Nº 0001` top right, below the title and subtitle (D-3). "Sem logotipo" leaves the logo out and the title keeps its place.
- **AC-9** **Field row:** 1, 2 or 3 columns of equal width; each column holds one field or is left empty. Each field has a label (required, up to 40 characters, printed as typed, e.g. "TALHÃO:"), an optional caption printed small below the label (up to 60, e.g. "nome do talhão"), its type and the type's settings (AC-11 to AC-18), "Obrigatório para emitir" (Q-PO-14), and "Limpar ao duplicar" (AC-29). The filled value prints to the right of the label, in blue ink; empty, it prints a line to write on.
- **AC-10** **Section title** (up to 60 characters, printed bold in the green of the palette) with an optional side note printed small in italic at its right (up to 120); **static note** (fixed text, up to 300 characters, normal or small italic, aligned left). Both are printed text, never filled.
- **AC-11** **Table:** a title is a section title block above it; the table has 1 to 6 columns (Q-PO-10), each with a header label (up to 30), an optional caption under it (up to 40), a field type among the field types (text, number, number with unit, date, time, time range, list, system list), a relative width (1 to 6 parts, the page width split by the parts), and a row count of 1 to 30 (Q-PO-10). Every row is printed, the filled rows from the top, the rest empty for writing by hand.
- **AC-12** **Text box:** a box with its label inside at the top left (e.g. "OBS:"), a height of 2 to 20 lines (Q-PO-10), and a character limit (up to 1.000). Filled text prints in blue ink, wrapped inside the box.
- **AC-13** **Signature lines:** 1 to 4 lines side by side, each with a label (up to 40, e.g. "ASSINATURA DO TRATORISTA") and an optional caption (up to 60, e.g. "quem aplicou"). Never filled by the system (no digital signature, D-13). At most one signature block per template, which may sit anywhere in the order (usually last).
- **AC-14** **Limits of a template** (Q-PO-10): up to 40 fields in total (a table column counts as one field), up to 2 tables, up to 3 text boxes, up to 30 blocks. Adding beyond a limit is not offered, and the API refuses it ("O modelo pode ter no máximo {n} {campos|tabelas|caixas de texto|blocos}.").

### The builder: field types

- **AC-15** **Text:** one line, a character limit chosen by Ana (1 to 200, default 60) (Q-PO-10).
- **AC-16** **Number:** decimals 0 to 3 (default 2), an optional minimum and maximum (default greater than 0, at most 9.999.999), and an optional suffix printed after the value (up to 10 characters, e.g. "alq": "10 alq"); the suffix is a label, never converted. **Number with unit:** the units offered among ml, L, g, kg, un (at least one; the first is the default), decimals 0 to 3 (default 3), bounds as Number (default greater than 0, at most 9.999); the filler picks the unit. Families: volume (ml, L), mass (g, kg), count (un).
- **AC-17** **Date** (`dd/mm/aaaa`, any date, future included), **Time** (`HH:MM`), **Time range** ("das HH:MM às HH:MM", each side optional; "às" before "das" is accepted, a night slot crosses midnight; an empty side prints the blank line with the ":" guide, as the blank reference).
- **AC-18** **List (fixed options):** 2 to 20 options (Q-PO-10), each up to 40 characters, unique; one choice. How a list prints, filled and blank, is Q-PO-11 (default: every option with a box, the chosen one marked in blue ink).
- **AC-19** **System list:** Ana chooses the list and "Aceitar texto livre" (on or off, default on):
  - **Talhões** (only on a `Farm`): the company's talhões not removed; label the talhão's name, with the propriedade when two share a name ("A — Fazenda Boa Vista").
  - **Funcionários atuais:** every current (not terminated) employee of the company; label the person's name.
  - **Insumos:** the company's products not removed outside `Grain`; label the product's name.
  The filler searches by name ignoring case and accents (20 results, Q-PO-10); with free text on and no match, "Usar “{texto}” sem cadastro"; a typed text equal to a registered name is kept as typed, never matched silently. With free text off, only a registered item is accepted ("Escolha um item da lista."). The option list answers only `{ id, label }`: who fills a form sees employees' names without `employee:read`, and nothing else of them.
- **AC-20** **Computed column (D-8):** in a table, a column of type number or number with unit may be "Calculada" = another column of the same table (number or number with unit) × a Number field of the field rows (the "header field"). Ana picks both from lists; a computed column cannot be the source of another computed column, use a header field of another type, or reference a field of another table ("Escolha uma coluna de número e um campo de número do cabeçalho."). Its unit family follows the source column's; it offers "Permitir alterar à mão" (default on). Removing a column or field that a computed column uses is refused until the computed column changes ("Esta coluna é usada no cálculo de {coluna}.").

### The builder's preview

- **AC-21** **Live preview (D-10):** while Ana edits, the A4 page beside the builder (below, on a phone) updates about 400 ms after the last change, blank, with `Nº ____`, from the same engine that prints (preview = paper).
- **AC-22** **One-page warning:** when the blocks pass one page, the preview shows "O modelo passa de uma página." over the page, marks the first block that doesn't fit, and "Publicar" stays disabled (AC-2); the page never spills to a second page.

### Filling and issuing

- **AC-23** Bruno opens a published template ("Preencher") and sees the form built from its newest published version, with the live preview of the page (filled values in blue ink, `Nº ____`). Validation messages appear on the field: a number out of bounds "Informe um valor entre {mín} e {máx}."; too many decimals "Use no máximo {n} casas decimais."; text too long "O texto passa do limite de {n} caracteres."; a required field empty "Preencha {rótulo}."; control characters "O texto tem caracteres que não podem ser impressos."; pt-BR decimals ("1,7", "1.000", "1.000,5"; "1.7" is "Use vírgula para os decimais.").
- **AC-24** **Table rows:** empty rows are dropped before issuing and the filled rows print from the top in the order typed; a row with any value is a filled row. The same registered item twice in one system-list column: "Este item já está na tabela."; two free texts may repeat.
- **AC-25** **Issue:** "Emitir" saves the form (company, template, version, values, issuer, time), takes the template's next number, renders and stores the PDF, and offers "Imprimir" and "Baixar PDF". A system-list id the company doesn't have (another company's, removed, an employee terminated meanwhile) is refused on that field: with free text on, "Este item não está mais cadastrado. Escolha outro ou digite o nome."; off, "Escolha um item da lista.". The names printed are those of the moment and never change afterwards.
- **AC-26** **Numbering (D-3):** `Nº 0001`, 4 digits with leading zeros, more from 10.000 on (`Nº 10000`); per company and template; another template and another company have their own; a new version continues the template's. No gaps: an issue refused (invalid, overflow, storage failure, stale version) takes no number; two issues at the same moment get consecutive numbers; a double click issues one form.
- **AC-27** **Overflow (D-6):** a value that doesn't fit its space at the printed font size (a long name in a narrow column, too many lines in a text box) marks that field on the form and in the preview ("Não cabe na ficha. Encurte o texto."), and "Emitir" stays disabled with "O formulário não cabe em uma página. Encurte os campos marcados."; the API answers 422 `form_overflow` with the fields; nothing is stored, no number taken. A registered name too long for its column is flagged the same way: Bruno uses free text (when allowed) or Ana widens the column in a new version.
- **AC-28** **Stale version:** a version published while Bruno was filling makes the issue answer 409 `template_version_changed`, "O modelo foi atualizado. Confira a prévia e emita de novo."; the screen reloads the form keeping the values that still fit, and nothing is issued.

### Duplicate, reprint, blank print, the issued list

- **AC-29** **Duplicate (D-5):** "Duplicar" on an issued form opens the form of its template's newest published version, filled from the source, except the fields with "Limpar ao duplicar" (the builder's default: on for Date and Time, off for every other type; Ana changes it per field) and the table's columns marked the same way. A system-list value no longer registered carries over as free text when the field allows it, otherwise it is cleared, and the screen tells "{n} itens não estão mais cadastrados: {campos}."; a field the newest version no longer has is dropped ("Não veio do formulário original: {campos}."). Nothing is saved until "Emitir"; the new form shows "Duplicado da Nº {n}".
- **AC-30** A duplicate of a form whose template is archived is refused ("Este modelo está arquivado. Reative-o para preencher ou duplicar.").
- **AC-31** **Reprint:** "Reimprimir" and "Baixar PDF" serve the stored PDF, byte-identical (same SHA-256) to the issued one, after any new version of the template or upgrade of the engine; never rendered again. File name `{nome-do-modelo}-0001.pdf` (lowercase, accents and spaces removed: `ficha-de-aplicacao-0001.pdf`).
- **AC-32** **Immutable:** an issued form has no edit, delete or cancel; a correction is a new form, and the wrong one stays listed (marking it replaced is Q-PO-5).
- **AC-33** **Blank print (D-4):** "Imprimir em branco" on a published template prints its newest version blank, with `Nº ____`, every field as a line to write on, every table row empty; not saved, no number, not audited. A draft's blank print is the builder's preview (AC-21).
- **AC-34** **Issued list:** "Formulários emitidos" lists the company's issued forms newest first, 20 per page: template, number, issued at (`dd/mm/aaaa HH:MM`, Brasília), issuer; filtered by template, number, period, and text (any filled text or name, ignoring case and accents). Opening one shows its values read-only, its version, and "Reimprimir", "Baixar PDF", "Duplicar".

### Computed values and units (normative vectors)

- **AC-35** **The computation** (server-side, at preview and again at issue; a value from the client is ignored):
  1. either the source cell or the header field empty → the computed cell is empty and prints blank (the filler writes it);
  2. a unit column: convert the source to its family's base (ml; g; un): L × 1.000, kg × 1.000;
  3. multiply by the header field, exactly;
  4. round half up (Q-PO-1 (a)): ml and g to 0,1; un and a plain number to 3 decimals;
  5. a volume or mass result of 1.000 ml or g or more after rounding is shown in L or kg, rounded half up to 3 decimals ("1.234,5 ml" → "1,235 L"); below, in ml or g; un is never converted;
  6. no trailing zeros, decimal comma, thousands with a dot;
  7. a result that rounds to 0 is refused on the row: "O valor calculado fica menor que o mínimo. Confira {coluna} e {campo}.".
- **AC-36** **Override:** with "Permitir alterar à mão", the filler may type the computed cell (bounds and decimals of the source column; a unit of the same family, any unit of the column when the source is empty: "Use a mesma medida de {coluna} ({unidades})."); it prints as typed, formatted by step 6 but not normalized ("1.500 ml" stays "1.500 ml"); the screen marks it "Alterado à mão" with "Voltar ao cálculo"; the paper shows no mark. Changing the header field recomputes every cell not overridden.
- **AC-37** **Vectors** (L. ALQ = source column, Q/Bomba = header field; both suites use them):

| Source | Header | Computed | Case |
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
| 150 ml | 7,5 | 1,125 L | exact to the ml (Q-PO-1 (b): 1,13 L) |
| 123,45 ml | 10 | 1,235 L | 1.234,5 ml → 3 decimals of L |
| 33,3 ml | 3 | 99,9 ml | one decimal of ml |
| 12,345 ml | 2 | 24,7 ml | rounded half up to 0,1 ml (24,69) |
| 99,996 ml | 10 | 1 L | 999,96 → 1.000,0 ml, so L |
| 999 ml | 1 | 999 ml | the edge below L |
| 1.000 ml | 1 | 1 L | the edge |
| 2,5 kg | 999,99 | 2.499,975 kg | thousands with a dot |
| 2 un | 10 | 20 un | count, never converted |
| 1.500 un | 2 | 3.000 un | count stays un above 1.000 |
| 0,5 (number) | 3 | 1,5 | plain number, no unit |
| 0,001 ml | 0,01 | (refused) | rounds to 0 |
| 100 ml | (empty) | (empty) | no header value |
| (empty) | 10 | (empty) | no source value |

- **AC-38** **Mixed units:** each row is independent (Disperse 100 ml → 1 L, Ubifol 600 g → 6 kg, a sachê 2 un → 20 un in the same table). The unit of a number-with-unit cell is never narrowed by another column of the row (an insumo measured in liters typed as "600 g" is accepted: no conditional fields, D-13).

### Logos, personal data, audit, export, purge

- **AC-39** **Logo** (with Q-PO-9 (a)): uploaded in the Header block, PNG or JPEG, up to 1 MB, through the file storage; printed within the reference logo's box keeping its proportions; part of the version (a new logo is a new version; an issued PDF keeps the logo it was printed with).
- **AC-40** **Personal data:** a name chosen from "Funcionários atuais", any free text typed in a system list, a text field or a text box are personal data (`backend/docs/gateways-and-audit.md`); they live only in the issued form's values and its stored PDF, readable with `printable_form:read` in the company; logs never carry them; retention per Q-PO-7.
- **AC-41** **Audit:** create, publish (with version), archive, reactivate, copy, delete a draft, and each issue ("{modelo} Nº 0001 emitido") write one change record with ids, name, version and number, never the blocks' texts nor the values. Draft saves, previews, blank prints and reprints are not audited.
- **AC-42** **Export:** the company's export has `formularios/modelos/` (each version's definition as JSON, with its logo) and `formularios/emitidos.csv` (id, template, version, number, issued at, issuer id, duplicated from, values as JSON), and with Q-PO-4 (a) each issued PDF in `formularios/emitidos/`.
- **AC-43** **Purge:** the company's purge deletes its templates, versions, logos, issued forms, counters, and stored PDFs.
- **AC-44** **Link point, not built:** issued forms keep typed values (system-list ids, numbers, units) so a later feature can read a form by id; nothing posts into the stock or a plantio from a form (D-13).

### Acceptance test: the Ficha de Aplicação recreated (D-12)

- **AC-45** Given Ana in Fazenda Boa Vista, using only the builder, builds "Ficha de Aplicação":
  1. Header: logo `logo-scvc.png`, title "FICHA DE APLICAÇÃO", subtitle "Preencher no campo · entregar no escritório ao terminar o talhão";
  2. field row, 1 column: "TALHÃO:" / "nome do talhão", system list Talhões, free text off, "Limpar ao duplicar" on;
  3. field row, 2 columns: "TRATORISTA:" / "nome de quem aplicou", system list Funcionários atuais, free text on; "Q/BOMBA:" / "alqueires por bomba", Number, 2 decimals, greater than 0, at most 999,99, suffix "alq";
  4. field row, 2 columns: "D.i:" / "data de início", Date; "HORA INÍCIO:" / "hora que começou a aplicar", Time;
  5. field row, 2 columns: "D.f:" / "data de fim", Date; "HORA TÉRMINO:" / "hora que terminou", Time;
  6. section title "HORÁRIOS BONS PARA APLICAR" with side note "Ideal: temp. abaixo de 30 °C · umidade acima de 55% · vento de 3 a 10 km/h";
  7. field row, 3 columns: "MANHÃ:", "TARDE:", "NOITE:", Time range each;
  8. section title "PRODUTOS";
  9. table, 13 rows: "PRODUTO" (system list Insumos, free text on, width 4); "L. ALQ" / "dose por alqueire" (number with unit ml, L, g, kg, un, width 1); "L. BOMBA" / "quanto vai na bomba" (number with unit, computed = L. ALQ × Q/BOMBA, alterável à mão, width 1);
  10. static note, small italic: "Exemplo: Off Road 6 L/alq × 10 alq por bomba = 60 L na bomba.";
  11. text box "OBS:", the height of the reference box;
  12. signature lines: "ASSINATURA DO TRATORISTA" / "quem aplicou"; "ASSINATURA DE QUEM FEZ A FOLHA" / "quem preencheu produtos e doses"; "RECEBIDO NA ENTREGA" / "assinatura e data".

  When she publishes it and Bruno fills the reference values (Talhão A; Jeferson; 10 alq; Manhã 06:00–10:00; Tarde 15:00–19:00; Noite empty; Disperse 100 ml, Ubifol Zn + Multimicros 600 g, Galil 1 L, Match 500 ml, Miravis Pro 1,7 L, Abamectina 200 ml, Aureo 400 ml) and issues it, then: the L. BOMBA column shows 1 L, 6 kg, 10 L, 5 L, 17 L, 2 L, 4 L; the PDF is one A4 page with the reference's texts, fonts, sizes and colors, the filled values in blue ink, `Nº 0001` top right below the title, and every text run of the reference within ±2 pt of its position (Q-PO-15); its blank print matches the blank reference the same way, with `Nº ____`. The rendered pages are approved once by the user side by side with the references and kept as the golden test.

### Errors (pt-BR)

| Code | Status | Message | When |
|---|---|---|---|
| `invalid` | 422 | the field's or block's message (AC-1 to AC-38) | a value or a block outside the rules, with `field` |
| `template_overflow` | 422 | O modelo passa de uma página. Remova blocos ou diminua linhas antes de publicar. | AC-2, AC-22 |
| `form_overflow` | 422 | O formulário não cabe em uma página. Encurte os campos marcados. | AC-27, with the fields |
| `template_version_changed` | 409 | O modelo foi atualizado. Confira a prévia e emita de novo. | AC-28 |
| `template_archived` | 422 | Este modelo está arquivado. Reative-o para preencher ou duplicar. | issue or duplicate on an archived template |
| `template_name_in_use` | 409 | Já existe um modelo com este nome. | AC-1 |
| `conflict` | 409 | Este rascunho foi alterado por outra pessoa. Recarregue para ver a versão atual. | AC-1, concurrent draft saves |
| `render_busy` | 503 | A prévia está ocupada. Tente de novo em instantes. | a preview waited too long; the screen keeps the last preview |
| `not_found` | 404 | | another company's template or form; the list "Talhões" on a `GrainMerchant` |

## Out of scope (D-13)

- Free-form drag-and-drop positioning; landscape or other paper sizes; more than one page.
- Conditional fields (a field shown or narrowed by another's value), formulas other than column × header field, chained computations.
- Pre-built standard templates (the Ficha as a standard template comes later).
- Linking issued forms to the lançamento da aplicação, posting into stock or cost.
- Digital signatures; marking a sheet as returned signed.
- The assistant (MCP).
- Editing or canceling an issued form.

## Notes for the team

- The architect's revision replaces ADR 0035 D2 (a template as a repo package) with a stored template definition (blocks as JSON, per version), still with no table per template; the computed function stays a named function, not an expression.
- The layout's default metrics are the reference's, so AC-45 tests the generic layout, not a special case.
- Designer: the builder (block list + properties + preview), the filling screen with its preview, the overflow and "Alterado à mão" states, the archived state, the issued list.

## Open questions

Decided and not repeated: ADR Q-1 to Q-5, v1's Q-PO-2, Q-PO-3, Q-PO-6, Q-PO-8 (see Decided by the user).

- **Q-PO-1. Precision of computed values.** (a) **Recommended:** ml and g to 0,1, L and kg to 3 decimals ("1.234,5 ml" → "1,235 L"; 150 ml × 7,5 → "1,125 L"), un and plain numbers to 3 decimals: a jug is marked in ml, and 1,13 L puts 5 ml more per tank; (b) 2 decimals in the unit shown ("1,13 L", "24,69 ml").
- **Q-PO-4. Issued PDFs in the company's export.** (a) **Recommended:** yes, beside the CSV and the template definitions: the PDF is the sheet that went to the field; (b) only the CSV.
- **Q-PO-5. A corrected form.** (a) **Recommended:** nothing more now; the new form shows "Duplicado da Nº {n}" and the wrong one stays as it is; (b) when issuing a duplicate, "Substitui a Nº {n}", which marks the old one "Substituído pela Nº {m}" in the list (the stored PDF never changes).
- **Q-PO-7. Names and free text on immutable forms (LGPD), for any "Funcionários atuais" field and any free text.** (a) **Recommended:** kept as long as the form (the company's record of who did what), deleted only with the company's purge; an employee's own purge changes nothing on issued forms (as `staff` keeps punches); (b) on the employee's partner purge, his name in the values becomes "[removido]" (the stored PDF would no longer match its record, or would be deleted).
- **Q-PO-9. Where the logo comes from.** No company has a logo today. (a) **Recommended:** uploaded in each template's Header (PNG/JPEG up to 1 MB), kept with the version: no change to company data, each form may carry a different logo; (b) one company logo in the company's settings (a new `party` field and screen), used by every template, and a change of logo reaches only forms issued afterwards.
- **Q-PO-10. Limits.** **Recommended** (each fits one A4 page at the reference's sizes and keeps the builder simple): per template up to 40 fields, 30 blocks, 2 tables, 3 text boxes, 1 signature block (1–4 lines); field rows of 1–3 columns (decided); per table 1–6 columns and 1–30 rows; text field 1–200 characters (default 60); text box 2–20 lines and up to 1.000 characters; list 2–20 options of up to 40 characters; labels 40, captions 60, column headers 30, column captions 40, title 60, subtitle 120, section title 60, side note 120, static note 300, template name 60, number suffix 10; Number up to 3 decimals, default bounds greater than 0 and up to 9.999.999 (number with unit up to 9.999); 20 results per system-list search. Any of them may be raised later without breaking issued forms.
- **Q-PO-11. How a fixed list prints.** (a) **Recommended:** every option printed with a box, the chosen one marked with an X in blue ink, so the blank print can be filled by hand and the filled and blank layouts are the same; (b) only the chosen option is printed (blank: a line), shorter but the blank print doesn't show the choices.
- **Q-PO-12. Company kinds.** (a) **Recommended:** the builder on farms and grain merchants (POPs and checklists exist in a cerealista), with "Talhões" only on farms; (b) farms only for now.
- **Q-PO-13. Copy a template.** (a) **Recommended:** "Copiar modelo" as a starting point for a new template (own name and numbering), cheap and saves rebuilding similar forms; (b) not now.
- **Q-PO-14. Required fields.** (a) **Recommended:** a per-field "Obrigatório para emitir", default off (a blank form is a valid form), so a template can demand e.g. the talhão; (b) every field optional, no option.
- **Q-PO-15. How close "matches the reference layout" must be for the recreated Ficha.** (a) **Recommended:** the same texts, fonts, sizes and colors, every text run within ±2 pt of its reference position, approved by the user once side by side (the generic grid can't reproduce ReportLab's exact positions without making the builder a positioning tool); (b) ±1 pt, as v1's fixed template (forces the generic layout to the reference's exact coordinates; may need per-block spacing settings); (c) visual approval only, no measured tolerance.
