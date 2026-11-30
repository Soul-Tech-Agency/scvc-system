# Printable forms (formulários para imprimir): the template builder

**Status:** specified (v5: the user's answers of 2026-11-26 morning and afternoon folded in, and the user-visible items of ADR 0035 revision 5's reviews); U-a, U-b, U-c decided by the user (2026-11-26 evening, D-33 to D-35); ADR 0035 revision 7's "For the PO" items folded; no open question; **ready for the user's approval** together with ADR 0035 revision 7 (`agent/fa-arch` @ b24fe489); DBA and backend on hold · **Backlog:** #87 · **Modules:** new `printable_forms`; reads through ports from `farming` (talhões), `staff` + `party` (current employees' names), `inventory` (insumos); `party` (the company logo, D-23, ADR 0035 D14; changed by the owner or `company:update`, D-27); kernel File storage (#33) for the logos and the stored PDFs; `shared_kernel` (`typeset`, the Typst engine); `app`; `data_export`; `audit`; frontend · **Company kinds:** `Farm` and `GrainMerchant` (D-20); the system list "Talhões" only on a `Farm`

**Source:** the user's request and adjustments (`inbox/specs/ficha-aplicacao/request.md`), the user's scope change of 2026-11-26 (relayed by the Maestro), which replaces the "standard template" scope of v1 of this spec, the user's answers of 2026-11-26 (~12:45 CET) to v2's questions, the user's answers of 2026-11-26 (afternoon) to v3's Q-PO-16 to Q-PO-19 and ADR Q-A3, Q-A4, and the user's answers of 2026-11-26 (evening) to U-a, U-b, U-c. **Design:** ADR 0035 (`docs/adr/0035-printable-forms.md`), revision 7 (its "For the PO" items of revisions 5 and 7 are folded here); its D1 (Typst embedded), D2 (template definition as JSON per version), D3 (one generic renderer, layout revisions), D5 (issued-form record, stored PDF), D7 (one page, overflow) and D9 (determinism). **Reference files:** [`printable-forms/ficha-aplicacao-talhao-a.pdf`](printable-forms/ficha-aplicacao-talhao-a.pdf) (filled), [`printable-forms/ficha-aplicacao-tratorista.pdf`](printable-forms/ficha-aplicacao-tratorista.pdf) (blank), [`printable-forms/logo-scvc.png`](printable-forms/logo-scvc.png); measured layout `docs/adr/0035-printable-forms-reference-layout.txt`.

No module doc holds these rules yet: `printable_forms` is a new module. Its `CLAUDE.md` and topic files are written from this spec and ADR 0035 once the user approves both; the company logo's rules go into `party`'s `docs/companies-and-members.md` (ADR 0035 D14 places the logo in `party`) in the same change (see "Note for the `party` doc owner" below).

## Decided by the user (2026-11-26, morning D-1 to D-26, afternoon D-27 to D-32, evening D-33 to D-35)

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
| D-12 | Acceptance test: a user recreates the reference Ficha de Aplicação with the builder only, including the L. BOMBA computed column and the three signature lines, and the issued PDF matches the reference layout (tolerance D-24). |
| D-13 | Out of scope: free-form positioning, conditional fields, formulas beyond column × header field, linking issued forms to the lançamento da aplicação, the assistant (MCP) (ADR Q-5 (b) settled: out). |
| D-14 | ADR Q-2 (Talhão registered-only) becomes a per-field option of the system list; v1's Q-PO-3 (what duplicate clears) and Q-PO-6 (who is in the employee list) become generic behavior (AC-29, AC-19). |
| D-15 | Precision of computed values (Q-PO-1 (a)): ml and g to 0,1; L and kg to 3 decimals; un and plain numbers to 3 decimals (AC-35, AC-37). Rejected: 2 decimals in the unit shown. |
| D-16 | Issued PDFs go into the company's export, beside the CSV and the template definitions (Q-PO-4 (a), AC-42). Rejected: only the CSV. |
| D-17 | A corrected form (Q-PO-5 (a)): nothing more now; the new form shows "Duplicado da Nº {n}", the wrong one stays as it is (AC-29, AC-32). Rejected: "Substitui a Nº {n}" marking the old one replaced. |
| D-18 | Names and free text on issued forms (LGPD, Q-PO-7 (a)): kept as long as the form, deleted only with the company's purge; an employee's own purge changes nothing on issued forms (AC-40). Rejected: "[removido]" on the employee's partner purge. |
| D-19 | Limits (Q-PO-10): the recommended values (AC-14 and the field and block ACs) are approved as **initial** values, adjustable later without a new ADR. |
| D-20 | Company kinds (Q-PO-12 (a)): the builder on farms and grain merchants, "Talhões" only on farms (AC-6, AC-19). Rejected: farms only. |
| D-21 | Fixed lists print every option with a box, the chosen one marked with an X in blue ink (Q-PO-11 (a), AC-18). Rejected: only the chosen option printed. |
| D-22 | "Copiar modelo" (Q-PO-13 (a), AC-5) and a per-field "Obrigatório para emitir", default off (Q-PO-14 (a), AC-9). |
| D-23 | **Logo (Q-PO-9, changed from v2's options):** one company default logo, in the company's settings, optionally overridden per template: the template's header uses the company logo or uploads its own (AC-39, AC-46, AC-47). Rejected: logo only per template (v2's (a)); logo only per company (v2's (b)). |
| D-24 | "Matches the reference layout" (Q-PO-15 (a)): the same texts, fonts, sizes and colors, every text run within ±2 pt of its reference position, approved by the user once side by side (AC-45). Rejected: ±1 pt; visual approval only. |
| D-25 | Standard templates, later (ADR Q-A1 (a) as a design rule): a standard template is a definition shipped by the system that a company **copies** into its own templates; no standard template in this delivery. Rejected: shared live templates owned by the system. |
| D-26 | Renderer fixes (ADR Q-A2 (a)): a published version keeps rendering with the layout metrics it was validated with; a metric change applies only to versions published afterwards (AC-3). Rejected: one current layout for every version. |
| D-27 | **Who changes the company logo (Q-PO-16 = ADR Q-A3 (a)):** the owner or a member with `company:update` sets, changes and removes it; `company:update`'s rule widens from "only the name" to "the name and the logo" (AC-7, AC-46). Every member sees it printed. Rejected: a new permission `company_logo:update`; owner only; (spec's Q-PO-16 (c)) `printable_form_template:manage`. |
| D-28 | **"Sem logotipo" kept (Q-PO-17 (a)):** the header offers three choices: "Logotipo da companhia", "Logotipo próprio do modelo", "Sem logotipo" (AC-8, AC-39). Rejected: only the first two. |
| D-29 | **Fixed list too wide in a field row (Q-PO-18):** the options print on one line in the cell; a list whose options don't fit is refused at publish on its block; every field row keeps the grid's height (AC-18). Rejected: the options wrap and the row grows. |
| D-30 | **Fixed list too wide in a table column (ADR Q-A4 (a)):** the same, on that column, with "As opções não cabem na largura da coluna. Use menos opções, textos mais curtos ou uma coluna mais larga." (AC-18). Rejected: print only the chosen option in table columns. |
| D-31 | **Required table column (Q-PO-19 (a)):** a required column must be filled in every filled row; the table may be issued empty (AC-49). Rejected: a table option "Pelo menos uma linha"; no "Obrigatório" on table columns. |
| D-32 | **Company logo change (derived rule, confirmed):** with "Logotipo da companhia", a later change or removal of the company logo reaches the builder's and fill previews, every later issue and the blank print, with no new template version; issued PDFs never change (AC-31, AC-47). |
| D-33 | **Discarding the only draft (U-a (a)):** "Descartar rascunho" on a template never published is refused with "Este modelo ainda não foi publicado. Para descartá-lo, use Excluir modelo." (AC-3). Rejected: discarding it deletes the template. |
| D-34 | **Rename (U-b (a)):** "Renomear modelo" with `printable_form_template:manage`, AC-1's name rules (characters included, D-36), not part of a version (issued forms and their PDFs keep the name they were printed with), audited; offered when "Reativar" hits a name conflict (AC-4, AC-50). Rejected: a new name asked only on reactivate; names fixed. |
| D-35 | **Template logos (U-c (a)):** the cap of 50 template logos per company is kept for this delivery, counting every upload for the company's life, with a picker of the logos already sent (AC-39). Rejected: "Excluir logotipo" for a logo no published version uses. |
| D-36 | **Template name characters (Q-D7, 2026-11-27):** a template's name follows AC-23's character rule on create, copy and rename; a name the forms' fonts can't print, or with a control, format or separator character, is refused with 422 `invalid` on `field: name`, "O texto tem caracteres que não podem ser impressos.". Rejected: no character rule on the name. |

