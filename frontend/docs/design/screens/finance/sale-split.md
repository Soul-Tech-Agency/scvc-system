# Dividir a venda entre contratos, and "Dividir ticket" from a contract

**Route:** `/comercial/vendas/{id}/dividir` (the editor) · **Layout:** App · **Users:** the commercial clerk (splits a truck between the buyer's contracts), the finance clerk (checks each part's price, due date and note), the owner · **Permission to open:** owner or `sale:update` (and `sale:read`, `contract:read` for the picker) · **Company kinds:** farm and grain merchant · **Feature:** `docs/product/features/sale-allocations.md` (#121: AC-1 to AC-11b, AC-21 to AC-21c, AC-23, AC-27, AC-27a, AC-27b, AC-28 to AC-33), ADR 0037 sections 1 to 5 and Delta 7 (S0-D, D-1), ADR 0041 Part A · **Track:** Full (money)

Rules: `backend/crates/finance/docs/purchases-sales-withdrawals.md` ("Allocations of a sale"), `contracts.md` (`delivered`, Several buyers, Barter), `stock-and-pricing.md` (Pricing, Titles), `brokerage.md`. Patterns: **`patterns-split.md` (6.28: suggestion, flags, excess, `SplitSummary`, `NoteCover`)**, 3.5, 6.3 (forms), 6.4, 6.5, 6.8, 6.9, 6.12 (`ContractSelect`), 6.15, 6.16, 7.1, 7.2, 8, 9. The purchase twin of this screen is `purchase-split.md`; what the two share is written once in 6.28.

## Purpose

One ticket's sale is split by quantity across several **sale contracts** of the same buyer, product and harvest, so each contract counts only its own part (US-1, US-2). The editor **opens with a suggestion**: the buyer's open contracts filled oldest first, one up to its room before the next (AC-27a), so the usual case is "check and save". Each line is a contract and a quantity; the screen keeps "how much is left" in view at every keystroke and never lets the sum pass the ticket. The same editor serves the contract's "Dividir ticket" (US-3).

Why a page and not a dialog: the list has up to 20 lines, a remainder price and, after a note or a payment, a reason (6.4: long forms get their own page). One job, one primary action, **Salvar divisão**.

```mermaid
flowchart LR
  S[Venda] -->|Dividir entre contratos| L[Carrega a sugestão]
  C[Contrato] -->|Dividir ticket| P[Escolher a venda] --> L
  L --> E[Editor com as linhas sugeridas]
  E -->|Refazer a sugestão| L
  E -->|soma > ticket| B[Salvar desabilitado]
  E -->|linha acima do contrato| X[Passar o excedente ao próximo] --> E
  E -->|Salvar divisão| W{Acima do contrato?}
  W -->|sim| WD[Lançar acima do contrato?] --> PUT
  W -->|não| PUT[PUT /sales/id/allocations]
  PUT -->|200| S2[Volta à venda ou ao contrato]
  PUT -->|venda travada| M[Motivo da correção]
```

## Layout

Desktop, the user's example: contract A (1.000,00 sc, 900,00 sc delivered), contract B (1.000,00 sc, nothing delivered), a 400,00 sc ticket (24.000,0 kg). The suggestion fills A with 100,00 sc and B with 300,00 sc; A becomes "Contrato completo" after saving:

```
+--------------------------------------------------------------------------------------------------+
| Vendas / Venda de Soja / Dividir entre contratos                                                 |
|                                                                                                  |
| Dividir a venda entre contratos                                                                  |
| Ticket 901 · Agro Comercial Ltda · Soja 2025/26 · 05/03/2026                                      |
| Peso do ticket  24.000,0 kg (400,00 sc)                                                          |
|                                                                                                  |
| +----------------------------------------------------------------------------------------------+ |
| | (i) Sugestão pronta: enchi os contratos do mais antigo para o mais novo, um de cada vez.      | |
| |     Confira e mude o que precisar. Nada foi salvo.                  [ Refazer a sugestão ]    | |
| +----------------------------------------------------------------------------------------------+ |
|                                                                                                  |
| +----------------------------------------------------------------------------------------------+ |
| | #  Contrato                               Quantidade        Preço       Valor        Nota    | |
| | 1  [Contrato de venda 001/2026 · Agro C.. v]  [  6.000,0 kg ]  R$ 120,00  R$ 12.000,00  Sem nota [x] | |
| |    Entrega desde 01/02/2026 · Falta 100,00 sc  100,00 sc       / sc       vence 05/03/2026        | |
| |    [Contrato completo ao salvar]                                                              | |
| | 2  [Contrato de venda 002/2026 · Agro C.. v]  [ 18.000,0 kg ]  R$ 122,00  R$ 36.600,00  Sem nota [x] | |
| |    Entrega desde 01/03/2026 · Falta 1.000,00 sc 300,00 sc       / sc       vence 04/04/2026        | |
| +----------------------------------------------------------------------------------------------+ |
| [ + Adicionar contrato ]                                                                         |
|                                                                                                  |
| +----------------------------------------------------------------------------------------------+ |
| | (v) Alocado 24.000,0 kg (400,00 sc) de 24.000,0 kg · Alocada                                  | |
| +----------------------------------------------------------------------------------------------+ |
|                                                                                                  |
| O que muda ao salvar                                                                             |
|   • Duas contas a receber: uma por contrato, cada uma com o preço e o vencimento do seu contrato.|
|   • O contrato 001/2026 chega à quantidade contratada: fica «Contrato completo» e aberto.        |
|                                                                                                  |
|                                                      [ Cancelar ]  [ Salvar divisão ]            |
+--------------------------------------------------------------------------------------------------+
```

The tag "Contrato completo ao salvar" (`info`, `PackageCheck`) is a preview on the line: shown when this line's quantity brings the contract to or past its `quantity` (room used up exactly). It is text with an icon, not a promise: the API sets the flag.

Ticket 832, 78.720,0 kg (1.312,00 sc), both lines typed (case 832-a). Prices and values are the feature spec's illustrative ones; the screen shows the contract's own:

```
| | 1  [Contrato de venda 007/2026 · Agro C.. v]  [ 19.819,8 kg ]   R$ 120,00  R$ 39.639,60  Sem nota [x] |
| |    Entrega desde 01/02/2026 · Falta 2.000,00 sc 330,33 sc       / sc       vence 05/03/2026        |
| | 2  [Contrato de venda 008/2026 · Agro C.. v]  [ 58.900,2 kg ]   R$ 122,00  R$ 119.763,74 Sem nota [x] |
| |    Entrega desde 01/03/2026 · Falta 1.000,00 sc 981,67 sc       / sc       vence 04/04/2026        |
```

The sum over the ticket (case 832-b): the summary turns `destructive`, **Salvar divisão** is disabled.

```
| +----------------------------------------------------------------------------------+ |
| | (x) A soma passa do peso do ticket em 1.099,8 kg.                                | |
| |     Alocado 79.819,8 kg (1.330,33 sc) de 78.720,0 kg                             | |
| +----------------------------------------------------------------------------------+ |
|                                   [ Cancelar ]  [ Salvar divisão ] (desabilitado)    |
```

Only line 1 (case 832-c): the summary is `warning`, and the remainder block opens.

```
| +----------------------------------------------------------------------------------+ |
| | (!) Alocado 19.819,8 kg (330,33 sc) de 78.720,0 kg · Parcialmente alocada        | |
| |     Não alocado 58.900,2 kg (981,67 sc)                                          | |
| +----------------------------------------------------------------------------------+ |
|                                                                                      |
| A parte sem contrato                                                                 |
|   Preço por saca da parte sem contrato (opcional)                                    |
|   [ R$          ] por saca                                                           |
|   Sem preço, esta parte não gera conta a receber. Parte do ticket está sem          |
|   contrato e sem preço: a nota só sai com todo o peso precificado.                  |
```

A line above its contract with the excess button (case 876-b: 008/2026 is already "Contrato completo" after ticket 832, and the clerk added it by hand; 009/2026 is next in order and has room):

```
| | 1  [Contrato de venda 008/2026 · …  v] [Contrato completo]  [  8.640,0 kg ]  R$ 122,00 [x] |
| |    (!) O contrato 008/2026 fica 8.640,0 kg (144,00 sc) acima da quantidade contratada.     |
| |        [ Passar 8.640,0 kg para o contrato 009/2026 ]                                      |
| | 2  [Contrato de venda 009/2026 · …  v]  [  9.279,6 kg ]   …                               |
| | 3  [Contrato de venda 010/2026 · …  v]  [ 35.760,4 kg ]   A fixar   300,00 sc pela fixação |
| |                                                                   296,01 sc sem preço      |
| Alocado 53.680,0 kg (894,67 sc) de 53.680,0 kg · Alocada                                    |
```

After the button, line 1 has 0,0 kg (cut to its room, which is 0) and line 2 grows by 8.640,0 kg; a line left at 0,0 kg shows "Informe uma quantidade maior que zero." until the user removes it or types.

A line locked by a note "por sacas" (case: 008/2026 has "NF 1201 · por sacas", 007/2026 has none):

```
| | (lock) 2  008/2026 · Agro Comercial     58.900,2 kg   R$ 122,00   R$ 119.763,74   NF 1201 · por sacas |
| |    Esta parte tem nota fiscal: ela não muda. As outras partes mudam normalmente.                       |
```

`max-w-4xl` (the table needs the width).

Phone (360 px): each line is a bordered block: "Contrato 1" as its heading with the remove button (`ghost` icon, 44 px) on the right, the contract picker full width (opens as a bottom sheet, 6.12), then the quantity field full width with the sacas under it, then "R$ 122,00 / sc · R$ 119.763,74 · vence 04/04/2026" in one muted line, then the note cover. The suggestion bar sits above the lines and is collapsible after the first edit (its text shortens). The summary is **sticky at the bottom** above the footer (6.22), and the footer stacks with **Salvar divisão** on top.

## Components

`PageHeader` with `Breadcrumb`, `Form` (React Hook Form + `useFieldArray`), `Table` (desktop) and stacked blocks (phone), `ContractSelect` (6.12) with the flags of 6.28.3, `QuantityInput` fixed to `kg` (below), `Quantity`, `Money`, `MoneyInput`, `Alert` (suggestion bar, notices, errors), `Badge` (6.9), `Button`, `Textarea` (the reason), `AlertDialog` (confirm over the contract), `ConfirmDialog` `simple` ("Refazer a sugestão?"), `Skeleton`, `RequirePermission`. Shared with the purchase side (6.28): `SplitSummary` (replaces the local `AllocationSummary`), `NoteCover`. The suggestion and the "Passar o excedente" button are 6.28.2 and 6.28.4.

## Header

| Part | Content |
|---|---|
| Breadcrumb | "Vendas / Venda de {produto} / Dividir entre contratos" (the middle one links to the sale); opened from a contract: "Contratos / {nome curto do contrato} / Dividir ticket" |
| Title (`h1`) | "Dividir a venda entre contratos" |
| Description | "Ticket {código} · {comprador} · {safra} · {data}" ("Saída manual" in place of the ticket when there is none) |
| Line | "Peso do ticket {kg} kg ({sc} sc)" from the sale's `quantity` |

## Notices (between the header and the suggestion bar, 6.16 order: blocking first)

| When | Variant | Text | Action |
|---|---|---|---|
| The sale has no buyer | `warning` | "Defina o comprador antes de dividir: só entram contratos do comprador da venda." | "Definir comprador e preço" (the dialog of `sale.md`); the table is disabled |
| The sale is to a producer (`movement_kind` `transfer`) | `info` | "Venda para produtor pela lousa não vai para contrato." | "Voltar para a venda"; nothing else is shown |
| The sale is Cancelada or Desfeita | `info` | "Esta venda foi {cancelada\|desfeita}: a divisão não muda mais." | "Voltar para a venda" |
| A live note "por ticket" (Processando or Autorizada) | `warning` | "Esta venda tem a nota {número} (por ticket). A divisão só muda como correção, com o motivo, e sem mudar o valor total nem as parcelas da nota." (Q-10 (a), decided) | none; the reason field shows (below); every line shows `NoteCover` |
| A live note "por sacas" on one or more parts (AC-21c) | `warning` | "As partes com nota não mudam: {contratos}. As outras partes mudam normalmente." | none; the covered lines are locked (below) and the reason field shows only for a change that touches a covered part, which the API refuses anyway (see Errors) |
| A line is locked by a payment | `info` | "Esta venda já tem recebimento. Estorne as baixas para mudar a divisão." (approved text) | "Ver a conta" per locked line, in the line |

## The suggestion (AC-27a, AC-27b)

The pattern is 6.28.2. Specifics of the sale side:

- **Source:** `GET /sales/{id}/allocation-suggestion` → `candidates[]` (ordered: `number`, `delivery_from`, `quantity`, `delivered`, `remaining`, `complete`, `over_delivered`, pricing, price) and `lines[]` (`contract_id`, `quantity`). `delivered` already leaves out this sale's own allocations, so reopening the editor suggests what was saved. A sale to a producer answers no candidates.
- **On opening:** a sale with **no active allocation** opens filled with `lines`; a sale with allocations opens with its saved lines in `position` order and the suggestion bar absent (the bar's button "Refazer a sugestão" is then in the summary's row). When part of the weight is unallocated, a hint under the summary says "Faltam {kg} kg ({sc} sc). «Refazer a sugestão» reparte o ticket inteiro de novo."
- **From a contract** ("Dividir ticket", below): no automatic suggestion for the other contracts; the editor opens with the saved lines plus this contract's line, so the clerk who came to settle one contract is not surprised by lines on other contracts. The button "Sugerir o resto" (`outline`, `sm`, in the suggestion bar's place, visible while weight is unallocated) fills what is unallocated from `candidates` in order, skipping contracts already in a line. **This is a design choice for the user to confirm (Q-1 of the report).**
- **A "Contrato completo" candidate** is listed in the picker with its badge and is never in `lines`.
- **Nothing is saved** by the suggestion: the page has no write until **Salvar divisão**.

