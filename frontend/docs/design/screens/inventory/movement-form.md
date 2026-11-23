# Register a movement (registrar movimento)

## Purpose, users, route

- **Purpose:** register a manual entry, exit, transfer, adjustment, or loss. Purchases, input purchases, tickets, and estornos are not registered here (they come from their modules or from the estorno action).
- **Users:** the office clerk (desktop, keyboard, many a day: opening stock, transfers, corrections); the farm manager on the phone in the field (exits and losses of fuel, fertilizer, seeds used in a harvest). The form is designed at 360 px first.
- **Route:** `/estoque/movimentos/novo` (assumed, A2), a page (more than 8 fields across kinds, 5.4). Query parameters prefill it: `tipo` (`entry`, `exit`, `transfer`, `adjustment`, `loss`), `product_id`, `owner_id`, `harvest_id` (used by "Registrar movimento" from a balance row). Only for the owner or `movement:create`; without it, the no-permission state.
- **API:** `POST /movements` (`RegisterMovementBody`; every `quantity` positive, the server sets the signs). Helpers: `GET /products`, `GET /partners`, `GET /harvests?crop&date`, `GET /stock-balances?product_id&owner_id&harvest_id` (current balance), `GET /companies` (destination companies), and for a transfer between companies `GET /products`, `GET /partners`, `GET /harvests` **with the destination's `X-Company-Id`**.

## Layout

```
< Movimentos
Registrar movimento

Tipo
[ Entrada ] [ Saída ] [ Transferência ] [ Ajuste ] [ Perda ]     (RadioGroup as cards)

Produto           [ Diesel S10                         v ]
                  Combustíveis · Diesel S10 · Litro (L)
Dono              [ Estoque próprio                    v ]
Quantidade        [          1.200 ] L
                  Saldo atual: 3.000 L
Data e hora       [21/11/2026] [14:05]  [Agora]
Usado na safra (opcional) [ Soja 2025/26               v ]
> Mais detalhes (opcional)
    Comprador (opcional)   [                           v ]
    Observação (opcional)  [                             ]

                         [Cancelar]  [Registrar e adicionar outro]  [Registrar saída]
```

- `base`: one column; Tipo as a 2-column grid of 56 px cards (icon + label); the primary button in a fixed bottom bar ("Registrar saída"), with "Registrar e adicionar outro" as a secondary link above it.
- `lg`: two columns where fields are short (Quantidade | Data e hora; Dono | Safra); the transfer's "De" and "Para" groups side by side.
- Changing Tipo keeps Produto, Dono, Quantidade, Data and clears the fields the new kind doesn't take.
- The primary label follows the kind: "Registrar entrada", "Registrar saída", "Registrar transferência", "Registrar ajuste", "Registrar perda".

## Fields by kind

Legend: R required, O optional, – not shown.

| Field | Entrada | Saída | Transferência | Ajuste | Perda | API field |
|---|---|---|---|---|---|---|
| Produto | R | R | R | R | R | `product_id` |
| Dono | R (default Estoque próprio) | R | R ("De") | R | R | `owner_id` (`null` = Estoque próprio) |
| Safra (grain only) | O | O | O ("De") | O | O | `harvest_id` (`null` = Sem safra) |
| Quantidade | R | R | R | R | R | `quantity` |
| Direção | – | – | – | R | – | `direction` |
| Custo total | R outside grain | – | – | R outside grain, increase only | – | `cost` |
| Data e hora | R (default now) | R | R | R | R | `occurred_at` |
| Motivo | O | O | O | R | R | `reason` |
| Comprador | – | O | – | – | – | `counterparty_id` |
| Usado na safra (outside grain) | – | O | – | – | O | `used_in_harvest_id` |
| Para onde | – | – | R | – | – | (UI only) |
| Objetivo (same company) | – | – | R | – | – | `transfer_purpose` |
| Destino: empresa, produto, dono, safra | – | – | see Transfer | – | – | `destination` |

### Field details