## Problem

- Farms and grain merchants fill paper forms by hand: the spraying sheet for the tractor operator, POPs, checklists, cadastros. Each one is a Word file someone keeps, with arithmetic done by hand (the L. BOMBA of the Ficha de Aplicação: 150 ml × 7,5 alq written as 112,5 ml instead of 1,125 L puts ten times less product in the tank) and no number to match the signed paper that comes back.
- Building each form into the system as code would make every new form a development task. The user wants the office to build its own.

## What exists in this lineage (checked 2026-11-26)

| Need | What exists | Consequence |
|---|---|---|
| Talhões | `farming` `Field` with its `Property`, `Farm` only (`backend/crates/farming/docs/fields-and-plantings.md`) | the system list "Talhões" exists only on a `Farm` |
| Employees | `staff` `Employee` (current = not terminated), name in `party`; the function is free text (`backend/crates/staff/CLAUDE.md`) | "Funcionários atuais" lists every current employee; no role filter |
| Employee's purge | `party` partner purge publishes `PartnerPurged`; `staff` keeps the dates, punches and closings (`backend/crates/staff/docs/integration.md`) | D-18 follows the same line: issued forms keep the names |
| Insumos | `inventory` `Product`, `ProductCategory`, `MeasurementUnit` `Kilogram` / `Liter` / `Unit` (`backend/crates/inventory/docs/products-and-harvests.md`) | "Insumos" lists products not removed outside `Grain`, as a field application does |
| Company logo | none. `party`'s company update is "owner or `company:update`; only the name can change" (`backend/crates/party/docs/companies-and-members.md`) | D-23 adds a company setting that doesn't exist (in `party`, ADR 0035 D14); D-27 widens `company:update` to the logo |
| File storage | kernel `FileStorage` (#33): photos and PDFs, served only through the API (`backend/crates/shared_kernel/docs/file-storage.md`) | keeps the logos and the issued PDFs |
| Personal data in the audit | every name and every free text a user types is a personal field (`backend/docs/gateways-and-audit.md`) | the audit of templates and issued forms carries no labels, texts or values (AC-41) |

## Glossary (proposed)

| Business term (pt-BR) | Code name |
|---|---|
| Modelo de formulário | `FormTemplate` |
| Versão do modelo (rascunho, publicada) | `FormTemplateVersion` (`Draft`, `Published`) |
| Arquivar o modelo | `archive` |
| Copiar modelo | `copy` |
| Bloco | `Block` (`Header`, `FieldRow`, `SectionTitle`, `StaticNote`, `Table`, `TextBox`, `Signatures`) |
| Campo | `Field` (`Text`, `Number`, `Quantity`, `Date`, `Time`, `TimeRange`, `Choice`, `SystemList`) |
| Obrigatório para emitir | `required` |
| Lista do sistema (Talhões, Funcionários atuais, Insumos) | `SystemList` (`Fields`, `CurrentEmployees`, `Inputs`) |
| Coluna calculada | `computed` column |
| Logotipo da companhia; logotipo próprio do modelo | company logo; template logo |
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
- **US-10** As an owner, I want to set the company's logo once and have every form use it, with a different logo on a form when I need one, so that I don't upload it in every template.

## Slices

| # | Slice | Delivers |
|---|---|---|
| 1 | Schema (DBA, after approval) | templates, versions, issued forms, counters, template logos; the company logo where the architect places it |
| 2 | Engine + generic layout (backend) | `typeset`; the page built from a template's blocks; one-page and per-field overflow; the computed column; the golden test of the Ficha recreated (AC-45) |
| 3 | Builder API, issue and read (backend) | templates, versions, publish, archive, copy, options, preview, issue, list, reprint, duplicate, blank; the company logo setting in `party` (D-27; ADR 0035 slice 3a) |
| 4 | Screens (designer, frontend) | the builder with its preview; filling, issuing, the issued list; the company logo in the company's settings |
| 5 | Security | the whole change |

## Acceptance criteria

Texts users read are in pt-BR. Ana is a member of Fazenda Boa Vista (a `Farm`) with the builder permission; Bruno is a member who only fills forms. The limits below are the user's initial values (D-19): changing one later is a configuration of the code, not a new ADR, and never breaks a published version or an issued form.

### Templates, versions, and who sees them

- **AC-1** **Create:** Ana, with `printable_form_template:manage`, opens "Fichas e formulários" › "Modelos" › "Novo modelo", types the name (required, unique among the company's templates not archived, up to 60 characters; "Já existe um modelo com este nome."; no character AC-23 refuses, else "O texto tem caracteres que não podem ser impressos." (D-36)), and gets a template in **Rascunho** with one Header block (title = the name, logo = "Logotipo da companhia", AC-39). A draft is saved as she edits (with the template's `version`; two people editing the same draft: the second save gets "Este rascunho foi alterado por outra pessoa. Recarregue para ver a versão atual.").
- **AC-2** **Publish:** "Publicar" turns the draft into version 1, **Publicada**, offered to fill. Publishing is refused when the blank page passes one page ("O modelo passa de uma página. Remova blocos ou diminua linhas antes de publicar.") or a block is incomplete (a computed column without its source, a list without options, a list whose options don't fit on one line (AC-18), a block over its limits), each with its message on the block; every refusal is answered at once, under the general message "O modelo tem blocos incompletos.".
- **AC-3** **Versions (D-7, D-26):** "Editar" on a published template opens a new draft copied from the newest published version; the published version stays the one offered to fill until the new draft is published as version 2. Published versions never change, and each keeps rendering (fill preview, issue, blank print) with the layout metrics it was published with: a later fix to the layout reaches only versions published after it. Issued forms keep their version and their stored PDF. The number sequence is per template and continues across versions (`Nº 0007` on v1 is followed by `Nº 0008` on v2). "Descartar rascunho" deletes the new draft of a published template, never a published version. On a template never published (its draft is its only version) it is refused with "Este modelo ainda não foi publicado. Para descartá-lo, use Excluir modelo." (D-33) and nothing changes; "Excluir modelo" (AC-4) removes such a template.
- **AC-4** **Archive:** "Arquivar" removes a template from the list offered to fill; its issued forms stay listed, reprintable, and duplicable only into a template not archived (AC-30). "Reativar" brings it back with its numbering; when another template not archived took its name meanwhile, reactivating is refused with "Já existe um modelo com este nome." and the screen offers "Renomear modelo" for this template or for the active one that holds the name (AC-50, D-34); after the rename, "Reativar" succeeds. A template with issued forms is never deleted; a template never published can be deleted ("Excluir modelo").
- **AC-5** **Copy a template (D-22):** "Copiar modelo" creates a new template in Rascunho with the same blocks as the newest published version (or the draft, when never published), with its own numbering from `Nº 0001`; the source template and its issued forms don't change. The name is proposed as "{nome} (cópia)" and Ana may change it before confirming; it follows AC-1's name rules (characters included, D-36). When the proposed name is taken or passes 60 characters, the copy is not made and Ana is asked for another name ("Já existe um modelo com este nome." or "O nome pode ter no máximo 60 caracteres."). The header keeps its logo choice (AC-39).
- **AC-6** **Company (D-20):** a template belongs to the company it was created in; another company's template or issued form answers 404. Templates and the builder are offered on `Farm` and `GrainMerchant` companies; on a `GrainMerchant` the system list "Talhões" is not offered (AC-19).
- **AC-7** **Permissions (D-11):** `printable_form_template:manage` (create, edit, rename, publish, archive, copy, delete a draft, upload a template's own logo; includes reading templates and drafts); `printable_form:issue` (fill: option lists, preview, issue, duplicate); `printable_form:read` (the published templates, blank print, the issued list, an issued form and its PDF). Owners have all. Bruno with `issue` and `read` sees "Modelos" as the list of published templates to fill, never the builder; without `read`, the menu entry is hidden and the routes answer 403. An integration key gets 403 on every route (D-13). **The company logo (D-27):** the owner or a member with `company:update` sets, changes and removes it (`company:update` now covers "the name and the logo"); `printable_form_template:manage` does not change it; every member sees it, with no extra permission; an integration key gets 403 on its writes (AC-46).
- **AC-50** **Rename (D-34):** Ana, with `printable_form_template:manage`, uses "Renomear modelo" on a template (draft, published or archived) and types the new name under AC-1's rules (characters included, D-36) (required, up to 60 characters, unique among the company's templates not archived, the template's own current name excepted; "Já existe um modelo com este nome."; an archived template's new name is checked against the active ones when it is reactivated, AC-4). API: `PATCH /printable-forms/templates/{id}` `{ name }` (ADR 0035 D12). The name is the template's, not part of a version: no new version is created, the draft and the published versions don't change, the header's title (AC-8, the text printed on the page) stays as it is, and every issued form's stored PDF stays byte-identical (AC-31). Each issued form keeps the template's name at the moment it was issued: the issued list (AC-34), its details, the download file name (AC-31), the CSV and each PDF's file name in the export (AC-42) use that kept name, so after a rename the forms issued earlier keep the old name and those issued afterwards carry the new one. The templates list, the filling screen and the template's export folder (AC-42) show the current name. A rename is audited with the old and the new name (AC-41). Given "Ficha de Aplicação" archived and another active template named "Ficha de Aplicação", when Ana clicks "Reativar", then it is refused (AC-4) and the screen offers "Renomear modelo"; after she renames it "Ficha de Aplicação (antiga)", "Reativar" succeeds.

### The builder: blocks

The page is A4 portrait, one column of blocks from top to bottom, in the reference's metrics by default (margins, fonts DejaVu Sans, label 10,5 pt bold, caption 6,5 pt, values 11 pt, the reference's green palette, filled values in dark blue ink RGB 26, 58, 138). Ana adds a block with "Adicionar bloco", moves it with "Subir"/"Descer" (and by keyboard), duplicates or removes it. There is no free positioning (D-13).

- **AC-8** **Header** (one, always first, cannot be removed or moved): the logo on the left, one of three choices (D-23, D-28, AC-39): "Logotipo da companhia" (the default), "Logotipo próprio do modelo", "Sem logotipo"; the title (required, up to 60 characters) and an optional subtitle (up to 120) on the right, and the number `Nº 0001` top right, below the title and subtitle (D-3). With no logo ("Sem logotipo", or the company has none), the logo's space stays empty and the title keeps its place.
- **AC-9** **Field row:** 1, 2 or 3 columns of equal width; each column holds one field or is left empty. Each field has a label (required, up to 40 characters, printed as typed, e.g. "TALHÃO:"), an optional caption printed small below the label (up to 60, e.g. "nome do talhão"), its type and the type's settings (AC-15 to AC-20), "Obrigatório para emitir" (D-22, default off), and "Limpar ao duplicar" (AC-29). The filled value prints to the right of the label, in blue ink; empty, it prints a line to write on.
- **AC-10** **Section title** (up to 60 characters, printed bold in the green of the palette) with an optional side note printed small in italic at its right (up to 120); **static note** (fixed text, up to 300 characters, normal or small italic, aligned left). Both are printed text, never filled.
- **AC-11** **Table:** a title is a section title block above it; the table has 1 to 6 columns, each with a header label (up to 30), an optional caption under it (up to 40), a field type among the field types (text, number, number with unit, date, time, time range, list, system list), a relative width (1 to 6 parts, the page width split by the parts), "Limpar ao duplicar" (AC-29), "Obrigatório para emitir" (default off, AC-49), and a row count of 1 to 30. Every row is printed, the filled rows from the top, the rest empty for writing by hand.
- **AC-12** **Text box:** a box with its label inside at the top left (e.g. "OBS:"), a height of 2 to 20 lines, and a character limit (up to 1.000). Filled text prints in blue ink, wrapped inside the box. A text box is the only place that accepts line breaks (Enter starts a new line; stored as one line break whatever the device sends); any other control character, tab included, is refused as in AC-23.
- **AC-13** **Signature lines:** 1 to 4 lines side by side, each with a label (up to 40, e.g. "ASSINATURA DO TRATORISTA") and an optional caption (up to 60, e.g. "quem aplicou"). Never filled by the system (no digital signature, D-13). At most one signature block per template, which may sit anywhere in the order (usually last).
- **AC-14** **Limits of a template (D-19):** up to 40 fields in total (a table column counts as one field), up to 2 tables, up to 3 text boxes, up to 30 blocks. Adding beyond a limit is not offered, and the API refuses it ("O modelo pode ter no máximo {n} {campos|tabelas|caixas de texto|blocos}."). Every limit in AC-1 to AC-20 is an initial value (D-19).

### The builder: field types

- **AC-15** **Text:** one line, a character limit chosen by Ana (1 to 200, default 60).
- **AC-16** **Number:** decimals 0 to 3 (default 2), an optional minimum and maximum (default greater than 0, at most 9.999.999), and an optional suffix printed after the value (up to 10 characters, e.g. "alq": "10 alq"); the suffix is a label, never converted. **Number with unit:** the units offered among ml, L, g, kg, un (at least one; the first is the default), decimals 0 to 3 (default 3), bounds as Number (default greater than 0, at most 9.999); the filler picks the unit. Families: volume (ml, L), mass (g, kg), count (un).
- **AC-17** **Date** (`dd/mm/aaaa`, any date, future included), **Time** (`HH:MM`), **Time range** ("das HH:MM às HH:MM", each side optional; "às" before "das" is accepted, a night slot crosses midnight; an empty side prints the blank line with the ":" guide, as the blank reference).
- **AC-18** **List (fixed options, D-21):** 2 to 20 options, each up to 40 characters, unique; one choice. Printed, every option appears with a box beside it, in the order Ana set: filled, the chosen option's box carries an X in blue ink and the others stay empty; empty or blank print, every box is empty, so the same layout is filled by hand. **The options always print on one line (D-29, D-30)**, so every field row keeps the grid's height and every table row its row height:
  - in a field row, a list whose options (boxes, labels, spacing, after the label) don't fit its cell's width is refused at publish on its block: "As opções não cabem na largura do campo. Use menos opções, textos mais curtos ou menos colunas nesta linha.";
  - in a table column, a list whose options don't fit the column's width is refused at publish on that column: "As opções não cabem na largura da coluna. Use menos opções, textos mais curtos ou uma coluna mais larga.".
  A draft with such a list is saved and previewed with the message on the block (AC-22); only "Publicar" refuses it (AC-2).
- **AC-19** **System list:** Ana chooses the list and "Aceitar texto livre" (on or off, default on):
  - **Talhões** (only on a `Farm`): the company's talhões not removed; label the talhão's name, with the propriedade when two share a name ("A — Fazenda Boa Vista").
  - **Funcionários atuais:** every current (not terminated) employee of the company; label the person's name.
  - **Insumos:** the company's products not removed outside `Grain`; label the product's name.
  The filler searches by name ignoring case and accents (20 results); with free text on and no match, "Usar “{texto}” sem cadastro"; a typed text equal to a registered name is kept as typed, never matched silently. With free text off, only a registered item is accepted ("Escolha um item da lista."). The option list answers only `{ id, label }`: who fills a form sees employees' names without `employee:read`, and nothing else of them.
- **AC-20** **Computed column (D-8):** in a table, a column of type number or number with unit may be "Calculada" = another column of the same table (number or number with unit) × a Number field of the field rows (the "header field"). Ana picks both from lists; a computed column cannot be the source of another computed column, use a header field of another type, or reference a field of another table ("Escolha uma coluna de número e um campo de número do cabeçalho."). Its unit family follows the source column's; it offers "Permitir alterar à mão" (default on). Removing a column or field that a computed column uses is refused until the computed column changes ("Esta coluna é usada no cálculo de {coluna}.").

### The builder's preview

- **AC-21** **Live preview (D-10):** while Ana edits, the A4 page beside the builder (below, on a phone) updates about 400 ms after the last change, blank, with `Nº ____`, from the same engine that prints (preview = paper), with the logo the header uses now (AC-39).
- **AC-22** **One-page warning:** when the blocks pass one page, the preview shows "O modelo passa de uma página." over the page, marks the first block that doesn't fit, and "Publicar" stays disabled (AC-2); the page never spills to a second page.

### Filling and issuing

- **AC-23** Bruno opens a published template ("Preencher") and sees the form built from its newest published version, with the live preview of the page (filled values in blue ink, `Nº ____`). Validation messages appear on the field: a number out of bounds "Informe um valor entre {mín} e {máx}."; too many decimals "Use no máximo {n} casas decimais."; text too long "O texto passa do limite de {n} caracteres."; a required field empty "Preencha {rótulo}." (AC-48), a required column empty in a filled row "Preencha {coluna} na linha {n}." (AC-49); a character that can't be printed "O texto tem caracteres que não podem ser impressos." (control characters, tab included, except line breaks in a text box (AC-12); invisible format characters such as bidi controls and zero-width characters, line/paragraph separators, and any character the form's fonts (DejaVu Sans) can't draw, e.g. an emoji: refused, never printed as an empty box; the same rule and message apply to every text Ana types in the builder, AC-8 to AC-20); pt-BR decimals ("1,7", "1.000", "1.000,5"; "1.7" is "Use vírgula para os decimais."). "Emitir" with any of these answers 422 `invalid` under the general message "Corrija os campos marcados.", each field with its own message; nothing stored, no number taken. A value over its limit (length, decimals, more filled rows than the table has) is refused by the fill preview as well. **Preview limits (ADR 0035 D8):** one preview at a time per user (a second one while the first runs answers `render_busy`; the screen keeps the last preview) and at most 120 previews per user in 10 minutes, builder and fill previews together; beyond, 429 "Muitas tentativas. Tente novamente mais tarde." (the screen keeps the last preview and the form stays editable).
- **AC-24** **Table rows:** empty rows are dropped before issuing and the filled rows print from the top in the order typed; a row with any value is a filled row. The same registered item twice in one system-list column: "Este item já está na tabela."; two free texts may repeat.
- **AC-25** **Issue:** "Emitir" saves the form (company, template, version, values, issuer, time), takes the template's next number, renders and stores the PDF, and offers "Imprimir" and "Baixar PDF". A system-list id the company doesn't have (another company's, removed, an employee terminated meanwhile) is refused on that field: with free text on, "Este item não está mais cadastrado. Escolha outro ou digite o nome."; off, "Escolha um item da lista.". A registered name (talhão, employee, insumo) with a character the form's fonts can't print (AC-23) is refused on that field, since Bruno can't fix a registered name: with free text on, "O nome cadastrado tem caracteres que não podem ser impressos. Digite o nome como texto livre ou corrija o cadastro."; off, "O nome cadastrado tem caracteres que não podem ser impressos. Corrija o cadastro ou escolha outro item.". The names printed are those of the moment and never change afterwards.
- **AC-26** **Numbering (D-3):** `Nº 0001`, 4 digits with leading zeros, more from 10.000 on (`Nº 10000`); per company and template; another template and another company have their own; a new version continues the template's. No gaps: an issue refused (invalid, overflow, storage failure, stale version) takes no number; two issues at the same moment get consecutive numbers; a double click issues one form.
- **AC-27** **Overflow (D-6):** a value that doesn't fit its space at the printed font size (a long name in a narrow column, too many lines in a text box) marks that field on the form and in the preview ("Não cabe na ficha. Encurte o texto."), and "Emitir" stays disabled with "O formulário não cabe em uma página. Encurte os campos marcados."; the API answers 422 `form_overflow` with the fields; nothing is stored, no number taken. A registered name too long for its column is flagged the same way: Bruno uses free text (when allowed) or Ana widens the column in a new version.
- **AC-28** **Stale version:** a version published while Bruno was filling makes the issue answer 409 `template_version_changed`, "O modelo foi atualizado. Confira a prévia e emita de novo."; the screen reloads the form keeping the values that still fit, and nothing is issued.

### Duplicate, reprint, blank print, the issued list

- **AC-29** **Duplicate (D-5, D-17):** "Duplicar" on an issued form opens the form of its template's newest published version, filled from the source, except the fields with "Limpar ao duplicar" (the builder's default: on for Date and Time, off for every other type; Ana changes it per field) and the table's columns marked the same way. What can't be carried is told on the screen, one message per case, each listing the fields' labels (table cells as "{coluna} (linha {n})"):

  | Case (API list) | What happens | Message |
  |---|---|---|
  | `became_free_text`: a system-list item no longer registered, the field allows free text | carried as free text, with the name as printed | "Não estão mais cadastrados e foram mantidos como texto livre: {campos}." |
  | `not_registered`: a system-list item no longer registered, the field doesn't allow free text | left empty | "Não estão mais cadastrados e ficaram em branco: {campos}." |
  | `field_gone`: the newest version no longer has the field, or the field changed type | not carried | "Mudaram no modelo e não foram copiados: {campos}." |
  | `cleared`: "Limpar ao duplicar" | left empty | no message (expected) |

  Nothing is saved until "Emitir"; the new form shows "Duplicado da Nº {n}" on the screen and in the issued form's details (AC-34), and the source form is left as it is.
- **AC-30** **Archived template:** filling (the fill preview and "Emitir"), duplicating a form, and the blank print of an archived template are refused with 422 `template_archived`, "Este modelo está arquivado. Reative-o para preencher ou duplicar."; the screens don't offer these actions on an archived template. Its issued forms stay readable and reprintable (AC-4, AC-31).
- **AC-31** **Reprint:** "Reimprimir" and "Baixar PDF" serve the stored PDF, byte-identical (same SHA-256) to the issued one, after any new version of the template, any change of the company logo or the template's logo (AC-47), or upgrade of the engine; never rendered again. File name `{nome-do-modelo}-0001.pdf` (lowercase, accents and spaces removed: `ficha-de-aplicacao-0001.pdf`), from the template's name kept on the issued form at issue (AC-50), never from its current name.
- **AC-32** **Immutable (D-17):** an issued form has no edit, delete or cancel; a correction is a new form (usually a duplicate, AC-29), and the wrong one stays listed as it is, with no mark of being replaced.
- **AC-33** **Blank print (D-4):** "Imprimir em branco" on a published template not archived (AC-30) prints its newest version blank, with `Nº ____`, every field as a line to write on, every list with its empty boxes (AC-18), every table row empty, with the logo the header uses now (AC-39); not saved, no number, not audited. A draft's blank print is the builder's preview (AC-21).
- **AC-34** **Issued list:** "Formulários emitidos" lists the company's issued forms newest first, 20 per page: template (its name at issue, AC-50; the filter by template finds a template's forms under any of its names), number, issued at (`dd/mm/aaaa HH:MM`, Brasília), issuer; filtered by template, number, period, and text (any filled text or name, ignoring case and accents). The period is two dates, "de" and "até", both included, in Brasília time (a form issued on 10/03 at 23:30 in Brasília is in the period ending 10/03). The API's text filter is the parameter `search` (ADR 0035 D12), so the request log anonymizes it. Opening one shows its values read-only, its version, "Duplicado da Nº {n}" when it was duplicated, and "Reimprimir", "Baixar PDF", "Duplicar".

