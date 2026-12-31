# Emitir documento (issue a document: pick the record, fill the free fields, see the pages, issue)

**Route:** `/formularios/modelos/{id}/emitir` (a screen route; from "Imprimir contrato": `?contrato={contract_id}`; from a partner flow: `?parceiro={partner_id}`). A `Documento` template opened at `/preencher` redirects here, and a `Ficha` opened here redirects to `/preencher` (`fill.md`) · **Layout:** App, two panes (form and pages) · **Users:** the office clerk (the document is printed at the desk) and the owner · **Permission to open:** `printable_form:issue`; plus `contract:read` for a contract source and `partner:read` for "Um parceiro" (AC-67) · **Company kinds:** both (contract sources by kind: "Contrato de compra" only on a `grain_merchant`) · **Designed to work at 360 px** · **Slice 1**

Rules: `docs/product/features/printable-forms.md` v6: AC-26, AC-28, AC-59 to AC-63, AC-64, AC-67, AC-71, AC-72, M-2, M-7 to M-9, M-21. Patterns: `fill.md` (the issue, `request_id`, stale version, archived, leaving; **read it first: this file lists what differs**), `index.md` (previews, PDF, required marker), `design-system.md` 6.3, 6.5, 6.8, 6.12, 7.1, 7.2, 7.4, 7.5, 10.

## Purpose

Print a document with the data of a record. One primary action: **Emitir**. The person picks the contract (or partner), types what the system does not hold (the free fields), checks the pages with the **real values**, sees what is blank in the registers, and issues. The word on this screen is "Emitir documento"; "Preencher" is for fichas.

## Layout

Desktop (≥ 1024 px): the form on the left (`max-w-xl`, scrolls), the pages on the right (sticky, as tall as the viewport).

```
+----------------------------------------------------------------------------------------------+
| Fichas e formulários / Modelos / Contrato de compra de grãos                                 |
| Contrato de compra de grãos [Documento]                                                      |
| Versão 2 · Nº ____ (o número sai ao emitir)                                                  |
+---------------------------------------+------------------------------------------------------+
| CONTRATO                              | Prévia                         [Ajustar|100%|150%]   |
| Escolha o contrato                    | [i] A prévia usa os dados de agora. Ao emitir, eles   |
| [ 004/2026 · João da Silva      v ]   |     ficam gravados no documento.                      |
| Soja 2026/27 · 1.000,00 sc            | [!] Em branco no cadastro                            |
|                                       |     - Vendedor › Inscrição estadual                   |
| DADOS PARA PREENCHER                  |     - Contrato › Número                               |
| Local de entrega (obrigatório)        |     Corrija o cadastro e atualize a prévia, ou emita  |
| [ Armazém 3, Rio Verde        ] 22/60 |     assim e preencha à mão.   [Atualizar a prévia]    |
| Prazo de retirada                     | 2 páginas                                             |
| [ 15 ] dias                           | Página 1 de 2                                         |
| Observações                           | +------------------------------------------------+   |
| [ textarea                         ]  | | CONTRATO DE COMPRA E VENDA DE GRÃOS Nº 004/2026 |   |
|                                       | | VENDEDOR: João da Silva, CPF/CNPJ 529.982.247-25|   |
|                                       | | ...                                             |   |
|                                       | | Nº ____                         Página 1 de 2   |   |
|                                       | +------------------------------------------------+   |
+---------------------------------------+------------------------------------------------------+
| [Cancelar]                       2 dados em branco no cadastro.                  [ Emitir ]  |
+----------------------------------------------------------------------------------------------+
```

Phone (< 1024 px): `Tabs` "Dados" (default) and "Prévia" under the header; the **sticky bottom bar** (`FormActions`) holds "Emitir" (`lg`, 44 px, full width) with one line of status above it. The line says, in this order of priority: "Corrija {n} campos para emitir." / "O documento passa de 10 páginas." / "{n} dados em branco no cadastro." with a link button "Ver" that opens the "Prévia" tab at the list. The tab "Prévia" has a hidden polite "atualizada" as in `fill.md`.