## The lines

A `useFieldArray`, in `position` order (empty for a sale without contract and without suggestion, with one empty line focused). The order typed is the order saved (`position`). The suggestion's order is the contract order (oldest first), so the numbers 1, 2, 3 read as "the order they will fill".

| Column | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| # | the line's number (1, 2, …) | — | — | — | `position` (from the order) |
| Contrato | `ContractSelect`, `kind=sale`, `partner_id` = the sale's buyer (finds the principal **or an additional** buyer), `product_id`, `harvest_id` = the sale's, `status=open`, ordered like `candidates`. The option shows the full name, "Soja 2025/26 · 2.000,00 sc · R$ 120,00 / sc ou A fixar", "Entrega desde {dd/mm/aaaa}", "Falta entregar {sc} sc" where **this sale's current part is added back** (AC-11), and the badges **Contrato completo** / **Acima do contrato** (6.28.3). A contract already chosen in another line is shown disabled with "Já está na linha {n}." (AC-2: one line per contract). A line kept from before whose contract was closed since keeps its name with the badge **Encerrado** and is accepted unchanged (AC-9) | yes | the suggestion's contract, else empty | "Escolha o contrato." | `allocations[i].contract_id` |
| Quantidade | `QuantityInput` fixed to `kg` (no unit `Select`: decision 9, the ticket's unit; an exception to 7.2 written in `inputs-numbers-dates.md`), up to 3 decimals, decimal comma; under it the sacas in `text-muted-foreground` ("981,67 sc") | yes | the suggestion's, else empty; in "Dividir ticket" what is still unallocated (below) | "Informe uma quantidade maior que zero." (AC-3) | `allocations[i].quantity` (grams) |
| Preço | read-only: "R$ 122,00 / sc" (a `Fixed` contract); **A fixar** badge (`info`) for `ToBeFixed` | — | — | — | from the contract |
| Valor | read-only preview: `Money` of `grams × price / 60.000` (7.1 `valueOf`, rounded once per line) and, under it, "vence {dd/mm/aaaa}" by the contract's modality (`OnDelivery`: the sale's date; `Term`: `payment_due_on`, or the date + `payment_term_days`). A `ToBeFixed` line reads "Preço pelas fixações do contrato" (the API prices it; the page does not guess how many sacas the fixations cover); after saving, the sale page shows "300,00 sc pela fixação · 296,01 sc sem preço" | — | — | — | preview only |
| Nota | `NoteCover` (6.28.6) of the line's part: "NF {número} · por sacas", "NF {número} · por ticket" or "Sem nota". A new line (not saved yet) says "Sem nota". Read-only | — | — | — | `allocations[i].note` (`invoice_id`, `number`, `basis`, `status`) |
| (remove) | `ghost` icon button `Trash2`, named "Remover a linha {n} ({contrato})" | — | — | — | — |

