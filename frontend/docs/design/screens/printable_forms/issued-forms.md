# Formulários emitidos (the list of issued forms)

**Route:** `/formularios/emitidos` · **Layout:** App, List template (3.5) · **Users:** the office clerk and the owner (find the paper that came back), anyone who reprints or duplicates · **Permission to open:** `printable_form:read` (all issued), or `printable_form:issue` (only the member's own; the hint "Somente os que você emitiu." under the count; the "Modelo" filter and "Ver modelos" stay: `index.md`, "Issue without read") · **Company kinds:** both · **Phone:** yes (360 px)

Rules: `docs/product/features/printable-forms.md` AC-29 to AC-34, AC-50; ADR 0035 D12 (`GET /printable-forms/issued`). Patterns: `design-system.md` 6.1, 6.2, 6.6, 6.26, 7.4; shared rules in `index.md`.

## Purpose

Find an issued ficha by its number (the paper in hand), by the template, by the day, or by something written on it, and open, reprint, or duplicate it. Issued forms never change (D-3): the list has no edit, cancel, or delete.

## Layout

```
+--------------------------------------------------------------------------------------+
| Fichas e formulários / Formulários emitidos                                          |
| Formulários emitidos                                                                 |
| 134 fichas                                                                           |
|                                                                                      |
| [ (lupa) Buscar em nomes e textos ] [Modelo: Todos v] [Nº  ____] [Período: Todo o período v] |
| +----------------------------------------------------------------------------------+ |
| | Nº        Modelo               Emitida em        Emitida por   Origem       [..] | |
| |----------------------------------------------------------------------------------| |
| | Nº 0041   Ficha de Aplicação   26/11/2026 14:30  Maria Souza   Duplicado da Nº 0038 [Reimprimir][...]|
| | Nº 0040   Ficha de Aplicação   26/11/2026 09:12  João Lima                 [...]  |
| | Nº 0007   POP de limpeza       25/11/2026 17:45  Maria Souza                      |
| +----------------------------------------------------------------------------------+ |
| 1–20 de 134      Linhas por página [20 v]          < Anterior  1 2 [3] ... Próxima > |
+--------------------------------------------------------------------------------------+
```

Phone (360 px): search, then "Filtros (n)" (a bottom sheet with Modelo, Nº, Período), the rows as blocks:

```
+--------------------------------+
| Nº 0041 · Ficha de Aplicação [...]|
| 26/11/2026 14:30 · Maria Souza |
| Duplicado da Nº 0038           |
+--------------------------------+
```

The first line is the link to the ficha; the menu button at the top right opens "Reimprimir", "Baixar PDF", "Duplicar".

## Components

`PageHeader` (breadcrumb, count), `FilterBar` (6.26: the search, three main filters, nothing under "Mais filtros"), `SearchInput`, `FilterSelect` / combobox for the template, a number `Input`, `PeriodFilter` (`allowAll`), `DataTable`, `DropdownMenu`, `PdfActions`, `Badge`/text, `Empty`, `Alert`, `Skeleton`, `Pagination`.

## Filters

| Label | Type | Required | Default | URL parameter | API parameter | Notes |
|---|---|---|---|---|---|---|
| Buscar (`SearchInput`, accessible name "Buscar em nomes e textos preenchidos"; placeholder "Buscar por nome ou texto") | text | no | empty | `busca` | `search` | any filled text or name, ignoring case and accents (AC-34); up to 60 characters; debounce 300 ms. **Never in a toast or a log** (6.2); the API anonymizes `search` |
| Modelo | combobox of the company's templates (`GET /printable-forms/templates`, `manage` sees all; a member with only `read` sees the published ones, so a template archived since or never listed to him is a chip when the URL holds it), first option "Todos" | no | Todos | `modelo` | `template_id` | lists current names; finds the forms of a template **under any name it had** (AC-34, AC-50): the helper under the list says "Mostra também as fichas emitidas com o nome antigo do modelo." |
| Nº (accessible name "Número da ficha") | number `Input`, `inputMode="numeric"`, whole numbers only, 112 px wide, a hidden prefix "Nº" shown as an addon | no | empty | `numero` | `number` | runs on Enter and on leaving the field (a whole number is searched: no debounce, as 6.2's whole-value search); "Use só números." for a non-number |
| Período (`PeriodFilter`, hidden prefix "Período:") | presets Hoje, Ontem, Últimos 7 dias, Últimos 30 dias, Este mês, Mês passado, **Todo o período**, Personalizado | no | **Todo o período** | `periodo`, `de`, `ate` | `from`, `to` (**dates `yyyy-MM-dd` in Brasília time**, both included) | the screen sends dates, never a time (AC-34's "10/03 at 23:30 is in the period ending 10/03" is the server's); "A data final não pode ser antes da inicial." |
| Página | | | 1 | `pagina`, `por_pagina` | `page` | 20 per page fixed by the API; the "Linhas por página" select is not drawn (the API takes no size) and the footer is the count and the pager only |

The default period is "Todo o período" on purpose: a member who looks for Nº 0007 from last month must not be filtered out silently by a default period. The list is newest first, so the most recent issues are on top anyway.

Filtered with no result, **"Limpar filtros"** sits on line 2 (6.26a) with the chips: "Modelo: Ficha de Aplicação (remover filtro)", "Nº: 41 (remover filtro)".

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Nº | "Nº 0041" as a link to the ficha (`number_text`); accessible name "Ficha Nº 0041" | left, `tabular-nums` | `number_text` |
| Modelo | the name **at issue** (AC-50), with " · v{n}" in `text-muted-foreground` | left | `template_name`, `template_version` |
| Emitida em | `dd/MM/yyyy HH:mm` (Brasília, 7.4) | right, `tabular-nums` | `issued_at` |
| Emitida por | the issuer's name; "—" when null | left | `issued_by_name` |
| Origem | "Duplicado da Nº {n}" in `text-muted-foreground`, a link to the source ficha when it exists; empty otherwise | left | `duplicated_from_number_text`, `duplicated_from_id` |
| (actions) | "Reimprimir" `outline` `sm` (desktop) + the menu | right | |

Row menu ("Ações da ficha Nº 0041"): **Ver** (the link), **Reimprimir**, **Baixar PDF**, **Duplicar** (`printable_form:issue` only; for a ficha of an archived template it is shown disabled with the visible reason in the menu "Este modelo está arquivado. Reative-o para preencher ou duplicar."). "Reimprimir" and "Baixar PDF" call `GET /printable-forms/issued/{id}/pdf` (the stored file, byte-identical to the first print, AC-31). There is **no edit, cancel, or delete**, and no mark of being replaced (AC-32).

The menu "Ver o modelo" is not offered (the template is not a record the ficha owns). A member who builds can reach it from "Modelos".

## Documents (v6, slice 1: AC-66, AC-69, AC-70)

The list shows **documents and fichas together** (AC-66). The page's title and the route stay "Formulários emitidos"; the count line says "{n} formulários" ("1 formulário"), since a document is one too. What changes:

```
| Nº       Tipo        Modelo                      Dados                           Emitido em        [..] |
| Nº 0012  [Documento] Contrato de compra · v2     Contrato 004/2026 · João da Silva  21/12/2026 14:30 [Reimprimir][...]|
|                      Maria Souza                                                                    |
| Nº 0041  [Ficha]     Ficha de Aplicação · v2     —                               26/11/2026 14:30 ...|
|                      João Lima · Duplicado da Nº 0038                                               |
```

| Column | Content | Alignment | API field |
|---|---|---|---|
| Tipo (new, after "Nº") | `Badge` `outline`, "Documento" (`FileText`) or "Ficha" (`ClipboardList`) | left | `kind` |
| Dados (new, after "Modelo") | for a document, from the values kept at issue: "Contrato 004/2026 · João da Silva", "Contrato sem número · João da Silva", "João da Silva" ("Um parceiro") or "—" ("Nenhum registro"); for a ficha "—". Truncated with `title` (a name is personal data: no `title` on a phone) | left | `record_label` |

- **Width:** at ≥ 1280 px the columns are Nº, Tipo, Modelo, Dados, Emitida em, Emitida por, Origem, actions. From 768 to 1279 px **"Emitida por" and "Origem" move into a second line under "Modelo"** (muted: "Maria Souza · Duplicado da Nº 0038"), so the table keeps six columns without scrolling sideways (designer decision DD-8).
- **Column headers:** the list holds both kinds and "formulário" is masculine, so the headers "Emitida em" and "Emitida por" of v5 become **"Emitido em"** and **"Emitido por"** (the list's title is "Formulários emitidos").
- **Search** (`busca`): the placeholder becomes "Buscar por nome, contrato ou texto" and the accessible name stays "Buscar em nomes e textos preenchidos". It finds the partner's name, CPF/CNPJ, the contract's number and any free field (AC-66). Up to 60 characters (a CPF/CNPJ fits). Never in a toast, a log, or the `<title>`.
- **Row menu for a document** ("Ações do documento Nº 0012"): "Ver", "Reimprimir", "Baixar PDF". **No "Duplicar"** (fichas only, AC-29) and no "Emitir de novo" (slice 2). The row link's accessible name is "Documento Nº 0012" (a ficha's stays "Ficha Nº 0041").
- The filter "Modelo" lists both kinds' templates; the helper "Mostra também as fichas emitidas com o nome antigo do modelo." becomes "Mostra também os formulários emitidos com o nome antigo do modelo."
- **Empty (nothing yet):** title "Nenhum formulário emitido", text "Os documentos e as fichas que você emitir aparecem aqui, do mais novo para o mais antigo." (replaces "Nenhuma ficha emitida" once documents exist; both kinds share it). Filtered: "Nenhum formulário com estes filtros. Confira o número, o período ou o texto."
- No filter by "Tipo" in this list (not in AC-66); the column and the badge serve the eye.

## Actions and calls

| Action | What it does | Call |
|---|---|---|
| Open the page | loads the first page | `GET /printable-forms/issued?template_id=&number=&from=&to=&search=&page=` (`printable_forms_issued_list`) |
| Open a ficha | goes to `/formularios/emitidos/{id}` | none |
| Reimprimir | fetches the stored PDF and prints it ("Preparando…") | `GET /printable-forms/issued/{id}/pdf` (`printable_forms_issued_pdf`) |
| Baixar PDF | saves `ficha-de-aplicacao-0041.pdf` ("Baixando…", then "Arquivo baixado.") | the same |
| Duplicar | goes to `/formularios/modelos/{template_id}/preencher?duplicar={id}` | none (the fill page calls `.../duplicate`) |

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | 8 skeleton rows (5 on phones) under the real title |
| Loading, again | the old rows at `opacity-60`, `aria-busy` |
| Empty, nothing yet | `Empty`, icon `FileCheck2`, title "Nenhuma ficha emitida", text "As fichas que você emitir aparecem aqui, da mais nova para a mais antiga.", the button "Ver modelos" (to `/formularios/modelos`) |
| Empty, filtered | "Nada encontrado", text "Nenhuma ficha com estes filtros. Confira o número, o período ou o texto.", "Limpar filtros" |
| Error loading | destructive `Alert` + "Tentar de novo" |
| Reprint failed | toast with the API's message; a 404 (gone) "Esta ficha não existe mais." |
| No permission | `ForbiddenState` |
| A filter by a template the member cannot see | the chip "Modelo: {nome}" is shown from the list; if the id is unknown the chip reads "Modelo: Modelo não encontrado" and "Limpar filtros" removes it (as the finance filters, 10) |

## Responsive

From 768 px the table; below, the blocks of "Layout". The filter bar follows 6.26 and 6.26a: search + three main filters on one line at ≥ 1280 px (the period button's text is the period alone), the chips on the second line; below 768 px the search and "Filtros (n)" (Modelo, Nº, Período in the sheet, "Aplicar" and "Limpar"). The "Reimprimir" button is in the menu on phones.

## Accessibility

- `h1` "Formulários emitidos"; the table's hidden caption "Lista de formulários emitidos"; a hidden "Ações" header.
- The number link is named "Ficha Nº 0041" (a list of links is not a list of bare numbers, as in the requests of `procurement`).
- The period button's accessible name starts "Período:" (6.2). The number field is a labelled `Input` with the visible addon "Nº" tied by `aria-describedby`.
- "Duplicado da Nº {n}" is a link with the text as its name.
- After a filter changes, a polite status reads the count ("12 fichas").
- A disabled "Duplicar" keeps its reason as text inside the menu.

## Acceptance criteria covered

AC-29 (duplicate starts here), AC-30 (archived: "Duplicar" refused with its reason), AC-31 (reprint, download), AC-32 (no edit, delete, cancel, no mark), AC-34 (the list, 20 per page, newest first, the filters, Brasília dates, `search`), AC-50 (the name at issue, the filter by template under any name).
