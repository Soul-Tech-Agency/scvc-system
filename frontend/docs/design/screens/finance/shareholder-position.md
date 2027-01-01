# Posição dos sócios e Posição do sócio

**Routes:** `/financeiro/posicao-de-socios` (the list of sócios) and `/financeiro/posicao-de-socios/{partner_id}` (one sócio's position) · **Layout:** App · **Users:** the owner (first user: reading a sócio's position to settle with him), and the member the owner gave "Ver conta corrente de sócios" · **Permission to open:** owner or `shareholder_account:read` (Q-6; no `title:read` needed to read the lines) · **Reference price:** owner only · **Mark and unmark a bill:** owner, or `shareholder_account:read` **and** `shareholder_account:post` **and** `title:read` (decided by the Maestro on the designer's recommendation, Q-1; the user may revise) · **Company kinds:** `grain_merchant` only (a farm: `NotAvailableState` without calling the API; the API answers 404 there)

Texts: approved by the user 2026-12-17 (72 items, with the changes listed in docs/delivery/decisions.md, 2026-12-17).

Rules: `docs/product/features/partner-current-account.md` (#128, slice S0: AC-25, AC-25a, AC-26, AC-26a, AC-27, AC-28, AC-29, AC-29a, AC-9, AC-22; decisions E-1 to E-13). Contract: ADR 0042 D8 and `0042-shared-no-bank-settlement-and-waiver.openapi.yaml` (`finance_shareholder_position_list`, `finance_shareholder_position_get`, `finance_shareholder_reference_price_set`, `finance_shareholder_bill_mark_register`, `finance_shareholder_bill_mark_unmark`, and `shareholder_mark` on `GET /titles/{id}`). The ADR is under revision; D8's shape is stable, so the names here follow it and the ADR wins. Patterns: `patterns-dialogs.md` (6.4, 6.5), `patterns-states.md` (6.6 to 6.8), `patterns-print.md` (6.23), `inputs-numbers-dates.md` (7.1, 7.2), `permissions-errors.md` (8, 9), `accessibility.md` (10).

## Where it lives (SOC-12, 2026-12-29)

Replaces every mention below of the menu entry, the list screen and the old routes.

- One sócio's position is `/parceiros/{partner_id}/posicao`, a page of the partner's record: the tab "Posição do sócio" in "Páginas do parceiro", for a current sócio, in a `grain_merchant`, for the owner or `shareholder_account:read`. The page's permission does not ask for `partner:read`. Breadcrumb "Parceiros" and the name; not found offers "Voltar para o cadastro". Without `partner:read` the breadcrumb is "Posição dos sócios" (the list), not found offers "Voltar para a posição dos sócios", and the "Páginas do parceiro" tabs are not shown. The tab of this page does not wait for the list of sócios.
- The list stays at `/financeiro/posicao-de-socios` (section 1) until the user decides about it, linked as "Posição dos sócios" in the header of Parceiros for who can see it. The menu entry exists only for who has `shareholder_account:read` and no `partner:read`. `/financeiro/posicao-de-socios/{partner_id}` leads to the new page.
- No new marks (SOC-12, SOC-14): the menu item "Pago em nome do sócio", `MarkBillDialog`, the helper "Para marcar outra conta…" and the action "Marcar a conta" are gone, and `POST /shareholder-bill-marks` answers 422 `shareholder_bill_mark_closed`. The marks that exist still count, with their row on the conta and "Desmarcar".
- What the sócio's Fazenda owes is on a separate line outside the total ("Fazendas do sócio", below; SOC-P7). A broker's debt is in the total, a line of "Contas a receber do sócio em aberto" (SOC-30).

## Purpose

Answer one question for the owner: **after the offset, who owes whom between the Cerealista and this sócio, and how much?** The screen adds up, from records that already exist, what the Cerealista owes the sócio, what he owes the Cerealista (in R$ and in sacas), and the net.

- **It posts nothing** (AC-28). Every page says so: "Posição para conferência: nada foi lançado."
- The grain he owes is shown in R$ only at a **"Valor de referência"**, a price per saca the owner types. It is a figure for conferring, not a charge.
- Three things are stored here and nothing else: the reference price, the "Pago em nome do sócio" marks, and (later, #127 S3) the "Não cobrado" decisions. The books, titles, categories and reports never change.

**Not here:** the ledger and its entries (S1), cash settlements, converting the grain debt to R$ (S3), moving past records (S5). The page has no "Lançar", "Acertar" or "Cobrar" button, on purpose.

```mermaid
flowchart TD
    M["Menu: Financeiro > Posição dos sócios"] --> L["Lista dos sócios"]
    L -->|"linha"| D["Posição do sócio"]
    D --> P["Definir ou alterar o preço de referência (dono)"]
    P -->|"201"| D
    D --> U["Desmarcar conta paga em nome do sócio"]
    U -->|"200"| D
    T["Conta a pagar (title.md): Pago em nome do sócio"] -->|"201"| D
    T -->|"link Ver posição"| D
    D --> X["Baixar CSV / Imprimir ou salvar PDF"]
```

## Menu entry

Group **Financeiro**, label **"Posição dos sócios"**, route `/financeiro/posicao-de-socios`, icon `Handshake`, visible to the owner or with `shareholder_account:read`, `grain_merchant` only. Place: after "Categorias", before "Configurações" (`system/navigation.md`). On the detail the entry stays active (`alsoActiveFor`).

## 1. The list: `/financeiro/posicao-de-socios`

One job: choose the sócio and see, at a glance, who owes whom. At most 50 rows (the API's cap), normally 2 or 3, so no search, no filters, no paging.

```
+--------------------------------------------------------------------------------------------+
| Posição dos sócios                                                                         |
| Quanto a Cerealista deve a cada sócio, quanto ele deve, e o saldo. Nada é lançado aqui.    |
|                                                                                            |
| +----------------------------------------------------------------------------------------+ |
| | Sócio                    A Cerealista deve   O sócio deve    Saldo após o encontro      | |
| |                                                                                        | |
| | Magno Antônio Moreira    R$ 150.000,00       R$ 234.061,00   A favor da Cerealista       | |
| | Lemos                                                        R$ 84.061,00      [>]      | |
| | Magno Filho              R$ 0,00             R$ 0,00         Zerado                     | |
| | Clovis                   R$ 0,00             R$ 0,00         Zerado                     | |
| +----------------------------------------------------------------------------------------+ |
| Valores até hoje, 11/12/2026. O grão que o sócio deve entra pelo preço de referência.     |
+--------------------------------------------------------------------------------------------+
```

**Components:** `PageHeader` (no actions), `Table` (not `DataTable`: no paging, no filters; rows are links), `Money`, `Badge`, `Skeleton`, `Empty`, `Alert`, `ForbiddenState`, `NotAvailableState`. Local to `features/finance`: `ShareholderNetCell`.

| Column | Content | Alignment | API field |
|---|---|---|---|
| Sócio | the name, as a link (`Link`) to the detail; accessible name "Ver a posição de {nome}"; `ChevronRight` at the row's end (`aria-hidden`) | left | `partner_name` (`null`: "Sem nome") |
| A Cerealista deve | `Money` | right, `tabular-nums` | `company_owes_total` |
| O sócio deve | `Money`. With `grain_value_missing`, under it `text-muted-foreground`: "sem o valor do grão" | right | `shareholder_owes_total` |
| Saldo após o encontro | `ShareholderNetCell`: the direction in words on the first line, the **absolute** amount on the second ("A favor da Cerealista" / "R$ 84.061,00"; "A favor de {nome}" / amount; "Zerado" alone). With `grain_value_missing`, a `Badge` `warning` "Sem preço de referência" under it | right | `net`, `grain_value_missing` |

- **The net is never written with a minus sign or in red**: "A favor da Cerealista" is not an error. The words carry the direction; the amount is `foreground`. (This is the one place where a signed money value is shown as words, because the sign of `net` means "who", not "negative".)
- **Order:** the API's (by name). The first row is not opened automatically, even with a single sócio: the list is the home of the area.
- **Footer line** (`text-muted-foreground`): "Valores até hoje, {dd/MM/yyyy}. O grão que o sócio deve entra pelo preço de referência." `GET` has no `as_of` in the list; the date is today in Brasília time, read on the client when the data arrives.
- **Whole row clickable** on desktop (the link covers the row, `after:absolute after:inset-0`), with one real focusable link per row.

**States of the list**

| State | What the user sees |
|---|---|
| Loading | header, then a skeleton of 3 rows (5 list rows below 768 px) |
| Loading, again | old rows at `opacity-60`, `aria-busy="true"` |
| Empty (no sócio in Settings) | `Empty`, icon `Handshake`, title "Nenhum sócio cadastrado", text "Os sócios são escolhidos nas configurações do Financeiro. Quando houver sócios, a posição de cada um aparece aqui.", button "Abrir configurações" (`/financeiro/configuracoes`) only for a member who can open it (`sale:read` or `withdrawal:read`); otherwise only the text |
| Error | `Alert` destructive with the API's message (or "Sem conexão com o servidor. Confira a internet e tente de novo.") and "Tentar de novo" (refetch only) |
| No permission (403 on the first query, or a deep link) | `ForbiddenState`: "Sem permissão para ver esta página" / "Peça a um dono da companhia para liberar o acesso." The menu entry is absent without the permission |
| A farm | `NotAvailableState` ("Esta área não existe para a sua companhia"), no API call |

**Phone (< 768 px):** each sócio is a list row (a link, 56 px tall at least): the name as the heading, then `dl` pairs "A Cerealista deve", "O sócio deve", and the net block under them with its words, then `ChevronRight`. No table, no sideways scroll.

## 2. The detail: `/financeiro/posicao-de-socios/{partner_id}`

```
+--------------------------------------------------------------------------------------------+
| Financeiro > Posição dos sócios > Magno Antônio Moreira Lemos                              |
| Posição de Magno Antônio Moreira Lemos              [ Baixar CSV ] [ Imprimir ou salvar PDF ]|
| Posição em 11/12/2026                                                      [ Atualizar ]   |
| (i) Posição para conferência: nada foi lançado.                                            |
|                                                                                            |
| Saldo após o encontro                                                                      |
| A favor da Cerealista: R$ 84.061,00                                      (display figure)  |
| A Cerealista deve R$ 150.000,00  −  o sócio deve R$ 234.061,00                             |
|--------------------------------------------------------------------------------------------|
| A Cerealista deve ao sócio                                          R$ 150.000,00          |
| +----------------------------------------------------------------------------------------+ |
| | Conta                         Vencimento   Valor da conta   Já pago     Em aberto       | |
| | Compra de milho 16/09/2026    30/09/2026   R$ 150.000,00    R$ 0,00     R$ 150.000,00  | |
| |   Bruto R$ 152.485,50 · Retido R$ 2.485,50 · Líquido R$ 150.000,00 (conta pelo líquido) | |
| |----------------------------------------------------------------------------------------| |
| | Total                                                                   R$ 150.000,00  | |
| +----------------------------------------------------------------------------------------+ |
| Não entram: salários e o que já foi pago ao sócio.                                         |
|--------------------------------------------------------------------------------------------|
| O sócio deve à Cerealista                                           R$ 234.061,00          |
|                                                                                            |
| Contas pagas pela Cerealista em nome do sócio                        R$ 40.000,00          |
| +----------------------------------------------------------------------------------------+ |
| | Conta                  Último pagto  Valor pago     Marcada por             (Ações)     | |
| | Energia fazenda        10/08/2026    R$ 40.000,00   Lauro, 11/12/2026  [ Desmarcar ]    | |
| | Copel                                                                                  | |
| +----------------------------------------------------------------------------------------+ |
| Para marcar outra conta, abra-a em Contas a pagar e escolha “Pago em nome do sócio”.       |
|                                                                                            |
| Contas a receber do sócio em aberto                                  R$ 0,00               |
|   Nenhuma conta a receber em aberto. Armazenagem, limpeza e secagem não são cobradas.      |
|                                                                                            |
| Grão devido                                                          R$ 194.061,00         |
| +----------------------------------------------------------------------------------------+ |
| | Grão devido: Milho safrinha 2026: 3.234,35 sc                 [ Alterar preço ]        | |
| |   194.061 kg                                                                            | |
| |   Valor de referência: R$ 194.061,00 (R$ 60,00/sc)                                      | |
| |   Preço definido por Magno... em 11/12/2026                                             | |
| +----------------------------------------------------------------------------------------+ |
| O valor de referência é só para conferir. O grão continua devido em sacas.                 |
|                                                                                            |
| Não cobrado (fora das somas)            (only when not_charged has items)                  |
+--------------------------------------------------------------------------------------------+
```

(Wireframe values are the illustrative ones of AC-27; the real figures are the API's. In the grain line the "safra" name already carries the product when the harvest is named that way; the line is always "Grão devido: {produto} {safra}: {sc} sc", see the table.)

### Components

`PageHeader` (with `breadcrumb`, `actions`), `Alert` (info), `Button`, `Table` (with `tfoot`; not `DataTable`), `Money`, `Quantity`, `DateTime`, `Badge`, `Dialog`, `DialogDescription`, `Field`, `FieldLabel`, `FieldError`, `MoneyInput`, `Input`, `Select` (the dialogs here have a field, so they are `Dialog`, not `ConfirmDialog`, 6.5), `Skeleton`, `Empty`, `ForbiddenState`, `NotFound` (`SearchX` state of 6.7), `RequirePermission`, `useCan`, `LabeledValue`, `Separator`. Local to `features/finance`: `ShareholderNet` (the figure and its equation line), `PositionSection` (heading + total + body), `CompanyOwesTable`, `PaidBillsTable`, `OpenReceivablesTable`, `GrainDebtList`, `NotChargedList`, `ReferencePriceDialog`, `UnmarkBillDialog`, `MarkBillDialog` (used by `title.md`, section 3).

### The header

- `h1` "Posição de {partner_name}". Breadcrumb "Financeiro" › "Posição dos sócios" › {nome}.
- Under the title: "Posição em {as_of dd/MM/yyyy}" (`text-muted-foreground`) and the button "Atualizar" (`ghost`, `RefreshCw`, accessible name "Atualizar a posição"): refetches only this query. While it runs: `Spinner` and "Atualizando…", disabled. The figures are computed at each request and the stock is read apart from finance's, so a ticket posted a moment ago may show on the next refresh.
- **The notice** (`Alert` `info`, `Info`, `role="status"` is not needed: static text): "Posição para conferência: nada foi lançado." It is always there, never dismissible, and also printed (see Print).
- **Actions** (`outline`): "Baixar CSV" (`Download`) and "Imprimir ou salvar PDF" (`Printer`), see section 5. Both visible to everyone who can open the page.

### The net: "Saldo após o encontro" (AC-27)

`ShareholderNet`, the display figure of 2.2, one per page, in a `section` named by its label.

- **Label:** "Saldo após o encontro".
- **Figure:** the direction and the absolute amount in one string: "A favor da Cerealista: R$ 84.061,00", "A favor de {nome}: R$ x" or "Zerado". `net.amount < 0` is "A favor da Cerealista", `> 0` "A favor de {nome}".
- **Equation line** (`text-muted-foreground`): "A Cerealista deve R$ {company_owes.total} − o sócio deve R$ {shareholder_owes.total}". Amounts by `Money`, with "−" (U+2212).
- **Sem preço de referência** (`net.grain_value_missing`): the label changes to "Saldo sem o valor do grão" and an `Alert` `warning` sits right under the figure: title "Falta o preço de referência", text "O saldo não conta o grão de {produtos sem preço}. Defina o preço para incluir o valor dele." and, for the owner, the button "Definir preço" that scrolls to and focuses the first grain line without price. For a member who is not the owner: "Peça a um dono para definir o preço."
- Colour: none. No red or green; the words carry the direction.

### Section "A Cerealista deve ao sócio" (AC-26, AC-29)

`h2` with the total at the right (`company_owes.total`).

| Column | Content | Alignment | API field |
|---|---|---|---|
| Conta | `description`; under it `text-muted-foreground`: the `category_name` ("Sem categoria" when `null`). A link to `/financeiro/contas-a-pagar/{title_id}` only with `title:read`; plain text otherwise | left | `open_payables[].description`, `category_name`, `title_id` |
| Vencimento | `dd/MM/yyyy`; "—" when `null` | right | `next_due_on` |
| Valor da conta | `Money` | right | `amount` |
| Já pago | `Money` | right | `settled_amount` |
| Em aberto | `Money`, `font-medium`: the figure that counts | right | `open_amount` |

- **Purchase line** (origin `purchase`, `purchase` not `null`, AC-29): a second line in the same row group, `text-sm`, three `LabeledValue` pairs side by side: "Bruto" `gross_value`, "Retido" `withheld`, "Líquido" `net_value`, and `text-muted-foreground`: "A conta é pelo líquido. Os impostos retidos são os registrados na compra." Also "Compra de {occurred_on}" as its label. The three values are `Money` with `tabular-nums`. Below 768 px the pairs stack.
- **Total** (`tfoot`): "Total" and the sum of "Em aberto" (= `company_owes.total` less `company_owes.to_return.total`, while `ledger_balance` is `null`).
- **Ledger line:** when `company_owes.ledger_balance` is not `null` (after S1), a row "Saldo da conta corrente" would be added by the S1 spec. S0 draws nothing for `null`.
- **Footnote** (`text-muted-foreground`): "Não entram: salários e o que já foi pago ao sócio."
- **Empty** (`open_payables` empty): one line "Nenhuma conta a pagar em aberto ao sócio." and the total "R$ 0,00".

### Section "O sócio deve à Cerealista" (AC-26, AC-26a, AC-25)

`h2` with the total at the right (`shareholder_owes.total`), then its sub-blocks (`h3`), each with its own subtotal. The sum of the subtotals equals the section total (the grain subtotal counts only lines with a price).

**a) "Contas pagas pela Cerealista em nome do sócio"** (`paid_bills`, subtotal `paid_bills.total`)

| Column | Content | Alignment | API field |
|---|---|---|---|
| Conta | `description`; under it `text-muted-foreground` the payee: `payee_name`, or "Sem favorecido" when `null`. A link to the conta with `title:read` | left | `description`, `payee_name`, `title_id` |
| Último pagamento | `dd/MM/yyyy`, "—" when `null` | right | `last_settled_on` |
| Valor pago | `Money`: the amount settled (interest included, discount deducted; a reversed settlement leaves the sum) | right | `paid_amount` |
| Marcada por | "{marked_by_name}, {dd/MM/yyyy}"; "—" for no name | left | `marked_by_name`, `marked_at` |
| (Ações) | `Desmarcar` (`outline`, `sm`; accessible name "Desmarcar {description}"), for the owner or a member with `shareholder_account:read`, `shareholder_account:post` and `title:read`; absent otherwise | right | `mark_id` |

- Helper under the table (`text-muted-foreground`): "Para marcar outra conta, abra-a em Contas a pagar e escolha “Pago em nome do sócio”." with the link "Ir para Contas a pagar" (`/financeiro/contas-a-pagar`, with `title:read`). The screen never guesses which expense was his (AC-26a).
- **Empty:** "Nenhuma conta marcada como paga em nome do sócio." and the helper above.
- These bills stay company expenses in the reports for now (E-10, C-12); the screen does not say anything about the books.

**b) "Contas a receber do sócio em aberto"** (`open_receivables`, subtotal `open_receivables.total`)

| Column | Content | Alignment | API field |
|---|---|---|---|
| Conta | `description`, category under it; link with `title:read` to `/financeiro/contas-a-receber/{title_id}` | left | `description`, `category_name`, `title_id` |
| Vencimento | date | right | `next_due_on` |
| Em aberto | `Money` | right | `open_amount` |

- Footnote: "Armazenagem, limpeza e secagem não são cobradas de sócios e não aparecem aqui." (E-5, E-9). A quirera charge is an ordinary line.
- **Empty:** "Nenhuma conta a receber em aberto."

**c) "Grão devido"** (`grain_debts`, subtotal `grain_debts.total_value`)

`GrainDebtList`: one block per line (product × safra), a `ul` of items, not a table (each line has a different state).

| Part | Content | API field |
|---|---|---|
| Title | "Grão devido: {produto} {safra}: {sc} sc" ("{produto}" without safra when `harvest_name` is `null`: "Grão devido: Milho (sem safra): 3.234,35 sc") | `product_name`, `harvest_name`, `quantity_grams` |
| Quantity | `Quantity` in sacas with 2 decimals; under it in `text-muted-foreground` the kilos ("194.061 kg"), as 7.2 asks for grain. The sacas are the system's balance as it is, never typed | `quantity_grams` ÷ 60.000 (display only, integer math) |
| With price | "Valor de referência: R$ {valor} (R$ {preço}/sc)" with `Money` and `per="sc"`; under it `text-muted-foreground`: "Preço definido por {set_by_name} em {dd/MM/yyyy}" | `reference_value`, `reference_price.price_per_sack`, `set_by_name`, `set_at` |
| Without price | `Badge` `warning` "Sem preço de referência" with the sacas still shown | `reference_price: null` |
| Action | owner only: "Alterar preço" (`outline`, `sm`) with a price, "Definir preço" (`default`, `sm`) without one; accessible name "Definir preço de referência do {produto}" (e.g. "Definir preço de referência do Milho"). Opens `ReferencePriceDialog`. Not drawn for anyone else; without a price a non-owner reads "Peça a um dono para definir o preço." | — |

- Footnote under the block: "O valor de referência é só para conferir. O grão continua devido em sacas e nada foi cobrado."
- **The price is per product, not per safra** (the API stores it per sócio and product): two lines of the same product share one price, and each line shows it. The dialog says so.
- **Empty** (`grain_debts.items` empty): "O sócio não deve grão." and the subtotal "R$ 0,00".
- A negative balance in a **non-grain** product never appears (the API only returns grain).

**d) "Adiantamentos a abater"** (`advances`, subtotal `advances.total`; `contract-advances.md`, section 11)

Only when the total is above zero, with or without the switch of the advances: it is part of "O sócio deve" and of the net. One line per purchase contract, "Compra {número} (aberto)" or "(encerrado)" and its balance, a link to the contract; without `contract:read` the API sends no contract and the line reads "Contrato de compra (aberto)", as plain text. Footnote: "Pago antes do grão. Sai daqui quando é abatido em uma carga ou devolvido." It is printed, and in the CSV each contract has a row after "Grão devido".

**e) "Dinheiro que o sócio tem a devolver"** (`shareholder_owes.to_return`), and in "A Cerealista deve ao sócio", under the table, **"Dinheiro a devolver ao sócio"** (`company_owes.to_return`)

