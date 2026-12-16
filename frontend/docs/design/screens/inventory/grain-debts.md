# Dívidas de grão (#127, S2 to S4)

**Route:** `/estoque/dividas-de-grao` (`?aba=abertas|historico`, `produto`, `dono`, `safra`, `periodo`, `de`, `ate`, `pagina`) · **Layout:** App · **Users:** the owner (decides: charge, "Não cobrar"), the office clerk (pays with grain; charges nothing until R2), the manager (reads) · **Permission to open:** owner or `stock_balance:read` · **Actions:** "Abater com o saldo" needs owner or `movement:create` (Q-8 (a)); **until R2, "Cobrar" is the company owner's only** (user, 2026-12-16): it is never drawn for a member who only has `movement:create`; "Não cobrar" and its estorno are the owner's only (Q-4 (a)) · **Company kinds:** both (any company that stores partners' grain) · **Sidebar:** Estoque > "Dívidas de grão" (`navigation.md`) · **Status:** proposed; texts marked (proposed) wait for the user

Feature: `docs/product/features/inventory-reality.md` (AC-6 to AC-15, decisions Q-3 to Q-8), the generic "Não cobrar" in `docs/product/features/waive-charges.md` (#140, AC-19 to AC-21, AC-26). Rules: `backend/crates/inventory/docs/stock-balances.md` (Grain debts), `transfers-and-reversals.md`. Patterns: `design-system.md` 6.1, 6.2, 6.5, 6.6, 6.9, 6.26, 7.1, 7.2, 8, 9. The three dialogs are in `grain-debt-actions.md`. Related: `negative-balance.md` (the notice and the badge on Saldos), `stock-balances.md`.

Privacy: the examples use P1 and P2, never a real person's name.

## Purpose

A partner who took out more grain than he had has a negative balance. The business calls it a **dívida de grão**: grain the company gave and has not yet been paid for, in money or in grain. This screen is the home of those debts: the owner sees who owes how much of what, and decides one thing per debt:

- **Cobrar** (owner only until R2): sell the grain to him at a price per saca the owner types, after a review step (a receivable is created). Until R2 a charge cannot be undone.
- **Não cobrar**: give it up, with a reason; it becomes a loss of the company (owner only).
- **Abater com o saldo**: he has grain in another harvest; move it over to cover the debt.
- or wait: a delivery in the debt's own harvest covers it with no action.

It is not a place to register stock: entries, tickets, and transfers keep their screens. A debt is never edited; every decision leaves a line in the history and is undone only by an estorno.

```mermaid
flowchart LR
    A[Dívida em aberto] --> B{Decisão}
    B -->|Cobrar, só dono| C[Dialog: quantidade e preço, depois Confira antes de cobrar] --> D[Venda do estoque da companhia + conta a receber]
    B -->|Não cobrar, só dono| E[Dialog: quantidade e motivo] --> F[Perda da companhia, sem conta]
    B -->|Abater com o saldo| G[Dialog: de qual safra] --> H[Correção do mesmo dono]
    B -->|Esperar| I[Entrega na mesma safra cobre sozinha]
    D --> J[Histórico: Cobrada]
    F --> K[Histórico: Não cobrado]
    H --> L[Histórico: Quitada com grão]
    K -.estorno do dono.-> A
```

## Layout

Desktop:

```
+------------------------------------------------------------------------------------------+
| Dívidas de grão                                                                          |
| 3 dívidas em aberto                                                                      |
| Parceiros que tiraram mais grão do que tinham. Cada dívida pode ser cobrada, deixada de  |
| cobrar ou abatida com o grão que ele tem em outra safra.                                 |
|                                                                                          |
| (!) O total de Milho no sistema está negativo (−1.580,00 sc). Falta registrar entradas   |
|     (estoque anterior ao sistema ou grão vindo da fazenda): confira antes de decidir     |
|     sobre as dívidas.                                                                    |
|                                                                                          |
| Por produto                                                                              |
| +--------------------------------------------------------------------------------------+ |
| | Produto   Devido em aberto      Estoque total no sistema                             | |
| | Milho     3.306,00 sc           (!) −1.580,00 sc  (−94.800 kg)                        | |
| | Soja        120,00 sc                  2.796,00 sc (167.760 kg)                        | |
| +--------------------------------------------------------------------------------------+ |
|                                                                                          |
| [ Em aberto (3) ] [ Histórico ]                                                          |
| [ Produto: Todos v ] [ Dono: Todos v ] [ Safra: Todas v ]               Limpar filtros   |
| +--------------------------------------------------------------------------------------+ |
| | Dono               Produto · Safra          Deve            Situação                   | |
| |--------------------------------------------------------------------------------------| |
| | P1                 Milho · Milho 2025/26    300,00 sc       [Em aberto]                | |
| |                                             (18.000 kg)     [ Cobrar ]  [ ... ]       | |
| | P2                 Soja · Soja 2025/26      120,00 sc       [Em aberto]                | |
| |                                             (7.200 kg)      [ Cobrar ]  [ ... ]       | |
| | S1 [Sócio]         Milho · Milho 2025/26  3.006,00 sc       [Em aberto]                | |
| |                                             (180.360 kg)    [ Ver na conta do sócio ] [...] |
| +--------------------------------------------------------------------------------------+ |
| 1-3 de 3                                                                                 |
+------------------------------------------------------------------------------------------+
```

The numbers above are illustrative. The menu `[ ... ]` of an open debt: "Abater com o saldo de outra safra", "Não cobrar" (owner only, `text-destructive`, after a `Separator`), "Ver saldo" (to `/estoque/saldos?produto=&dono=&safra=`, `stock_balance:read`), "Ver movimentos" (`/estoque/movimentos?produto=&dono=&safra=`, `movement:read`).

Tab "Histórico":

```
| [ Em aberto (3) ] [ Histórico ]                                                          |
| [ Período: Todo o período v ] [ Produto: Todos v ] [ Dono: Todos v ] [ Ação: Todas v ]   |
| +--------------------------------------------------------------------------------------+ |
| | Quando       Dono   Produto · Safra       Ação              Quantidade   Valor       | |
| |--------------------------------------------------------------------------------------| |
| | 10/12/2026   P1     Milho · Milho 2025/26 [Cobrada]         100,00 sc    R$ 6.000,00 | |
| |              por Ana  R$ 60,00 / sc · conta a receber         (6.000 kg)              | |
| | 09/12/2026   P2     Soja · Soja 2025/26   [Não cobrado]      50,00 sc    ref. R$ 3.100,00 | |
| |              por Dono 1   “Acordo na entrega da safra” · lousa R$ 62,00 / sc [Estornar]| |
| | 08/12/2026   P1     Milho · Milho 2025/26 [Quitada com grão]  40,00 sc    —          | |
| |              por Ana  de Milho 2024/25 para Milho 2025/26                              | |
| +--------------------------------------------------------------------------------------+ |
```

Phone (360 px): the summary "Por produto" is one block per product (product as the heading, then two labelled pairs). The tabs share the width. Filters: "Produto" and the tab's main control inline, the rest in the "Filtros" sheet (6.26). Each debt is a list item: "{dono}" and the situation badge on the first line, "Milho · Milho 2025/26" below in `text-muted-foreground`, "Deve 300,00 sc (18.000 kg)" on its own line, the button "Cobrar" full width at 44 px, the menu button (44 px, with the word "Mais") beside it. A history entry is a list item: date and action badge, the owner, the quantity and value, the detail text below, "Estornar" full width when the line has it (a "Cobrada" line has none).

## Components

`PageHeader` (no primary button: debts are not created here, they appear when a balance goes below zero), `Alert` (`warning`, the negative total), `Table` (the per-product summary), `Tabs` (two panels of one page: `aba`; arrow keys), `FilterBar` (`ProductCombobox`, `PartnerCombobox`, `HarvestSelect`, `PeriodFilter`, `Select`, "Limpar filtros", the "Filtros" `Sheet` on phones, 6.26), `DataTable` with `mobileRow` and the pager, `Badge` (6.9), `Quantity`, `Money`, `DateTime`, `Button`, `DropdownMenu`, the dialogs of `grain-debt-actions.md`, `ConfirmDialog`, `Empty`, `Skeleton`, `RequirePermission`.

## The summary "Por produto"

One row per product that has an open debt or a negative total, read with the list's company-wide data, whatever the filters say (so a filter never hides the warning).

| Column | Content | Alignment | API field (proposed) |
|---|---|---|---|
| Produto | the product's name | left | `product_name` |
| Devido em aberto | `Quantity` in sc with the kilos in parentheses; sum of the open debts of the product (AC-6) | right, `tabular-nums` | `open_quantity` |
| Estoque total no sistema | `Quantity`, **signed**: the sum of every balance of the product in the company (own stock and partners', positive and negative; AC-7). When below zero: `text-warning`, "−", icon `TriangleAlert` with the hidden text "negativo" | right, `tabular-nums` | `system_total_quantity` |

The `Alert` (warning, `role="status"`) above it appears for each product whose total is below zero, one per product (AC-7): title none; text **"O total de {produto} no sistema está negativo (−{x} sc). Falta registrar entradas (estoque anterior ao sistema ou grão vindo da fazenda): confira antes de decidir sobre as dívidas."** (approved 2026-12-16; the spec's text said "cobrar ou perdoar"; "decidir sobre as dívidas" avoids the second word, which the screen does not use). The alert does not block any action: the server refuses a charge or a "Não cobrar" that the company's own stock cannot cover (AC-10), and the dialogs say so.

**Units (user, 2026-12-16):** every quantity on this screen (summary, "Deve", history) is shown in **the product's own unit**, which the API now sends with each quantity (use the field of `schema.ts`). "sc" appears only for grain; another product reads in its unit (L, un, kg), with no kilos in parentheses unless the unit is not kg. "Cobrar" is offered only for grain (the price is per saca, AC-8): for another product's debt the row has "Abater com o saldo" and "Não cobrar" only (see Questions Q-D1).

## Filters

Default: tab "Em aberto", no filter, sorted by the largest debt first (the API's order, proposed: `quantity` descending, then owner name), 20 per page.

| Control | Label (the closed control says it) | Options | URL | API parameter (proposed) |
|---|---|---|---|---|
| Aba | "Em aberto (n)" / "Histórico"; the count from the list's `meta.total` of the open tab | the two | `aba` (`abertas` default, `historico`) | none |
| Produto | "Produto: Todos" | `ProductCombobox`, first option "Todos os produtos" | `produto` | `product_id` |
| Dono | "Dono: Todos" | `PartnerCombobox`, first option "Todos os donos" | `dono` | `owner_id` |
| Safra | "Safra: Todas" | `HarvestSelect`, first option "Todas as safras" (the open tab; the harvest of the debt) | `safra` | `harvest_id` |
| Período (history) | "Período: Todo o período" | the presets of 6.2 plus "Todo o período"; default Todo o período (the history is short and a charge from last month must not hide); on the date of the action | `periodo`, `de`, `ate` | `from`, `to` |
| Ação (history) | "Ação: Todas" | Todas; Cobrada; Não cobrado; Quitada com grão (a delivery or "Abater" only); Coberta (any other entry that covered the debt) | `acao` | `action` (`charged`, `waived`, `paid_with_grain`, `covered`) |

A change goes back to page 1; "Limpar filtros" puts the defaults back. Each tab keeps its own filters in the URL.

## Columns, open debts

| Column | Content | Alignment | API field (proposed) |
|---|---|---|---|
| Dono | the partner's name, as a link to `/parceiros/{id}` (`partner:read`; plain text otherwise); "Parceiro removido" when `owner_name` is `null`; the badge **Sócio** (`outline` neutral, `UserRound`) after the name when he is a sócio | left | `owner_id`, `owner_name`, `owner_is_shareholder` |
| Produto · Safra | the product and the harvest, "Sem safra" when none | left | `product_name`, `harvest_name` |
| Deve | `Quantity` in the product's unit (sc for grain), the kilos under it for grain. The number carries no minus: the column header says the direction (a debt is "o que ele deve"; the minus is on Saldos) | right, `tabular-nums` | `open_quantity` |
| Situação | badge **Em aberto** (`warning`, `TriangleAlert`). A debt partly charged or waived stays "Em aberto" for what is left; the history shows the parts | left | `status` |
| (Ações) | see "Row actions" | right | — |

## Columns, history

| Column | Content | Alignment | API field (proposed) |
|---|---|---|---|
| Quando | `DateTime` of the decision; under it "por {nome}"; **"por Ex-membro"** whenever `user_name` is `null` and the line is not an automatic delivery (24 (a), decided 2026-12-16); an automatic delivery (`source: delivery`) has no "por" line | left | `occurred_at`, `user_name` |
| Dono | as above | left | `owner_name` |
| Produto · Safra | as above | left | `product_name`, `harvest_name` |
| Ação | the badge (below, **by `source`**); under it the detail in `text-muted-foreground`: Cobrada "R$ 60,00 / sc · conta a receber" (the second half is a link to `/financeiro/contas-a-receber/{title_id}` with `title:read`; price, value and title come only for the owner or `title:read`, else the line is just "Cobrada"); Não cobrado “{motivo}” (2 lines, full text in a `Tooltip`) and "lousa R$ 62,00 / sc" when there was one; Quitada com grão by an offset "de {safra} para {safra}", by a delivery "entrega no ticket {código}" (a link with `ticket:read`); the covered kinds as in the table below. An entry already reversed shows "Estornado por {nome} em {data}: {motivo}" under it | left | `action`, `source`, `price_per_sack`, `title_id`, `reason`, `reference_price_per_sack`, `ticket_id`, `ticket_code`, `reversed { at, by_name, reason }` |
| Quantidade | `Quantity` in **the product's own unit** (sc only for grain), kilos under it for grain | right, `tabular-nums` | `quantity`, the unit field |
| Valor | Cobrada: `Money`, the receivable. Não cobrado: `Money` of the reference value (quantity × the lousa of the day) prefixed "ref." with the hidden text "valor de referência, não lançado"; "—" when there was no lousa that day. Quitada com grão: "—" | right, `tabular-nums` | `value`, `reference_value` |
| (Ações) | "Estornar" (see below) | right | — |

A waived entry is also written the way #140 writes every waiver, in the detail and in the Auditoria view: **"Não cobrado: {x} sc · {motivo} · {quem}, {data}"** (`waive-charges.md` AC-1). On the history row the pieces are in separate cells; the same sentence is the row's hidden description.

### Badges (6.9, `patterns-badges.md`)

| Word | Variant | Icon | Meaning |
|---|---|---|---|
| Em aberto | `warning` | `TriangleAlert` | grain owed, no decision yet |
| Cobrada | `info` | `Receipt` | sold to the partner; a receivable exists (it may or may not be paid: that is finance's) |
| Não cobrado | `outline` neutral | `Ban` | given up; the company's loss. "Não cobrado" is the record and status name, "Não cobrar" the action (the user's rule 1, 2026-12-15). The shared sentence "Não cobrado: …" follows #140 |
| Quitada com grão | `success` | `CheckCircle2` | covered **by grain**: a delivery (a ticket) in the debt's harvest (`source: delivery`) or "Abater" (the `offset` action). Nothing else is called this |
| Coberta por outro parceiro | `outline` neutral | `ArrowLeftRight` | a correction from another partner's balance (`source: correction_from_partner`; `action: covered`) |
| Coberta por lançamento manual | `outline` neutral | `PencilLine` | a manual entry, an increase adjustment, or a correction from the company's own stock (`source: manual`; for example the opening quantity of a sócio). Proposed text; it is **never** shown as a payment |
| Vendida ao parceiro | `outline` neutral | `Receipt` | a sale transfer made by hand through the movement form (`source: sale`) |

**The label follows the source, never a free choice** (ADR R2.3): the history derives it from the movement. Only `delivery` and the offset count as "Quitada com grão", and the filter "Quitada com grão" returns only them; the other three are "Coberta" (filter `covered`). These entries come from the lines that covered a negative balance and begin at the release (older deliveries are not listed: the empty history says so). They have no "Estornar": the movement is undone where it was made (the ticket, the movement). A reversal is never listed as a payment.

The status "Perdoada" of the feature spec is shown as **Não cobrado**, so the same word is on the button, the badge, and the reports (#140); see Q-D2.

## Row actions

The menu button is named "Ações da dívida de {dono}, {produto}, {safra}".

| Item | Visible when | What it does |
|---|---|---|
| Cobrar (inline button, `outline`) | the row's `actions.charge` is true (grain, not a residue product, not a sócio, **the caller is the company's owner**: until R2 a member with `movement:create` never sees it) | opens the dialog "Cobrar" (two steps) |
| "Cobrar" replaced by a text, for a **residue product** (quirera; `is_residue`) | always, whoever the caller is | the inline cell reads "Cobrada em grão" in `text-muted-foreground` with the hidden text "A quirera é cobrada em grão, nunca em dinheiro." (the API's text, also a `Tooltip`); only "Abater" and "Não cobrar" remain |
| Ver na conta do sócio (inline `outline` button, replaces "Cobrar") | the owner is a sócio; the permission and the route are #128's (see Q-D3) | goes to the sócio's position in #128; until #128 is posted it shows the debt at a reference price and posts nothing (AC-15). The tooltip: "A dívida de sócio é cobrada pela conta do sócio." |
| Abater com o saldo de outra safra | owner or `movement:create` | opens the dialog "Abater" |
| Não cobrar | the company's owner only; hidden for everyone else (AC-12); `text-destructive`, after a `Separator` | opens the dialog "Não cobrar" |
| Ver saldo, Ver movimentos | with the permission each needs | goes to the list, filtered |

Without any action permission the row has only the links; the page works read-only (`stock_balance:read`).

## Estorno (history)

- **Cobrada:** **no "Estornar" until R2** (option B, user 2026-12-16). The line is drawn with no button and no menu. If an out-of-date screen or a hand-made request reaches the API and it answers 422 `grain_debt_charge_reversal_unavailable`, the text is **"Estornar a cobrança ainda não está disponível."** (approved) in an `Alert` `destructive` or a toast, whichever surface made the call. The earlier design (confirmation "Estornar a cobrança de {x} sc de {produto}?", receivable "Estornado") returns with R2 and is not specified now. This is why the review step of "Cobrar" warns that the charge cannot be undone.
- **Não cobrado:** "Estornar" for the **owner only** (AC-13); a `Dialog` (it has a field) titled "Estornar o Não cobrado de {x} sc?" with the field **Motivo do estorno** (`Textarea`, required, 10 to 200 characters: **"Escreva o motivo do estorno (pelo menos 10 caracteres)."**); call `POST /grain-debts/waivers/{action_id}/reverse` `{ reason }` (details in `grain-debt-actions.md`); the body: "A dívida de {dono} volta a ficar em aberto por {x} sc e o estoque da companhia recebe essas sacas de volta. O Não cobrado e este estorno ficam no histórico." Confirm "Estornar" (`destructive`). Success toast "Não cobrado estornado." The reason and the date go to the audit as personal fields.
- **Quitada com grão by "Abater" (the offset action):** "Estornar" (owner or `movement:create`): `ConfirmDialog` `simple`, title "Estornar o abatimento de {x} sc?", body "As {x} sc voltam para {safra de origem} e a dívida em {safra da dívida} volta a ficar em aberto." Call `POST /movements/{id}/reverse` (the ADR makes an offset's `Correction` reversible; Q-D6 answered). The assistant never reverses these (403).
- A line already reversed shows the badge **Estornado** (`secondary`, `Undo2`) in place of the button, and the original keeps its badge.
- The covered lines (delivery, other partner, manual, sale) have no "Estornar" here (see Badges).
- Empty-history note: "O histórico das entregas que cobriram dívidas começa na data da liberação desta tela." (approved 2026-12-16) is drawn under the table in `text-muted-foreground`.

## Actions

| Action | What it does | Call (ADR 0046 and its route fragment; `schema.ts` is final) |
|---|---|---|
| Open the list; tab; filter; page | changes the URL, then the query | `GET /grain-debts?product_id=&owner_id=&harvest_id=&page=&per_page=` (only open debts: there is **no `status` parameter**; `per_page` up to 100) → `{ data, meta }`, each row with `open_quantity`, `owner_is_shareholder`, `is_residue`, `actions: { charge, offset, waive }`; `GET /grain-debts/summary` for "Por produto" (`open_quantity`, `system_total_quantity`); `GET /grain-debts/history?action=&from=&to=&product_id=&owner_id=` with `action` = `charged`, `waived`, `paid_with_grain` or `covered` and `source` on each entry |
| Cobrar (owner), Não cobrar (owner), Abater | the three dialogs | `grain-debt-actions.md` |
| Estornar (Não cobrado, Quitada com grão by "Abater"; never "Cobrada") | the confirmations above | reverses the transfer of the line |

A debt has no id of its own: it is the balance `owner × product × harvest`, so the calls carry the three ids and the `expected_open_quantity` the row showed. After any success the list, the summary, and the shell's negative-balance counts are fetched again.

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header; skeleton of the summary (2 rows); the tabs without counts; 8 skeleton rows (5 list items on a phone) |
| Loading, again | rows at `opacity-60`, `aria-busy` |
| Empty, open (none at all) | `Empty`, icon `CircleCheck`, title "Nenhuma dívida de grão em aberto", text "Nenhum parceiro está devendo grão agora. Quando um saldo ficar abaixo de zero, ele aparece aqui.", button "Ver o histórico" (`outline`) |
| Empty, open, filtered | `SearchX`, "Nada encontrado", "Nenhuma dívida corresponde aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.", "Limpar filtros" |
| Empty, history | `History`, "Nenhuma decisão registrada", "Quando uma dívida for cobrada, não cobrada ou abatida, ela aparece aqui." |
| Error | `Alert` destructive with the API's message and "Tentar de novo"; the summary and the list fail alone (the summary's failure draws one line "Não foi possível ver os totais." with "Tentar de novo" and the list works) |
| No permission | `ForbiddenState` |
| An action refused | the dialog's own states (`grain-debt-actions.md`) |
| Success | the toasts of each dialog and estorno; the list is read again; focus as below |
| Wording for people who are not the owner | "dono da companhia" and "Estoque da companhia" are the words; a text a non-owner can read never says "Reabra…" (nothing tells them to reopen anything) |

## Responsive

360 px as in the layout; the summary and the items are blocks. From 768 px the table shows all columns; between 768 and 1023 px "Produto · Safra" goes under the owner's name in the first column. The inline "Cobrar" is `h-11` below 768 px, `h-9` above. The history's "Valor" and "Quantidade" merge into one column "Quantidade e valor" between 768 and 1023 px (quantity on top).

## Accessibility

- `h1` "Dívidas de grão" (`<title>` "Dívidas de grão · {APP_NAME}"); tables with the captions "Total por produto", "Dívidas de grão em aberto", "Histórico das dívidas de grão".
- The negative total is "−" (U+2212), an icon with the hidden text "negativo", and the `Alert` sentence: never color alone. The "Deve" cell has the hidden prefix "deve ".
- The tabs: `role="tablist"`; each name includes the count ("Em aberto, 3").
- The buttons are named by the verb and the debt: "Cobrar: P1, Milho, Milho 2025/26". The menu as above.
- After a decision that makes the row leave the list, a polite status says what happened and what is left: **"Dívida de {dono} cobrada. Restam {n} dívidas em aberto."** or, for one left, **"Resta 1 dívida em aberto."** (approved); when none is left, **"Nenhuma dívida em aberto."** (approved 2026-12-16); after a partial charge, where the row stays, **"Dívida de {dono} cobrada em parte. Ficam {x} sc em aberto." (sc for grain; the product's own unit otherwise)** (approved 2026-12-16). Focus goes to the next row's first action, else to the tab, else to the page heading. (The sentence "Resta 1 dívida em aberto." replaces the plural one when n is 1.)
- Targets 44 px on phones; the Estorno dialog returns focus to the history row's button, or to the tab when the row is gone.

## Acceptance criteria covered

`inventory-reality.md`: AC-6 (the list, the totals per product, the history), AC-7 (the negative total warning), AC-8 to AC-10 (through the dialog), AC-12, AC-13 (hidden for non-owners, the history line, the estorno), AC-14 (the history line "Quitada com grão"), AC-15 (the sócio row). `waive-charges.md`: AC-19, AC-20, AC-26 (the history of waivers; the period report of #140 AC-26 is this tab filtered by "Não cobrado", plus an export: Q-D5).

## Questions

- **Answered by ADR 0046 (D11):** Q-D1 (every product is listed; `actions` per row), Q-D4 (reason 10 to 200; the PO still aligns AC-12, R2-Q2), Q-D5 (the history tab with `action=waived`; export later), Q-D6 (the offset by `POST /movements/{id}/reverse`; the waiver by its own route). Q-D3 stands: the button stays disabled until #128's route exists.
- **Q-D2.** Name of the waived status: the feature says "Perdoada", #140 says "Não cobrado". **Answered (user rule 1, 2026-12-15):** "Não cobrado" on the badge and in the shared sentence "Não cobrado: …"; "Não cobrar" is the action.
- **Q-D3.** The route and permission of the sócio's position (#128) for the link "Ver na conta do sócio". Until it exists the row shows the button disabled with "Disponível com a conta do sócio." **Recommended:** disabled until #128's screen is built.
- **Q-D4.** The reason's length: #127 AC-12 says 500, #140 (ADR N-3) says 200. This spec uses 200 with a counter "{n}/200" (K-4 of #140: the PO aligns).
- **Q-D5.** The period report "Dívidas de grão perdoadas" of #140 AC-26 (totals per product, reference values): the history tab filtered by "Não cobrado" with the totals under the table would serve; a print or CSV is not designed. **Recommended:** the tab now, an export later.
- **Q-D6.** What undoes "Quitada com grão" (a `Correction` back)? The estorno is designed as a confirmation; the Architect says whether the API reverses the transfer or registers the opposite one.
