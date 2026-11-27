# Patterns: printed documents (section 6.23)

### 6.23 Printed documents

A few documents are printed: signed records (the monthly time sheet, `screens/staff/time-sheet-print.md`) and reports taken to a meeting (the expense report, `screens/finance/expense-report-print.md`, whose page 1 is a summary that fits one A4 and whose bars print in black and white). The app generates **no PDF**: the browser prints the page (`window.print()` from the button "Imprimir"), so the screen and the paper are one markup, with no second "print version". A printed page is a record and a signature, so it carries its own rules.

| Rule | Value |
|---|---|
| Page | `@page { size: A4 portrait; margin: 15mm; }` |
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

The `@media print` rules live in the stylesheet of the document's own component (`TimeSheetPaper`, local to `features/staff`); no library is used.

**The exception: a PDF the server made and stored (printable forms, #87).** The forms the office builds (`screens/printable_forms/`) are numbered, immutable, and reprinted byte for byte, so the PDF is made by the server and the screen **never calls `window.print()` on the page**. `usePdfFile` fetches the PDF through the API client (the routes need the session and the company), makes a `blob:` URL, and either prints it or saves it, then revokes the URL. "Imprimir" on a desktop (`pointer: fine`) loads the blob into a hidden same-origin `iframe` and prints it, falling back to a new tab when the browser blocks it; on phones and tablets (`pointer: coarse`) it opens the blob in a new tab, where the phone's viewer has Print and Share. "Baixar PDF" saves it with the `Content-Disposition` name. The pending texts are "Preparando…" and "Baixando…"; a failure is a toast with "Não foi possível abrir o PDF. Baixe o arquivo e imprima por ele." The line of help is: "Na janela de impressão, escolha papel A4 e tamanho real (100%)." (a fixed-size PDF printed "ajustar à página" shifts the form). The CSP needs `frame-src blob:` beside `img-src blob:`. The page preview of the same forms is `PagePreview` (an `<img>` of the server's SVG, white in both themes).
