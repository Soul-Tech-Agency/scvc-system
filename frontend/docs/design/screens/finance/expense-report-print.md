# Relatório de gastos (a página para imprimir, A4)

**Route:** `/financeiro/relatorio-de-gastos/imprimir` with the report's URL parameters (`periodo` and `mes` / `trimestre` / `ano` / `de` and `ate`) · **Layout:** App on the screen; **the printed page shows only the report** · **Users:** the owner or the member who presents to the sócios, printing it or saving it as PDF for the meeting · **Permission to open:** the same as `expense-report.md` (owner or `finance_report:read` [Q-7]; "Pessoal" and the suppliers follow their permissions) · **Company kinds:** both · Desktop (printing)

Rules: `docs/product/features/partner-expense-report.md` @ 00655aeb, slice 2 (AC-20 to AC-23) [Q-6]. Patterns: `design-system.md` 6.23 (printed documents), which the rules below instantiate, and `expense-report.md` for every figure, text and permission. The model is `screens/staff/time-sheet-print.md`.

**Status:** designed on the PO's recommendation **(a)** of Q-6 (print or save as PDF from the browser). With Q-6 (b), this page is replaced by a generated file; with (c), it stays and slice 4 adds a spreadsheet. The figures depend on Q-1 to Q-5 and Q-7 to Q-9 exactly as `expense-report.md` says.

## Purpose

The paper (or PDF) put in front of the sócios: **page 1 is the whole summary**, so a meeting can run on one sheet; the categories and the suppliers follow for whoever wants the detail. The app generates **no file and keeps none** (AC-23): the browser prints, and "Salvar como PDF" in the browser's print window makes the PDF.

## Layout on the screen

```
+------------------------------------------------------------------------------+
| Relatório de gastos / Imprimir                                               |
|                                                                              |
| Relatório de gastos para impressão         [ Imprimir ] [ Voltar ao relatório ] |
| Na janela de impressão, escolha papel A4 e desmarque «Cabeçalhos e rodapés». |
| Para gerar o PDF, escolha «Salvar como PDF» como impressora.                 |
|                                                                              |
|   +----------------------------------------------------------------------+   |
|   |  the report, as it prints (below)                                    |   |
|   +----------------------------------------------------------------------+   |
+------------------------------------------------------------------------------+
```

- The paper is drawn on the page as a white block with a `border` (no shadow), at the width of A4's printable area (180 mm) on a wide screen and full width below 768 px (6.23). On a phone it is read; printing still works.
- **"Imprimir"** (`default`, `Printer`) calls `window.print()`. It is disabled with "Carregando…" until the figures have loaded, so a half-loaded page is never printed.
- **"Voltar ao relatório"** goes to `/financeiro/relatorio-de-gastos` with the same parameters.
- **The period is not changed here.** To print another period, the person goes back and chooses it; the breadcrumb and the title of the paper say which period it is.
- The `PageHeader`, the sidebar, the banners, the help lines and the buttons do not print (`print:hidden`).
- **The browser's tab title** (which becomes the PDF's suggested file name in most browsers): "Relatório de gastos – {empresa} – {período}" ("Relatório de gastos – Cerealista Boa Safra – outubro de 2026").

## The report as it prints (A4, portrait)

### Page 1: the summary (AC-20, AC-21)

