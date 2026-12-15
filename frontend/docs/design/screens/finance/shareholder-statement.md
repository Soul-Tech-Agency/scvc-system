# Extrato do sócio

**Route:** `/financeiro/conta-corrente-de-socios/{partner_id}` (query `de`, `ate`, `pagina`) · **Layout:** App · **Users:** the owner and the office clerk (read, post, estornar, export), the member with "Ver conta corrente de sócios" (read and export) · **Permission to open:** owner or `shareholder_account:read` · **Actions:** "Novo lançamento" and "Estornar" need owner, or `shareholder_account:post` + `shareholder_account:read` (+ `transaction:create` for a cash entry); estornar a `history` entry is owner only · **Company kinds:** `grain_merchant` only · **Status:** proposed

Rules: SA; AC-2, AC-3, AC-8, AC-10, AC-11, AC-14, AC-33; ADR 0047 D2 (entries, balance, reversal), D4.5, D5 (month lock), D8.1, D8.2. Contract: `finance_shareholder_statement_get`, `finance_shareholder_entry_get`, `finance_shareholder_entry_reverse`, `finance_shareholder_entry_register`, `GET /shareholder-ledger-pending`. Patterns: `patterns-states.md`, `patterns-dialogs.md`, `patterns-print.md` (6.23), `patterns-files.md` (6.18), `patterns-not-charged.md` (the "Estornado" look), `period-close-month.md` (month locked). Texts: see the note in `shareholder-accounts.md` (every text is proposto unless marked *existente*).

## Purpose

The statement of one sócio for a period: the opening balance, each entry by date with the running balance, the closing balance. From here the clerk posts, estorna and exports. It is what the accountant reads, so nothing is ever hidden: a reversed entry stays, marked "Estornado", and its reversal is its own line.

```
+--------------------------------------------------------------------------------------------+
| Financeiro > Conta corrente de sócios > Marco Antônio Martins Ramos                        |
| Conta corrente de Marco Antônio Martins Ramos       [ Novo lançamento ] [ Exportar v ]     |
| Saldo hoje                                                                                 |
| A favor da empresa: R$ 10.000,00                                         (display figure)  |
| Grão devido: 3.006,35 sc · Quirera devida: 192,00 sc   (em sacas, fora dos valores em R$)  |
|                                                                                            |
| (!) 1 item a lançar: fora do saldo até alguém lançar.        [ Ver abaixo ]               |
|                                                                                            |
| [ Período: Este ano v ]  01/01/2026 a 20/01/2026                        Limpar filtros     |
| +--------------------------------------------------------------------------------------+   |
| | Data        Lançamento                       Crédito       Débito      Saldo          |   |
| |--------------------------------------------------------------------------------------|   |
| | Saldo inicial em 01/01/2026                                         Zerado            |   |
| | 05/01/2026  Aporte                           R$ 5.000,00      —       A favor de      |   |
| |             Sicredi · Sem descrição                                   Marco           |   |
| |                                                                       R$ 5.000,00     |   |
| | 10/01/2026  Retirada de sócio [Estornado]       —       R$ 2.000,00   A favor de ...  |   |
| |             Caixa · Compra de um trator                                               |   |
| |             Estornado por Ana em 11/01/2026: Valor digitado errado.                   |   |
| | 11/01/2026  Estorno                          R$ 2.000,00      —       ...             |   |
| |             Estorno de Retirada de sócio de 10/01/2026                                |   |
| | ...                                                                                   |   |
| |--------------------------------------------------------------------------------------|   |
| | Saldo final em 20/01/2026                                           A favor da empresa|   |
| |                                                                     R$ 10.000,00      |   |
| +--------------------------------------------------------------------------------------+   |
| 1–20 de 46      Linhas por página [50 v]                    < Anterior 1 2 Próxima >       |
+--------------------------------------------------------------------------------------------+
```

