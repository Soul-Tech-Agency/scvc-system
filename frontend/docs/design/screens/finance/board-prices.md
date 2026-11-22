# Lousa (board prices)

## Purpose, users, route

- **Purpose:** the price the company posts for each grain, per saca, from a moment on. It can change several times a day; each change is a new entry, never edited. Purchases "pela lousa" and sales to producers use the entry in effect at their moment and keep it.
- **Users:** the owner or the trader who posts prices (several times a day on busy days, often on the phone); the clerk reads it to close purchases; the scale operator glances at it on a tablet.
- **Route:** `/financeiro/lousa`. Assumed, A2. Menu: Financeiro > Lousa, owner or `board_price:read`. Both company kinds.
- **API:** `GET /board-prices?page&per_page&product_id&from&to&in_effect_at` (`from`/`to` on `effective_at`, date-time `[from, to)`; `in_effect_at`: for each product, only the entry in effect then; ordered `effective_at` desc), `POST /board-prices` (`product_id`, `price_per_sack`, `effective_at`? default now, not in the future), `GET /board-prices/{id}`, `DELETE /board-prices/{id}` (only an entry never used: `board_price_in_use`; a hard delete).
- `BoardPriceData`: `id`, `product_id`, `effective_at`, `price_per_sack`, `created_at`.

## Layout

```
Lousa                                                        [+ Novo preço]
Preços em vigor agora                                  atualizado 21/11/2026 14:05
+----------------------------------------------------------------------+
| Milho        R$ 59,00/sc     desde hoje 08:00      [Novo preço]      |
| Soja         R$ 121,50/sc    desde hoje 14:00      [Novo preço]      |
| Trigo        Sem lousa       –                     [Definir preço]   |
+----------------------------------------------------------------------+

Histórico
+----------------------------------------------------------------------+
| [Produto v] [De 21/11/2026] [Até 21/11/2026] [Limpar filtros]        |
+----------------------------------------------------------------------+
| Desde               Produto   Preço (R$/sc)   Variação      [..]     |
| 21/11/2026 14:00    Soja      121,50          +1,50                  |
| 21/11/2026 08:00    Soja      120,00          -0,50                  |
| 21/11/2026 08:00    Milho     59,00           0,00                   |
+----------------------------------------------------------------------+
```

- **Preços em vigor agora:** `GET /board-prices?in_effect_at={now}&per_page=100`, one card row per grain product (all products with `category=grain`, so a product without an entry shows "Sem lousa" and "Definir preço"). Price `text-xl` `tabular-nums`; "desde {hoje HH:mm | dd/MM/yyyy HH:mm}". Refetches every 60 s while the page is visible (prices change during the day) and on focus; "atualizado {hora}" shows the last fetch.
- **Histórico:** the paginated list. Columns: Desde (`effective_at`, `dd/MM/yyyy HH:mm`), Produto, Preço (R$/sc), Variação (difference to the previous entry of the same product, when it is on the same page; `–` otherwise; sign as text, no colors for up/down per 2.2), row actions.
- **Filters** (URL): `product_id` (grain products), period `from`/`to` (`PeriodFilter` date-time mode; default **Hoje**, chip).
- **Row actions:** "Excluir" (`board_price:delete`, destructive): `ConfirmDialog` level 1 (a hard delete, but only of an entry nothing used, so no typed confirmation), with the text "Excluir o preço de {produto} de {data hora}?" / "Só é possível excluir um preço que nenhuma compra ou venda usou. Esta ação não pode ser desfeita." / "Cancelar", "Excluir". Toast "Preço excluído."
- **`base`:** the in-effect block as a list of cards (product, price `text-xl`, since); history as cards.
- **`md`:** both blocks full width; tablet-friendly 48 px rows.

## New price (`ResponsiveDialog`, 24rem)

```
Novo preço na lousa
Produto        [ Soja                      v]     Em vigor agora: R$ 120,00/sc
Preço por saca [ R$ 121,50 ]/sc                    +R$ 1,50 (1,25%)
A partir de    (o) Agora   ( ) Outro momento [21/11/2026] [14:00]
                                    [Cancelar]  [Publicar preço]
```

| Label | Component | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Produto | `Select` of grain products | yes | the row's product (from "Novo preço" in a row) or none | "Escolha o produto." | `product_id` |
| Preço por saca | `MoneyInput` "/sc" | yes | empty | "Informe um preço maior que zero." | `price_per_sack` |
| A partir de | `RadioGroup` Agora / Outro momento (`DateInput` + time) | yes | Agora (field omitted) | "O momento não pode ser futuro." | `effective_at` |

- Shows the price in effect now and the difference live (informative).
- "Outro momento" in the past: help "Compras e vendas já registradas não mudam: elas guardam o preço que usaram. Vendas a produtores esperando lousa nesse momento recebem este preço." (module doc: a new entry prices the sales waiting for a lousa in effect at their moment).
- Primary "Publicar preço". 201: toast "Preço publicado.", the in-effect block and history refetch.
- Keyboard: from the page, `n` opens the dialog; Enter publishes.

## Error mapping

| Status / code | Placement |
|---|---|
| 422 `invalid` + `field` (`product_id`, `price_per_sack`, `effective_at`) | under the field |
| 422 `product_not_grain` | under Produto |
| 422 `board_price_in_use` (remove) | toast with the message; the confirm dialog closes |
| 409 `conflict` (an entry with the same moment, or a sale waiting arrived at the same time: board question 32) | `Alert` in the dialog: message + "Tentar de novo" |
| 404 | toast |
| 403 | toast / no-permission |

## States

| State | Text |
|---|---|
| Loading | in-effect block: 3 card skeletons; history: table skeleton |
| No grain product | `Empty` icon `Wheat`, "Nenhum produto de grãos", "Cadastre um produto da categoria Grãos para publicar a lousa.", "Cadastrar produto" (`product:create`) |
| Never had a price | in-effect rows "Sem lousa"; history `Empty`: "Nenhum preço publicado ainda", "Publique o preço do dia para comprar pela lousa.", "Novo preço" (`board_price:create`) |
| History empty today | "Nenhum preço publicado hoje" / "Ver todos os períodos" |
| Error | `ErrorState` per block (one can fail while the other shows) |
| No permission | "Você não tem acesso a esta tela" |

## Responsive and accessibility

- 360 px: in-effect cards first (the reason to open the page on the phone), history below; "Novo preço" as a fixed bottom button.
- The in-effect block is a `<section aria-labelledby>` "Preços em vigor agora"; the auto refresh doesn't move focus and announces nothing (prices are not announced every minute; the "atualizado" time is plain text).
- Variation sign as text (`sr-only` "subiu", "caiu").

## Acceptance criteria covered

No feature spec. Follows `crates/finance/CLAUDE.md` BoardPrice: grain only; price > 0; from now by default, never in the future; a new price is a new entry, never edited; one history per product (not per harvest); in-effect lookup; remove only entries never used.

## Questions

Board questions 31 and 32 (races with purchases and sales).