```
+------------------------------------------------------------------+
| Cerealista Boa Safra · CNPJ 12.345.678/0001-95                   |
| Relatório de gastos · outubro de 2026 · Valores pagos            |
|------------------------------------------------------------------|
| Gastos pagos em outubro de 2026                                  |
| R$ 184.320,50                                                    |
| ↑ R$ 12.410,00 a mais que setembro de 2026 (+7,2%)               |
| ↓ R$ 3.050,00 a menos que outubro de 2025 (−1,6%)                |
|                                                                  |
| Onde mais se gastou                                              |
| Pessoal            R$ 62.400,00  33,9%  ■■■■■■■■■■■■■■■■■■■■     |
| Energia            R$ 41.880,00  22,7%  ■■■■■■■■■■■■■            |
| Frete              R$ 28.300,00  15,4%  ■■■■■■■■■                |
| Manutenção         R$ 18.910,00  10,3%  ■■■■■■                   |
| Combustível        R$ 12.700,00   6,9%  ■■■■                     |
| Outras categorias  R$ 20.130,50  10,9%  ■■■■■■                   |
|                                                                  |
| Fora dos gastos (não entram no total)                            |
| Compras de grão               R$ 2.410.300,00  +18,0% que set/26 |
| Impostos retidos repassados      R$ 31.150,00  +11,2% que set/26 |
| A compra de grão é a mercadoria que a empresa revende. Os        |
| impostos retidos são dos produtores, só repassados ao governo.   |
|                                                                  |
| Perdoado pelo credor                                             |
| Contas a pagar que o credor perdoou. Não entram em Pago nem no   |
| total.                                                           |
| R$ 3.200,00 no período                                           |
| ↑ R$ 1.200,00 a mais que set/26 (+60,0%)                         |
| Por categoria, na página 2.                                      |
|                                                                  |
| Pago: o que saiu no período, com juros, multa e desconto, mais   |
| os lançamentos manuais.                                          |
|------------------------------------------------------------------|
| Gerado em 07/11/2026 às 15:42 por Ana Souza · Página 1 de 2      |
+------------------------------------------------------------------+
```

