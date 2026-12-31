# Dividir a venda entre contratos, and "Dividir ticket" from a contract

**Route:** `/comercial/vendas/{id}/dividir` (the editor) · **Layout:** App · **Users:** the commercial clerk (splits a truck between the buyer's contracts), the finance clerk (checks each part's price and due date), the owner · **Permission to open:** owner or `sale:update` (and `sale:read`, `contract:read` for the picker) · **Company kinds:** farm and grain merchant · **Feature:** `docs/product/features/sale-allocations.md` (#121), ADR 0037 sections 1 to 5 (S0-D) · **Track:** Full (money)

Rules: `backend/crates/finance/docs/purchases-sales-withdrawals.md` ("Allocations of a sale"), `contracts.md` (`delivered`, Several buyers, Barter), `stock-and-pricing.md` (Pricing, Titles), `brokerage.md`. Patterns: 3.5, 6.3 (forms), 6.4, 6.5, 6.8, 6.9, 6.12 (`ContractSelect`), 6.15, 6.16, 7.1, 7.2, 8, 9.

## Purpose

One ticket's sale is split by quantity across several **sale contracts** of the same buyer, product and harvest, so each contract counts only its own part (US-1, US-2). Each line is a contract and a quantity; the screen keeps "how much is left" in view at every keystroke and never lets the sum pass the ticket. The same editor serves the contract's "Dividir ticket" (US-3): it opens with that contract's line ready.

Why a page and not a dialog: the list has up to 20 lines, a remainder price and, after a note or a payment, a reason (6.4: long forms get their own page). The page is still one job with one primary action, **Salvar divisão**.

```mermaid
flowchart LR
  S[Venda] -->|Dividir entre contratos| E[Editor]
  C[Contrato] -->|Dividir ticket| P[Escolher a venda] --> E
  E -->|soma > ticket| B[Salvar desabilitado]
  E -->|linha acima do contrato| W[Confirmar acima do contrato] --> PUT
  E -->|Salvar divisão| PUT[PUT /sales/id/allocations]
  PUT -->|200| S2[Volta à venda ou ao contrato]
  PUT -->|venda travada| M[Motivo da correção]
```

## Layout

Desktop, ticket 732 (76.500,0 kg, 1.275,00 sc), both lines typed (case 732-a):

```
+--------------------------------------------------------------------------------------+
| Vendas / Venda de Soja / Dividir entre contratos                                     |
|                                                                                      |
| Dividir a venda entre contratos                                                      |
| Ticket 732 · Agro Comercial Ltda · Soja 2025/26 · 05/03/2026                          |
|                                                                                      |
| Peso do ticket  76.500,0 kg (1.275,00 sc)                                            |
|                                                                                      |
| +----------------------------------------------------------------------------------+ |
| | #  Contrato                                   Quantidade        Preço      Valor  | |
| | 1  [Contrato de venda 037/2026 · Agro C.. v]  [ 19.219,8 kg ]   R$ 120,00  R$ 38.439,60 [x] |
| |    Falta entregar 2.000,00 sc · Na entrega    320,33 sc         / sc       vence 05/03/2026 |
| | 2  [Contrato de venda 038/2026 · Agro C.. v]  [ 57.280,2 kg ]   R$ 122,00  R$ 116.469,74 [x] |
| |    Falta entregar 1.000,00 sc · A prazo 30 d  954,67 sc         / sc       vence 04/04/2026 |
| +----------------------------------------------------------------------------------+ |
| [ + Adicionar contrato ]                                                             |
|                                                                                      |
| +----------------------------------------------------------------------------------+ |
| | Alocado 76.500,0 kg (1.275,00 sc) de 76.500,0 kg · Alocada                        | |
| +----------------------------------------------------------------------------------+ |
|                                                                                      |
| O que muda ao salvar                                                                 |
|   • Duas contas a receber: uma por contrato, cada uma com o preço e o vencimento    |
|     do seu contrato.                                                                 |
|   • Comissão do corretor do contrato 038/2026 sobre 954,67 sc.                       |
|                                                                                      |
|                                   [ Cancelar ]  [ Salvar divisão ]                   |
+--------------------------------------------------------------------------------------+
```

Ticket 732 with the second line over the ticket (case 732-b): the summary turns `destructive`, **Salvar divisão** is disabled.

```
| +----------------------------------------------------------------------------------+ |
| | (x) A soma passa do peso do ticket em 2.719,8 kg.                                | |
| |     Alocado 79.219,8 kg (1.320,33 sc) de 76.500,0 kg                             | |
| +----------------------------------------------------------------------------------+ |
|                                   [ Cancelar ]  [ Salvar divisão ] (desabilitado)    |
```

Ticket 732 with only line 1 (case 732-c): the summary is `warning`, and the remainder block opens.

```
| +----------------------------------------------------------------------------------+ |
| | (!) Alocado 19.219,8 kg (320,33 sc) de 76.500,0 kg                               | |
| |     Não alocado 57.280,2 kg (954,67 sc)                                          | |
| +----------------------------------------------------------------------------------+ |
|                                                                                      |
| A parte sem contrato                                                                 |
|   Preço por saca da parte sem contrato (opcional)                                    |
|   [ R$          ] por saca                                                           |
|   Sem preço, esta parte não gera conta a receber. Parte do ticket está sem          |
|   contrato e sem preço: a nota só sai com todo o peso precificado.                  |
```

Ticket 776 (50.500,0 kg, 841,67 sc), three lines, 038/2026 already at its quantity after ticket 732 (case 776-b):

```
| | 1  [Contrato de venda 038/2026 · …  v]  [  8.100,0 kg ]   R$ 122,00  R$ 16.470,00 [x] |
| |    (!) O contrato 038/2026 fica 8.100,0 kg (135,00 sc) acima da quantidade        |
| |        contratada.                                                                |
| | 2  [Contrato de venda 039/2026 · …  v]  [  8.799,6 kg ]   …                       |
| | 3  [Contrato de venda 040/2026 · …  v]  [ 33.600,4 kg ]   A fixar   300,00 sc pela fixação |
| |                                                                   260,01 sc sem preço |
| Alocado 50.500,0 kg (841,67 sc) de 50.500,0 kg · Alocada                             |
```

`max-w-4xl` (the table needs the width). Prices and values of the wireframes are the illustrative ones of the feature spec; the screen shows the contract's own.

Phone (360 px): each line is a bordered block: "Contrato 1" as its heading with the remove button (`ghost` icon, 44 px) on the right, the contract picker full width (opens as a bottom sheet, 6.12), then the quantity field full width with the sacas under it, then "R$ 122,00 / sc · R$ 116.469,74 · vence 04/04/2026" in one muted line. The summary is **sticky at the bottom** above the footer (the sticky bar of 6.22, used here because the figure must stay in view while typing), and the footer stacks with **Salvar divisão** on top.

## Components

`PageHeader` with `Breadcrumb`, `Form` (React Hook Form + `useFieldArray`), `Table` (desktop) and stacked blocks (phone), `ContractSelect` (6.12), `QuantityInput` fixed to `kg` (below), `Quantity`, `Money`, `MoneyInput`, `Alert` (summary, notices, errors), `Badge` (6.9), `Button`, `Textarea` (the reason), `AlertDialog` (confirm over the contract), `Skeleton`, `RequirePermission`. No new shared component: the live summary is a local `AllocationSummary` in `features/finance/components/`.

## Header

| Part | Content |
|---|---|
| Breadcrumb | "Vendas / Venda de {produto} / Dividir entre contratos" (the middle one links to the sale); opened from a contract: "Contratos / {nome curto do contrato} / Dividir ticket" |
| Title (`h1`) | "Dividir a venda entre contratos" |
| Description | "Ticket {código} · {comprador} · {safra} · {data}" ("Saída manual" in place of the ticket when there is none) |
| Line | "Peso do ticket {kg} kg ({sc} sc)" from the sale's `quantity` |

## Notices (between the header and the table, 6.16 order: blocking first)

| When | Variant | Text | Action |
|---|---|---|---|
| The sale has no buyer | `warning` | "Defina o comprador antes de dividir: só entram contratos do comprador da venda." | "Definir comprador e preço" (the dialog of `sale.md`); the table is disabled |
| The sale is to a producer (`movement_kind` `transfer`) | `info` | "Venda para produtor pela lousa não vai para contrato." | "Voltar para a venda"; nothing else is shown (the menu never offers it; this covers an old link) |
| The sale is Cancelada or Desfeita | `info` | "Esta venda foi {cancelada\|desfeita}: a divisão não muda mais." | "Voltar para a venda" |
| The sale has a note Processando or Autorizada (D7.f, D11) | `warning` | "Esta venda já tem nota fiscal. A divisão só muda como correção, com o motivo, e sem mudar o valor total nem as parcelas da nota." (Q-10 (a), decided) | none; the reason field shows (below) |
| Always (#159 AC-9), the first of them | `info` | "A divisão entre contratos é feita por você. Confira as quantidades." | none |
| The sale has neither contract nor price, and its buyer has an open contract by value of that product and harvest | `info` | "O comprador tem contrato por valor aberto. Ele só recebe a carga inteira, por isso não aparece aqui: para usar, abra a venda e clique em "Definir comprador e preço"." | none. The load waits in the bell also for this contract, and the picker leaves it out (the API refuses a part in it) |
| A line is locked by a payment (below) | `info` | "Esta venda já tem recebimento. Estorne as baixas para mudar a divisão." (approved text); when only an advance paid it, "Esta venda tem abatimento de adiantamento. Desfaça o abatimento para mudar a divisão." | "Ver a conta" per locked line, in the line |

## The lines

A `useFieldArray`, opened with the sale's active `allocations[]` in `position` order. The order typed is the order saved (`position`). A sale without any contract opens:

- **with a price already: with no line,** only "A parte sem contrato" (its price filled in) and "Adicionar contrato". Whoever only corrects the price moves no load into a contract, and saving without a change says "Alterações salvas." and sends nothing;
- without a price: with the server's suggestion (`GET /sales/{id}/allocation-suggestion`) and its notice, "Esta divisão é uma sugestão: …"; with nothing to suggest, one empty line, focused;
- from a contract (`contrato` in the address): with that contract's line, as in "Dividir ticket" below; a contract that can't take this sale counts as none.

| Column | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| # | the line's number (1, 2, …) | — | — | — | `position` (from the order) |
| Contrato | `ContractSelect`, `kind=sale`, `partner_id` = the sale's buyer (finds the principal **or an additional** buyer), `product_id`, `harvest_id` = the sale's, `status=open`. The option shows the full name, "Soja 2025/26 · 2.000,00 sc · R$ 120,00 / sc ou A fixar" and "Falta entregar {sc} sc" where **this sale's current part is added back** (the remaining without this sale, AC-11). A contract already chosen in another line is shown disabled with "Já está na linha {n}." (AC-2: one line per contract). A line kept from before whose contract was closed since keeps its name with the badge **Encerrado** and is accepted unchanged (AC-9) | yes | empty | "Escolha o contrato." | `allocations[i].contract_id` |
| Quantidade | `QuantityInput` fixed to `kg` (no unit `Select`: decision 9 of the feature, the ticket's unit; an exception to 7.2 "finance trades in sacas", written in `inputs-numbers-dates.md`), up to 3 decimals, decimal comma; under it the sacas in `text-muted-foreground` ("954,67 sc") | yes | empty; in "Dividir ticket", what is still unallocated (below) | "Informe uma quantidade maior que zero." (AC-3) | `allocations[i].quantity` (grams) |
| Preço | read-only: "R$ 122,00 / sc" (a `Fixed` contract); **A fixar** badge (`info`) for `ToBeFixed` | — | — | — | from the contract |
| Valor | read-only preview: `Money` of `grams × price / 60.000` (7.1 `valueOf`, rounded once per line) and, under it, "vence {dd/mm/aaaa}" by the contract's modality (`OnDelivery`: the sale's date; `Term`: `payment_due_on`, or the date + `payment_term_days`). A `ToBeFixed` line reads "Preço pelas fixações do contrato" (the API prices it; the page does not guess how many sacas the fixations cover); after saving, the sale page shows "300,00 sc pela fixação · 260,01 sc sem preço" | — | — | — | preview only |
| (remove) | `ghost` icon button `Trash2`, named "Remover a linha {n} ({contrato})" | — | — | — | — |

- **Adicionar contrato** (`outline`, `Plus`): adds an empty line and focuses its picker. Disabled at 20 lines with the helper "A venda aceita no máximo 20 contratos." (AC-4).
- **Removing a line** is immediate (no confirmation: nothing is saved until **Salvar divisão**); a hidden polite status says "Linha {n} removida." and focus goes to the next line's picker, or to "Adicionar contrato".
- **A locked line** (its own receivable has a baixa or an offset: `allocations[i].title_has_settlements`, or the requested `allocations[i].locked`): the picker and the quantity are read-only, a `Lock` icon with the hidden text "Linha travada" sits before the number, the remove button is absent, and the line's second row says "Esta venda já tem recebimento. Estorne as baixas para mudar a divisão." with the link "Ver a conta" (`title:read`). The page never sends a change to it; if the API still answers `title_has_settlements`, see Errors.
- **A line of a contract a fixar whose fixation receivable has a baixa (Q-9 (b), decided)** is **not** locked: it may change while that fixation receivable stays at or above what was already settled on it. The change needs "Motivo da correção" (`correction.note`; without it `sale_allocation_locked`), even on a sale without a note. The page can't know the result, so it lets the clerk edit; when the change would take the receivable below the settled amount, the API refuses with `title_has_settlements` and the error shows under that line (Errors). The line's second row says, as a hint, "A conta da fixação já tem baixa: a parte paga não pode sair deste contrato."

### Over the contract (AC-11, decision 4)

When a line's quantity is more than its contract's remaining without this sale, the line's second row shows, in `text-warning` with `TriangleAlert`, "O contrato {número} fica {kg} kg ({sc} sc) acima da quantidade contratada." It does not block typing or the button. On **Salvar divisão** with at least one such line, the `AlertDialog` below opens first.

```
+------------------------------------------------------------+
| Lançar acima do contrato?                                  |
| O contrato 038/2026 fica 8.100,0 kg (135,00 sc) acima da   |
| quantidade contratada. Ele passa a aparecer como “Acima do |
| contrato”.                                                 |
|                                                            |
|                     [ Voltar ] [ Lançar acima do contrato ] |
+------------------------------------------------------------+
```

One sentence per contract. Confirm (`default`, not destructive: nothing is lost) sends the PUT with `confirm_over_contract: true`. "Voltar" returns focus to the first warned line's quantity.

## The live summary

An `Alert` under the table, `role="status"` `aria-live="polite"` (announced at most once per 500 ms of typing pause), recomputed from the grams on every change:

| Sum of lines (A) vs ticket (Q) | Variant | Text | Salvar divisão |
|---|---|---|---|
| A = Q | `success` (`CheckCircle2`) | "Alocado {kg} kg ({sc} sc) de {kg} kg · Alocada" | enabled |
| A < Q | `warning` (`TriangleAlert`) | "Alocado {kg} kg ({sc} sc) de {kg} kg · Parcialmente alocada · Não alocado {kg} kg ({sc} sc)" (when A = 0, "Alocado 0,0 kg (0,00 sc) de {kg} kg · Não alocado {kg} kg ({sc} sc)", without the word of the situation, which would say the same twice) | enabled (a remainder is allowed, AC-6) |
| A > Q | `destructive` (`XCircle`) | "A soma passa do peso do ticket em {kg} kg." then "Alocado {kg} kg ({sc} sc) de {kg} kg" (AC-27, case 732-b, 776-c) | **disabled**, with `aria-describedby` on the summary |

The comparison is on integer grams; the sacas are display only. 776-c: 33.600,5 kg on line 3 makes "A soma passa do peso do ticket em 0,1 kg."

## A parte sem contrato (shown while A < Q)

| Label | Type | Required | Default | Validation | API field |
|---|---|---|---|---|---|
| Preço por saca da parte sem contrato (opcional) | `MoneyInput`, addon "por saca" | no | the sale's current typed price, else empty | "Informe um valor maior que zero." | `remainder_price_per_sack` (cents) |

- Empty: the line under it, `text-muted-foreground`, "Sem preço, esta parte não gera conta a receber." and an `Alert` `warning` "Parte do ticket está sem contrato e sem preço: a nota só sai com todo o peso precificado." (AC-8).
- Filled: "Venda avulsa: {valor}. A conta a receber vence em {data}." (D7.c): the due date of the conta this part already has, which the new one keeps; when it has none, the date of the contract that leaves the sale whole (the only date, if more than one leaves); otherwise the line of `default-term.md` (the company's term, counted from today). If it can't be read, "Não foi possível ver o vencimento: ele é calculado ao salvar.", and saving goes on. The date can't be chosen here. When the conta of this part has nothing left to fall due (received, compensada, não cobrada), only "Venda avulsa: {valor}." shows.
- Hidden and not sent when A = Q.

## O que muda ao salvar

A short list, worked out on the screen by comparing the form with the sale as loaded (a preview; the API decides). Only the lines that apply:

- "{n} conta(s) a receber: uma por contrato com preço fixo, cada uma com o preço e o vencimento do seu contrato." (new or changed `Fixed` lines)
- "As linhas a fixar entram nas contas das fixações do contrato." (a `ToBeFixed` line)
- "A conta da linha do contrato {número} é refeita." (a kept contract whose quantity changed: it ends and starts again, D6)
- "A conta do contrato {número} é estornada." (a removed line with a receivable and no baixa)
- "A conta da parte sem contrato, de {valor}, é estornada e feita de novo, de {valor}." (its price or its weight changed; only the first half when no conta takes its place)
- After any of the three sentences above, when that conta was divided (`title_installments_count` above 1): "Estava em {n} parcelas: a nova vem em uma só e pode ser dividida de novo na página da conta.", or, when no conta takes its place (a removed line, a part left without weight or price), "Estava em {n} parcelas, que deixam de existir." The API makes every conta again as a single parcela. The question "Trocar o comprador?" says the first; "Desfazer a divisão desta venda?", the second, after each conta it reverses.
- "A comissão do corretor segue cada parte." (any contract with a brokerage; shown to everyone, it names no value; the values are on the sale page for `commission:read`)
- "A compensação na troca do contrato {número} segue só a parte dele." (a contract with a troca)
- Nothing changed: the list says "Nada mudou." and **Salvar divisão** sends nothing (toast "Alterações salvas.", as the other forms).

## Motivo da correção (only when the sale has a note Processando or Autorizada)

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Motivo da correção | `Textarea`, 3 rows, counter "{n}/500" | yes, when any line changed | empty | "Informe o motivo da correção." | `correction.note` |

Helper: "Fica no histórico da venda, com a divisão de antes e a de depois." The field sits right above the footer. The note is personal data (D7.f): it is never put in a toast or the URL.

A sale with a payment but **no** note needs a reason only when a changed line a fixar has a baixa on its fixation receivable (AC-30, AC-31a); its locked lines simply can't change (above), and the other lines change freely (AC-29).

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | loads the sale (allocations, titles, items), then the contracts for the picker and the sale's notes (lock state) | `GET /sales/{id}`; `GET /sales/{id}/allocation-suggestion`, whose `candidates` are the picker's contracts; for a sale with neither contract nor price, also `GET /contracts?kind=sale&partner_id=&product_id=&harvest_id=&status=open`, only to know if there is one by value (without the answer, the page says nothing of it); `GET /invoices?operation=sale&operation_id={id}` (only to know Processando/Autorizada: a note issued outside the system locks nothing; with `invoice:read`, see API needs) |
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
| 422 `allocation_over_contract` | "Esta alocação passa a quantidade do contrato {número} em {kg} kg ({sacas} sc). Confirme para lançar assim." | opens "Lançar acima do contrato?" with the API's sentences (another sale took the contract's balance meanwhile) |
| 422 `sale_allocation_locked` | "Esta venda já tem nota ou recebimento: corrija a alocação informando o motivo." | `Alert` destructive at the top; the reason field appears (the note was authorized meanwhile) and gets focus |
| 422 `title_has_settlements` | "A conta já tem baixas. Estorne as baixas antes." | under the line when `field` names it (a fixation line, Q-9 (b)), otherwise `Alert` destructive with the link "Ver a conta" when the API names it; case 732-d |
| 422 `sale_invoiced_value_change` | "A nota desta venda já foi autorizada: cancele a nota ou faça a correção fiscal antes de mudar o valor." | `Alert` destructive above the footer |
| 422 `sale_invoiced_terms_change` (Q-10 (a), decided) | "A nota desta venda já foi autorizada: as parcelas não podem mudar. Cancele a nota ou faça a correção fiscal antes." | `Alert` destructive above the footer |
| 409 `conflict` | "Esta venda mudou desde que a página abriu." | `Alert` with "Atualizar" (reloads the sale and the contracts, keeps nothing typed: the answer of the reload is the new start) |

A line's error comes by the error's `field` (`allocations[{i}].contract_id`, `allocations[{i}].quantity`); a `field` the page can't place goes to the top `Alert`.

## States and texts

| State | What the user sees |
|---|---|
| Loading | header and breadcrumb at once; skeleton of 2 lines and of the summary |
| Loaded, no allocation yet | the suggestion, one empty line focused, or, for a sale with a price, no line (see "The lines"); with nothing chosen, the summary is "Alocado 0 kg (0,00 sc) de {kg} kg · Não alocado {kg} kg ({sc} sc)" |
| No open contract for this buyer, product and harvest | the picker says "Nenhum contrato de venda aberto de {comprador} para a safra {safra}." ("Nenhum contrato de venda por quantidade aberto de …" when the buyer has one by value) with "Cadastrar contrato" (`contract:create`) |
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
| ( ) Ticket 776 · 06/03/2026 · 50.500,0 kg                  |
|     Não alocado 50.500,0 kg (841,67 sc)                    |
| ( ) Ticket 732 · 05/03/2026 · 76.500,0 kg                  |
|     Não alocado 57.280,2 kg (954,67 sc) · em 037/2026      |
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
- **Continuar** goes to `/comercial/vendas/{id}/dividir?contrato={contractId}&voltar=contrato`. The editor then: keeps the sale's lines; when this contract already has a line, focuses its quantity; otherwise appends a line with this contract and, as its quantity, what is unallocated (0 → empty), and focuses it. A hidden polite status says "Linha do contrato {número} pronta.". Save returns to the contract; the toast is "Divisão salva."
- A contract that isn't the sale's product or harvest never shows (the list is filtered); a closed contract has no button.

## Responsive

360 px: as in the layout. The table becomes blocks; the summary is sticky; the "Dividir ticket" dialog is full width at the bottom, with rounded top corners, the options at least 44 px high, the footer stacked.

## Accessibility

- `h1` "Dividir a venda entre contratos"; "A parte sem contrato", "O que muda ao salvar", "Motivo da correção" are `h2`.
- The table is a real `table` with the hidden caption "Contratos desta venda"; each input is labelled "Contrato da linha {n}" and "Quantidade da linha {n}, em kg"; the sacas under the quantity are tied by `aria-describedby`.
- The summary is `role="status"`; its state is in words (Alocada / Parcialmente alocada / Não alocado / A soma passa), never color alone; the disabled **Salvar divisão** keeps focusable via `aria-disabled` and its description points to the summary.
- The lock of a locked line is an icon with hidden text plus the sentence in the line.
- The over-contract warning is text with an icon in the line and is repeated in the confirmation.

## Acceptance criteria covered

| AC | Where |
|---|---|
| AC-1, AC-2, AC-3, AC-4 | the lines (one per contract, quantity > 0, at most 20) |
| AC-5, AC-6, AC-27 | the live summary; **Salvar divisão** disabled over the ticket |
| AC-8 | "A parte sem contrato" and its warning |
| AC-9, AC-10 | the picker's filters and the errors under the line |
| AC-11 | the line's warning and "Lançar acima do contrato?" |
| AC-11b | the notice for a sale to a producer |
| AC-23 | one PUT with the whole list and `version`; 409 |
| AC-28 | "Dividir ticket" |
| AC-29 to AC-32 | locked lines, "Motivo da correção", and the errors |
| Cases 732-a to 732-e, 776-a to 776-d | the wireframes and the error table |

## Open points

- **Q-9, decided (b)** (2026-12-01 17:40): a line a fixar changes while the fixation receivable stays at or above what was settled; refused otherwise (`title_has_settlements`).
- **Q-10, decided (a)**: after an authorized note the parcelas may not change either, `sale_invoiced_terms_change`.
- **Texts approved** (2026-12-01 17:40, part D) with the changes written here: "Alocada", "Parcialmente alocada", "Não alocada", "Acima do contrato", and the locked line's sentence.
- **API needs (for B4/B5):** (1) `allocations[i].title_has_settlements` and the line's lock as one field `allocations[i].locked` (recommended, so the screen doesn't rebuild D7.f), and the sale's `invoice_locked` (`processing` or `authorized`), so a member without `invoice:read` also sees the notice; (2) the contract's `delivered` already includes this sale's part: the page adds it back from `allocations[]`; (3) `GET /sales` takes `buyer_id` with `unallocated=true` together.