| Label | Component | Default | Validation message (client) | Notes |
|---|---|---|---|---|
| Tipo | `RadioGroup` of cards with icon | `tipo` from the URL, else none (focus starts here) | "Escolha o tipo de movimento." | icons as in `movements.md` |
| Produto | `EntityCombobox` products (search by name; secondary line `Categoria · Tipo · Unidade`); footer "Cadastrar produto" opens `ProductFormDialog` (owner or `product:create`) | from URL | "Escolha o produto." | the product decides the unit of Quantidade and whether Safra / Custo / Usado na safra show |
| Dono | `EntityCombobox` partners with a first fixed item "Estoque próprio"; footer "Cadastrar parceiro" opens `PartnerFormDialog` | Estoque próprio | "Escolha o dono." | help: "De quem é o produto guardado." |
| Safra | `EntityCombobox` of harvests of the product's crop (`GET /harvests?crop=`) with a first fixed item "Sem safra" | suggested (below) | none | shown only for a `grain` product; help when suggested: "Sugerida pela data." |
| Quantidade | `QuantityInput` with the product's unit (kg, L, un); grain also shows the sacas live under it ("= 540,00 sc", `aria-live="polite"`) | empty | "Informe a quantidade." / "A quantidade deve ser maior que zero." | sent in grams, milliliters, or units; `inputmode="decimal"` (`numeric` for un); `text-lg` on `base` |
| Saldo atual | read-only line under Quantidade, from `GET /stock-balances` for the chosen product, owner, harvest | | | for kinds that take stock out (saída, transferência, perda, ajuste diminuir): when the typed quantity is greater, a warning (not a block): **outside grain** "A quantidade é maior que o saldo atual ({saldo}). O saldo de itens não pode ficar negativo." (the API refuses with `insufficient_stock`, and the primary button stays enabled so the API remains the authority); **grain** "A quantidade é maior que o saldo atual ({saldo}). O saldo ficará negativo." (the confirmation below follows on submit). A negative current balance shows in `text-destructive` with the sign. Without `stock_balance:read`, the line is hidden (and so is the early warning; the confirmation below is then always generic) |
| Direção | `RadioGroup` "Aumentar" / "Diminuir" | none | "Escolha se o ajuste aumenta ou diminui o saldo." | |
| Custo total | `MoneyInput` (R$), 0 accepted | empty | "Informe o custo total. Use 0 se não houver." | help: "Valor total desta quantidade. Entra no custo médio do produto." Not shown for grain (grain is valued in finance). Q25 |
| Data e hora | `DateInput` + time `Input` + "Agora" | now | "A data não pode ser futura." | sent with `-03:00`; help, when the date is before today: "Movimento com data passada." (no block) |
| Motivo | `Textarea`, 2 rows | empty | "Informe o motivo." (ajuste, perda) | label "Motivo" for ajuste and perda; "Observação (opcional)" inside "Mais detalhes" for the others; no counter (no limit in the docs) |
| Comprador | `EntityCombobox` partners (type Cliente first) | empty | none | label "Comprador (opcional)", help "Para quem foi vendido, quando a saída é uma venda." |
| Usado na safra | `EntityCombobox` all harvests (any crop), most recent first | the harvest containing today, if exactly one; else empty | none | shown only for a product outside grain; help "Em qual safra o item foi usado. Soma no custo da safra." |

### Harvest suggestion (grain)

The frontend suggests, the user can change (module doc, Harvests):