- **The running header** (every page, AC-21): line 1 the company's name and CNPJ (the company in use; never another, AC-2); line 2 "Relatório de gastos · {período} · {base}", where the base is **"Valores pagos"** [Q-1 (a)] ("Valores com vencimento no período" with Q-1 (b); with Q-1 (c), the base chosen on the screen).
- **The running footer** (every page, AC-21): "Gerado em {dd/MM/yyyy} às {HH:mm} por {nome do membro}", repeated through the `tfoot` of a presentation table. The time is when the page loaded, Brasília time. **"Página {n} de {total}" is the `@page` `@bottom-right` margin box** (9pt; Chrome 131+), a separate element at the right edge, not part of the footer line (accepted deviation, review of R3 d2557e20). Where the browser does not support margin boxes, the footer prints without "Página" (6.23). The wireframes show both on one line only as a sketch. **On the last page the footer line sits right after the content, not at the bottom of the sheet** (`tfoot` behaviour; accepted, review of c68452e4): it is the document's metadata, it still prints on every page, and "Página" stays at the sheet's bottom. Do not pin it with `position: fixed` or a spacer: fixed elements overlap rows on the other pages and a spacer can push a blank last page. In Firefox (no margin boxes) the footer prints without "Página", as above.
- **The figure** is 22pt semibold (the print's display figure; the screen's `text-3xl` is too big for paper); the rest follows 6.23 (10pt; rows 9pt; never below 9pt).
- **A period not yet ended** [Q-9 (a)]: the line "Comparado até o mesmo dia: {data}." prints right under the two comparisons on page 1 (without the icon, 6.23), and again under the heading "Gastos por categoria"; the comparisons are named by their cut dates, as on the screen. The header's period stays as chosen ("novembro de 2026"), followed by "(em andamento)": "Relatório de gastos · novembro de 2026 (em andamento) · Valores pagos". With Q-9 (b): no sentence, whole earlier periods, and the header keeps "(em andamento)". It adds one line to page 1's budget (35 of about 52).
- **The comparisons** keep their words and arrows; in "Fora dos gastos" the period is shortened to "set/26" to keep each row on one line (the header already names the period in full).
- **Without "Pessoal"** (AC-9, AC-22): the label is "Gastos pagos em {período}, sem pessoal" and the line "Pessoal: sem permissão para ver. O total não inclui o pessoal." prints under the figure, with the word, not the `Lock` icon (no images on paper, 6.23). The same for an empty period: "Nenhum gasto neste período." in place of the bars (AC-17).
- **"Perdoado pelo credor" on page 1** (#140, A14, same content as `expense-report.md`): right after "Fora dos gastos" and its sentence, before the "Pago:" explanation. A heading line "Perdoado pelo credor" (approved), the help line "Contas a pagar que o credor perdoou. Não entram em Pago nem no total." (approved), the figure "R$ {valor} no período" at 10pt semibold (not the 22pt display figure: there is one per page), the two comparison lines as the total's (arrows as text, periods shortened to "set/26" like "Fora dos gastos", "Comparado até o mesmo dia" not repeated), and the line "Por categoria, na página 2." (proposed; the screen's "Por categoria, na tabela abaixo." does not fit paper). No icon (no images on paper). **Drawn only when `forgiven` is not `null`**; otherwise the page is exactly as before. With the personnel permission missing, nothing is added about Pessoal (the line under the figure already says it). The block adds up to 6 lines to the budget below.
- **Page 1 must fit one A4 page** (AC-21). It always does, because its content is bounded: a header, the figure and two lines, at most 6 bars, at most 2 "Fora dos gastos" rows and their sentence, the "Perdoado pelo credor" block and the explanation. Measured budget at 10pt with 15 mm margins: about 52 lines available, about 40 used in the worst case (both comparisons, 6 bars, 2 outside rows, the forgiven block, the permission line, the "permuta" line). The whole summary is one block with `break-inside: avoid` and the detail starts with `break-before: page`.

### Page 2 and after: the detail (AC-20)

```
+------------------------------------------------------------------+
| Cerealista Boa Safra · CNPJ 12.345.678/0001-95                   |
| Relatório de gastos · outubro de 2026 · Valores pagos            |
|------------------------------------------------------------------|
| Gastos por categoria                                             |
| Categoria       Pago      %     Comparado com    Comparado com   Venceu   |
|                                 set/2026         out/2025                 |
| Pessoal     62.400,00  33,9%  +2.100,00 +3,5%  +4.000,00 +6,8%  62.400,00 |
| ...                                                              |
| Total      184.320,50  100%  +12.410,00 +7,2%  −3.050,00 −1,6% 190.200,00 |
|                                                                  |
| Perdoado pelo credor, por categoria                              |
| Contas a pagar que o credor perdoou. Não entram em Pago nem no   |
| total.                                                           |
| Categoria   Perdoado (R$)  Comparado com    Comparado com       |
|                            set/2026         out/2025            |
| Manutenção     2.000,00   +800,00 +66,7%   +2.000,00 (—)       |
| ...                                                              |
| Total perdoado 3.200,00 +1.200,00 +60,0%   +3.200,00 (—)        |
| Fora do total                                                    |
| Compras de grão  500,00   +500,00 (—)      +500,00 (—)          |
| Compras de grão e impostos retidos perdoados não entram no       |
| total acima, como nos gastos.                                    |
|                                                                  |
| Maiores fornecedores                                             |
| Fornecedor               Pago       %     Comparado com set/2026 |
| Copel               41.880,00   22,7%    +9.880,00  +30,9%       |
| ...                                                              |
| Outros (23 fornecedores) 30.410,50 16,5% −1.020,00 −3,2%          |
|------------------------------------------------------------------|
| Gerado em 07/11/2026 às 15:42 por Ana Souza · Página 2 de 2      |
+------------------------------------------------------------------+
```

- **Tables:** the screen's columns at 9pt. The column headers keep the **full words** of the screen ("Comparado com setembro de 2026"), wrapping on two lines at 9pt; the short "set/2026" of the sketch above is not used (accepted deviation: no ambiguity on paper; only "Fora dos gastos" on page 1 keeps "set/26"). The money columns drop "R$" (the header row says "R$" once: "Pago (R$)") to fit five number columns in 180 mm; each comparison is one line, "+2.100,00 +3,5%". The "antes R$ …" line of the screen does not print (the earlier values are in the difference).
- **Rows** never split across pages; `thead` repeats on each page; the total row (`tfoot`) stays with at least the last two rows (6.23). Only the frame's `tfoot` (the running footer) repeats; a table's own total row must not repeat at the foot of each page (it is a `table-row-group`, fix c68452e4).
- **"Perdoado pelo credor, por categoria"** (#140, A14) prints after "Gastos por categoria" and before "Maiores fornecedores", only when `forgiven` is not `null`. Under the heading, the help line "Contas a pagar que o credor perdoou. Não entram em Pago nem no total." (approved; and "Comparado até o mesmo dia: {data}." when the period has not ended). Columns as the screen's `ForgivenTable` at 9pt: Categoria, "Perdoado (R$)" (no "R$" in the cells), the two comparisons ("+800,00 +66,7%"; "(—)" on a zero base; the second absent for a year); no share and no "Venceu" column. "Pessoal" is a row only when `personnel` is not `null`; a removed category keeps "(removida)". **"Total perdoado"** ("Total perdoado, sem pessoal" when `personnel` is `null`) is the last row of the first body (no `tfoot`, so it does not repeat on each page). **"Fora do total"** (approved) follows as a second body: a caption line, then "Compras de grão" and "Impostos retidos repassados", **each drawn only when not zero (not `null`)**, with the same columns, and the sentence "Compras de grão e impostos retidos perdoados não entram no total acima, como nos gastos." (proposed, as on the screen); with both absent, the caption and the sentence do not print. Black and white: text only, no bar, no color, no icon; the total row is told apart by a 0.5pt top rule and semibold, and "Fora do total" by its caption and a 0.5pt rule above it, not by shade. Rows stay whole; `thead` repeats; the total row stays with at least the last two category rows. The block follows the table rules above and the same helpers as the screen.
- **The suppliers** print only when the member sees them on the screen; otherwise the heading and the line "Fornecedores: sem permissão para ver as contas a pagar." print (AC-12, AC-22) [Q-4] [Q-7].
- **Links** print as plain text (no URLs written after them). The drill-down menus (and their "Permutas não aparecem no extrato" line) do not print; the "permuta" line under the total does.
- **The explanation** of "Pago" and "Venceu" prints once, under the category table.

## Print rules (6.23 applied)

| Rule | Value |
|---|---|
| Page | `@page { size: A4 portrait; margin: 15mm; }`; the running header and footer as above |
| Colours | light tokens forced; text `foreground`; no other colour |
| **The bars in black and white** (AC-22) | the bar is solid `foreground` (black) on a 0.5pt `border` track, 6 pt high; `print-color-adjust: exact` on the bar only, so it prints even when the browser drops backgrounds. If a browser still drops it, the share written beside it keeps the information |
| Arrows | text characters (↑ ↓ =) in the font, never icons |
| Hidden | sidebar, header, banners, `PageHeader`, help lines, buttons, alerts, focus rings |
| Blocks | the summary is one block; each table row is whole; the explanation stays with the table |
| No images, no shadow, no radius | 6.23 |
| What the page never says | that it is an accounting statement, a DRE or an audited report; it is a report of expenses as recorded |

The `@media print` rules live in the stylesheet of the report's own components (`ExpenseReportPaper`, local to `features/finance`), as the time sheet does. The paper reuses the screen's `ExpenseSummary` (with `variant="print"`), `CategoryBars` and `OutsideExpenses`. **The two tables are paper-specific components** in `ExpenseReportPaper` (accepted deviation: the screen's tables carry menus, phone list rows and the "antes" line), built from the **same row and format helpers** as the screen (`rowsOf`, `formatShare`, `formatChangePercent`, `formatAmount`), so screen and paper never disagree on a figure (AC-22). A new column or rule goes in the helper, not in one table only.

## Data

The same call as the screen (`GET /finance/reports/expenses?from=&to=`, ADR 0020 @ e62c1ea8), plus what the page already has: the company's name and CNPJ (the company in use) and the member's name (the session). Nothing is sent to the server to print.

## States

| State | What the user sees (screen only; nothing prints until loaded) |
|---|---|
| Loading | the header with "Imprimir" disabled ("Carregando…"), the paper's skeleton |
| Error | `Alert` destructive with the API's message and "Tentar de novo"; "Imprimir" stays disabled |
| No permission | `ForbiddenState` |
| Missing or invalid period parameters | the default period (the last closed month), as the report |

## Accessibility

- On the screen, the paper is an `article` named "Relatório de gastos de {período}", with the same heading levels as the report (`h1` is the page's "Relatório de gastos para impressão"; the paper starts at `h2`).
- "Imprimir" is a real button; after the print window closes, focus returns to it.
- The PDF made by the browser is a tagged PDF only where the browser makes one (Chrome does); the design does not promise PDF/UA.

## Acceptance criteria covered

AC-20 (the action, page 1 summary, then categories and suppliers), AC-21 (page 1 on one A4; company, period, basis and "Gerado em … por …" on every page), AC-22 (only what the member sees; no menus or buttons; bars readable in black and white), AC-23 (no file generated or kept).

## Open points

1. **Q-6 (user).** Designed on (a). With (b), a generated PDF is a new API and this page is not built.
2. **The CNPJ in the header** comes from the company in use; if the member's session does not carry it, the line shows the name only (the Frontend Engineer confirms the source).
3. **The member's name** in "Gerado por": settled, it stays (PO default, AC-21 @ 00655aeb); the session's display name. Only the user may ask to remove it.