```
+--------------------------------+
| < Modelos                      |
| Contrato de compra de grãos    |
| Versão 2 · Nº ____             |
| [ Dados ] [ Prévia ]           |
|                                |
| CONTRATO                       |
| Escolha o contrato             |
| [ 004/2026 · João da Silva  v ]|
| Soja 2026/27 · 1.000,00 sc     |
| DADOS PARA PREENCHER           |
| Local de entrega (obrigatório) |
| [ Armazém 3, Rio Verde      ]  |
| ...                            |
| 2 dados em branco...   [Ver]   |
| [          Emitir            ] |
+--------------------------------+
```

## What the form shows

| Block | Shown when | Content |
|---|---|---|
| Record | the data source is not "Nenhum registro" | an `h2` "Contrato" or, for a partner, the role's name ("Vendedor", "Comprador", "Produtor", "Parceiro"); the picker (below) and, under the chosen record, a muted summary line |
| Free fields | the template has at least one | an `h2` "Dados para preencher" and one field per free field, **in the order of the panel** |
| Nothing to type | no record and no free field ("Nenhum registro", no free field) | the line "Este documento não precisa de dados. Confira a prévia e emita." |

The header description is "Versão {n} · Nº ____ (o número sai ao emitir)" as `fill.md`. A `Badge` "Documento" (`outline`, `FileText`) sits beside the title. The line "A prévia usa os dados de agora. Ao emitir, eles ficam gravados no documento." (new; M-8) is an `Alert` `info` at the top of the pages pane, dismissible for the session.

### The record picker (AC-59)

| Source | Label | Control | Rows | Search | Needs |
|---|---|---|---|---|---|
| Contrato de compra / Contrato de venda | "Escolha o contrato" | `DocumentContractCombobox` (`Popover` + `Command`; a bottom `Sheet` on phones) | the company's contracts **of that kind, not removed, open and closed**, newest first, 20 per page, "Mostrar mais" at the end loads the next 20. Row: "{número ou 'sem número'} · {parceiro} · {produto} {safra} · {quantidade} sc" (on a phone two lines: "{número} · {parceiro}" and, muted, "{produto} {safra} · {quantidade} sc"); a closed contract carries the `Badge` "Encerrado" (the word, `secondary`) | by number or partner name, ignoring case and accents, 300 ms debounce | `contract:read`, plus `partner:read` when the template prints partner data other than the name (M-25) |
| Um parceiro | "Escolha o {papel em minúsculas}" ("Escolha o vendedor", "Escolha o comprador", "Escolha o produtor", "Escolha o parceiro") | `PartnerCombobox` (6.12) | the company's partners not removed (name; below it the masked document, "sem CPF/CNPJ" when none) | by name or CPF/CNPJ (the list takes both) | `partner:read` |
| Nenhum registro | none | none | | | |

Rules: required when shown ("Escolha o contrato." / "Escolha o vendedor." on "Emitir" without one; new); the choice can change until "Emitir" and **the pages follow it at once** (no debounce: a choice is one action) while the typed free fields are kept; the trigger shows the chosen row's first line; changing it moves no focus. A contract without a number reads "sem número" in `text-muted-foreground`. The list never shows a margin, link or any figure beyond the row (M-12).

From **"Imprimir contrato"** the page opens with `?contrato={id}`: the page reads that contract (`GET /contracts/{id}`) and chooses it; if it is removed, of another company, of the wrong kind, or the member has no `contract:read`, the picker stays empty and shows `FieldError` "Este contrato não está mais disponível. Escolha outro." (the 403 case shows the no-permission state below). Focus starts on the first free field when the record came from the URL, otherwise on the picker.

**Preset contract whose preview fails** (`?contrato=` chosen, then the issue preview answers 422, 429, 503, 413 or a network error): the picker stops loading and its trigger reads **"Contrato escolhido"** (`text-muted-foreground`; confirmed), since the row's text (number, partner) could not be built. The contract stays chosen, the free fields stay editable, and the failure is in the pane's `notice` with "Atualizar a prévia" (`index.md`, rule 3). When the row loads again the trigger shows the first line as usual. The text carries no personal data and is the trigger's accessible name too.