### Computed values and units (normative vectors)

- **AC-35** **The computation** (server-side, at preview and again at issue; a value from the client is ignored):
  1. either the source cell or the header field empty → the computed cell is empty and prints blank (the filler writes it);
  2. a unit column: convert the source to its family's base (ml; g; un): L × 1.000, kg × 1.000;
  3. multiply by the header field, exactly;
  4. round half up (D-15): ml and g to 0,1; un and a plain number to 3 decimals;
  5. a volume or mass result of 1.000 ml or g or more after rounding is shown in L or kg, rounded half up to 3 decimals (D-15: "1.234,5 ml" → "1,235 L"); below, in ml or g; un is never converted;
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
| 150 ml | 7,5 | 1,125 L | exact to the ml (D-15) |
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

- **AC-39** **The header's logo (D-23, D-28):** the Header block offers three choices: "Logotipo da companhia" (the default), "Logotipo próprio do modelo" ("Enviar logotipo") and "Sem logotipo". The version keeps the **choice**; the form prints:
  - with "Logotipo próprio do modelo": the template's uploaded logo, which is part of the version (uploading another logo, or switching to another choice, is a change of the draft, published as a new version);
  - with "Logotipo da companhia": the company logo resolved at render, i.e. the one current at the moment of the preview, the issue or the blank print (D-32, AC-47); the version holds no copy of it. When the company has none (AC-46), no logo prints, and the builder's preview tells Ana "A companhia não tem logotipo. Cadastre-o nas configurações da companhia." without blocking anything;
  - with "Sem logotipo": no logo, whether the company has one or not;
  - with no logo, the space stays empty and the title keeps its place (AC-8); publishing and issuing are never blocked by a missing logo.
  Every logo prints within the reference logo's box keeping its proportions, so a logo never changes the page's height nor the one-page check. "Copiar modelo" (AC-5) keeps the header's choice and, with "Logotipo próprio do modelo", the same logo.
  - **The template's own logo (D-35):** the file rules are AC-46's. A template's logo is never deleted while the company exists (a published version may print it; there is no "Excluir logotipo"), so "Logotipo próprio do modelo" offers the logos already sent in the company to pick from (thumbnails, newest first, 50 per page; API `GET /printable-forms/logos`, `printable_form_template:manage`), besides "Enviar logotipo". A company keeps at most **50** template logos (initial value, D-19), counting every upload in the company's life, used or not (a logo sent in a draft later discarded counts too); the 51st upload is refused: "A companhia já enviou o máximo de {n} logotipos de modelos. Use um dos logotipos já enviados." A header pointing at a logo that isn't the company's (unknown or another company's) is refused everywhere with 422 `invalid` on the header, "Logotipo não encontrado. Envie o logotipo de novo.": on draft save, publish and the builder's preview, which shows no page until Ana picks or sends a logo or changes the choice.
- **AC-40** **Personal data (D-18):** a name chosen from "Funcionários atuais", any free text typed in a system list, a text field or a text box are personal data (`backend/docs/gateways-and-audit.md`); they live only in the issued form's values, its search text and its stored PDF, readable with `printable_form:read` in the company; logs never carry them. They are kept as long as the issued form and deleted only with the company's purge (AC-43): the purge of an employee's partner (`PartnerPurged`) or of a user changes nothing in issued forms, their values or their PDFs, as `staff` keeps the punches.
- **AC-41** **Audit:** create, rename (old and new name, AC-50), publish (with version), archive, reactivate, copy, delete a draft, and each issue ("{modelo} Nº 0001 emitido") write one change record with ids, name, version and number, never the blocks' texts nor the values. Draft saves, previews, blank prints, a template's logo upload and reprints are not audited. A change of the company logo is recorded as a change of the company, by the rules of the module that holds it.
- **AC-42** **Export (D-16):** every template has its own folder, `{nome-do-modelo}-{últimos 12 dígitos hexadecimais do id do modelo}` (the template's current name, written as in AC-31's file names; the id's tail keeps two templates with similar names apart), always, not only when names collide. The export has `formularios/modelos/{pasta}/` (each published version as `v{n}.json`, the draft as `rascunho.json`, and the template's own logos under `logotipos/`), `formularios/emitidos.csv` (id, template id and name at issue, version, number, issued at, issuer id and name, duplicated from (id and number), file name, and the values as JSON), and each issued PDF in `formularios/emitidos/{pasta}/`, named as AC-31 from the name kept at issue (`{nome-do-modelo}-0001.pdf`), so after a rename a template's folder may hold PDFs under its old and new names (ADR 0035 D13). The company logo is exported by `party`, not under `formularios/`: `companhia/logotipo.png` (or `.jpg`) when the company has one (ADR 0035 D14).
- **AC-43** **Purge:** the company's purge deletes its templates, versions, template logos, the company logo, issued forms, counters, and stored PDFs.
- **AC-44** **Link point, not built:** issued forms keep typed values (system-list ids, numbers, units) so a later feature can read a form by id; nothing posts into the stock or a plantio from a form (D-13).

### The company logo (D-23)

- **AC-46** **Company logo in the company's settings:** in the company's settings, "Logotipo da companhia" shows the current logo (or "Nenhum logotipo"), with "Enviar logotipo" (or "Trocar logotipo") and "Remover logotipo". The file is PNG or JPEG up to 1 MB, checked by its content, not its name: another kind answers "Envie uma imagem PNG ou JPEG."; larger, "A imagem deve ter no máximo 1 MB."; wider or taller than 4096 pixels, "A imagem deve ter no máximo 4096 × 4096 pixels."; a file that claims to be PNG or JPEG but can't be read, "Não foi possível ler esta imagem.". Each user sends at most 20 logos per hour (company's and templates' together); beyond, "Muitas tentativas. Tente novamente mais tarde.". **What is kept (LGPD, ADR 0035 D10):** the image's hidden data (EXIF/XMP: camera, place, date, comments) is removed when it is stored, without changing the picture; the cleaned file is the one kept, shown as the thumbnail and exported; the paper prints a copy reduced to at most 600 pixels on its longest side (same format, transparency kept), so a large logo doesn't bloat every PDF. The same rules apply to a template's own logo (AC-39). **Who (D-27):** given Carla, a member with `company:update`, when she sends, replaces or removes the logo, then it is saved and the company's history records the change; given Bruno, without `company:update` and not an owner, the three actions are not offered and the API answers 403; `printable_form_template:manage` alone doesn't allow it. Every member who previews, fills or prints a form sees it printed, without any extra permission. It exists on `Farm` and `GrainMerchant` companies.
- **AC-47** **A logo change never touches what was issued (D-32):** given Fazenda Boa Vista issued `Nº 0001` of "Ficha de Aplicação" (header "Logotipo da companhia") with logo A, when an owner changes the company logo to B, then: the reprint and the download of `Nº 0001` are byte-identical to the issued PDF, with logo A (AC-31); the builder's preview, the fill preview, `Nº 0002` and the blank print show logo B, with no new version of the template; a template with "Logotipo próprio do modelo" keeps its own logo. When the company logo is removed, templates on "Logotipo da companhia" print no logo from then on (AC-39), and issued forms keep theirs.

### Required fields (D-22)

- **AC-48** **"Obrigatório para emitir"** (default off, per field of a field row and per text box): when on, "Emitir" is refused while the field is empty, with "Preencha {rótulo}." on the field (AC-23) and nothing stored, no number taken. The fill preview shows the message without blocking the preview; the blank print is unaffected (a blank form is printed for filling by hand).
- **AC-49** **Required table column (D-31):** a table column may be "Obrigatório para emitir" (default off). Given the column "PRODUTO" required, when Bruno issues with a filled row (any value, AC-24) whose "PRODUTO" is empty, then "Emitir" is refused with "Preencha {coluna} na linha {n}." on that cell, nothing stored, no number taken; when the table has no filled row, the form is issued (the table prints empty, as the blank reference). **Row numbers:** the API's message and its path count {n} among the **filled rows sent** (empty rows dropped, AC-24), i.e. the line the row would print on; the filling screen shows its own text with the row's number **as on the screen** (e.g. Bruno left row 2 empty and row 3 lacks "PRODUTO": the API says "linha 2", the screen marks the cell on its row 3 with "Preencha PRODUTO na linha 3.").

### Acceptance test: the Ficha de Aplicação recreated (D-12, D-24)

- **AC-45** Given Fazenda Boa Vista's company logo is `logo-scvc.png` (AC-46), and Ana, using only the builder, builds "Ficha de Aplicação":
  1. Header: "Logotipo da companhia", title "FICHA DE APLICAÇÃO", subtitle "Preencher no campo · entregar no escritório ao terminar o talhão";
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

  When she publishes it and Bruno fills the reference values (Talhão A; Jeferson; 10 alq; Manhã 06:00–10:00; Tarde 15:00–19:00; Noite empty; Disperse 100 ml, Ubifol Zn + Multimicros 600 g, Galil 1 L, Match 500 ml, Miravis Pro 1,7 L, Abamectina 200 ml, Aureo 400 ml) and issues it, then: the L. BOMBA column shows 1 L, 6 kg, 10 L, 5 L, 17 L, 2 L, 4 L; the PDF is one A4 page with the reference's texts, fonts, sizes and colors, the filled values in blue ink, `Nº 0001` top right below the title, and every text run of the reference within ±2 pt of its position (D-24); its blank print matches the blank reference the same way, with `Nº ____`. The rendered pages are approved once by the user side by side with the references and kept as the golden test.

### Errors (pt-BR)

| Code | Status | Message | When |
|---|---|---|---|
| `invalid` | 422 | publish: "O modelo tem blocos incompletos." (AC-2); issue and fill preview: "Corrija os campos marcados." (AC-23); other routes: the field's message; each block or field with its own message in `details` (AC-1 to AC-38, AC-39, AC-46, AC-48, AC-49) | a value, a block or a logo file outside the rules, with `field` or `details` |
| `too_many_requests` | 429 | Muitas tentativas. Tente novamente mais tarde. | the preview budget (AC-23), the logo upload budget (AC-46) |
| `payload_too_large` | 413 | O pedido é grande demais. | a request body over the route's limit (ADR 0035 D8) |
| `template_overflow` | 422 | O modelo passa de uma página. Remova blocos ou diminua linhas antes de publicar. | AC-2, AC-22 |
| `form_overflow` | 422 | O formulário não cabe em uma página. Encurte os campos marcados. | AC-27, with the fields |
| `template_version_changed` | 409 | O modelo foi atualizado. Confira a prévia e emita de novo. | AC-28 |
| `template_archived` | 422 | Este modelo está arquivado. Reative-o para preencher ou duplicar. | fill preview, issue, duplicate or blank print of an archived template (AC-30) |
| `template_name_in_use` | 409 | Já existe um modelo com este nome. | AC-1, AC-5 |
| `conflict` | 409 | Este rascunho foi alterado por outra pessoa. Recarregue para ver a versão atual. | AC-1, concurrent draft saves |
| `render_busy` | 503 | O sistema está ocupado. Tente de novo em instantes. | a preview waited too long or the user already has one running (AC-23); an issue that waited too long for the engine or behind another issue's number (nothing stored, no number taken; Bruno clicks "Emitir" again, and a double click still issues one form, AC-26); the screen keeps the last preview and the values typed. One neutral text for both, since it answers previews and "Emitir" |
| `not_found` | 404 | | another company's template or form; the list "Talhões" on a `GrainMerchant` |

## Out of scope (D-13)

- Free-form drag-and-drop positioning; landscape or other paper sizes; more than one page.
- Conditional fields (a field shown or narrowed by another's value), formulas other than column × header field, chained computations.
- Standard templates (D-25: when they come, a company copies one into its own templates; none in this delivery, the Ficha included).
- Linking issued forms to the lançamento da aplicação, posting into stock or cost.
- Digital signatures; marking a sheet as returned signed; marking a sheet as replaced by another (D-17).
- The assistant (MCP).
- Editing or canceling an issued form.
- Using the company logo in other documents (DANFE, contract print #67): not in this delivery.

## Notes for the team

- ADR 0035 revision 2 replaces revision 1's D2 (a template as a repo package) with a stored template definition (blocks as JSON, per version), with no table per template; the computed function stays a named function, not an expression.
- The layout's default metrics are the reference's, so AC-45 tests the generic layout, not a special case. Layout revisions are pinned per published version (D-26, AC-3).
- **Architect:** ADR 0035 revision 5 (7df97c72) is aligned with D-27 to D-32 and its "For the PO" items 1 to 10 are folded in v5: error texts (AC-2, AC-23, errors table), header status, AC-49's row numbers, AC-29's four cases, the font-coverage rule (AC-23), the 4096 px and unreadable-image texts and the logo metadata and print rendition (AC-46), the template-logo cap (AC-39), copy with a name (AC-5), the archived template's blank print and fill preview (AC-30, AC-33), the issued list's Brasília dates and `search` (AC-34), and the preview budget (AC-23). The cap's text replaces the ADR's draft wording ("Este modelo já tem logotipos demais…"), since the cap is per company, not per template. Revision 7 (b24fe489) folds D-33 to D-35 (discard refusal, `PATCH` rename with its audit, the logo picker `GET /printable-forms/logos`); its "For the PO" items are folded in this spec: AC-4 and AC-50 (rename route), AC-39 (unknown or foreign logo a hard 422 everywhere, previews included; the picker, 50 per page, newest first), AC-42 (every template in its own `{slug}-{12 hex}` folder), AC-25 (a registered name the fonts can't print), AC-12 and AC-23 (line breaks only in text boxes), and `render_busy`'s neutral text. The issued form stores the template's name at issue (`issued_forms.template_name`): the issued list, the download file name, the CSV and each exported PDF's file name use it; only the export folder uses the current name (AC-31, AC-34, AC-42, AC-50).
- **Note for the `party` doc owner (D-27, to write in `backend/crates/party/docs/companies-and-members.md` in the change that builds the company logo, ADR 0035 slice 3a; not edited by this spec):**

| Action | Who | Rules |
|---|---|---|
| update | owner or `company:update` | **the name and the logo** can change; the document and the kind are immutable |
| set / replace the logo | owner or `company:update` | PNG or JPEG, checked by content, up to 1 MB, up to 4096 × 4096 px (ADR 0035 D10); one logo per company; replacing deletes the old file after the commit; audited as a change of the company (`party.company.update_logo`) |
| remove the logo | owner or `company:update` | the company has no logo from then on; audited (`party.company.remove_logo`) |
| read the logo | any member | printed on forms; integration keys: 403 on the writes |

  Plus: the company logo is in the company's export (`companhia/logotipo.png` or `.jpg`) and deleted with the company's purge; `party` gains file storage under `party/<company_id>/`; "Logotipo da companhia" goes into `party`'s glossary. Rejected options to record: a new `company_logo:update`; owner only.
- **Designer:** the builder (block list + properties + preview), the header's three logo choices and the "company has no logo" hint (AC-39), the filling screen with its preview, the overflow, required and "Alterado à mão" states, the archived state, the issued list with "Duplicado da Nº {n}", and the company logo in the company's settings (AC-46).

## Open questions

Decided and not repeated: ADR Q-1 to Q-5, Q-A1 to Q-A4; Q-PO-1 to Q-PO-19; U-a to U-c (see Decided by the user). None pending.