- **Entrada, ajuste aumentar, transferência "Para":** the harvest of the product's crop that contains the date (`GET /harvests?crop={crop}&date={yyyy-MM-dd}`); none: "Sem safra".
- **Saída, perda, ajuste diminuir, transferência "De":** the most recent harvest of the crop (latest `starts_on`) that started on or before the date and where the owner has a balance; else, since grain may go negative (#32), the most recent harvest that started on or before the date even without a balance (the same fallback as an outbound ticket, N4); "Sem safra" only when no harvest started by then. Decided (Q-N2): the suggestion stays as is; it does not prefer a harvest with enough balance.
- The suggestion re-runs when product, owner, or date change, unless the user picked a harvest by hand.

## Transfer

```
Para onde     (o) Nesta empresa   ( ) Outra empresa do mesmo dono

-- Nesta empresa --
Objetivo      (o) Venda      ( ) Correção
De            Dono [Estoque próprio v]   Safra [Soja 2025/26 v]
Para          Dono [Coop. Vale       v]   Safra [Soja 2025/26 v]  (locked for Venda)

-- Outra empresa --
Empresa de destino [Fazenda Boa Vista - filial v]
Produto no destino [Soja v]   (only products with the same category, type and unit)
Dono no destino    [Estoque próprio v]
Safra no destino   [Sem safra v]
```

| Field | Rule shown by the form (the API is the authority) | API |
|---|---|---|
| Objetivo: Venda | help "O estoque próprio vai para um parceiro, na mesma safra." "De" Dono is locked to Estoque próprio; "Para" Dono is a partner (required, "Escolha para quem foi vendido."); "Para" Safra is locked to the "De" Safra | `transfer_purpose: "sale"`, `destination.owner_id`, `destination.harvest_id` = origin's |
| Objetivo: Correção | help "Corrige um saldo lançado no dono ou na safra errada." "De" and "Para" free; they must differ in dono, safra, or both: "Escolha outro dono ou outra safra para o destino." | `transfer_purpose: "correction"` |
| Compra | not offered: grain purchases are registered in Financeiro > Compras (help under Objetivo: "Compras de grãos são registradas em Financeiro.", link when the route exists) | |
| Outra empresa | no Objetivo (the API takes none between companies). Help: "Só entre empresas do mesmo dono (mesmo CPF ou mesma raiz de CNPJ)." | `destination.company_id` |
| Empresa de destino | `Select` of the user's other companies (`GET /companies`), listing first those with the same document root (same CPF, or the same first 8 characters of the CNPJ) and the others disabled with "Outro dono"; required: "Escolha a empresa de destino." | |
| Produto no destino | `EntityCombobox` over the destination's products (`X-Company-Id` = destination), only those with the same category, subcategory, and unit as the origin product; empty list: "A empresa de destino não tem um produto igual. Cadastre-o lá primeiro." | `destination.product_id` |
| Dono, Safra no destino | same components as "De", reading the destination's partners and harvests | `destination.owner_id`, `destination.harvest_id` |

- If the user lacks access to the destination company's lists (403 on those reads), the destination fields show "Você não tem acesso aos cadastros dessa empresa." and the button stays disabled: the API also requires `movement:create` there.
- Transfers between companies are only for a user: integration keys never see this form.

## Actions

| Action | What it does |
|---|---|
| Registrar {tipo} (primary, Enter in single-line fields) | After client validation, for grain only, the negative-balance confirmation (below); then `POST /movements`. 201: toast "{Tipo} registrada." ("Entrada registrada.", "Saída registrada.", "Transferência registrada.", "Perda registrada.", "Ajuste registrado."), navigate to `/estoque/movimentos?movimento=<id>` with the period that contains it; balances queries invalidated. |
| Registrar e adicionar outro (secondary) | same call; stays on the page; keeps Tipo, Dono, Safra, Data, Usado na safra; clears Produto, Quantidade, Custo, Motivo; focus on Produto; toast as above. For the farm manager logging several items used in the same harvest. |
| Cancelar | back to the list; dirty-form guard (5.2). |

### Confirmation: the balance will go negative (grain, #32 AC-9)

- **When:** on "Registrar {tipo}", after the client validation passes, when the product is grain (category Grãos) and the kind takes grain out of a balance of the active company: Saída, Perda, Ajuste · Diminuir, and Transferência (the "De" balance, any purpose or between companies; the destination never matters). The form refetches `GET /stock-balances?product_id&owner_id&harvest_id` at that moment (no cache) and computes `saldo - quantidade` in grams (integer math). Only when the result is below 0 does the dialog open; otherwise the form submits directly. An already negative balance that this movement lowers further also asks.
- **Never for items** (any category outside Grãos, seeds included): they can't go negative, the early warning under Quantidade says so, and the API's `insufficient_stock` is the answer. Entrada, Ajuste · Aumentar and the destination side never ask.
- **Dialog** (`ConfirmDialog`, level 1, but **not** `destructive`: the primary button uses the default variant, because the user is making a choice, not deleting; icon `TriangleAlert` in `warning` color plus text):
  - Title: "O saldo vai ficar negativo"
  - Body (from the product spec, AC-9): "O saldo de {dono} em {produto} / {safra} ficará negativo: {quantidade}. Deseja continuar?" with {dono} = partner name or "Estoque próprio", {safra} = the harvest or "Sem safra", {quantidade} = the resulting balance with the minus sign in kg and sacas ("-12.000 kg (-200,00 sc)"). A muted second line: "Grão negativo é grão que o dono ainda deve. As próximas entradas diminuem esse saldo."
  - Buttons: "Cancelar" (default focus; back to the form with the values kept) / "Registrar {tipo}" (same label as the form button: "Registrar saída", "Registrar perda", "Registrar ajuste", "Registrar transferência"). Never "Sim"/"Não".
  - On confirm: `POST /movements` as usual, with no extra field (the API doesn't ask for a confirmation flag and never refuses grain for this reason).
- **"Registrar e adicionar outro"** goes through the same dialog.
- **Without `stock_balance:read`** (decided, Q-N1) the form cannot know the balance, so there is no early warning under Quantidade. On "Registrar {tipo}" (and "Registrar e adicionar outro"), for every grain decrease the confirmation covers (Saída, Perda, Ajuste · Diminuir, Transferência "De"), the dialog always opens, without checking the balance, with the same title "O saldo vai ficar negativo", the generic body "Este movimento pode deixar o saldo negativo. Deseja continuar?" (no owner, product, harvest, or quantity, and no muted second line), and the same buttons ("Cancelar" focused / "Registrar {tipo}"). No `GET /stock-balances` call is made. Items and the increasing kinds never ask.
- **Between the dialog and the answer** the balance can change by someone else's movement; it makes no difference to the API, so the registered movement is still written. The toast stays "Saída registrada.".
- The "Venda" transfer (optional sale to a producer, N7) is the same form as before; it also asks when the company's own stock goes negative. No text suggests it as the fix for a negative balance.

## Error mapping

| Status / code | Placement |
|---|---|
| 422 `invalid` + `field` (`product_id`, `owner_id`, `harvest_id`, `quantity`, `cost`, `direction`, `occurred_at`, `reason`, `counterparty_id`, `used_in_harvest_id`, `transfer_purpose`, `destination.company_id`, `destination.product_id`, `destination.owner_id`, `destination.harvest_id`) | under the field |
| 422 `insufficient_stock` | under Quantidade, with the current balance refetched and shown. Since #32 it happens only for a product outside Grãos (items, seeds included); a grain movement is never refused for lack of balance (the confirmation above replaced it). A grain transfer of purpose Compra is not registered here |
| 422 `companies_not_same_owner` | under Empresa de destino |
| 404 `not_found` (a product, partner, or harvest removed meanwhile) | top `Alert` with the message; the comboboxes refetch |
| 403 `forbidden` (no `movement:create` in the destination company) | top `Alert` with the message: the user must ask the destination's owner |
| 409 `conflict` | top `Alert` with "Tentar de novo" |

## States

| State | Text |
|---|---|
| Loading prefill (URL ids) | `Skeleton` in the prefilled fields only |
| Product list empty | inside the combobox: "Nenhum produto cadastrado." + "Cadastrar produto" |
| Harvest list empty (grain) | inside the combobox: "Nenhuma safra de {cultura}." + "Cadastrar safra" (link to `/estoque/safras?nova=1`, owner or `harvest:create`); "Sem safra" stays available |
| No permission | "Você não tem acesso a esta tela" |
| Offline | banner (6.4); the primary button disabled with "Sem conexão" tooltip; typed values kept |
| Submitting | button "Registrando..." with spinner, form read-only |

## Responsive and accessibility

- 360 px: one column, 48 px inputs, quantity `text-lg`, numeric keyboard, fixed bottom bar with the primary button (safe-area padding; `scroll-padding-bottom` so the bar never covers the focused field).
- Tipo cards are a `RadioGroup` with arrow keys; each card is a 56 px target with icon + text.
- The warning "A quantidade é maior que o saldo atual" is `aria-live="polite"`, not an error (`aria-invalid` stays false).
- The negative-balance confirmation is an `AlertDialog`: focus starts on "Cancelar", the body is the dialog's description (`aria-describedby`), the negative quantity is text with a minus sign (read "menos 12.000 quilos"), and closing returns focus to the primary button. It works by keyboard (Enter on the focused button, Esc cancels).
- The sacas equivalence is read once, after typing stops.
- Locked "Para" fields (Venda) are read-only text with the lock icon and "Definido pelo objetivo Venda." (`sr-only` "bloqueado").
- Errors: first invalid field focused; the form has more than 6 fields, so the top summary "Corrija os campos destacados." appears.

## Acceptance criteria covered

[negative-grain-balance](../../../../../docs/product/features/negative-grain-balance.md): AC-9 (confirmation for grain, N3/N9), AC-1 to AC-3 (the API writes grain movements below zero), AC-2 (`insufficient_stock` kept for items), AC-16 (the `Sale` transfer stays). US-5.

Follows `crates/inventory/CLAUDE.md`: lines per kind; signs set by the server; reason required for adjustment and loss; cost for a non-grain entry or adjustment increase; harvest only for grain; `used_in_harvest_id` only for exits and losses outside grain; counterparty only on exits; transfer purposes and their rows; between companies only with the same document root and permission in both; `occurred_at` not in the future; harvest suggestion by date.

## Questions

Q19 (names by ids), Q25 (is `cost` required on a non-grain entry or adjustment increase, or does missing mean 0?), A1.