(Figures are illustrative; the real ones are the API's.) Crédito = a Cerealista passa a dever mais ao sócio. Débito = o sócio passa a dever mais à Cerealista. The column headers carry a `title`/helper in a popover button "O que é crédito e débito?" with exactly these two sentences (proposto).

## Regions

1. Breadcrumb "Financeiro" › "Conta corrente de sócios" › {nome}.
2. Header: `h1` "Conta corrente de {nome}"; a `Badge` `outline` "Ex-sócio" when `is_current` is false; actions "Novo lançamento" (`default`, visible to who may post) and "Exportar" (`DropdownMenu`: "Baixar CSV", "Imprimir ou salvar PDF").
3. **Saldo hoje** (`section` named by its label): the display figure of `ShareholderNetCell` ("A favor da empresa: R$ 10.000,00", "A favor de {nome}: R$ x", "Zerado"), from `GET /shareholder-accounts` (`balance`; reads the list, cached). It is the balance of **all** entries until today, independent of the period filter, and says so under the figure: "Todos os lançamentos até hoje." Under it the grain lines (below).
4. Notices (`Alert`s), only when they apply: former sócio, month locked (per entry, not here), items "A lançar".
5. Filter bar: `PeriodFilter` only (presets of 6.2; default **"Este ano"**; "Todo o período" enabled). One filter, no search: a sócio's ledger is read by date. URL `de`, `ate`; API `from`, `to` (dates `yyyy-MM-dd`, both included). A change goes back to page 1; "Limpar filtros" restores "Este ano".
6. **A lançar** section (when there are items; `shareholder-pending.md`), above the table.
7. The table (`DataTable` with `mobileRow`, but the order is fixed by the API, no sort), then the pager.

### Grain debt and quirera in the header (AC-25, AC-33)

A line under the balance, `text-muted-foreground`, from the Position read (`GET /shareholder-positions/{partner_id}`, same permission): "Grão devido: {produto} {safra}: {sc} sc" for each line (as `shareholder-position.md`) and "Quirera devida: {sc} sc". They are **sacas only, never added to the balance**: the line ends with the sentence "Em sacas, fora do saldo em R$." For the owner each grain line has the link-button "Cobrar em R$" (`shareholder-conversion.md`); quirera has none (it is paid in grain: AC-33) and shows "Devida em grão, nunca em R$." Not drawn when there is nothing owed. If the Position read fails, the line is omitted and the statement works (a muted "Não foi possível ver o grão devido." with "Tentar de novo").

### A former sócio (AC-11)

`Alert` info under the balance: "{Nome} não é mais sócio. A conta continua visível e só aceita Acerto em dinheiro e estornos." The "Novo lançamento" dialog offers only "Acerto em dinheiro" (`shareholder-entry-dialogs.md`).

## The table

| Column | Content | Alignment | API field |
|---|---|---|---|
| Data | `dd/MM/yyyy` | left, `tabular-nums` | `occurred_on` |
| Lançamento | first line: the kind label (below) as text, then `Badge` `secondary` with `Undo2` "Estornado" when `reversed` is set; second line (`text-muted-foreground`): the origin and the description; for a reversed entry a third line "Estornado por {by_name} em {dd/MM/yyyy}: {motivo}"; for a reversal "Estorno de {kind} de {data}" with a link that scrolls to the original (or opens it, when it is on another page) and the reversal's own reason | left | `kind`, `description`, `origin`, `reversed.{by_name, occurred_on, reason}`, `reversal_of`, `reason` |
| Crédito | `Money` when `direction` is `credit`; "—" with hidden text "não se aplica" otherwise | right, `tabular-nums` | `amount` |
| Débito | the same for `debit` | right | `amount` |
| Saldo | `ShareholderNetCell` in its compact form: the absolute amount and, under it in `text-xs text-muted-foreground`, "a favor de {primeiro nome}" / "a favor da empresa" / "zerado" | right | `running_balance` |
| (Ações) | `MoreHorizontal` menu "Ações do lançamento de {data}, {kind}, {R$}" | right | — |

- Rows are in the API's order, **oldest first** (`occurred_on`, `created_at`, `id`), so the balance reads downward like a bank's. This is the opposite of `transactions.md` (newest first) on purpose: a ledger is read as a running account. The API computes the opening, the closing and every `running_balance` over the **whole period**, never the page, so the figures do not jump between pages.
- First row of page 1: "Saldo inicial em {from}" (`opening_balance` in the Saldo column, nothing in Crédito and Débito). Last row of the last page: "Saldo final em {to}" (`closing_balance`). On pages in the middle neither is drawn; both are also in the header of the export. The two rows are plain rows with `font-medium`, not entries.
- **Never strike a reversed line through and never remove it.** "Estornado" is a badge with text and icon; colour is never the signal.
- **Origin line** by kind:

| `kind` | Label (pt-BR) | Second line shows |
|---|---|---|
| `aporte` | Aporte *(existente)* | "{conta bancária} · {descrição}" with the account name as a link to `/financeiro/lancamentos?conta={id}` (with `transaction:read`) |
| `shareholder_draw` | Retirada de sócio *(existente)* | the same |
| `cash_settlement` | Acerto em dinheiro *(existente)*: "Recebido do sócio" (credit) or "Pago ao sócio" (debit) is added after the label | the same |
| `on_behalf_payment` | Pagamento por conta do sócio | "Conta {descrição da conta}" link to the title with `title:read` (`/financeiro/contas-a-pagar/{title_id}`), and "Pago em {data}" |
| `title_settlement` | Baixa contra a conta corrente *(existente)* | "Conta {descrição}" link to the title (payable → "Conta a pagar", receivable → "Conta a receber") |
| `grain_sale` | Venda de grão do sócio | "Compra de {data}" link to the purchase/title |
| `grain_debt_charge` | Dívida de grão cobrada | "{produto} {safra}: {sc} sc a R$ {preço}/sc" is not in the API row: the description carries it; the link to the sale/title |
| `history` | Lançamento do histórico | the description, which holds the original date ("Compra de 23/09/2026"); `history_source` as a link when it is a title or transaction. A fixed muted line: "Lançado nesta data. A data original está na descrição." |
| `reversal` | Estorno | "Estorno de {kind do original} de {data}", the reason, and, for a cash reversal, the account |

Kind labels other than the four *existente* are proposto (they come from ADR 0047 D2.1). The word "Retirada" is never used alone for money (Q-14): always "Retirada de sócio".

## Row menu

| Item | Visible and enabled when | What it does |
|---|---|---|
| Ver detalhe | everyone who can read | opens the `Sheet` "Detalhe do lançamento" (below) |
| Estornar | the row is not a `reversal`, not already `reversed`, kind is `aporte`, `shareholder_draw`, `cash_settlement`, `title_settlement` or `history`; owner or who may post; `history` owner only | opens `ReverseEntryDialog` (`shareholder-entry-dialogs.md`) |
| Estornar (kinds with an origin) | `on_behalf_payment`, `grain_sale`, `grain_debt_charge`: the item is `aria-disabled` with the second line from the API (D2.3): "Estorne pela operação de origem: a baixa da conta." / "…: a compra." / "…: a cobrança da dívida de grão." and a link to the origin: the title (the baixa is estornada there, `shareholder-bill.md`), the purchase, or, for the charge, the button "Estornar a cobrança" for the owner (`shareholder-conversion.md`) | no call here |
| Estornar a venda de grão | the `grain_sale` row named by an unresolved "A lançar" item of cause `grain_sale_undo` (the one exception, D2.3) | `ReverseEntryDialog` |
| Ver a conta | the origin is a title and the member has `title:read` | goes to the title |

A reversed entry or a reversal has only "Ver detalhe" (and "Ver a conta"). For a `title_settlement` or `history` entry whose original month is closed the API answers 422 `period_closed`; the dialog shows it (see below), the item stays enabled because the screen cannot know (gap 2).

## Detail `Sheet` ("Detalhe do lançamento")

Right-side `Sheet` (full screen on a phone), opened by "Ver detalhe" or by the row's date link. Content from `GET /shareholder-entries/{id}`: a `dl` with Tipo (label), Sentido ("Crédito: a Cerealista deve mais ao sócio" / "Débito: o sócio deve mais à Cerealista"), Valor, Data, Descrição, Origem (the links of the table), Lançado por ("{nome} em dd/MM/yyyy HH:mm"; for `created_by_name` `null`: "Lançado pelo sistema"), and, when reversed, the block "Estornado por {nome} em {data}: {motivo}" with a link to the reversal. Footer: "Estornar" when allowed (same rules), "Fechar". Focus goes to the title; closing returns to the row's menu button.

## "A lançar" (outside the balance)

The section sits above the table (specified in `shareholder-pending.md`): each open item is a line with its amount, **never added to the balance, the opening, the closing or any running balance**. The export carries them in a separate block. The header notice says "{n} item a lançar" / "{n} itens a lançar: ficam fora do saldo até alguém lançar."

## Export (AC-10, Q-7, D8.1)

Both formats are built in the browser from the statement JSON: no download route, no file stored, no audit (a read).

**Before building**, the screen reads every page of the period (`per_page=100`, `page` 1…n, with the same `from`/`to`; a progress line "Preparando o extrato… {n} de {total} lançamentos" `role="status"`, button disabled, "Cancelar" stops it), so the file always has the whole period and never only the page on screen. If a read fails: toast "Não foi possível gerar o arquivo. Tente de novo." and nothing is downloaded.

**"Baixar CSV"**

- File name `conta-corrente-{nome-do-socio-em-kebab}-{de}-{ate}.csv`; UTF-8 with BOM; separator `;`; CRLF; decimal comma; no thousands separator; no "R$" in number cells (a spreadsheet reads them as numbers). Dates `dd/MM/yyyy`.
- Columns: `Data;Lançamento;Situação;Descrição;Origem;Crédito (R$);Débito (R$);Saldo (R$);Saldo, de quem`. "Situação" is "Estornado" for a reversed entry and "Estorno" for a reversal, empty otherwise; "Saldo, de quem" is "A favor de {nome}", "A favor da empresa" or "Zerado" (so the signed number is never the only reading).
- Rows: a header block ("Conta corrente de {nome}", the period, "Gerado em {dd/MM/yyyy}"), the row "Saldo inicial", every entry **including reversed ones and reversals**, "Saldo final", then, if any, a block "A lançar (fora do saldo)" with one row per item (cause in words, conta, amount). The grain lines and "Quirera devida: {sc} sc" go in a last block, in sacas, with the sentence "Em sacas, fora do saldo em R$.".
- **CSV injection rule** (`data_export/docs/contents-and-format.md`, line 48; ADR 0047 D8.1): a **text** cell that begins with `=`, `+`, `-`, `@`, a tab or a CR gets a leading `'`. This applies to: description, origin, reason, names, kind labels, account names. **Money and dates are never prefixed**, even negative (the "Saldo (R$)" cell "-1000,00" stays a number). Frontend unit test: one case per leading character (`=`, `+`, `-`, `@`, tab, CR), a negative money cell (not prefixed), and a description "-abc" (prefixed). The rule applies to the first character of the text as stored; the helper trims nothing.
- States: pending "Gerando…" (after the pages are read); success: polite status "Arquivo baixado."; error: the toast above.

**"Imprimir ou salvar PDF"** (`window.print()` of a print view; the app generates no PDF, 6.23). After the same page-reading step, the screen renders a print layout with all entries and calls `print()`. Under the buttons (hidden in print), `text-muted-foreground`: "Na janela de impressão, escolha papel A4 e desmarque “Cabeçalhos e rodapés”." Print rules:

- Hidden: sidebar, header, breadcrumb, buttons, the filter bar, notices that are not content, row menus. **Kept as plain text**: the title with the sócio, the period and "Gerado em {data}", the company's name, a running line "Conta corrente de {nome} · {de} a {ate} · {companhia}" on every page, the notice "Posição do período. Os itens a lançar não entram no saldo." when there are items, and each reversed entry's "Estornado por…" line.
- Table header rows repeat; rows never split; the opening and closing rows are `break-inside: avoid`; the sums read in words and numbers, so black and white loses nothing; no signature lines (it is a conference statement, not a legal document).

## Actions and calls

| Action | What it does | Call |
|---|---|---|
| Open | reads the statement, the balance, the pending items, the grain lines | `GET /shareholder-accounts/{partner_id}/statement?from&to&page&per_page` (`finance_shareholder_statement_get`); `GET /shareholder-accounts` (balance); `GET /shareholder-ledger-pending`; `GET /shareholder-positions/{partner_id}` |
| Filter the period, page | changes the URL, then the statement | same statement call |
| Ver detalhe | reads one entry | `GET /shareholder-entries/{id}` |
| Novo lançamento | `NewEntryDialog` | `POST /shareholder-accounts/{partner_id}/entries` |
| Estornar | `ReverseEntryDialog` | `POST /shareholder-entries/{id}/reverse` |
| Baixar CSV, Imprimir | read all pages, then build in the browser | the statement call, per page |

After any write the page reads the statement, the balance and the pending items again; focus goes to the new row, or to the heading when the row is on another page.

## States

| State | What the user sees |
|---|---|
| Loading, first | the real header and filter bar; skeleton of the balance figure and 8 rows (5 list items on a phone) |
| Loading, again | rows at `opacity-60`, `aria-busy="true"` |
| Empty (the sócio has no entry at all) | `Empty`, icon `BookUser`, title "Nenhum lançamento ainda", text "A conta corrente de {nome} nasce com o primeiro lançamento: um aporte, uma retirada de sócio ou um acerto em dinheiro.", button "Novo lançamento" (only who may post) |
| Empty, only in this period | the opening and closing rows are still drawn (same figure) with the line "Nenhum lançamento neste período." and "Limpar filtros" |
| Error | `Alert` destructive with the API's message and "Tentar de novo"; the header and breadcrumb stay |
| 404 (neither a current sócio nor with entries) | the not-found state of 6.7: icon `SearchX`, title "Sócio não encontrado", text "Ele pode ter saído da lista de sócios e não ter lançamentos. Volte para a lista e tente de novo.", button "Voltar para a conta corrente de sócios" |
| No permission | `ForbiddenState`; a farm: `NotAvailableState` |
| Overflow of a sum | 422 `invalid`: `Alert` destructive with the API's message and "Tentar de novo"; never a wrong number |
| **Month locked** | see below |
| The account changed meanwhile | a write answers 409 `conflict`: the dialog shows "A conta corrente mudou. Atualize e tente de novo." with "Atualizar" (reads again and keeps what was typed) |

### Month locked (D5)

A closed month locks the ledger **per month** (ADR 0047 D5): a new entry, or an estorno that moves an offset, dated in a closed month is refused with 422 `period_closed` ("O mês {mm/aaaa} está fechado. Lance com uma data de um mês aberto."). On screen:

- In every dialog the message lands **under "Data"** (the field that decides), as `period-close-dialogs.md` does, with the link "Ver o fechamento de {mm/aaaa}" (`/financeiro/fechamento/{aaaa-mm}`, with `account:read`); never a toast alone.
- The statement does not draw a lock on rows (the API does not say which entries are in a closed month; gap 2). When it does, each locked row gets a `Badge` `outline` with `Lock` "Mês fechado" and its "Estornar" says "O mês {mm/aaaa} está fechado. Reabra o mês antes." as the second line (the word is "antes", never "primeiro"; "mês", never "período").
- A cash entry can also be refused by the **bank account's** own closed month (ADR 0045); the same text and place, with the account named by the API's message.

## Responsive

- ≥ 1024 px as the wireframe; content `max-w-6xl`. 768 to 1023 px: "Crédito" and "Débito" stay; "Saldo" keeps its two lines; the origin line wraps.
- **< 768 px:** each entry is a list item: first line the kind label and the signed amount at the right ("+R$ 5.000,00" for a credit, "−R$ 2.000,00" for a debit; the sign **is** spelled, and the words "Crédito"/"Débito" are in the hidden text); second line the date and the origin; third line `Saldo: R$ 5.000,00 a favor de Marco`; the "Estornado" badge and its reason under it; the menu button 44 px. The opening and closing rows are items with "Saldo inicial"/"Saldo final". The display figure stays one line (`text-3xl`); "Novo lançamento" goes under the title at full width; "Exportar" under it. 360 px: nothing scrolls sideways.

## Accessibility

- Table `caption` "Extrato de {nome}, de {de} a {ate}"; "Crédito" and "Débito" are columns with headers; the empty cell has the hidden text "não se aplica". The running balance is a sentence for a screen reader ("Saldo: R$ 5.000,00, a favor de Marco").
- Colour never carries meaning: credit/debit are columns and signs, "Estornado" is a badge with text and icon, the balance is words.
- The period change announces the new count politely ("{n} lançamentos") after the data arrives; "1 lançamento" in the singular.
- Each row's menu button names its target; links in rows have meaningful names ("Ver a conta {descrição}").
- Sheet and dialogs: focus to the first control; Esc closes; focus returns to the opener; an error `Alert` is `role="alert"`.
- The export progress line is `role="status"`; success "Arquivo baixado." is polite.

## Acceptance criteria covered

AC-2 (balance in words, computed), AC-3 (each entry's kind, direction, amount, date, description, who, when, origin: table and Sheet), AC-8 (the original stays "Estornado"; the reversal is its own line; no edit, no delete), AC-10 (opening, running balance, closing; CSV and PDF in the browser; reversals included), AC-11 (a former sócio: notice and only Acerto em dinheiro and estornos), AC-14 (the debit of an estornada baixa appears reversed with its origin), AC-33 (quirera in sacas, never in R$), AC-22 and AC-23 (permission, farm).

## Contract gaps and questions for the Architect (proposed)

1. **`version`** of the sócio's ledger in the statement (see `shareholder-accounts.md`, gap 1).
2. **Locked month per entry.** To disable "Estornar" for a `title_settlement`/`history` entry whose original month is closed, and to draw "Mês fechado", the entry needs `period_closed: boolean` (or `reversible: boolean` with a reason code). Without it the screen relies on the 422.
3. **`grain_debt_action_id`** in `origin` of a `grain_debt_charge` entry, to open "Estornar a cobrança" (`POST /grain-debts/shareholder-charges/{action_id}/reverse`); and a way to know the title behind a `grain_sale` (it has `title_id`, ok).
4. **Quirera and grain lines.** The Position's detail answers only grain (`shareholder-position.md`); AC-33 asks for "Quirera devida: {sc} sc" in the Position and in the statement header. Add a residue field (name the Architect's) to `GET /shareholder-positions/{partner_id}`, or to the statement.
5. **Saldo hoje** is read from the list; if the Architect prefers, add `current_balance` to the statement answer so one read is enough.