- **Adicionar contrato** (`outline`, `Plus`): adds an empty line and focuses its picker. Disabled at 20 lines with the helper "A venda aceita no máximo 20 contratos." (AC-4).
- **Removing a line** is immediate (no confirmation: nothing is saved until **Salvar divisão**); a hidden polite status says "Linha {n} removida." and focus goes to the next line's picker, or to "Adicionar contrato".
- **A locked line** (its own receivable has a baixa or an offset: `allocations[i].locked` with the reason, or `title_has_settlements`; **or a live note "por sacas" covers its part**, AC-21c): the picker and the quantity are read-only, a `Lock` icon with the hidden text "Linha travada" sits before the number, the remove button is absent, and the line's second row says the reason: "Esta venda já tem recebimento. Estorne as baixas para mudar a divisão." with the link "Ver a conta" (`title:read`), or "Esta parte tem nota fiscal: ela não muda." with the note's `NoteCover`. The page never sends a change to it; if the API still answers, see Errors. With a note "por ticket" no line is read-only (the whole sale is a correction with a reason), but each shows `NoteCover`.
- **Moving quantity into or out of a covered part** is refused by the API (`sale_invoiced_value_change`, AC-21c). Because a covered line is read-only and its contract's line cannot be added twice, the page cannot build that request except by removing the covered line, which it does not offer.
- **A line of a contract a fixar whose fixation receivable has a baixa (Q-9 (b), decided)** is **not** locked: it may change while that fixation receivable stays at or above what was already settled on it. The page can't know the result, so it lets the clerk edit; when the change would take the receivable below the settled amount, the API refuses with `title_has_settlements` and the error shows under that line (Errors). The line's second row says, as a hint, "A conta da fixação já tem baixa: a parte paga não pode sair deste contrato."

