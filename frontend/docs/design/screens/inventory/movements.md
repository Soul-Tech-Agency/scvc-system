# Movements (movimentos)

## Purpose, users, route

- **Purpose:** the stock ledger: every entry, exit, transfer, adjustment, loss, and estorno of the active company, with what it changed. Movements are never edited or deleted; a mistake is fixed with a new movement or an estorno.
- **Users:** the office clerk and the owner (look up, register, estornar); the farm manager on the phone (registers exits and losses used in a harvest, see `movement-form.md`); the scale operator reads.
- **Route:** `/estoque/movimentos` (assumed, A2). Detail in a `Sheet` (`?movimento=<id>`). Register: `/estoque/movimentos/novo` (`movement-form.md`). Menu: Estoque > Movimentos, owner or `movement:read`. Both company kinds.
- **API:** `GET /movements?page&per_page&product_id&owner_id&harvest_id&kind&used_in_harvest_id&origin&origin_id&from&to`, `GET /movements/{id}`, `POST /movements/{id}/reverse`.
- `MovementData`: `id`, `company_id`, `kind`, `origin`, `origin_id`, `transfer_purpose`, `reason`, `counterparty_id`, `used_in_harvest_id`, `occurred_at`, `created_at`, `lines[]` (`line`, `company_id`, `product_id`, `owner_id`, `harvest_id`, `quantity` signed, `cost` signed, cents).
- The API sends ids only. Product, harvest, and partner names are resolved with the shared `useEntityNames` hook (design system 14.1); while they load the cell shows a `Skeleton`, never the id.

## Labels (`lib/inventory-labels.ts`)

| Value | Label | Badge variant | Icon |
|---|---|---|---|
| kind `entry` | Entrada | outline | `ArrowDownToLine` |
| kind `exit` | Saída | outline | `ArrowUpFromLine` |
| kind `transfer` | Transferência | outline | `ArrowLeftRight` |
| kind `adjustment` | Ajuste | outline | `SlidersHorizontal` |
| kind `loss` | Perda | outline | `TriangleAlert` |
| kind `reversal` | Estorno | muted | `Undo2` |
| purpose `purchase` / `sale` / `correction` | Compra / Venda / Correção | shown after the kind: "Transferência · Venda" | none |
| origin `manual` | Manual | text | none |
| origin `ticket` | Ticket (link to `/balanca/tickets?ticket=<origin_id>` when the company is a Cerealista and the user has `ticket:read`; plain text otherwise) | text | `Scale` |
| origin `purchase` | Compra (link to `/financeiro/compras?compra=<origin_id>` once wave 2 ships; plain text before) | text | `ShoppingCart` |
| origin `input_purchase` | Compra de insumo (link to `/financeiro/compras-de-insumo?compra=<origin_id>`, same rule) | text | `PackagePlus` |
| origin `reversal` | Estorno de (link to the reversed movement: `?movimento=<origin_id>`) | text | `Undo2` |
| owner `null` | Estoque próprio | text | none |
| harvest `null` on grain | Sem safra | text | none |
| harvest `null` on other products | – (not applicable) | | |

Kinds are outline badges with icon + text; they are a classification, not a status, so they carry no status color.

## Layout

```
Movimentos                                         [+ Registrar movimento]
+---------------------------------------------------------------------------+
| [Produto v] [Dono v] [Safra v] [Tipo v] [Origem v] [De 01/11] [Até 21/11] [Limpar] |
| Filtro: Este mês (x)                                                      |
+---------------------------------------------------------------------------+
| Data              Tipo                 Produto     Dono            Safra        Quantidade      Origem      [..]|
| 21/11/2026 14:05  Saída                Diesel S10  Estoque próprio –          -1.200 L        Manual          |
|                                                    usado em Soja 2025/26                                      |
| 20/11/2026 09:12  Entrada              Soja        João da Silva   Soja 25/26   +32.400 kg      Ticket          |
|                                                                                 540,00 sc                     |
| 19/11/2026 17:40  Transferência·Venda  Soja        Estoque próprio Soja 25/26   -10.000 kg      Manual          |
|                                         →          Coop. Vale      Soja 25/26   +10.000 kg                      |
+---------------------------------------------------------------------------+
| 1-20 de 312                       [20 v] por página       [<] 1 2 3 ... [>] |
+---------------------------------------------------------------------------+
```

