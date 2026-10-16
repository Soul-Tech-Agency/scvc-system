# Uma compra

**Route:** `/comercial/compras/{id}` · **Layout:** App · **Users:** the grain buyer and the office clerk (checks the price and the conta, defines a missing price, undoes a mistake), the owner or manager · **Permission to open:** owner or `purchase:read`; the actions need `purchase:update` (define the price) and `movement:create` (estornar) · **Company kinds:** farm and grain merchant

Rules: `backend/crates/finance/docs/purchases-sales-withdrawals.md` (Purchase, Purchase and Sale usecases), `backend/crates/finance/docs/board-price-and-settings.md` (BoardPrice), `backend/crates/finance/docs/contracts.md` (Contract), `backend/crates/finance/docs/integration.md` (Events), `backend/crates/finance/docs/stock-and-pricing.md` (Registering a purchase, Applying a movement step 2 and 5, Pricing, Titles), `backend/crates/inventory/docs/tickets-and-purchases.md` (Purchases), `backend/crates/inventory/docs/transfers-and-reversals.md` (Reversing a movement). Contract: `src/infra/http/purchase.rs` (`finance_purchase_get`, `finance_purchase_update`). Patterns: `design-system.md` 3.5 (Detail), 6.5, 6.7, 6.9 (finance), 6.13, 6.15 (operations that follow the stock), 7.1, 7.2, 8, 9.

## Purpose

Show one purchase completely and say, in one block at the top, where it stands: priced or waiting for a price, whether the stock already moved the grain, and what conta it made. A purchase is never edited after it is priced. What the page does:

- **Sem preço:** define the price (by the lousa or by a contract) so the conta a pagar is made.
- **Precificada:** show the price, the lousa entry it used, the conta, and the movement; offer the estorno if it was a mistake.
- **Waiting for the stock:** say so, and update by itself (6.13).
- **Cancelada** or **Desfeita:** say why and what to do.

It follows the anatomy of 6.15.

## Layout

Desktop, a purchase priced by a contract a fixar (the example of AC-4):

```
+------------------------------------------------------------------------------+
| Compras de grão / Compra de Soja                                             |
|                                                                              |
| Compra de Soja  [Precificada]                              [Mais ações v]    |
| Ana · 10/03/2026                                                             |
|                                                                              |
| +--------------------------------------------------------------------------+ |
| | (v) Precificada                                                          | |
| |     A compra está registrada: R$ 24.200,00 a pagar a Ana.                | |
| |     Aguardando o estoque: o grão ainda não passou para a companhia.      | |
| |     Ver a conta a pagar                                                  | |
| +--------------------------------------------------------------------------+ |
|                                                                              |
| A compra                                                                     |
|   Produtor     Ana                                                           |
|   Produto      Soja                                                          |
|   Safra        Soja 2025/26                                                  |
|   Quantidade   200,00 sc  (12.000 kg)                                        |
|   Data         10/03/2026                                                    |
|   Contrato     Contrato de compra · Ana (500,00 sc, a fixar)                 |
|                                                                              |
| Valores                                                                      |
| +--------------------------------------------------------------------------+ |
| | Quantidade    Preço             De onde vem o preço                  Valor | |
| | 200,00 sc     R$ 121,00 / sc    Lousa de R$ 120,00 (desde 08:00 de        | |
| |                                 10/03/2026) mais adicional do contrato     | |
| |                                 de R$ 1,00                    R$ 24.200,00 | |
| +--------------------------------------------------------------------------+ |
| A lousa muda ao longo do dia. Esta compra guarda a que usou: se uma lousa    |
| nova for lançada depois, o preço dela não muda.                              |
|                                                                              |
| No financeiro e no estoque                                                   |
|   Conta a pagar   Compra de Soja em 10/03/2026 · vence em 10/03/2026 [Em aberto] |
|   Movimento       Aguardando o estoque                                       |
|                                                                              |
| Como corrigir                                                                |
|   Se esta compra foi registrada por engano, você pode estornar. O estoque    |
|   volta ao que era e a conta a pagar é removida. Para mudar o preço ou a     |
|   quantidade, estorne e registre a compra de novo.   [ Estornar compra ]     |
|                                                                              |
| Ver o histórico desta compra                                                 |
+------------------------------------------------------------------------------+
```