### Above the contract and the excess to the next (AC-11, decision 4, #127 Q-14)

6.28.4 is the rule. Sale texts: the confirmation dialog title "Lançar acima do contrato?" and its confirm "Lançar acima do contrato" (the wireframe of the previous version stays):

```
+------------------------------------------------------------+
| Lançar acima do contrato?                                  |
| O contrato 008/2026 fica 8.640,0 kg (144,00 sc) acima da   |
| quantidade contratada. Ele passa a aparecer como «Acima do |
| contrato».                                                 |
|                                                            |
|                     [ Voltar ] [ Lançar acima do contrato ] |
+------------------------------------------------------------+
```

A contract that the line makes complete exactly (room used up, nothing above) needs no confirmation: it only shows the line tag "Contrato completo ao salvar".

## The live summary

`SplitSummary` (6.28.5), `side="sale"`. The comparison is on integer grams; the sacas are display only. 876-c: 35.760,5 kg on line 3 makes "A soma passa do peso do ticket em 0,1 kg."

## A parte sem contrato (shown while A < Q)

| Label | Type | Required | Default | Validation | API field |
|---|---|---|---|---|---|
| Preço por saca da parte sem contrato (opcional) | `MoneyInput`, addon "por saca" | no | the sale's current typed price, else empty | "Informe um valor maior que zero." | `remainder_price_per_sack` (cents) |