What was paid of bills whose operation was undone. Each only when it comes and its total isn't zero (absent while the server's switch is off): an `h3` with the subtotal, one line per bill with its description (a link with `title:read`: Contas a pagar on his side, Contas a receber on the Cerealista's), "Último pagamento: {data}" and the amount. Footnote: "Já pago em contas de operações desfeitas. Sai daqui quando as baixas são estornadas." Printed, and in the CSV one row per bill, with the heading in "Bloco", "Último pagamento" in "Detalhe" and its date, after the rows of the side it belongs to. The blocks of a side add up to its total.

### Section "Fazendas do sócio" (SOC-P7; user, 2026-12-30; only when `farm_debts` or `farms_not_linked` has items)

`h2` "Fazendas do sócio (fora do total)", without an amount beside it, then a `ul`:

| Line | Text | API field |
|---|---|---|
| A farm of this sócio: the owner chose him in Configurações or, without a choice, it has his CPF | "{fazenda} deve à Cerealista: R$ {valor}. Fora do total." | `farm_debts[].farm_name`, `open_amount` |
| A farm that owes and is linked to no sócio (`text-muted-foreground`, screen only), on every sócio's page. No amount | by `reason`: `other_cpf` "Não ligada a nenhum sócio pelo CPF: {fazenda}."; `several_partners` "Não ligada: {fazenda} tem o CPF de um sócio, mas tem mais de um sócio nas Configurações dela."; `other_partner` "Não ligada: {fazenda} tem o CPF de um sócio, mas o sócio nas Configurações dela não tem esse CPF no cadastro." | `farms_not_linked[]` |

- Footnote (`text-muted-foreground`): "A fazenda é do sócio que o dono escolheu em Configurações. Sem escolha, é de quem tem o CPF dela, a não ser que as Configurações dela digam outro sócio ou mais de um. Só contas entram aqui: nada muda no saldo." Under it, only for an owner and not in print, the link "Escolher o sócio de cada fazenda" (`/financeiro/configuracoes#fazendas-dos-socios`, `settings.md`)
- The API answers only for who reads contas in both companies, so the section is absent for anyone else: nothing says that something was hidden. No link: the bills are in Contas a receber. No CPF on the screen, in the CSV or in print.
- The sócio's farms are printed, and in the CSV each has a row before the totals: "Fazendas do sócio (fora do total);{fazenda};Fora do total;;;{valor}". The ones not linked are in neither, as the paper goes to the sócio and they may be someone else's; with only those, the whole section is `print:hidden`.

### Section "Não cobrado" (AC-26, AC-30; only when `not_charged` has items)

`h2` "Não cobrado (fora das somas)". A `ul`; each item: the kind ("Conta" for `title`, "Grão" for `grain_debt`), the amount (`Money`) or the quantity (`Quantity` in sc), "Motivo: {reason}" (plain text, wraps), "Decidido por {decided_by_name} em {dd/MM/yyyy}". The section is absent when empty.

- **The action "Não cobrar"** of AC-30 is **not drawn in S0**: it lands with #127 S3. The place is reserved at the end of each grain line (after "Alterar preço"); the #127 spec defines the dialog and its texts.

## 3. Marking a conta "Pago em nome do sócio" (AC-26a)

The mark is made **on the conta**, not on this screen: the office finds the candidate in the contas a pagar list (filters by payee, category, period) and opens it. This is a change to `title.md` and its list; this spec defines the part that belongs to #128.

**On the conta's page (`title.md`)**

- The "Ações" menu of a conta a pagar gains the item **"Pago em nome do sócio"** (`Handshake`), visible to the owner or a member with `shareholder_account:read`, `shareholder_account:post` and `title:read`, and only on a conta **a pagar** that is not a salary (`origin` `employee_payment`) nor a monthly withholding nor an inter-company payable (the API refuses them; hiding avoids a useless click). When the conta has **no baixa yet**, the item is `aria-disabled="true"` with the second line "Dê baixa na conta antes de marcar." (an unpaid conta may become paid, so it is shown, with the reason as text).
- When the conta has a live mark (`shareholder_mark` in `GET /titles/{id}`, filled only for the owner or `shareholder_account:read`): a `LabeledValue` "Pago em nome do sócio" in the "A conta" block: "{partner_name}, desde {dd/MM/yyyy}", with the link "Ver a posição" (`/financeiro/posicao-de-socios/{partner_id}`, with `shareholder_account:read`) and the button "Desmarcar" (`outline`, `sm`) for whoever may unmark. The menu item is replaced by "Desmarcar" in that case. Nothing else on the conta changes (amount, category, payee, baixas, reports).

**`MarkBillDialog`** (a `Dialog`, it has a field)

```
+--------------------------------------------------------------+
| Pago em nome do sócio                                   [x]  |
| Energia fazenda · Copel                                      |
| A Cerealista pagou esta conta por conta de um sócio. Ela     |
| entra como dívida dele na posição. A conta e os relatórios   |
| não mudam.                                                   |
|                                                              |
| Sócio *                                                      |
| [ Escolha o sócio                                        v ] |
|                                                              |
|                         [ Cancelar ] [ Marcar ]              |
+--------------------------------------------------------------+
```

| Field | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Sócio | `Select` of the current sócios (names), loaded when the dialog opens | none | yes | the only sócio when there is exactly one; otherwise none | "Escolha o sócio." | `partner_id` |
| (the conta) | read-only line in the description: the conta's description and payee | — | — | the open conta | — | `title_id` |

- **Submit** ("Marcar", Enter): `POST /shareholder-bill-marks` `{ title_id, partner_id }`. Pending "Marcando…", the select and both buttons disabled; the dialog stays until the answer.
- **201:** the dialog closes, toast "Conta marcada como paga em nome de {sócio}." The conta and the position queries are invalidated. Focus returns to the menu button that opened it (which now offers "Desmarcar").
- **Errors** (each leaves the choice; the API's `message` is shown as it comes, already in pt-BR):

| Answer | Where | Text |
|---|---|---|
| 409 `shareholder_bill_already_marked` | `Alert` destructive in the dialog; the conta is read again | "Esta conta já está marcada para {sócio}." (API) |
| 422 `shareholder_bill_salary` | `Alert` | "Salários não entram no acerto do sócio." |
| 422 `shareholder_bill_own_payable` | `Alert` | "Esta conta é a pagar ao próprio sócio: ela já entra na posição." |
| 422 `shareholder_bill_unpaid` | `Alert`; "Dar baixa" link to the conta's parcelas | "Esta conta ainda não foi paga." |
| 422 `shareholder_bill_not_payable` | `Alert` | "Só contas a pagar podem ser marcadas como pagas em nome do sócio." |
| 422 `not_a_shareholder` | `Alert`; the sócio list is read again | "Só sócios cadastrados nas configurações têm conta corrente." |
| 404 | toast, dialog closes, the conta is read again | "Essa conta não existe mais." |
| 403 | toast, permissions refreshed | "Você não tem permissão para esta ação." |
| Network | `Alert` | "Sem conexão com o servidor. Confira a internet e tente de novo." |

- The "proposed" API texts above are the ADR's; if the Architect changes them, the screen shows the API's.

**`UnmarkBillDialog`** (a `Dialog`, not an `AlertDialog`, because it has a field; same shape as the inventory estorno with a reason, 6.5). Opened by "Desmarcar" here (each row of "Contas pagas...") and on the conta's page.

```
+--------------------------------------------------------------+
| Desmarcar a conta?                                      [x]  |
| Energia fazenda · R$ 40.000,00                               |
| A conta sai da dívida de Magno Antônio Moreira Lemos na      |
| posição. Fica registrado quem desmarcou, quando e por quê.   |
|                                                              |
| Motivo *                                                     |
| [                                                         ]  |
| 0/200                                                        |
|                                                              |
|                      [ Cancelar ] [ Desmarcar ]              |
+--------------------------------------------------------------+
```

| Field | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Motivo | single-line `Input` (the API refuses line breaks), counter "0/200", `maxLength` 200, initial focus here; Enter submits | none | yes | empty | "Informe o motivo para desmarcar." (also for only spaces) | `reason` (1 to 200) |

- **Submit** ("Desmarcar", `destructive`): `POST /shareholder-bill-marks/{id}/unmark` `{ reason }`. Pending "Desmarcando…".
- **200:** closes; toast "Conta desmarcada."; the position and the conta are read again; focus goes to the section heading "Contas pagas pela Cerealista em nome do sócio" (the row is gone), or, on the conta's page, to the menu button.
- **422 `invalid`:** under "Motivo" with the API's message. **404** (already unmarked by someone else): closes, toast "Essa marca já foi desfeita.", the data is read again. **403:** toast, permissions refreshed. **Network:** `Alert`.
- The mark stays in the history; the screen shows no history of marks (S0 has no read route for it).

## 4. The reference price (AC-25a, owner only)

**`ReferencePriceDialog`** (a `Dialog`, it has a field), opened from a grain line ("Definir preço" or "Alterar preço"). Owner only: the button is not drawn for anyone else (hide, 8).

```
+--------------------------------------------------------------+
| Definir preço de referência do Milho                    [x]  |
| Magno Antônio Moreira Lemos · Milho safrinha 2026            |
| É só para conferir: nada é lançado. O preço vale para todas  |
| as safras de Milho deste sócio.                              |
|                                                              |
| Preço de referência *                                        |
| R$ [ 60,00 ] por saca                                        |
| Preço atual: R$ 60,00/sc, definido em 11/12/2026 por Lauro.  |
|                                                              |
| Grão devido: 3.234,35 sc                                     |
| Valor de referência: R$ 194.061,00                           |
|                                                              |
|                     [ Cancelar ] [ Salvar preço ]            |
+--------------------------------------------------------------+
```

| Field | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Preço de referência | `MoneyInput` with the right addon "por saca" (7.1), initial focus | R$ with cents, typing from the right | yes | the current price when there is one; **empty otherwise. No price ever comes from code or seed** (AC-25a, Q-17) | "Informe um valor." / "Informe um valor maior que zero." / "Informe um valor de até R$ 100.000.000.000,00." | `price_per_sack` (cents) |
| (the sócio and the product) | context in the title and the description, not editable | — | — | the line's | — | `partner_id`, `product_id` |

- **The preview** ("Grão devido" and "Valor de referência") is computed on the client with `valueOf` (7.1: `quantity in grams × price in cents ÷ 60.000`, half up to the cent, integer math, `lib/units.ts`) as the owner types, in a polite `role="status"` region (announced after a pause, not at every digit). It is marked as a preview by the dialog's line "É só para conferir"; the number shown on the page afterwards is the API's. With the field empty or zero, the preview line reads "Digite o preço para ver o valor."
- **When the product has lines in more than one safra**, the preview lists each line ("Milho safrinha 2026: 3.234,35 sc → R$ 194.061,00") and the description says "O preço vale para todas as safras de {produto} deste sócio."
- **A new price replaces the current one** and keeps the old in the history (append-only, audited). The screen does not show the history in S0; it does show who and when set the current one.
- **Submit** ("Salvar preço", Enter): `POST /shareholder-reference-prices` `{ partner_id, product_id, price_per_sack }`. Pending "Salvando…", field and buttons disabled. **Same value as the current one:** the button still saves (a new row, who and when); no special case.
- **201:** closes; toast "Preço de referência salvo."; the position is read again (the list's net too); focus returns to the button that opened it (now "Alterar preço").
- **Errors:** 422 `invalid` under the field with the API's message; 422 `not_a_shareholder` `Alert` in the dialog with the API's message, and the position is read again (he may have left the sócios); 422 `product_not_grain` `Alert` with the API's message; 404 (product gone) `Alert` "Este produto não existe mais." and the position is read again; 403 toast "Você não tem permissão para esta ação." and permissions refreshed (the button disappears); network `Alert` "Sem conexão com o servidor. Confira a internet e tente de novo."
- **Lost answer** (no response, a timeout, a 5xx): `Alert` in the dialog, focused: "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado."; the price typed stays.
- **Sending again:** the rules of `title-form.md`, "Sending again", with one pending key per sócio and product. An earlier record (a 200, `idempotency_key_reused`) shows in the same `Alert`, focused, with the button "Registrar outro" and no link. The position is read again, and "Preço atual" is the price of that reading: the answer of a repeated request may be older than the current price and is never shown as it.

## 5. Exporting (AC-29a)

Two buttons in the header, both for any member who can open the page. Neither calls a new API route nor writes anything (no audit; the reads write none).

**"Baixar CSV"** (client side, from the data already loaded; a new small pattern, `patterns-files.md` 6.18):

- File name `posicao-{nome-do-socio-em-kebab}-{yyyy-MM-dd}.csv`, UTF-8 with BOM, separator `;`, line break CRLF, decimal comma, no thousands separator and no "R$" in the number cells, so a spreadsheet reads them as numbers.
- Columns: `Bloco;Linha;Detalhe;Data;Quantidade (sc);Valor (R$)`.
- Rows, in this order: "Posição do sócio" (name, `as_of`), "A Cerealista deve ao sócio" (each conta: description, Vencimento, Em aberto; for a purchase, three extra rows "Bruto", "Retido", "Líquido"), "O sócio deve à Cerealista" with "Contas pagas pela Cerealista em nome do sócio", "Contas a receber do sócio em aberto" and "Grão devido" (sacas, preço, "Valor de referência" or "Sem preço de referência"), "Não cobrado" when present, the two totals, and "Saldo após o encontro" with its direction in words ("A favor da Cerealista"), last line "Posição para conferência: nada foi lançado.".
- A text cell that begins with `=`, `+`, `-`, `@` or a tab gets a leading `'` (spreadsheet formula injection: descriptions are typed by users).
- Button states: pending "Gerando…" for a moment (client side); success: polite status "Arquivo baixado."; nothing to say on error beyond a toast with "Não foi possível gerar o arquivo. Tente de novo."

**"Imprimir ou salvar PDF"** (`window.print()` of the same page, 6.23: the app generates no PDF). Under the two buttons, `text-muted-foreground`, hidden in print: "Na janela de impressão, escolha papel A4 e desmarque “Cabeçalhos e rodapés”." Print rules specific to this page (stylesheet of `ShareholderNet`/`PositionSection`, no library):

- A4 portrait as 6.23; hidden: sidebar, header, breadcrumb, buttons (including "Desmarcar", "Alterar preço", "Atualizar"), alerts, the helper lines about where to mark.
- **Kept and printed as plain text** (an `Alert` does not print): the title with the name and "Posição em {data}", the sentence "Posição para conferência: nada foi lançado.", the company's name, and a running line "Posição de {nome} em {data} · {companhia}" on every page.
- The net, the two section totals and each purchase's gross/withheld/net block are `break-inside: avoid`; table rows never split; the header rows repeat. "Sem preço de referência" and "A favor da Cerealista" are words, so black and white loses nothing.
- Signature lines are **not** added: it is a conference sheet, not a signed record, and it never claims to be a legal document.

## 6. Actions and API calls

| Action | What it does | Call |
|---|---|---|
| Open the list | reads the sócios' totals | `GET /shareholder-positions` (`finance_shareholder_position_list`); `data[]` with `partner_id`, `partner_name`, `company_owes_total`, `shareholder_owes_total`, `net`, `grain_value_missing` |
| Open a sócio | reads the position, computed at the request | `GET /shareholder-positions/{partner_id}` (`finance_shareholder_position_get`); 404 `not_found` for anyone who is not a current sócio of the company |
| Atualizar | refetches the detail | the same `GET` |
| Definir ou alterar preço | stores a new price (owner) | `POST /shareholder-reference-prices` |
| Marcar a conta | links a paid conta to a sócio | `POST /shareholder-bill-marks` |
| Desmarcar | unlinks it, with a reason | `POST /shareholder-bill-marks/{id}/unmark` |
| Baixar CSV, Imprimir | none | none |
| On the conta's page | reads the mark | `GET /titles/{id}` → `shareholder_mark` |

TanStack Query: keys `shareholderKeys.list()`, `shareholderKeys.detail(partnerId)`; `staleTime` 30 s as everywhere. Every write invalidates `shareholderKeys.*` and the conta's key. Changing the active company clears the cache (as `frontend/CLAUDE.md`).

## 7. States of the detail

| State | What the user sees |
|---|---|
| Loading, first | the header with the real title unknown yet shows "Posição do sócio"; skeleton of the net figure (one block), the equation line, and the three sections with 2 rows each. No spinner |
| Loading, again (after Atualizar or a write) | the figures at `opacity-60`, `aria-busy="true"` on the content |
| Zero everything | the net reads "Zerado"; each section shows its empty line (above) and "R$ 0,00"; no `Empty` block, because the position is still a valid answer |
| No price (one or more lines) | the `warning` alert and the badge on each line (see "The net"); "Saldo sem o valor do grão" |
| Error | `Alert` destructive in the content area with the API's message and "Tentar de novo" (refetch only). The header and the breadcrumb stay |
| No permission (403 on the first query) | `ForbiddenState`: "Sem permissão para ver esta página" / "Peça a um dono da companhia para liberar o acesso." |
| Not a current sócio (404) | the "not found" state of 6.7: icon `SearchX`, title "Sócio não encontrado", text "O cadastro pode ter sido retirado da lista de sócios nas configurações. Volte para a lista e tente de novo.", button "Voltar para a posição dos sócios" |
| A farm | `NotAvailableState`, no API call |
| Permission lost while open (a write answers 403) | toast "Você não tem permissão para esta ação."; permissions refreshed; the buttons that need it disappear; the page stays |
| Success | toasts named in sections 3 and 4; the new numbers are on the page |

## 8. Responsive (360, 768, 1024, 1280)

| Width | What changes |
|---|---|
| ≥ 1024 px | as the wireframe; content `max-w-5xl` |
| 768 to 1023 px | the two export buttons wrap under the title; the tables keep all columns, "Valor da conta" and "Já pago" of the payables table drop into a second line of the "Conta" cell ("Valor R$ x · pago R$ y") |
| < 768 px | the header buttons stack at full width (44 px), "Atualizar" beside "Posição em …". The net figure stays `text-3xl`; the equation line wraps in two lines (one per side). **Every table becomes list rows**: the conta as the heading (a link when allowed), then `dl` pairs ("Vencimento", "Valor da conta", "Já pago", "Em aberto", "Último pagamento", "Valor pago", "Marcada por"); the purchase's gross, withheld and net become three stacked pairs; the action ("Desmarcar") is a full-width `outline` button at 44 px under the row; the section total is the last row, `font-medium`. A grain line is already a block. Dialogs are full width with the footer stacked, "Salvar preço", "Marcar" and "Desmarcar" on top |
| 320 px | the same; "R$ 999.999.999,99" in the display figure wraps after the "R$" rather than scroll; nothing scrolls sideways (1.4.10) |

The field users are not the audience (this is an office screen), but it must work at 360 px: the owner may read it on the phone.

## 9. Accessibility

- **Headings:** `h1` "Posição de {nome}" (the list: "Posição dos sócios"); "Saldo após o encontro" is a `section` named by its label; "A Cerealista deve ao sócio", "O sócio deve à Cerealista" and "Não cobrado" are `h2`; the three sub-blocks are `h3`.
- **The net** is read as one sentence: "Saldo após o encontro: A favor da Cerealista: R$ 84.061,00". The equation line is text, not an image or an icon.
- **Tables** are real `table`s with hidden `caption`s ("Contas a pagar em aberto ao sócio", "Contas pagas em nome do sócio", "Contas a receber em aberto do sócio"), `th scope`, and the totals in `tfoot`. Money is `Money` (right, `tabular-nums`, "−" U+2212 when negative, which does not happen here).
- **No colour as the only signal:** direction is words; "Sem preço de referência" is a `Badge` with text and an icon (`TriangleAlert`, `aria-hidden`); the warning `Alert` has its icon and title.
- **Buttons carry their line:** "Desmarcar {descrição}", "Definir preço de referência do {produto}", "Ver a posição de {nome}". An icon is never alone.
- **Dialogs** (6.4): focus to the first control (the "Sócio" select, the "Motivo" input, the price field), focus returns to the opener (or, when the opener is gone, to the section heading, which has `tabIndex={-1}`); Esc closes; an error `Alert` in a dialog is `role="alert"`; field errors are tied by `aria-describedby` and `aria-invalid`; "Motivo" has its counter in the description ("0/200") and does not announce at every character.
- **The preview in the price dialog** is a `role="status"` (polite) region updated after the owner pauses typing (300 ms), so a screen reader does not read each digit.
- **Locked states are text:** the disabled "Pago em nome do sócio" item says "Dê baixa na conta antes de marcar." (an `aria-disabled` item, focusable, not only a tooltip).
- **After Atualizar** a polite status: "Posição atualizada." After CSV: "Arquivo baixado."
- Targets 44 px on phones; focus visible on every link and button; the list row's link covers the row but is one tab stop.
- **Print:** black and white safe (words, not colour); the notice is plain text.

## 10. Permissions summary

| Who | List and detail | Reference price | Mark / unmark | Export |
|---|---|---|---|---|
| Owner | yes | yes | yes | yes |
| `shareholder_account:read` only | yes | no (buttons absent, text "Peça a um dono…") | no | yes |
| `read` + `shareholder_account:post` + `title:read` | yes | no | yes, here and on the conta's page | yes |
| `shareholder_account:post` without `read` | no (menu absent, `ForbiddenState`) | no | no (the API refuses; the conta's page does not draw the item) | no |
| Neither | menu absent; the routes answer 403 → `ForbiddenState` | no | no | no |
| A farm | `NotAvailableState` | — | — | — |

`shareholder_account:read` ("Ver conta corrente de sócios") and `shareholder_account:post` ("Lançar na conta corrente de sócios") are granted **only by an owner**, in the member form, as the checkboxes of `patterns-permissions-matrix.md` (6.10, owner-granted, outside the grid). They are not on integration keys. In the member's read-only view they are two lines after the resource lines; in the members list each counts as one permission in "{n} permissões".

## 11. Texts (all in pt-BR, as shown)

| Where | Text |
|---|---|
| Menu | Posição dos sócios |
| Notice | Posição para conferência: nada foi lançado. |
| Headers | A Cerealista deve ao sócio · O sócio deve à Cerealista · Contas pagas pela Cerealista em nome do sócio · Contas a receber do sócio em aberto · Grão devido · Não cobrado (fora das somas) |
| Net | Saldo após o encontro · A favor de {nome} · A favor da Cerealista · Zerado · Saldo sem o valor do grão |
| Grain | Grão devido: {produto} {safra}: {sc} sc · Valor de referência: R$ {valor} (R$ {preço}/sc) · Sem preço de referência |
| Actions | Definir preço · Alterar preço · Salvar preço · Marcar · Desmarcar · Atualizar · Baixar CSV · Imprimir ou salvar PDF |
| Mark | Pago em nome do sócio |
| Toasts | Conta marcada como paga em nome de {sócio}. · Conta desmarcada. · Preço de referência salvo. · Arquivo baixado. |
| Not charged lines | Motivo: {motivo} · Decidido por {nome} em {data} |

Words the screen avoids: "lançar", "cobrar", "acertar" and "encontro de contas" as actions (nothing is posted here); "saldo devedor/credor" (use "A favor de…"); "conta corrente" in the page text (the ledger is S1; the permission keeps the Architect's name).

## 12. Changes to other files

- `system/navigation.md`: the row "Posição dos sócios" and its place in the order of Financeiro.
- `system/screen-index.md`: the row for the two routes.
- `system/patterns-permissions-matrix.md`: the two owner-granted permissions join `shared_account:use` under "Owner-granted permissions".
- `system/patterns-files.md` (6.18): the table exported in the browser (CSV).
- `screens/finance/title.md`: the menu item "Pago em nome do sócio" / "Desmarcar", the "A conta" row and the `shareholder_mark` field (done).
- `screens/party/member-form.md`: the two owner-granted checkboxes, with the rules of `intercompany-payment.md` section 5 (done).

## Acceptance criteria covered

AC-25 (the grain lines in sacas as the system has them, with the reference value, and "Sem preço de referência" with "Saldo sem o valor do grão"), AC-25a (the price dialog: owner only, above zero, capped, no default; posts nothing), AC-26 (the two sides line by line, what never enters, the "Não cobrado" block), AC-26a (the mark on the conta, the lines, the unmark with a reason; the candidates are found in Contas a pagar), AC-27 (the net, in words, with the equation), AC-28 (the notice on screen and print, no posting action), AC-29 (gross, withheld and net of the 16/09/2026 purchase side by side), AC-29a (CSV and print to PDF), AC-22 (menu hidden, 403 → `ForbiddenState`, Q-6 permissions), AC-23 (a farm: not available), AC-9 (writes audited by the API; reads and exports write none), AC-21 has no screen. AC-30 ("Não cobrar") is #127 S3; only its display (`not_charged`) is here.

## Open points

Decided by the Maestro on the designer's recommendation; the user may revise:

- **Q-1 (decided):** marking and unmarking need `shareholder_account:read` together with `shareholder_account:post` (and `title:read`), or the owner. So the "Sócio" select of the mark dialog can always read the sócios. **Architect:** ADR 0042 D8.1/D8.4 must require `read` on both mark routes (the fragment says `post` + `title:read`).
- **Q-2 (decided):** candidate contas are found in the existing Contas a pagar list, with a link only; no new filter.
- **Q-3 (decided):** CSV generated in the browser, no route.
- **Q-4 (decided):** "PDF" is the browser's print (6.23).
- **Q-5 (decided):** the reference price is per sócio and product, not per safra (AC-25a); the dialog keeps the note.
- **Q-6 (decided):** both names stay: menu "Posição dos sócios", detail "Posição do sócio".

## Long lists and overflow (ADR 0042 revision, commit 9c90e3a6)

The detail answers at most **500 lines per list**, with a flag per list: `company_owes.open_payables_truncated`, `shareholder_owes.paid_bills.truncated`, `open_receivables.truncated`, `grain_debts.truncated`, `not_charged_truncated`. **Totals, subtotals and the net always cover every line**, so the figures stay right when a list is cut.

- **The notice:** under the heading of a truncated list, an `Alert` `warning` (`role="status"`): title "Lista cortada", text "Mostrando só as primeiras 500 linhas. Os totais contam todas." plus, when the member can open the origin list, the link "Ver todas em Contas a pagar" or "Ver todas em Contas a receber" (`title:read`). Not drawn when the flag is `false`. While truncated, the table's total row reads "Total (todas as linhas)", so nobody adds the visible rows and finds a different number.
- **CSV and print** carry only the lines on screen. For a truncated list both add "Lista cortada em 500 linhas; os totais contam todas." under that block (CSV: a row in the block; print: plain text).
- **Overflow:** the two `GET`s answer 422 `invalid` when a sum or the value of a quantity overflows. The page shows the error state (`Alert` destructive with the API's message and "Tentar de novo"; the header stays), never a wrong number. On the list, the whole list fails with the same `Alert`.