`max-w-3xl`. When the movement exists, the "Movimento" line becomes the link "Ver o movimento", and the status block's waiting sentence goes away. A purchase with a fixed-price contract says "Preço do contrato" in "De onde vem o preço"; one by the lousa of the day says "Lousa de R$ 59,00 (desde 08:00 de 09/03/2026) mais adicional de R$ 2,00".

Phone (360 px): the status block comes first and is the largest thing on the page (`text-base`, buttons full width); the pairs stack; "Valores" is a block (quantity and price on a line, the origin below, the value last); "Estornar compra" is an `outline` button, full width, 44 px.

## Components

`PageHeader` with `Breadcrumb`, `Alert` (the status block, with `AlertTitle` as an `h2`), `Badge` (6.9), `LabeledValue` (`dl`), `Table`, `Quantity`, `Money`, `DateTime`, `Button`, `DropdownMenu`, `Dialog` (define the price), `ReverseMovementDialog` (`components/shared`), `OperationInvoices` (`components/shared`, the block "Notas fiscais"), `Skeleton`, `RequirePermission`.

## Header

| Part | Content |
|---|---|
| Breadcrumb | "Compras de grão / Compra de {produto}"; below 640 px a single link "Compras de grão" |
| Title | "Compra de {produto}" |
| Badge | the situation (6.9: Sem preço, Precificada, Cancelada, Desfeita) |
| Description | "{produtor} · {data}" |
| Button "Definir preço" | `default`; owner or `purchase:update`; only while Sem preço; **below 768 px only** (`md:hidden`). From 768 px the one primary button is the status block's "Definir preço", next to the words that explain it, so a desktop page never has two (6.15) |
| Menu "Mais ações" | "Ver o movimento" (owner or `movement:read`; when it exists); "Ver conta a pagar" (owner or `title:read`; when it exists); "Ver histórico" (owner or `change_record:read`); a `Separator`; "Estornar compra" (owner or `movement:create`, `text-destructive`; only when the purchase has a movement and is Precificada or Sem preço) |

## The status block

One block, always first. Its title is the situation's word, with the hidden prefix "Situação: ". The variant follows 6.15.

| Situation | Sentence | Buttons |
|---|---|---|
| Sem preço | "A compra ainda não tem preço, então não gerou conta a pagar." then "O que falta:" and the list "O preço: pela lousa do dia ou por um contrato." | "Definir preço" (`default`) |
| Precificada | "A compra está registrada: {valor} a pagar a {produtor}." and the link "Ver a conta a pagar" (with `title:read`) | none |
| Cancelada, with `rejection_code` | "O estoque recusou esta compra." + the cause (table below) | "Registrar compra" (`outline` link to `/comercial/compras/nova?produtor=…&produto=…&safra=…`, with `purchase:create`; a purchase that had no harvest sends `safra=sem`, which opens the form on "Sem safra") |
| Cancelada, without a cause, the grain never moved | "Esta compra foi cancelada e não gera conta a pagar." | none |
| Cancelada, the movement was undone | "O estoque desfez o movimento desta compra. A conta a pagar foi removida e o grão voltou ao saldo do produtor." | none |
| Desfeita | `warning`: "O estoque desfez o movimento desta compra, mas a conta a pagar já tinha baixa e foi mantida. Estorne as baixas da conta para fechá-la." and the link "Ver a conta a pagar" | none |

**Waiting for the stock** (6.13): while the purchase is Sem preço or Precificada and has no movement, the block adds the line "Aguardando o estoque: o grão ainda não passou para a companhia. Costuma levar poucos segundos." and the page asks for it every 3 seconds, up to 40 times, paused while the tab is hidden. When the movement appears, a polite status says "O estoque registrou a compra." (no second toast); when the stock refuses, the badge becomes Cancelada and the block turns into the refusal, as an `Alert` with `role="alert"` only if the person was on the page when it happened. After 2 minutes: "O estoque ainda não respondeu. Isso pode levar alguns minutos." and the `outline` `sm` button "Atualizar".