- Empty: the line under it, `text-muted-foreground`, "Sem preço, esta parte não gera conta a receber." and an `Alert` `warning` "Parte do ticket está sem contrato e sem preço: a nota só sai com todo o peso precificado." (AC-8, "por ticket"). The text adds, when the sale has other priced parts: "Na nota «por sacas», as partes com preço saem sozinhas." (AC-21a).
- Filled: "Venda avulsa: {valor}. A conta a receber vence em {data da venda}." (D7.c). It is a part of its own for the note: its `NoteCover` shows under the field.
- Hidden and not sent when A = Q.

## O que muda ao salvar

A short list, worked out on the screen by comparing the form with the sale as loaded (a preview; the API decides). Only the lines that apply:

- "{n} conta(s) a receber: uma por contrato com preço fixo, cada uma com o preço e o vencimento do seu contrato." (new or changed `Fixed` lines)
- "As linhas a fixar entram nas contas das fixações do contrato." (a `ToBeFixed` line)
- "A conta da linha do contrato {número} é refeita." (a kept contract whose quantity changed: it ends and starts again, D6)
- "A conta do contrato {número} é removida." (a removed line with a receivable and no baixa)
- "O contrato {número} chega à quantidade contratada: fica «Contrato completo» e continua aberto até você encerrar." (a line that uses the contract's room up)
- "A comissão do corretor segue cada parte." (any contract with a brokerage; shown to everyone, it names no value; the values are on the sale page for `commission:read`)
- "A compensação na troca do contrato {número} segue só a parte dele." (a contract with a troca)
- Nothing changed: the list says "Nada mudou." and **Salvar divisão** sends nothing (toast "Alterações salvas.", as the other forms).

## Motivo da correção (only when a touched part has a note, or the sale has a note "por ticket" and any line changed)

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Motivo da correção | `Textarea`, 3 rows, counter "{n}/500" | yes, when any line changed | empty | "Informe o motivo da correção." | `correction.note` |

Helper: "Fica no histórico da venda, com a divisão de antes e a de depois." The field sits right above the footer. The note is personal data (D7.f): it is never put in a toast or the URL.

A sale with a payment but **no** note needs no reason: its locked lines simply can't change (above), and the other lines change freely (AC-29). A sale with notes **only "por sacas"** on some parts needs no reason for changes to the uncovered parts (AC-21c: "the other parts change as AC-29").

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | loads the sale (allocations with `note`, titles, items), then the suggestion, then the contracts for the picker | `GET /sales/{id}`; `GET /sales/{id}/allocation-suggestion`; `GET /contracts?kind=sale&partner_id=&product_id=&harvest_id=&status=open` (the picker; `complete` and `over_delivered` come with each contract) |
| Refazer a sugestão | replaces the lines with `lines` (confirmation when dirty) | `GET /sales/{id}/allocation-suggestion` |
| Passar o excedente | local: moves quantity between lines, walking `candidates` | none |
| Salvar divisão (`default`; pending "Salvando…") | validates on the screen; opens "Lançar acima do contrato?" when needed; sends the whole list. On 200: toast "Divisão salva." ("Venda precificada." when the answer's status became `priced`), back to where it came from (the sale, or the contract with `voltar`) | `PUT /sales/{id}/allocations` with `{ version, allocations: [{ contract_id, quantity }], remainder_price_per_sack?, confirm_over_contract?, correction?: { note } }` (`[]` when every line was removed) |
| Cancelar (`outline`) | back to the origin; with changes, the "leave a dirty form" confirmation of 6.3 ("Sair sem salvar?") | none |

## Errors (section 9, plus the codes of this feature)

| Code | Text (the API's, pt-BR) | Where |
|---|---|---|
| 422 `invalid` on a line's quantity | "Informe uma quantidade maior que zero." | under that line's quantity |
| 422 `invalid` on `allocations` | "A venda aceita no máximo 20 contratos." | `Alert` destructive above the table |
| 422 `invalid` (sale to a producer) | "Venda para produtor pela lousa não vai para contrato." | `Alert` destructive at the top |
| 422 `allocation_exceeds_sale` | "A soma das alocações passa do peso do ticket." (only when the ticket changed after the page loaded) | the summary turns `destructive` with the API's text and "Atualizar" |
| 422 `contract_mismatch` | "O contrato não é deste comprador e deste produto, ou não é um contrato de venda." | under that line's contract |
| 422 `contract_harvest_mismatch` | the module's text | under that line's contract |
| 422 `contract_closed` | "Este contrato foi encerrado." | under that line's contract |
| 404 `not_found` (a contract removed) | the API's message | under that line, when `field` names it; otherwise `Alert` |
| 422 `allocation_over_contract` | "Esta alocação passa a quantidade do contrato {número} em {kg} kg ({sacas} sc). Confirme para lançar assim." | opens "Lançar acima do contrato?" with the API's sentences (another sale took the contract's room meanwhile) |
| 422 `sale_allocation_locked` | "Esta venda já tem nota ou recebimento: corrija a alocação informando o motivo." | `Alert` destructive at the top; the reason field appears (a note was authorized meanwhile) and gets focus |
| 422 `title_has_settlements` | "A conta já tem baixas. Estorne as baixas antes." | under the line when `field` names it (a fixation line, Q-9 (b)), otherwise `Alert` destructive with the link "Ver a conta" when the API names it; case 832-d |
| 422 `sale_invoiced_value_change` | "A nota desta venda já foi autorizada: cancele a nota ou faça a correção fiscal antes de mudar o valor." | `Alert` destructive above the footer. With a note "por sacas" it names the covered part when the API says which (`details.contract_id`): "A nota da parte do contrato {número} já foi autorizada: essa parte não pode mudar de valor." (text for the PO to confirm) |
| 422 `sale_invoiced_terms_change` (Q-10 (a), decided) | "A nota desta venda já foi autorizada: as parcelas não podem mudar. Cancele a nota ou faça a correção fiscal antes." | `Alert` destructive above the footer |
| 409 `conflict` | "Esta venda mudou desde que a página abriu." | `Alert` with "Atualizar" (reloads the sale, the suggestion and the contracts, keeps nothing typed: the answer of the reload is the new start) |

A line's error comes by the error's `field` (`allocations[{i}].contract_id`, `allocations[{i}].quantity`); a `field` the page can't place goes to the top `Alert`.

## States and texts

| State | What the user sees |
|---|---|
| Loading | header and breadcrumb at once; skeleton of the suggestion bar, 2 lines and the summary |
| Loaded, no allocation yet | the suggestion's lines and the bar; summary as 6.28.5 |
| Loaded, nothing to suggest | the bar "Nenhum contrato tem saldo a entregar para este ticket. O peso fica sem contrato; você pode escolher um contrato completo, acima do contrato." and one empty line focused; summary "Alocado 0 kg (0,00 sc) de {kg} kg · Não alocada · Não alocado {kg} kg ({sc} sc)" |
| Loaded, suggestion failed | `Alert` `warning` "Não foi possível montar a sugestão. Preencha os contratos à mão ou tente de novo." with "Tentar de novo"; one empty line |
| No open contract for this buyer, product and harvest | the picker says "Nenhum contrato de venda aberto de {comprador} para a safra {safra}." with "Cadastrar contrato" (`contract:create`) |
| No permission | `ForbiddenState` (6.7) |
| Not found | "Registro não encontrado", "Voltar para vendas" |
| Error loading | `Alert` destructive with the API's message and "Tentar de novo" |
| Saving | "Salvando…" on the button; every field disabled |
| Success | toast, then the origin page |

## "Dividir ticket" from a contract (AC-28, decision 10)

On the page of an **open sale contract** (`contract.md`), section "Entregas (vendas)", the `outline` button **Dividir ticket** (`Split` icon; owner or `sale:update` and `sale:read`). It never creates a sale: it chooses one and opens the editor above.

`Dialog` `sm:max-w-lg`, title "Dividir ticket", description "Escolha a venda do ticket. Você informa a parte deste contrato na tela seguinte."

```
+------------------------------------------------------------+
| Dividir ticket                                        [x]  |
| Escolha a venda do ticket. Você informa a parte deste      |
| contrato na tela seguinte.                                 |
|                                                            |
| Comprador                                                  |
| [ Agro Comercial Ltda (principal)                      v ] |
| [x] Só vendas com peso não alocado                         |
|                                                            |
| ( ) Ticket 876 · 06/03/2026 · 53.680,0 kg                  |
|     Não alocado 53.680,0 kg (894,67 sc)                    |
| ( ) Ticket 832 · 05/03/2026 · 78.720,0 kg                  |
|     Não alocado 58.900,2 kg (981,67 sc) · em 007/2026      |
|                                                            |
|                          [ Cancelar ] [ Continuar ]        |
+------------------------------------------------------------+
```

| Label | Type | Required | Default | API |
|---|---|---|---|---|
| Comprador | `Select` of the contract's `buyers` (principal first, "(principal)" after it); hidden when the contract has one buyer | yes | the principal | `buyer_id` |
| Só vendas com peso não alocado | `Checkbox` | — | on | `unallocated=true` |
| The sale | `RadioGroup`, one option per sale: "Ticket {código} · {data} · {kg} kg" ("Saída manual · …" without a ticket) and, under it, "Não alocado {kg} kg ({sc} sc)" or "Alocada", plus " · em {números}" for the contracts it already has | yes | none | `GET /sales?buyer_id=&product_id=&harvest_id=&status=&unallocated=&per_page=20` with the contract's product and harvest, newest first, excluding Cancelada and Desfeita and sales to producers (`movement_kind` `transfer`) |

- The list shows the 20 newest; under it "Mostrando as 20 vendas mais recentes. Para uma mais antiga, abra a venda pela lista de vendas." (the sales list has no search).
- Empty: "Nenhuma venda de {comprador} com peso não alocado nesta safra." (or "Nenhuma venda de {comprador} nesta safra.") and, with the box on, the button "Mostrar todas".
- **The contract is complete.** A "Contrato completo" contract has no "Dividir ticket" button on its page (it is "never suggested"); to send an excess to it the clerk opens the sale's editor from the sale and picks it, under the warning of 6.28.4. The contract page says so in its notice ("Contrato completo", `contract.md`): "Para mandar mais sacas para ele, abra a venda e escolha este contrato: ele fica acima do contrato."
- **Continuar** goes to `/comercial/vendas/{id}/dividir?contrato={contractId}&voltar=contrato`. The editor then follows "The suggestion, From a contract": it keeps the sale's lines; when this contract already has a line, focuses its quantity; otherwise appends a line with this contract and, as its quantity, what is unallocated up to this contract's room (0 → empty), and focuses it. A hidden polite status says "Linha do contrato {número} pronta.". Save returns to the contract; the toast is "Divisão salva."
- A contract that isn't the sale's product or harvest never shows (the list is filtered).

## Responsive

360 px: as in the layout. The table becomes blocks; the summary is sticky; the "Dividir ticket" dialog is full width with 16 px margins, the options at least 44 px high, the footer stacked. The excess button is full width inside its line's block. 768 to 1023 px: "Preço" and "Valor" share one cell and "Nota" goes to the line's second row.

## Accessibility

- `h1` "Dividir a venda entre contratos"; "A parte sem contrato", "O que muda ao salvar", "Motivo da correção" are `h2`.
- The table is a real `table` with the hidden caption "Contratos desta venda"; each input is labelled "Contrato da linha {n}" and "Quantidade da linha {n}, em kg"; the sacas under the quantity are tied by `aria-describedby`.
- The summary is `role="status"`; its state is in words (Alocada / Parcialmente alocada / Não alocada / A soma passa), never color alone; the disabled **Salvar divisão** stays focusable via `aria-disabled` and its description points to the summary. Ctrl+Enter submits (6.28.1).
- The suggestion bar is `role="status"`, read once on opening ("Sugestão pronta…"); "Refazer a sugestão" is a normal button. The excess button is named "Passar {kg} kg da linha {n} para o contrato {número}"; after it, focus goes to the target's quantity and the hidden status announces the move.
- The lock of a locked line is an icon with hidden text plus the sentence in the line; the badges "Contrato completo" and "Acima do contrato" are words with icons.
- The over-contract warning is text with an icon in the line and is repeated in the confirmation.

## Acceptance criteria covered

| AC | Where |
|---|---|
| AC-1, AC-2, AC-3, AC-4 | the lines (one per contract, quantity > 0, at most 20) |
| AC-5, AC-6, AC-6a, AC-27 | `SplitSummary`; **Salvar divisão** disabled over the ticket |
| AC-8 | "A parte sem contrato" and its warning |
| AC-9, AC-10 | the picker's filters and the errors under the line |
| AC-11, #127 Q-14 | the line's warning, "Passar o excedente", and "Lançar acima do contrato?" |
| AC-11b | the notice for a sale to a producer |
| AC-21 to AC-21c | the "Nota" column, the covered line locked, the notices, the errors `sale_invoiced_value_change` and `sale_invoiced_terms_change` |
| AC-23 | one PUT with the whole list and `version`; 409 |
| AC-27a | the suggestion on opening, "Refazer a sugestão", "Sugerir o resto" |
| AC-27b | the flags in the picker, the tag "Contrato completo ao salvar", never in the suggestion |
| AC-28 | "Dividir ticket" |
| AC-29 to AC-32a | locked lines, "Motivo da correção", and the errors |
| Cases 832-a to 832-e, 876-a to 876-d, and the user's example (A 100 sc, B 300 sc) | the wireframes and the error table |

## Open points

- **Q-9, decided (b)** (2026-12-01 17:40): a line a fixar changes while the fixation receivable stays at or above what was settled; refused otherwise (`title_has_settlements`).
- **Q-10, decided (a)**: after an authorized note the parcelas may not change either, `sale_invoiced_terms_change`.
- **Texts approved** (2026-12-01 17:40, part D) with the changes written here: "Alocada", "Parcialmente alocada", "Não alocada", "Acima do contrato", and the locked line's sentence.
- **API needs (for B4/B5a):** (1) `allocations[i].locked` with the reason (`settlement`, `note`) and `title_has_settlements`, and the sale's `invoice_locked` (`processing` or `authorized`), so a member without `invoice:read` also sees the notice; (2) `allocations[i].note` and the remainder's `note` (`ADR 0037 Delta 7 §7.3`), readable without `invoice:read` (number and basis only; the link needs it); (3) the contract's `delivered` already includes this sale's part in the contract picker's answer (the page adds it back from `allocations[]`), unlike `allocation-suggestion`, whose `remaining` already leaves it out; (4) `GET /sales` takes `buyer_id` with `unallocated=true` together; (5) `sale_invoiced_value_change` carries `details.contract_id` of the covered part when the basis is "por sacas".