- **Columns:** Data (`dd/MM/yyyy HH:mm` of `occurred_at`; the cell is the link that opens the detail), Tipo (kind badge, plus " · {purpose}" for a transfer), Produto, Dono, Safra (grain only; `–` otherwise), Quantidade (signed, with unit, `.num`; grain shows sacas in a second muted line; the sign is the movement's, not the balance's: movements never show "saldo negativo", that lives in `balances.md`), Origem (label from the table), row actions.
- **Transfers** show both lines in the same row, the destination as a second line prefixed by `→` (with `sr-only` "para"). A line in another company shows "Outra empresa: {nome}" when the company is in the user's `GET /companies`, else "Outra empresa"; its product, owner, and harvest are not resolved (they belong to that company).
- **Exits and losses** with `used_in_harvest_id` show "usado em {safra}" as a muted second line under Dono.
- **Lines of another company only:** the list returns movements with a line in the active company; the row shows only the lines the user can resolve, as above.
- **Order:** the API's (most recent first).
- **Filters** (URL, names as the API):
  - `product_id`: `EntityCombobox` of products (remote search by name).
  - `owner_id`: `EntityCombobox` of partners with a first fixed option "Estoque próprio". **Gap:** the API has no value for "own stock only" in `owner_id` (empty means "any owner"); the option is hidden until the API offers it (Q23).
  - `harvest_id`: `EntityCombobox` of harvests (secondary line: crop and period). Shown when no product is chosen or the product is grain.
  - `used_in_harvest_id`: not a separate control: the harvest detail links here with it (`harvests.md`); when present in the URL it shows as a chip "Usado em {safra}" that can be cleared.
  - `kind`: `Select` Todos, Entrada, Saída, Transferência, Ajuste, Perda, Estorno.
  - `origin`: `Select` Todas, Manual, Ticket, Compra, Compra de insumo, Estorno. `origin_id` is only set by links from other screens (a ticket, a purchase) and shows as a chip "Do ticket {código}" / "Da compra".
  - Period `from`/`to`: two `DateInput`s "De" and "Até" plus presets (Hoje, 7 dias, Este mês, Mês passado). **Default: Este mês**, shown as a chip (5.1). Sent as `from = De 00:00 -03:00`, `to = (Até + 1 day) 00:00 -03:00` (the API's period is `[from, to)`). "Até" before "De": "A data final deve ser depois da inicial." and nothing is sent.
- **Row actions** (`DropdownMenu`, "Ações do movimento de {dd/MM/yyyy HH:mm}"): "Ver detalhes", "Estornar movimento" (only when reversible, see Estorno; owner or `movement:create`), "Ver saldo" (link to `/estoque/saldos?product_id=&owner_id=&harvest_id=` of the first line).
- **No totals:** a page mixes products and units; no total row. When a single product is filtered, a footer "Total da página: entradas {+q} · saídas {-q}" in its unit.
- **`base`:** cards: kind badge + date on the first line, product and signed quantity on the second (quantity `text-lg`), owner · harvest muted, chevron.
- **`md`:** Origem and Safra hidden below `lg`; Safra moves under Produto as a muted line.
- **Keyboard:** `n` goes to "Registrar movimento"; `/` is not used (no search in the API); `j`/`k`, Enter as in 5.1.

## Detail (`Sheet` right, 480 px; full width on `base`)

```
Saída                                        [Estornar movimento]
21/11/2026 14:05 · registrado em 21/11/2026 14:07
[Estornado] Estornado em 22/11/2026 08:00 → Ver estorno     (when reversed)

Linhas
  Diesel S10 · Estoque próprio            -1.200 L     -R$ 7.320,00
Comprador        –
Usado na safra   Soja 2025/26  (link to the harvest)
Motivo           –
Origem           Manual
Código           0193f2...a1  (copy)
```

- `<dl>` pairs. "Linhas": one row per line of the movement: product, owner, harvest (grain), signed quantity with unit (grain also in sacas), and the signed cost in R$ for products outside grain (`cost`; `–` for grain). A transfer shows "Sai de" (line 1) and "Entra em" (line 2).
- "Comprador" (`counterparty_id`, exits only), "Usado na safra" (exits and losses outside grain), "Motivo" (`reason`), "Objetivo" (transfers: Compra, Venda, Correção), "Origem" (label with link), "Registrado em" (`created_at`, shown only when it differs from `occurred_at` by more than a minute, so retroactive entries are visible).
- "Código" is the movement id in monospace with a copy button (5.7), for support.
- **Was it reversed?** The detail asks `GET /movements?origin=reversal&origin_id={id}&per_page=1`. When one exists: badge "Estornado" (muted, `Undo2`) under the title and the line "Estornado em {data} · Ver estorno" (opens that movement). A `reversal` movement shows "Estorno de: {tipo} de {data}" linking back.
- Links to the other modules' pages (ticket, purchase) appear only for routes that exist; until then the origin is plain text.

## Estorno (reverse)

Follows 5.6. Only movements the API can reverse show the action:

| Movement | "Estornar movimento" |
|---|---|
| `transfer` with purpose `sale` or `purchase`, not reversed | shown |
| `entry` with origin `input_purchase`, not reversed | shown, with the extra sentence below |
| a transfer `correction` | hidden; the detail says "Uma correção é desfeita com outra transferência de correção." with the link "Registrar correção" (opens the form as a transfer · Correção with the lines swapped) |
| a ticket's entry or exit (origin `ticket`) | hidden; the detail says "Movimentos de tickets são desfeitos na tela do ticket." with the link to the ticket when it exists |
| any other kind, or already reversed | hidden; the detail says "Este movimento já foi estornado." when reversed |

In the list, the reversed state is not known (the API doesn't say it per row, Q24): the row action is shown for the reversible kinds and a `movement_not_reversible` answer is handled as below.

Dialog (`ConfirmDialog`, level 1, destructive):

- Title: "Estornar este movimento?"
- Body: summary (kind · purpose, product, signed quantity with unit, owner, harvest, date), then "O saldo volta ao que era antes deste movimento. O estorno fica registrado no histórico e não pode ser desfeito." For an input purchase's entry, add: "Todas as entradas desta compra de insumo são estornadas juntas, e a compra é cancelada no financeiro." For a purchase or sale transfer, add: "A compra ou venda ligada a ele é cancelada no financeiro." (from the module doc: `finance` cancels it).
- For a grain movement (Compra or Venda transfer), when the reversal would take a balance below 0 (the company's own after a Compra whose grain it already sold; the producer's after a Venda whose grain he already took out), the dialog shows no extra confirmation and no block (the reversal is written, N6); the body adds a muted line, computed from `GET /stock-balances` of the lines: "O saldo de {dono} em {produto} / {safra} ficará negativo: {quantidade}." (**provisional**, same wording as the form's confirmation, with the full question left out because the dialog is already the confirmation).
- Buttons: "Cancelar" (focus) / "Estornar" (`destructive`).
- `POST /movements/{id}/reverse`. 200: toast "Movimento estornado.", the list and the open detail refetch, and balances queries are invalidated.

| Status / code | Placement |
|---|---|
| 422 `insufficient_stock` | `Alert` destructive inside the dialog with the API's text; the dialog stays open; the "Estornar" button is disabled; link "Ver saldo". Since #32 it happens only when the reversed line is of a product outside Grãos (e.g., an input purchase's entry whose items were already used); a grain reversal (a `Purchase` or `Sale` transfer) is always written, and the balance may go negative (AC-14) |
| 422 `movement_not_reversible` | dialog closes, toast with the message, the detail refetches (it was reversed by someone else or is not reversible) |
| 403 `forbidden` | toast with the message |
| 404 `not_found` | toast, list refetches |
| 409 `conflict` | toast with the message and "Recarregar" |

## States

| State | Text |
|---|---|
| Loading | table skeleton, 8 rows; cards on `base`; detail: `Skeleton` blocks |
| Empty, never had (no filters, no default period) | `Empty` icon `ArrowLeftRight`, "Nenhum movimento ainda", "Entradas, saídas e transferências aparecem aqui. Os tickets da balança e as compras também lançam movimentos.", button "Registrar movimento" (owner or `movement:create`) |
| Empty in the default period | "Nenhum movimento neste mês" / "Escolha outro período para ver movimentos anteriores." / "Ver todos os períodos" (clears the period) |
| Empty, filtered | "Nada encontrado" / "Nenhum resultado para os filtros escolhidos." / "Limpar filtros" |
| Error | `ErrorState`, "Tentar de novo" |
| No permission | "Você não tem acesso a esta tela" |
| Detail not found (`?movimento=` of another company or a typo) | inside the `Sheet`: "Não encontramos este movimento." and "Fechar" |
| Names that fail to load | the cell shows "Não encontrado" muted (the record was purged or removed); never the id |

## Responsive and accessibility

- 360 px: cards; filters in the "Filtros" bottom `Sheet` with a count badge; the detail `Sheet` is full screen; "Estornar movimento" is the last button of the detail, full width.
- 768 px (tablet, first class): table with Data, Tipo, Produto, Dono, Quantidade; 48 px rows; actions reachable without hover.
- Table caption "Movimentos do período {De} a {Até}". The signed quantity is read with its sign and unit in words (`sr-only` "menos 1.200 litros").
- The transfer's two lines are in one cell group with `aria-label` "Transferência de {origem} para {destino}".
- Kind badges are text + icon; the `→` arrow is `aria-hidden` with `sr-only` "para".

## Acceptance criteria covered

[negative-grain-balance](../../../../../docs/product/features/negative-grain-balance.md): AC-14 (grain reversals are written even when the balance goes negative; `insufficient_stock` on a reversal only outside grain), AC-9 (the confirmation lives in `movement-form.md`, not here).

Follows `crates/inventory/CLAUDE.md`: movements never edited or deleted; lines per kind; transfers between companies visible in both; reversal only of purchase/sale transfers and input purchase entries (all entries of the purchase together); a correction is undone by another correction; ticket movements are undone in `weighing`.

## Questions

Q19 (names by ids), Q23 (filter by own stock), Q24 (reversed state in the list), A1 (button visibility).