**Causes of a refusal** (`rejection_code`, Q37; the stock's own codes, all five handled the same way by finance, which cancels the purchase and keeps the code). The data export writes the same causes in words, so these texts are the product's one wording:

| Code | Text |
|---|---|
| `invalid` | "A quantidade da compra é inválida." |
| `insufficient_stock` | "O produtor não tinha mais essa quantidade no estoque." |
| `product_not_found` | "O produto não existe mais no estoque." |
| `owner_not_found` | "O produtor não existe mais no sistema." |
| `harvest_not_found` | "A safra não existe mais, ou não é a do produto." |
| any other | "O estoque recusou a compra." and, in `text-muted-foreground`, "Código: {código}" (the export writes it as one sentence: "O estoque recusou a compra. Código: {código}") |

`rejection_code` is only on a canceled or reverted purchase and is `null` otherwise; a Cancelada purchase with no code is the row "Cancelada, without a cause" of the status table.

## Content below the block

### A compra

| Label | Content | API field |
|---|---|---|
| Produtor | the name as a link to `/parceiros/{producer_id}` (with `partner:read`); "Produtor removido" when `producer_name` is `null` | `producer_id`, `producer_name` |
| Produto | the name as a link to `/estoque/produtos/{product_id}` (with `product:read`); "Produto removido" when `product_name` is `null` | `product_id`, `product_name` |
| Safra | the name as a link to `/estoque/safras/{harvest_id}` (with `harvest:read`), "Sem safra" (`harvest_id` is `null`), or "Safra removida" (`harvest_id` is set and `harvest_name` is `null`) | `harvest_id`, `harvest_name` |
| Quantidade | `Quantity` in sacas with the kilos beside it | `quantity` |
| Data | `purchased_on` | `purchased_on` |
| Contrato | "Contrato de compra · {produtor}" with the quantity and the price ("500,00 sc, a fixar"), as a link to `/comercial/contratos/{contract_id}` (with `contract:read`); absent without a contract (`contract_id` is `null`) | `contract_id`, `contract_partner_name`, `contract_quantity`, `contract_pricing` (`fixed`, `to_be_fixed`), `contract_price_per_sack`, `contract_premium`, `contract_payment_modality` |

### Valores

A table of one row (a purchase has one item), `text-base`, right-aligned numbers:

| Column | Content | API field |
|---|---|---|
| Quantidade | `Quantity` in sacas | `items[0].quantity` |
| Preço | `Money` with `per="sc"`; "—" while Sem preço | `items[0].price_per_sack` |
| De onde vem o preço | by origin: "Lousa de {preço da lousa} (desde {data e hora}) mais adicional de {adicional}" (a `spot_price`: `spot_price.board_price`, `spot_price.board_price_effective_at`, `spot_price.premium`) · "Lousa de {…} mais adicional do contrato de {adicional}" (a contract a fixar: `items[0].board_price`, `items[0].board_price_effective_at`, `contract_premium`) · "Preço do contrato" (`contract_pricing` is `fixed`) · "—" (no price) | `spot_price`, `items[0]`, `contract_*` |
| Valor | `Money` | `items[0].value` (and `value` of the purchase) |

Under it, when the price came from the lousa: "A lousa muda ao longo do dia. Esta compra guarda a que usou: se uma lousa nova for lançada depois, o preço dela não muda." (AC-5).

### No financeiro e no estoque

| Label | Content | API field |
|---|---|---|
| Conta a pagar | the description as a link to `/financeiro/contas-a-pagar/{title_id}`, "vence em {title_next_due_on}" (or "{title_installments_count} parcelas") and the situation badge (`title_status`, with the mark Vencida when `title_overdue`); "Ainda não há: ela nasce quando o preço for definido." while Sem preço; "Removida." when Cancelada | `title_id`, `title_description`, `title_amount`, `title_status`, `title_overdue`, `title_next_due_on`, `title_installments_count`, `title_has_settlements` (all `null` without a conta) |
| Movimento | "Ver o movimento" (a link to `/estoque/movimentos/{stock_movement_id}`, with `movement:read`); "Aguardando o estoque" while it does not exist | `stock_movement_id` |

### Notas fiscais

The block `OperationInvoices` (`components/shared`, specified in `screens/fiscal/issue-invoice-dialog.md`), for `operation="purchase"`: the notes the company received about this purchase (the producer's note, for example) and the button "Anexar nota" (owner or `invoice:create`), which opens `screens/fiscal/invoice-attach-form.md` with the purchase already set as the link. The producer issues the note of what he sells and not every purchase has one, so an empty block says only "Nenhuma nota anexada a esta compra." It is drawn for a member who is an owner or holds `invoice:read` or `invoice:create`.

### Como corrigir

| Situation | Text | Action |
|---|---|---|
| Sem preço | "Defina o preço para gerar a conta a pagar. Se a compra foi registrada por engano, estorne." | "Definir preço" (`outline`: the primary one is in the status block), "Estornar compra" (`outline`, `text-destructive`) |
| Precificada | "Se esta compra foi registrada por engano, você pode estornar. O estoque volta ao que era e a conta a pagar é removida. Para mudar o preço ou a quantidade, estorne e registre a compra de novo." | "Estornar compra" |
| Precificada, and the conta has a baixa | the text above and, in an `Alert` (warning): "A conta a pagar desta compra tem baixa. Estorne a baixa antes, para a conta sair junto: senão a compra fica como «Desfeita» e a conta é mantida." and the link "Ver a conta a pagar" | "Estornar compra" stays available |
| Cancelada | "Nada a corrigir: esta compra não vale. Registre outra, se for o caso." | "Registrar compra" (`outline` link, as in the status block) |
| Desfeita | "Estorne as baixas da conta a pagar." | "Ver a conta a pagar" |

## Dialog: Definir preço

```
+--------------------------------------------------------------+
| Definir o preço da compra de Soja                       [x]  |
| Marco · 100,00 sc · 08/03/2026                               |
|                                                              |
| (•) Pela lousa do dia      ( ) Por um contrato               |
| Lousa usada                                                  |
| [ R$ 120,00 · desde 08:00 de 08/03/2026                  v ] |
| Adicional por saca                                           |
| [ R$ 0,00 ] por saca                                         |
|                                                              |
| Preço: R$ 120,00 / sc · Valor: R$ 12.000,00                  |
| A conta a pagar vence em 08/03/2026. Para dividi-la em       |
| parcelas, edite a conta depois.                              |
|                                                              |
|                     [ Cancelar ] [ Definir preço ]           |
+--------------------------------------------------------------+
```

The fields are the price block of `purchase-form.md` ("Pela lousa do dia" or "Por um contrato", the lousa used, the adicional, the contract), for this purchase's producer, product, harvest, and date; the same messages, errors, and due-date lines. Two things differ in the dialog. "Lançar lousa", offered when no lousa is in effect (or when the API answers `board_price_missing`), is a **link** to `/comercial/lousa?produto={id}`, not a second dialog on top of this one; and a purchase without a harvest has "Por um contrato" disabled (contracts are of a harvest) and the dialog cannot choose a harvest, so its note reads "Contratos são de uma safra, e esta compra não tem safra." (Q107). The announcements are those of the form ("Campos da lousa mostrados", "Campos do contrato mostrados"). `sm:max-w-lg`. The API has no way to clear a price choice and a pending purchase has none to clear, so the dialog has no "Tirar a escolha atual" button (removed: it assumed a `PATCH` that sends the price as none, which the API does not take).

| Action | What it does | Call |
|---|---|---|
| Definir preço (submit; pending "Salvando…") | on 200 the dialog closes, toast "Preço definido.", the page asks for the purchase again and shows the new block (and the conta) | `PATCH /purchases/{id}` with **one** of `spot_price: { board_price_id, premium }` (both optional: the lousa in effect at the end of the purchase's date, and no adicional) or `contract: { contract_id, board_price_id }` (`board_price_id` only for a contract a fixar); both together is a 422 `invalid` on `contract`, neither changes nothing; any other field is a 400 (`finance_purchase_update`) |
| Cancelar, `X`, Esc | closes with no question | none |

Errors: `purchase_not_pending` ("Esta compra já tem preço ou foi cancelada.") as an `Alert` destructive inside the dialog with the button "Atualizar"; `board_price_missing`, `board_price_not_in_effect`, `contract_mismatch`, `contract_harvest_mismatch`, and `contract_closed` under their fields, as in the form; 409 `conflict` (the purchase or the contract changed at the same time) as an `Alert` with "Atualizar"; the rest as in section 9.

## Estornar compra

Opens the `ReverseMovementDialog` (kind "purchase") of `screens/inventory/movement.md`, on the purchase's movement, with its sentences about what the financeiro does. The dialog is the same one the movement's page uses. When the conta has a baixa the dialog adds the warning of "Como corrigir". On success the page reloads: the badge becomes Cancelada (or Desfeita), and focus goes to the status block's heading. Call: `POST /movements/{id}/reverse` (inventory, reverse movement).

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | loads the purchase with its item, the lousa entry, the contract, the conta, and the movement | `GET /purchases/{id}` (`finance_purchase_get`) |
| Definir preço | the dialog above | `PATCH /purchases/{id}` |
| Estornar compra | the dialog above | `POST /movements/{id}/reverse` |
| Atualizar (after the wait ran out) | asks the purchase again | `GET /purchases/{id}` |
| Ver o movimento; Ver a conta a pagar; Ver histórico | navigate | none |
| Anexar nota; ver as notas da compra | the block "Notas fiscais" | `GET /invoices?operation=purchase&operation_id={id}&direction=received`; the attach form (fiscal) |

## What the response carries

As built (flat names; Q34 and Q37 answered):

| Part | Fields |
|---|---|
| Purchase | `id`, `producer_id`, `producer_name`, `product_id`, `product_name`, `harvest_id`, `harvest_name` (both `null` for sem safra), `quantity`, `purchased_on`, `status`, `stock_movement_id` (`null` until the grain moved), `rejection_code` (when the stock refused), `value`, `created_at` |
| Price | `spot_price: { board_price_id, board_price, board_price_effective_at, premium }` or `null`; `contract_id`, `contract_kind`, `contract_partner_name`, `contract_quantity`, `contract_pricing`, `contract_price_per_sack`, `contract_premium`, `contract_payment_modality` (all `null` without a contract) |
| Item (one) | `items[0]`: `quantity`, `price_per_sack`, `board_price_id`, `board_price`, `board_price_effective_at`, `value` |
| Conta | `title_id`, `title_description`, `title_amount`, `title_status`, `title_overdue`, `title_next_due_on`, `title_installments_count`, `title_has_settlements` (all `null` without one) |

The product's category and unit are not in the response: a purchase is always of a grain, written in sacas and kilos.

## States and texts

| State | What the user sees |
|---|---|
| Loading | the breadcrumb and the title area at once; then the skeleton of the status block (a tall bar), of a `dl`, and of the table |
| Loaded | as in the layout |
| Waiting for the stock | the block with the waiting line and the live refetch above; after 2 minutes the line and "Atualizar" |
| Not found | `Not found` state (6.7): "Registro não encontrado", button "Voltar para compras" |
| Error loading | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| A name the member may not open | plain text instead of the link |
| Success | the toasts of the actions and the new state of the page |

## Responsive

360 px as above. Dialogs are full width with 16 px margins and stacked footers (6.4). The menu opens as a normal dropdown with items at least 44 px high.

## Accessibility

- `h1` "Compra de Soja" (`<title>` "Compra de Soja · {APP_NAME}"); the status block title and the sections are `h2`; the pairs are `dl`; the table has a hidden `caption` "Valores da compra".
- The situation is a word with an icon in the block and in the header; the block's variant color is a second signal. When the situation changes after a wait, a polite status says it ("Situação da compra: Precificada.").
- Disabled or absent actions keep their reason as visible text. Dialogs return focus to the button that opened them, or to the status block's heading when that button is gone.

## Acceptance criteria covered

From `docs/product/features/contract-payment-modalities.md`:

| AC | Where |
|---|---|
| AC-4 (a purchase of 200 sacas at the lousa of R$ 120,00 plus R$ 1,00 is R$ 121,00, R$ 24.200,00, keeping the 08:00 entry) | the "Valores" table and "De onde vem o preço" |
| AC-5 (a later lousa does not change the purchase) | the line under "Valores" |
| AC-8 (the producer must have the quantity) | the refusal cause `insufficient_stock` of a purchase the stock canceled |
| AC-11 (the due date) | "Conta a pagar … vence em" |

Derived from the finance rules: a purchase is priced when its item has a price and then generates its payable; `purchase update` only while Pending (`purchase_not_pending`); a purchase is undone by reversing its movement, and the conta is removed, or kept with the purchase marked Reverted when it has a baixa; a purchase is never removed.

## Open points

- `stock_movement_id` and `rejection_code` (Q37) and the flat names and the conta fields (Q34) are answered by the API as built. A conta kept by an undone purchase (Q38) is open in `design-system.md`, 14.2.
- The module's docs add the way to undo a paid purchase: estornar the baixa first, which the "Como corrigir" row already says.
