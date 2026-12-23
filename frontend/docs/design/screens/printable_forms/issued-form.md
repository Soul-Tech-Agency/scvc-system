# Uma ficha emitida (the detail, and where an issue ends)

**Route:** `/formularios/emitidos/{id}` (`?emitida=1` right after issuing) · **Layout:** App, Detail template (3.5) · **Users:** whoever issued it, the clerk who matches the paper, the owner · **Permission to open:** `printable_form:read`, or `printable_form:issue` for what the member issued himself (`index.md`, "Issue without read"; a colleague's shows the not-found state) · **Actions:** "Duplicar" needs `printable_form:issue` · **Company kinds:** both · **Phone:** yes (360 px)

Rules: `docs/product/features/printable-forms.md` AC-25, AC-29 to AC-32, AC-34, AC-36, AC-40, AC-50; ADR 0035 D5, D11, D12. Patterns: `index.md` (PDF), `design-system.md` 3.5 (Detail), 6.8, 7.2, 7.4, 7.10, 10.

**v6:** this screen is for an issued **ficha**. An issued **document** (kind `document`) opens on the same route with `issued-document.md`.

## Purpose

Show an issued ficha as it was filled (read-only), reprint the very same paper, and start a duplicate. It is also **the screen where an issue ends**: after "Emitir" the member lands here with "Imprimir" in focus. The ficha is immutable (D-3): nothing on this page edits, cancels, or deletes it.

## Layout

```
+---------------------------------------------------------------------------------+
| Fichas e formulários / Formulários emitidos / Nº 0041                           |
| Ficha de Aplicação · Nº 0041                  [ Imprimir ] [ Baixar PDF ] [ Duplicar ] |
| [Versão 2] [Duplicado da Nº 0038]                                               |
|                                                                                 |
| [ok] Ficha Nº 0041 emitida.   (only right after issuing)                        |
|      Imprima agora ou baixe o PDF. O número já é desta ficha.                   |
|                                                                                 |
| Emissão                                                                         |
|   Modelo         Ficha de Aplicação (nome na emissão)                           |
|   Versão         2                                                              |
|   Emitida em     26/11/2026 14:30                                               |
|   Emitida por    Maria Souza                                                    |
|   Arquivo        PDF, 84 KB                                                     |
|                                                                                 |
| Valores                                                                         |
|   TALHÃO           A — Fazenda Boa Vista                                        |
|   TRATORISTA       Jeferson                    Q/BOMBA  10 alq                  |
|   D.i              25/11/2026                  HORA INÍCIO  06:00               |
|   MANHÃ            das 06:00 às 10:00     TARDE  das 15:00 às 19:00   NOITE  —  |
|                                                                                 |
|   PRODUTOS                                                                      |
|   Produto                     L. ALQ     L. BOMBA                               |
|   Disperse                    100 ml     1 L                                    |
|   Ubifol Zn + Multimicros     600 g      6 kg                                   |
|   OBS: …                                                                        |
|                                                                                 |
| Fichas emitidas não mudam. Para corrigir uma ficha, use Duplicar.               |
+---------------------------------------------------------------------------------+
```

`max-w-3xl`; the table of products may use the full width (3.5). On a phone the three buttons become: "Imprimir" (primary, full width, 44 px), then "Baixar PDF" and "Duplicar" side by side (or stacked under 360 px).

## Components

`PageHeader` (breadcrumb, title, badges, actions), `PdfActions`, `Badge` ("Versão {n}"), a link "Duplicado da Nº {n}", `Alert` (success), `LabeledValue` in `dl`s, `Table` (read-only, a table block), `Skeleton`, `Spinner`, `FileSize`, `DateTime`, `Quantity`.

## What is shown

**Header:** the title is "{template_name} · {number_text}" (the name **kept at issue**, AC-50: a later rename does not change it). Badges: `outline` "Versão {n}"; and, when it exists, the link "Duplicado da Nº {n}" (to `/formularios/emitidos/{duplicated_from_id}`; plain text if the source cannot be read).

**Emissão** (`LabeledValue`s): Modelo (the name at issue), Versão, Emitida em (`dd/MM/yyyy HH:mm`, Brasília), Emitida por (`issued_by_name`, "—" when null), Arquivo ("PDF, {n} páginas, 84 KB", `FileSize`; the page count only when the API sends it, otherwise "PDF, 84 KB"; one order on both screens: type, pages, size).

**Valores:** the filled values **by the version's definition**: the screen reads `GET /printable-forms/templates/{template_id}/versions/{template_version}` (`printable_forms_template_version_get`, `read`) and walks its blocks in order:

| Block | Shown as |
|---|---|
| Cabeçalho | not repeated (the title is the page's) |
| Linha de campos | a `dl` in the row's columns (stacked below 768 px): the label (without the colon) and the value; an empty value "—" with the hidden "não informado" |
| Título de seção | an `h3` |
| Nota fixa | text in `text-muted-foreground` |
| Tabela | a read-only `Table` with the template's column labels; **only the filled rows** (as stored), numbers right-aligned `tabular-nums`; a computed cell shows its text and, when it was changed by hand, a small `Badge` "Alterado à mão" (the paper shows none; the screen may) |
| Caixa de texto | the label and the text, line breaks kept (`whitespace-pre-wrap`) |
| Linhas de assinatura | not shown (nothing is filled) |

Value formats: text as stored; a number with its suffix ("10 alq") and the decimal comma; a quantity "{amount} {unit}" through `Quantity` (7.2: comma, thousands dot, unit after); a date `dd/MM/yyyy`; a time `HH:mm`; a range "das 06:00 às 10:00" (an empty side "das --:-- às 10:00"); a choice as the chosen label (and, for the list's options, the others are not listed); a system-list value as its label with, for a free text, nothing marked; values are the ones **as stored** at issue (names never change afterwards).

A value whose field the version no longer has is impossible (published versions never change); a value not in the definition (it should not happen) is skipped.

**The line at the end:** "Fichas emitidas não mudam. Para corrigir uma ficha, use Duplicar." (`text-sm text-muted-foreground`). The wrong ficha stays as it is, with no mark (AC-32).

The page does **not** draw the page itself: the stored PDF is the proof; "Imprimir" and "Baixar PDF" open it. (Showing the PDF inline is question 7 of the report.)

## After "Emitir" (`?emitida=1`)

A `success` `Alert` (`role="status"`, icon `CheckCircle2`) opens the page: title "Ficha Nº 0041 emitida.", text "Imprima agora ou baixe o PDF. O número já é desta ficha." and two links, "Emitir outra ficha" (the fill page of the same template, empty) and "Ver todas as fichas" (the list). **"Imprimir" takes the focus** when the page loads with the parameter (6.22's one-tap write: the result is in the page, not only in a toast). The parameter is removed from the URL after the first render (`replace`), so a reload shows the normal page.

If the print is blocked, the fallback is the new tab of `index.md`, rule 2.

## Fields

None: the page edits nothing.

## Actions and calls

| Action | What it does | Call |
|---|---|---|
| Open | loads the ficha and, in parallel, the version's definition | `GET /printable-forms/issued/{id}` (`printable_forms_issued_get`), `GET /printable-forms/templates/{template_id}/versions/{n}` |
| Imprimir (Reimprimir) | fetches the stored PDF and prints it | `GET /printable-forms/issued/{id}/pdf` |
| Baixar PDF | saves `{nome}-0041.pdf` | the same |
| Duplicar | goes to `/formularios/modelos/{template_id}/preencher?duplicar={id}`; **disabled with the visible reason** when the template is archived: "Este modelo está arquivado. Reative-o para preencher ou duplicar." and, with `manage`, a link "Reativar modelo" (a call from the list's dialog logic) | none |
| Emitir outra ficha | goes to the fill page | none |

The print button uses the spec's two words: **"Imprimir"** when the page opens right after issuing (AC-25: the first paper) and **"Reimprimir"** on every later visit and in the list (AC-34). It is the same call and the same file; its description says "Imprime o mesmo arquivo da emissão." Whether one word should serve both is question 5 of the report.

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | `Skeleton` of the header and the sections; the breadcrumb already shows "Formulários emitidos" |
| Loaded | as in the layout |
| The definition does not load | `Alert` `warning` in "Valores": "Não foi possível mostrar os valores. Você ainda pode imprimir e baixar o PDF." with "Tentar de novo"; the buttons work |
| The PDF does not load | toast with the API's message; 404 "Esta ficha não existe mais." |
| Another company's ficha, unknown, or (without `printable_form:read`) issued by someone else | `Not found` of 6.7, "Esta ficha não existe mais.", "Voltar para Formulários emitidos" |
| No permission | `ForbiddenState` |
| Right after issuing | the success `Alert` above |
| Template archived | "Duplicar" disabled with its reason; "Imprimir" and "Baixar PDF" work (AC-4, AC-30) |

## Responsive

Below 768 px the `dl`s are one column and the table of values scrolls inside its container with a sticky first column (6.1's exception for wide tables) if it has more than three columns; below 360 px the buttons stack. The success `Alert` is the first thing on the screen.

## Accessibility

- `h1` "{nome} · Nº 0041", the `<title>` the same plus " · {APP_NAME}"; sections "Emissão" and "Valores" are `h2`; the template's section titles are `h3`.
- The table has the hidden caption "{título da seção}" or "{nome} · produtos"; the cells are `td` with `th scope="col"`.
- The success `Alert` is `role="status"`; focus goes to "Imprimir", whose description includes the first sentence. After an "Alterado à mão" badge the text is the word, with an icon.
- "Duplicado da Nº {n}" is a link named by its text.
- Personal data (names, free text) appear here and **never** in the title tag's dynamic part beyond the template's name and the number, a toast, or the URL.

## Acceptance criteria covered

AC-25 (the end of the issue: the number, "Imprimir", "Baixar PDF"), AC-29 ("Duplicado da Nº {n}", duplicate from here), AC-30 (archived), AC-31 (reprint is the stored file), AC-32 (immutable: no edit, delete, cancel), AC-34 (opening one: values read-only, version, "Duplicado da Nº {n}", "Reimprimir", "Baixar PDF", "Duplicar"), AC-36 (the "Alterado à mão" mark kept on screen), AC-40 (the personal values only here and in the PDF), AC-50 (the name at issue).