**Without any record in the company** (the list of that kind is empty at first load): in place of the picker an `Empty` (compact, icon `FileSearch`), title "Nenhum contrato de compra" / "Nenhum contrato de venda" / "Nenhum parceiro", text "Cadastre um para emitir este documento.", and a link button "Ver contratos" (to `/comercial/contratos`) or "Ver parceiros" (to `/parceiros`) when the member may open them; "Emitir" is absent.

### The free fields (AC-55, AC-60, AC-61)

Each is generated from the template version's definition, with no text of its own except the messages. A required one is marked " (obrigatório)" in `text-muted-foreground` at the end of the label (the inverse rule of `index.md`, rule 4); optional ones are not marked.

| Type | Control | Mask and input | Validation message | Value sent (`free_values.<id>`) |
|---|---|---|---|---|
| Texto curto | `Input`, counter from 80% of the limit | none; a pasted break becomes a space | "Preencha {rótulo}." (required) · "O texto passa do limite de {n} caracteres." · "O texto tem caracteres que não podem ser impressos." | string |
| Texto longo | `Textarea` (4 rows), counter always "0/1.000" | Enter breaks the line | as Texto curto, limit 1.000 | string with `\n` |
| Número | `DecimalInput` (7.14), the field's decimals (0 to 3), from 0 to 100.000.000.000 | decimal comma, thousands dot accepted; "1.7" refused | "Informe um valor entre 0 e 100.000.000.000." · "Use no máximo {n} casas decimais." · "Use vírgula para os decimais." · "Preencha {rótulo}." | decimal string with a dot |
| Valor em R$ | `MoneyInput` (7.1) | `R$ 0,00`, up to R$ 100.000.000.000,00 | "Informe um valor entre R$ 0,00 e R$ 100.000.000.000,00." · "Preencha {rótulo}." | integer cents |
| Data | `DateInput` (7.5) | `dd/mm/aaaa` | "Data inválida. Use dd/mm/aaaa." · "Preencha {rótulo}." | `YYYY-MM-DD` |

Messages show after a field was touched or after "Emitir" was tried (no page of red on open). A free field left empty and not required **prints a line to write on** (AC-61): under such a field, once the preview has come, nothing is said (the field is the person's own); the paper shows the line. The Número limits are settled (ruling of 2026-12-21): from 0 to 100.000.000.000, no negative.

## The pages (`PagesPreview`, AC-57, AC-60, AC-61, AC-64)

The same component as the editor's, fed by the **issue preview**: `POST /printable-forms/templates/{id}/issue-preview` `{ template_version, record_id, free_values }` → `pages[]` (SVG, at most 10), `page_count`, `too_long`, `missing[]` (labels such as "Vendedor › Inscrição estadual") and `invalid[]` (the free fields' messages; paths `free_values.<id>`); an 11th page is the screen's own A4 placeholder, with the real values, the footer "Nº ____" and "Página {n} de {total}". Debounce **600 ms** after typing in a free field, **no debounce** on a record choice, one request at a time, skipped when nothing changed (the 120 previews per 10 minutes are shared with the other screens, `index.md`, rule 1). Statuses and the `notice` line for 422, 429, 503 and network failures are `index.md`'s, rule 3.

