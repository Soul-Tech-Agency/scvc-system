# Dividir a entrega entre contratos (purchase side)

**Route:** `/comercial/compras/dividir?ticket={id}` · **Layout:** App · **Users:** the commercial clerk (registers a producer's delivery against his contracts), finance (each part becomes a payable), the owner · **Permission to open:** owner or `purchase:create` (and `purchase:read` for the ticket's view, `contract:read` for the picker) · **Company kind:** grain merchant only (on a farm: `NotAvailableState`, 6.7, without calling the API; AC-14) · **Feature:** `docs/product/features/purchase-split.md` (#130: AC-1 to AC-9a, AC-12, AC-14), ADR 0041 Part A and PS0 to PS4 · **Track:** Full (money)

Rules: `backend/crates/finance/docs/stock-and-pricing.md` (Registering a purchase, Titles), `purchases-sales-withdrawals.md` (Purchase), `contracts.md`, `withholdings.md`, `brokerage.md`, `backend/crates/inventory/docs/tickets-and-purchases.md`. Patterns: **`patterns-split.md` (6.28)**, 3.5, 6.3, 6.4, 6.8, 6.9, 6.12, 6.14 (`InstallmentsField`), 6.15, 7.1, 7.2, 8, 9. The sale twin is `sale-split.md`; the lines, suggestion, flags, excess and summary are the same pattern.

## Purpose

A producer's delivery often covers more than one of his purchase contracts. This page registers **one purchase per line** in one step, all or none, each linked to the ticket. It opens with a **suggestion** (contracts oldest first, one filled before the next, "Contrato completo" never suggested); the clerk checks, changes what is wrong, and confirms. What no line takes stays **in the producer's balance as deposit**: it is not a purchase (AC-4).

A line is one of three things: a **fixed-price contract** (price of the contract), a contract **a fixar** (enters with no price, "A fixar"; the price comes with the fixação, `purchase-fixation-dialog.md`), or **Pela lousa do dia** (a spot price: the lousa plus an adicional, as in `purchase-form.md`).

```mermaid
flowchart LR
  T[Ticket de entrada no estoque] -->|Dividir entre contratos| L[Carrega a view e a sugestão]
  L --> E[Editor com as linhas sugeridas]
  E -->|Refazer a sugestão| L
  E -->|soma > peso livre| B[Confirmar desabilitado]
  E -->|linha acima do contrato| X[Passar o excedente ao próximo] --> E
  E -->|Confirmar compras| W{Acima do contrato?}
  W -->|sim| WD[Registrar acima do contrato?] --> POST
  W -->|não| POST[POST /purchase-splits]
  POST -->|201| T2[Volta ao ticket: Compras deste ticket]
  POST -->|saldo negativo| N[Confirmar saldo negativo] --> POST
  POST -->|a fixar| F[Parte entra A fixar] --> T2
```

## Layout

Desktop. The producer Ana, ticket 48213, 24.000,0 kg (400,00 sc) free. Contract 003/2026 (1.000,00 sc, 900,00 sc delivered, fixed price), contract 004/2026 (1.000,00 sc, a fixar, nothing delivered): the suggestion is 100,00 sc and 300,00 sc, 0 in deposit (the user's example):

```
+--------------------------------------------------------------------------------------------------+
| Ticket 48213 / Dividir entre contratos                                                           |
|                                                                                                  |
| Dividir a entrega entre contratos                                                                |
| Ticket 48213 · Ana · Soja · Soja 2025/26 · 2ª pesagem 10/03/2026                                  |
| Peso do ticket 24.000,0 kg (400,00 sc) · já comprado 0,0 kg · livre 24.000,0 kg (400,00 sc)      |
|                                                                                                  |
| Data da compra  [ 10/03/2026 ]                                                                   |
|                                                                                                  |
| +----------------------------------------------------------------------------------------------+ |
| | (i) Sugestão pronta: enchi os contratos do mais antigo para o mais novo, um de cada vez.      | |
| |     Confira e mude o que precisar. Nada foi salvo.                  [ Refazer a sugestão ]    | |
| +----------------------------------------------------------------------------------------------+ |
|                                                                                                  |
| +----------------------------------------------------------------------------------------------+ |
| | #  Contrato                           Quantidade       Preço            Valor                | |
| | 1  [Compra 003/2026 · Ana           v] [  6.000,0 kg ]  R$ 118,00 / sc   R$ 11.800,00     [x] | |
| |    Entrega desde 01/02/2026 · Falta 100,00 sc  100,00 sc  Preço do contrato                    | |
| |    [Contrato completo ao confirmar]                                                            | |
| | 2  [Compra 004/2026 · Ana           v] [ 18.000,0 kg ]  [A fixar]        —                [x] | |
| |    Entrega desde 01/03/2026 · Falta 1.000,00 sc  300,00 sc                                     | |
| |    Esta parte entra a fixar: o preço vem na fixação.                                           | |
| +----------------------------------------------------------------------------------------------+ |
| [ + Adicionar contrato ou lousa ]                                                                |
|                                                                                                  |
| +----------------------------------------------------------------------------------------------+ |
| | (v) Comprado 24.000,0 kg (400,00 sc) de 24.000,0 kg · Nada em depósito                        | |
| +----------------------------------------------------------------------------------------------+ |
|                                                                                                  |
| O que muda ao confirmar                                                                          |
|   • 2 compras, uma por linha, ligadas ao ticket 48213.                                           |
|   • 1 conta a pagar a Ana (a parte do contrato 003/2026). A outra parte não tem conta ainda.     |
|   • 1 parte entra a fixar: sem preço e sem conta a pagar até a fixação.                          |
|   • O grão passa do saldo do produtor para o estoque da companhia.                               |
|                                                                                                  |
|                                                [ Cancelar ]  [ Confirmar compras ]               |
+--------------------------------------------------------------------------------------------------+
```

A spot line ("Pela lousa do dia") expands under its row:

```
| | 3  [Pela lousa do dia              v] [  6.000,0 kg ]  R$ 121,00 / sc   R$ 12.100,00     [x] |
| |    Lousa usada  [ R$ 120,00 · desde 08:00 (em vigor agora) v ]   Adicional [ R$ 1,00 ] por saca |
| |    Impostos e parcelas: como o cadastro do produtor · uma conta no vencimento  [ Mudar ]       |
```

Free weight smaller than the ticket (an earlier purchase took 6.000,0 kg): the weight line says it and the summary's "de" is the free weight:

```
| Peso do ticket 24.000,0 kg (400,00 sc) · já comprado 6.000,0 kg · livre 18.000,0 kg (300,00 sc) |
| (i) Comprado 18.000,0 kg (300,00 sc) de 18.000,0 kg · Nada em depósito                          |
```

Part in deposit (the clerk bought only the contract's room; the rest stays with the producer, case AC-4):

```
| +----------------------------------------------------------------------------------------------+ |
| | (i) Comprado 6.000,0 kg (100,00 sc) de 24.000,0 kg                                            | |
| |     Em depósito 18.000,0 kg (300,00 sc): fica no saldo do produtor.                           | |
| +----------------------------------------------------------------------------------------------+ |
```

Over the ticket: the summary is `destructive`, "A soma passa do peso do ticket em {kg} kg.", **Confirmar compras** disabled (as `sale-split.md`).

Phone (360 px): each line is a bordered block (heading "Linha 1" with the remove button, the contract picker as a bottom sheet, the quantity with the sacas under it, one muted line "R$ 118,00 / sc · R$ 11.800,00", the extra fields stacked); the suggestion bar collapsible; `SplitSummary` sticky above the footer; the footer stacked with **Confirmar compras** on top. The "Data da compra" field is above the suggestion.

`max-w-4xl`.

## Components

`PageHeader` with `Breadcrumb`, `Form` (React Hook Form + `useFieldArray`), `Table` / stacked blocks, `PurchaseLineSelect` (a `ContractSelect` of 6.12 whose last option is "Pela lousa do dia"), `QuantityInput` fixed to `kg`, `DateInput`, `BoardPriceSelect` and `MoneyInput` (the lousa and the adicional, as `purchase-form.md`), `WithholdingTaxesField` and `InstallmentsField` (6.14) inside a `Collapsible`, `Quantity`, `Money`, `Alert`, `Badge`, `Button`, `AlertDialog` (over the contract, negative balance), `ConfirmDialog` `simple` ("Refazer a sugestão?"), `Skeleton`, `RequirePermission`. Shared (6.28): `SplitSummary` (`side="purchase"`), `NoteCover`, the suggestion bar, the excess button.

## Header

| Part | Content |
|---|---|
| Breadcrumb | "Ticket {código} / Dividir entre contratos" (the first links to `/balanca/tickets/{id}` with `ticket:read`; without it, "Compras / Dividir entre contratos") |
| Title (`h1`) | "Dividir a entrega entre contratos" |
| Description | "Ticket {código} · {produtor} · {produto} · {safra} · 2ª pesagem {data}" |
| Line | "Peso do ticket {kg} kg ({sc} sc) · já comprado {kg} kg · livre {kg} kg ({sc} sc)"; the middle part is left out when nothing was bought |

## Notices (blocking first)

| When | Variant | Text | Action |
|---|---|---|---|
| Not a purchasable ticket (422 `ticket_not_purchasable` on load, or the view says so) | `destructive` | "Este ticket não pode receber compras: precisa ser uma entrada de produtor lançada no estoque." | "Voltar para o ticket"; nothing else shows |
| The ticket has `ticket_alert` (reversed, removed, or deleted at the scale) | `warning` | "Ticket estornado na balança: confira as compras deste ticket." | "Voltar para o ticket"; the table is disabled (a new split on such a ticket is refused by the API as `ticket_not_purchasable`) |
| `purchases_exceed_ticket` (the weight was corrected down after purchases) | `warning` | "As compras deste ticket passam do peso dele em {kg} kg." | "Ver as compras do ticket" |
| Free weight is 0 | `info` | "Este ticket já foi todo comprado. Não há peso livre para dividir." | "Ver as compras do ticket" |
| The producer has no open purchase contract for the product and harvest | `info` | "{Produtor} não tem contrato de compra aberto para a safra {safra}. Escolha «Pela lousa do dia» ou deixe o peso em depósito." | "Cadastrar contrato" (`contract:create`) |

## The suggestion (AC-2, AC-6a)

6.28.2. Source: `GET /purchase-splits/{ticket_id}` → `candidates[]` (the producer's open purchase contracts of the ticket's product and harvest, ordered by delivery start then registration: `number`, `delivery_from`, `quantity`, `delivered`, `remaining`, `complete`, `over_delivered`, pricing, price) and `suggestion.lines[]`, already filled up to `in_deposit_quantity` (the free weight). The suggestion has **only contract lines**, never a spot line: "Pela lousa" is always a choice of the clerk. The page opens filled with the suggestion every time (a new split is always new lines; what was bought earlier is in "já comprado"). "Refazer a sugestão" reloads the view. "Contrato completo" candidates are in the picker and not in `lines`.

## The lines

| Column | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| # | the line's number | — | — | — | order |
| Contrato | `PurchaseLineSelect`: the `candidates` in order, each "Compra 003/2026 · Soja 2025/26 · 1.000,00 sc · R$ 118,00 / sc" or "A fixar", "Entrega desde {data}", "Falta entregar {sc} sc", and the flags **Contrato completo** / **Acima do contrato**; last, "Pela lousa do dia". The same contract may be chosen in more than one line (each line is its own purchase; this is how a producer fixes in lots, see the hint below) | yes | the suggestion's, else empty | "Escolha o contrato ou a lousa." | `lines[i].contract_id` or `lines[i].spot_price` |
| Quantidade | `QuantityInput` fixed to `kg`, up to 3 decimals; the sacas under it | yes | the suggestion's | "Informe uma quantidade maior que zero." | `lines[i].quantity` (grams) |
| Preço | read-only: "R$ 118,00 / sc" and "Preço do contrato" (a fixed contract); the **A fixar** badge (a contract a fixar); the lousa line's price (below) | — | — | — | from the contract / the lousa |
| Valor | read-only preview of `grams × price / 60.000` (`valueOf`), "—" for a part a fixar | — | — | — | preview |
| Lousa usada, Adicional (a spot line only) | `BoardPriceSelect` for the product and the purchase date (entries in effect that day, as `purchase-form.md`, "The lousa used"); `MoneyInput` "por saca", zero allowed | yes (spot line) | the entry in effect at the end of the date; R$ 0,00 | "Escolha a lousa." · "Informe o adicional. Use R$ 0,00 se não houver." · from the API: `board_price_missing`, `board_price_not_in_effect` | `lines[i].spot_price.board_price_id`, `.premium` (cents) |
| Impostos e parcelas (a priced line only) | a `Collapsible` closed by default, with the summary "Impostos: como o cadastro do produtor · uma conta no vencimento" and the button "Mudar". Open: `WithholdingTaxesField` (the producer's setting preselected) and "Como pagar" (`InstallmentsField` over this line's net value). Hidden for a line a fixar: its taxes and parcelas are chosen at the fixação | no | closed: sends `null` for both (the API applies the producer's setting and one payable) | the messages of `purchase-form.md` and 6.14 · `installments_total_mismatch` | `lines[i].withholding_tax_ids`, `lines[i].installments` |
| (remove) | `ghost` icon button `Trash2`, "Remover a linha {n} ({contrato})" | — | — | — | — |

- **Data da compra** (`DateInput`, above the lines): default today, not in the future ("A data não pode ser no futuro."), shared by every line; it dates the lousa lines' entry and the payables' due dates. API `purchased_on`.
- **A line a fixar** shows under its row: "Esta parte entra a fixar: o preço vem na fixação." (AC-3a) and, in `text-muted-foreground`, "O produtor fixa a parte inteira de uma vez. Para fixar em lotes, use o mesmo contrato em mais de uma linha." (PS4: a fixação prices the whole part).
- **Adicionar contrato ou lousa** (`outline`, `Plus`): adds an empty line, focus on its picker. Disabled at 20 lines: "A divisão aceita no máximo 20 linhas." (the API's `invalid` on `lines`).
- **Remover:** immediate, nothing is written until **Confirmar compras**; the polite status and focus move as in 6.28.1.
- **Only one source per line:** a line is a contract or the lousa, never both.
- **Over the contract** and **the excess to the next contract:** 6.28.4. The line's room is the contract's `remaining` minus the other lines on the same contract. The confirmation is "Registrar acima do contrato?" with the confirm "Registrar acima do contrato" (`confirm_over_contract: true`).
- **A completed line** (the quantity uses the contract's room exactly): the tag "Contrato completo ao confirmar".

## The live summary

`SplitSummary` (6.28.5), `side="purchase"`, over the **free weight** (`in_deposit_quantity` as loaded). The "Em depósito" part is information (`info`): leaving grain with the producer is normal. **Confirmar compras** is disabled when A = 0 ("Adicione ao menos uma linha com quantidade.") or A > Q.

## O que muda ao confirmar

Worked out on the screen from the lines (a preview; the API decides). Only what applies:

- "{n} compras, uma por linha, ligadas ao ticket {código}." ("1 compra", singular)
- "{n} contas a pagar ao produtor, uma por compra com preço, cada uma com o vencimento da sua compra." (the lines with a price)
- "{n} parte(s) entram a fixar: sem preço e sem conta a pagar até a fixação." (contract a fixar lines)
- "O contrato {número} chega à quantidade contratada: fica «Contrato completo» e continua aberto até você encerrar."
- "A comissão do corretor do contrato {número} segue a compra dele." (a contract with a brokerage; no value is shown)
- "O grão passa do saldo do produtor para o estoque da companhia." (always)
- "{kg} kg ({sc} sc) ficam em depósito, no saldo do produtor." (A < Q)

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | loads the ticket's view, its candidates and its suggestion; the board prices for spot lines are read when a spot line exists | `GET /purchase-splits/{ticket_id}`; `GET /board-prices?product_id=&in_effect_on={purchased_on}` |
| Refazer a sugestão | reloads the view, replaces the lines (confirmation when dirty) | `GET /purchase-splits/{ticket_id}` |
| Confirmar compras (`default`; pending "Registrando…") | validates; opens the over-contract confirmation when needed; sends every line. On 201: toast "Compras registradas.", goes back to the ticket (or where `voltar` says), focus on the heading of "Compras deste ticket" | `POST /purchase-splits` with `{ ticket_id, purchased_on, expected_in_deposit: {in_deposit_quantity as loaded}, confirm_over_contract?, confirm_negative_balance?, lines: [{ contract_id, quantity, withholding_tax_ids?, installments? } or { spot_price: { board_price_id, premium }, quantity, withholding_tax_ids?, installments? }] }` |
| Cancelar | back to the origin; with changes, "Sair sem salvar?" (6.3) | none |

## Errors (section 9, plus this feature's codes)

| Code | Text | Where |
|---|---|---|
| 422 `ticket_not_purchasable` | "Este ticket não pode receber compras: precisa ser uma entrada de produtor lançada no estoque." | the blocking notice |
| 404 `not_found` (a ticket of another company looks the same) | "Registro não encontrado" | `NotFound` state |
| 422 `invalid` on `lines` (more than 20 / none) | "A divisão aceita no máximo 20 linhas." · "Adicione ao menos uma linha." | `Alert` above the table |
| 422 `invalid` on a quantity | "Informe uma quantidade maior que zero." | under the line's quantity |
| 422 `purchase_split_exceeds_ticket` | "A soma passa do peso do ticket em {kg} kg." | the summary turns `destructive` with the API's text and "Atualizar" |
| 409 `conflict` (the free weight changed since the page opened: `expected_in_deposit`) | "Este ticket mudou desde que a página abriu: outra compra foi registrada." | `Alert` with "Atualizar" (reloads the view and the suggestion; nothing typed is kept) |
| 422 `contract_mismatch`, `contract_harvest_mismatch`, `contract_closed`, 404 on a contract | the module's text ("Este contrato foi encerrado.") | under that line's contract; one failing line refuses all, so the page says "Nenhuma compra foi registrada." in the top `Alert` |
| 422 `purchase_over_contract` | "Esta compra passa a quantidade do contrato {número} em {kg} kg ({sc} sc). Confirme para registrar assim." | opens "Registrar acima do contrato?" with the API's sentences |
| 422 `negative_balance_unconfirmed` | the confirmation of `inventory/negative-balance.md`, section 4, then the same request with `confirm_negative_balance: true`; "Voltar" sends nothing and focuses the first quantity | `AlertDialog` |
| 422 `board_price_missing` / `board_price_not_in_effect` | "Não há lousa de {produto} em vigor nesse momento." / the module's text | under the spot line's lousa, with the link "Lançar lousa" (`/comercial/lousa?produto={id}`) |
| 422 `installments_total_mismatch`, `withholding_tax_inactive` | the texts of `purchase-form.md` | under the field in the line's `Collapsible`, which opens |
| 403 | the API's message; permissions refreshed (section 8) | `Alert` |
| Network failure | "Sem conexão com o servidor. Confira a internet e tente de novo." | `Alert`; the typed values stay |

## States and texts

| State | What the user sees |
|---|---|
| Loading | header and breadcrumb at once; skeleton of the weight line, the suggestion bar, 2 lines and the summary |
| Loaded with suggestion | as in the layout |
| Loaded, nothing to suggest | the bar "Nenhum contrato tem saldo a entregar para este ticket. O peso fica em depósito; você pode escolher um contrato completo, acima do contrato, ou «Pela lousa do dia»." and no line; **Confirmar compras** disabled |
| Error loading | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState`; farm: `NotAvailableState` |
| Saving | "Registrando…"; every field disabled; the page does not close until the API answers |
| Success | toast "Compras registradas." and the ticket page with the panel updated |

## Responsive

360 px as above; 768 to 1023 px: "Preço" and "Valor" share a cell; the extra fields of a spot line go to the line's second row. Dialogs full width with 16 px margins and stacked footers (6.4).

## Accessibility

As `sale-split.md`: `h1`, `h2` for "O que muda ao confirmar"; real `table` with the hidden caption "Linhas da divisão da entrega"; inputs labelled "Contrato da linha {n}" and "Quantidade da linha {n}, em kg"; `SplitSummary` is `role="status"`; Ctrl+Enter submits; the badges are words with icons. The `Collapsible` trigger is a button "Impostos e parcelas da linha {n}" with `aria-expanded`. The line a fixar's sentence is tied to its quantity by `aria-describedby`.

## Acceptance criteria covered

| AC (`purchase-split.md`) | Where |
|---|---|
| AC-1 | the lines (contract or "Pela lousa do dia", quantity in kg with sacas) and the live summary "Comprado … de … · Em depósito …" |
| AC-2 | the suggestion, "Refazer a sugestão"; the user's example in the layout |
| AC-3, AC-3a | one `POST`, all or none; the part a fixar with "Esta parte entra a fixar: o preço vem na fixação." |
| AC-4 | `SplitSummary`, Confirmar disabled over the free weight, the deposit stays |
| AC-5 | the picker's filters and the errors under the line |
| AC-6, AC-6a | the line's warning, "Passar o excedente", "Registrar acima do contrato?", the flags |
| AC-7, AC-9a | `TicketPartsPanel` on the ticket (`weighing/ticket.md`) and the notices here |
| AC-9 | a wrong part is undone by `Estornar compra` on the purchase (`purchase.md`); the free weight returns, and the page can be used again |
| AC-10 | the "Nota" shown on the panel and the purchase (`split-note-basis.md`) |
| AC-12 | audit written by the API; nothing on this screen |
| AC-14 | farm: `NotAvailableState` |

## Open points

- Entry points: the ticket's panel (primary) is the only one. A button on the purchase contract's page ("Dividir ticket", as on the sale side) is a possible addition (Q-3 of the report).
- A fixação prices the **whole** part (ADR 0041 PS4, Q-1 (a), not answered by the user): fixing part of a part is not designed.
- **API needs (P1a/P2):** (1) `GET /purchase-splits/{ticket_id}` answers the contract's `delivery_from`, `complete`, `over_delivered` and each candidate's `remaining` as the sale's suggestion does; (2) a list of the producer's purchasable tickets with their free weight, for the manual link (`purchase.md`, "Ligar a um ticket"): `GET /purchase-splits?producer_id=&product_id=&harvest_id=` (not in the ADR); (3) `board-prices` is read by the page, so `board_price:read` is needed for spot lines (without it the "Pela lousa do dia" option is disabled with "Você não tem permissão para ver a lousa.").
