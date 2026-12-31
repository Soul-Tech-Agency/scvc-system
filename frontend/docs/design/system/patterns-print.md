# Patterns: printed documents (section 6.23)

### 6.23 Printed documents

A few documents are printed: signed records (the monthly time sheet, `screens/staff/time-sheet-print.md`) and reports taken to a meeting (the expense report was one until its screens were removed, 2026-12-24: `screens/finance/expense-report-print.md`, whose page 1 is a summary that fits one A4 and whose bars print in black and white). The app generates **no PDF**: the browser prints the page (`window.print()` from the button "Imprimir"), so the screen and the paper are one markup, with no second "print version". A printed page is a record and a signature, so it carries its own rules.

| Rule | Value |
|---|---|
| Page | `@page { size: A4 portrait; margin: 15mm; }`; a document that must fit one page takes 10 mm above and below, and 9pt throughout (`screens/staff/time-sheet-print.md`) |
| Colors | the print forces the light tokens (`color-scheme: light`); text is `foreground` on `background`; no other color; table borders are `border`, 0.5pt solid. Marks are **words** (and, at most, an asterisk that points at a time), never color, because the paper may be black and white |
| Type | IBM Plex Sans 10pt; numbers `tabular-nums`; row text 9pt; the title 14pt semibold; never below 9pt |
| Rows | `tr { break-inside: avoid }`; `thead { display: table-header-group }` so the header rows repeat on every page; a line is never cut between pages |
| Blocks that must stay whole | the totals, the legend, the declaration, and the signatures are one block with `break-inside: avoid`; if it does not fit under the last row, the whole block moves to the next page |
| Hidden when printing | the sidebar, header, banners, `PageHeader`, alerts, buttons, and focus rings (`print:hidden`) |
| Page numbers | "Página 1 de 2" at the bottom center with `@page` margin boxes, where the browser supports them; a running line with the document's owner and period names every page where it does not |
| No shadow, no radius, no images | a printed page has none |
| Sentence case | the title and labels follow 2.2 (no capitals for emphasis) |
| The button's help | next to "Imprimir", a plain line: "Na janela de impressão, escolha papel A4 e desmarque «Cabeçalhos e rodapés»." |
| What the page never says | that it complies with a regulation. A document that is an internal control says so by not claiming otherwise (the time sheet never writes "REP") |

The screen shows the same block on a white surface with a `border` (no shadow), at the width of the printable area on a wide screen and at full width below 768 px, where it is read and not printed.

The `@media print` rules live in the stylesheet of the document's own component (`TimeSheetPaper`, local to `features/staff`); no library is used. The router keeps the last pages mounted and hidden, so a rule that hides the rest of the paper must stop with its page: the `style` gets `media="not all"` when the page is hidden (`onlyWhileShown`, in `src/lib/only-while-shown.ts`; "Posição do sócio" and the ticket use it for their `@page` too), or the next page would print blank or on the wrong paper.

**Any other page printed from the browser** keeps its titles, totals, notices and tables. The shared pieces leave the paper by themselves: `FilterBar`, `SectionNav`, the page buttons of a list, `FormActions`, `StepActions`, and every `Button`, except the ones that say something on paper: a link in the text (`variant="link"`), a chosen value (`role="combobox"`, a date, or a pressed toggle), and the title of a part that opens and closes. A row is never cut between pages. A list narrowed by a filter or a search says so in one line that `FilterBar` prints ("Filtros: Vencimento 01/12/2026 a 31/12/2026, Situação Em aberto"); a filter built in a page joins the line with `useFilterOnPaper`. The line is the same at every width and follows the applied values: on a phone, where the controls are in the sheet, `FilterBar` keeps a copy of the main ones outside the document, which sends no request. Nothing is added to a page for this.