| Part | Rule |
|---|---|
| Before a record is chosen (a contract or partner source) | the pane shows `Empty` (icon `FileSearch`) with the text "Escolha o contrato para ver as páginas." / "Escolha o vendedor para ver as páginas." (new; the noun follows the picker's label); nothing is requested |
| Pages | `figure` per page with the `figcaption` "Página {n} de {total}"; `alt` "Prévia da página {n} de {total} com os dados escolhidos" |
| Page count | "{n} páginas" line; a polite status "O documento tem {n} páginas." only when the count changes |
| **Em branco no cadastro** | an `Alert` `warning` (`TriangleAlert`, `role="status"`) **above the pages** when `missing` is not empty: title "Em branco no cadastro", a `ul` with each item as "{grupo} › {nome}" ("Vendedor › Inscrição estadual", "Contrato › Número"), then the sentence "Corrija o cadastro e atualize a prévia, ou emita assim e preencha à mão." (the spec's, as one string when read: "Em branco no cadastro: Vendedor › Inscrição estadual; Contrato › Número. Corrija o cadastro e atualize a prévia, ou emita assim e preencha à mão."), the button "Atualizar a prévia" (`outline` `sm`; reads the records again) and, as `link` buttons that open in a new tab (named "Abrir o parceiro (abre em outra aba)", "Abrir o contrato (abre em outra aba)"), the registers where the items live: the partner when an item belongs to the partner's group (with `partner:read`), the contract (with `contract:read`). A company item (the fiscal profile) has no link: it is the owner's screen and the member may not open it. **Issuing is never blocked by this list** (M-7). A variable that doesn't apply (no premium on a fixed price, no broker) is not listed |
| Over 10 pages | `Alert` `warning` "O documento passa de 10 páginas. Encurte os campos livres ou o texto do modelo." (the issue's message), only the first 10 pages drawn and the A4-shaped box "O documento passa de 10 páginas."; "Emitir" is `aria-disabled` with `aria-describedby` on the alert (a click moves focus to it) |
| Free-field problems | each `invalid[]` goes to its field by path; the `notice` "Corrija os campos marcados para atualizar a prévia." and the last pages kept at `opacity-60` (`index.md`, rule 3) |
| Zoom | `ToggleGroup` as `index.md`; on a phone the pages open at 100% and scroll on both axes with "Ampliar" per page |

The pages are **never** composed by the screen from the values: they are the engine's image (rule 6 of `index.md`), and the values are also in the form, so the image is not the only way to read them.

## Emitir (AC-62, AC-26, AC-28)

```mermaid
flowchart TD
  A[Emitir] --> B{Registro escolhido e campos obrigatórios preenchidos?}
  B -->|não| C[Marca os campos e leva o foco ao primeiro]
  B -->|sim| D[POST /issued com request_id]
  D -->|201| E[Vai para o documento emitido: Nº 0001 emitido]
  D -->|sem resposta, 200 ou 422 idempotency_key_reused| L[Envio repetido: Alert ou aviso, sem duplicar]
  D -->|422 invalid| F[Mensagem em cada campo; Corrija os campos marcados.]
  D -->|422 record_unavailable| G[Alert com o foco; o seletor volta vazio]
  D -->|422 document_too_long| H[Alert das 10 páginas]
  D -->|409 versão mudou| I[Recarrega mantendo registro e campos que ainda cabem]
  D -->|403 forbidden| J[Estado sem permissão]
  D -->|503 render_busy, 429| K[Aviso; valores ficam; Emitir de novo]
```

- **Client checks first** (the API stays the authority): the record is chosen, required free fields filled, masks and lengths. A failure marks the fields (`FieldError`, `aria-invalid`), focus goes to the first, and a polite status says "Corrija {n} campos para emitir." (the same sentence as `fill.md`). Nothing is sent. Pressed from the phone's "Prévia", "Emitir" opens "Dados" first.
- **A refusal of the server that shows in "Dados"** (`invalid`, `record_unavailable`, `document_too_long`, `template_version_changed` and any other without a place of its own below): on the phone "Dados" opens by itself, and the focus goes to the `Alert` at its top, on every width.
- **Contract by value** (#149, AC-16; `../finance/contract-by-value.md`, section 7): when the template's published version prints a quantity (`uses_quantity`) and the chosen contract has none (`quantity` `null` in `GET /contracts/{id}`, read only for such a template), an `Alert` `warning` (`role="status"`) shows in the bottom bar, above "Emitir" and in both tabs of the phone: "Este contrato é por valor. A quantidade de sacas vai sair como «—»." It describes the button (`aria-describedby`) and blocks nothing; it goes away with another contract.
- **The request:** `POST /printable-forms/issued` `{ request_id, template_id, template_version, record_id, free_values }`. The `request_id` is the pending key of `../finance/title-form.md`, "Sending again", of the path `/printable-forms/issued` and the template: kept while the answer is unknown, also when the values change or the page is opened again. The button is disabled while the call runs and shows `Spinner` + "Emitindo…". **Whatever the screen shows for a variable is not sent**: the server resolves the values again at issue (AC-60), so the issued document may differ from the last preview if a register changed in between; this is correct and is told by the line "A prévia usa os dados de agora. Ao emitir, eles ficam gravados no documento." (the server's values are what is kept).
- **Lost answer** (no response, a timeout, a 5xx other than `render_busy`): `Alert` `destructive` at the top, focused, "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado."; the values stay.
- **200, in the page that lost the answer of the first try:** the info toast "Este registro já tinha sido salvo. Nada foi duplicado.", then the issued document, without `emitida=1`.
- **200 in any other case, or 422 `idempotency_key_reused`** (issued with other data): `Alert` `destructive` at the top, focused, with that sentence or the API's message; under it the link "Ver formulários emitidos", in another tab, and the button "Registrar outro", which issues with a new `request_id`.
- **201:** goes to `/formularios/emitidos/{id}?emitida=1` (`issued-document.md`), where the success `Alert` says "Documento Nº 0001 emitido." and "Imprimir" has the focus. No toast (6.22's rule: the page is the result).
- **422 `invalid`** ("Corrija os campos marcados."): each `details[]` goes to its field by path; an `Alert` `destructive` at the top of the form says "Corrija os campos marcados." with the count, and takes the focus. "Preencha {rótulo}." on an empty required free field; the fonts message of AC-23; a registered name the fonts can't print: `Alert` `destructive` "O nome cadastrado tem caracteres que não podem ser impressos. Corrija o cadastro." (it is the register's problem, not a field's).
- **422 `record_unavailable`:** the `Alert` `destructive` shows the API's message ("Este contrato não está mais disponível. Escolha outro." / "Este parceiro não está mais disponível. Escolha outro."), the picker is cleared, the pages return to the empty state and focus goes to the `Alert`, with the picker right below it. Typed free fields stay. Nothing was issued, no number taken.
- **422 `document_too_long`:** `Alert` `destructive` "O documento passa de 10 páginas. Encurte os campos livres ou o texto do modelo.".
- **409 `template_version_changed`:** reload the template, keep the record and the free fields that still fit by id and type, `Alert` `warning` "O modelo foi atualizado. Confira a prévia e emita de novo." and, when a field was dropped, "Mudaram no modelo e não foram mantidos: {campos}.". The preview is requested at once.
- **403 `forbidden`** (the permission was taken away meanwhile): the no-permission state below.
- **503 `render_busy`, 429 `too_many_requests`** (each person issues at most 60 documents in 10 minutes; the previews have a count of their own): `Alert` `destructive` at the top, above the phone's tabs, focused, with the API's text ("O sistema está ocupado. Tente de novo em instantes." or "Cada pessoa emite no máximo 60 documentos em 10 minutos. Espere alguns minutos e tente de novo."); values stay; "Emitir" enabled again; nothing stored, no number taken. A double click issues one document (AC-26).
- **The number is never typed and never shown before the issue** ("Nº ____").

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real title; `Skeleton` of the form (a picker and 2 fields) and of the pages (A4 block, "Montando a prévia…") |
| Loaded, no record yet | the form, and the pane `Empty` "Escolha o contrato para ver as páginas." |
| Page updating | the old pages at `opacity-60`, `aria-busy` on the pane |
| Missing data | the "Em branco no cadastro" `Alert` |
| **No permission for the record** (AC-67) | the template stays listed and opens, but in place of the picker, the free fields, the pages and "Emitir" the page shows `Empty` (icon `Lock`): title **"Você não tem permissão para ver contratos."** (or "…parceiros.") and the text "Para emitir este documento é preciso poder ver {contratos\|parceiros}. Peça a um dono da companhia." with the button "Voltar para Modelos". The title and header stay. The same state replaces the form when the API answers 403 on a preview or an issue |
| **Contract source, template with partner variables other than the name, member without `partner:read`** (M-25) | the member **has** `contract:read`, so the page opens, but the contract picker call (`GET .../templates/{id}/contracts`), the preview and the issue answer 403 with "Você não tem permissão para ver parceiros.". The screen shows the same inline state as above, with the title **"Você não tem permissão para ver parceiros."**, the text "Este documento usa dados do parceiro do contrato. Para emitir, é preciso poder ver parceiros. Peça a um dono da companhia." and "Voltar para Modelos"; no picker, no free fields, no "Emitir". It is told **on opening** (the first 403 of the picker), not after the person types. A template whose only partner variable is the name does not reach this state (the contract's own data carries the name) |
| Source "Contrato de compra" on a `farm` | `Not found` (404 of the API, 6.7), "Voltar para Modelos" |
| Archived template | as `fill.md`: `Alert` `destructive` "Este modelo está arquivado. Reative-o para emitir." (the API's text for documents) with, for `manage`, "Reativar modelo", else "Voltar para Modelos"; no form |
| Template never published | `Empty` `FilePen`, "Este modelo ainda não foi publicado", text "Só dá para emitir depois que ele for publicado.", with `manage` the button "Abrir o editor" |
| Error loading the template | destructive `Alert` + "Tentar de novo" |
| Issuing | "Emitindo…", the form disabled |
| Leaving with typed free fields | `ConfirmDialog` `simple` "Descartar o que você preencheu?" "O que você digitou será perdido." "Continuar preenchendo" / "Descartar"; a record choice alone asks nothing. Nothing typed is kept in the browser (personal data, AC-69) |

## Components

`PageHeader`, `Badge`, `Tabs` (phones), `FieldGroup`, `Field`, `FieldLabel`, `FieldDescription`, `FieldError`, `Input`, `Textarea`, `DecimalInput`, `MoneyInput`, `DateInput`, `PartnerCombobox`, `DocumentContractCombobox` (local; may reuse `ContractSelect` of 6.12 if it can show this row), `Command`, `Popover`, `Sheet`, `Alert`, `Empty`, `Button`, `FormActions`, `PagesPreview`, `ConfirmDialog`, `Skeleton`, `Spinner`, `ForbiddenState`, `RequirePermission`/`useCan`.

## Actions and calls

| Action | Call |
|---|---|
| Open | `GET /printable-forms/templates/{id}` (published version; `printable_form:issue` or `read` may read it, A-6), then, with `?contrato=`, `GET /contracts/{id}` |
| Search the records | contracts: `GET /printable-forms/templates/{id}/contracts?search=&page=` (rows carry `quantity_text`); partners: `GET /partners?search=` (finds the start of a CPF/CNPJ with or without punctuation) |
| Preview | `POST /printable-forms/templates/{id}/issue-preview` |
| Emitir | `POST /printable-forms/issued` |
| Atualizar a prévia | the preview again, with the same values; drawn only inside the `notice` line while a notice is shown (`index.md`, rule 3), and in "Em branco no cadastro" |

## Responsive

| Width | Layout |
|---|---|
| ≥ 1280 px | the form `max-w-xl`, the pages fill the rest |
| 1024–1279 px | the same, pages "Ajustar" |
| < 1024 px | tabs "Dados" and "Prévia", the bar sticky; pickers open as bottom `Sheet`s |
| < 768 px | one column, targets 44 px, `inputMode` per type (`decimal` for Número and Valor, `text` for the rest), `enterkeyhint="next"`, the last control "done" |

## Accessibility

- `h1` the template's name (`<title>` "Emitir documento: {nome} · {APP_NAME}"); the form's sections are `h2`.
- Every control has its visible label tied to it; helpers and counters are `aria-describedby`; required adds the word "obrigatório" to the label (no asterisk).
- The pickers are comboboxes (`role="combobox"`, `aria-expanded`, `aria-controls`, `aria-activedescendant`); each row's text is its accessible name; "Mostrar mais" is a button in the list; the number of results is announced politely after a search ("{n} contratos").
- The "Em branco no cadastro" alert is a `ul` inside an `Alert` (`role="status"`); links that open another tab say so in their names. It is not the only place the information lives: the pages show the lines to write on.
- Errors: `aria-invalid`, `FieldError`, one `role="alert"` summary; the first invalid control takes focus on "Emitir".
- Preview updates are not announced; only these changes, once each: the page count ("O documento tem {n} páginas."), "O documento passa de 10 páginas." and the end of it.
- Targets 44 px on phones; reduced motion: nothing animates.

## Acceptance criteria covered

AC-26 (one document per request, no number on refusal), AC-28 (stale version), AC-59 (the record picker by source, search, 20 per page), AC-60 (the values come from the server; the pages show them), AC-61 (the blank list, free fields' required rule), AC-62 (issue and its refusals), AC-64 (footer in the pages), AC-67 (the three permissions and the no-permission state), AC-71 and AC-72 (the examples run through this screen), M-2, M-7 to M-9, M-21.
