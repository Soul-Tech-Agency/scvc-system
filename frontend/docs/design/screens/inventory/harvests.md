# Harvests (safras)

## Purpose, users, route

- **Purpose:** the company's harvests, one crop each, with their period ("Soja 2025/26", 01/09/2025 to 30/04/2026). Grain stock is kept per harvest, and items used in the field (fuel, fertilizer, seeds) add to a harvest's cost.
- **Users:** the owner and the office clerk (register before the season, adjust dates); the farm manager reads costs; everyone picks harvests in other screens.
- **Routes:** list `/estoque/safras`; detail `/estoque/safras/[id]` (a page: it holds the costs table). Assumed, A2. Menu: Estoque > Safras, owner or `harvest:read`. Both company kinds.
- **API:** `GET /harvests?page&per_page&crop&date`, `POST /harvests`, `GET /harvests/{id}`, `PATCH /harvests/{id}` (`name`, `starts_on`, `ends_on`), `DELETE /harvests/{id}`, `GET /harvests/{id}/costs`. `POST /harvests/{id}/purge` exists and is **not offered** (Q22, same as products).
- `HarvestData`: `id`, `name`, `crop`, `starts_on`, `ends_on`, `created_at`, `deleted_at`. `HarvestCostsData`: `items[]` (`product_id`, `quantity`, `cost` cents) and `total` (cents).
- Crop labels: the `Crop` table of `backend/crates/inventory/docs/product-categories.md` (third column), in `lib/product-categories.ts` (shared with `products.md`).

## List

```
Safras                                                 [+ Cadastrar safra]
+-----------------------------------------------------------------------+
| [Cultura v] [Contém a data [dd/mm/aaaa]] [Limpar filtros]             |
+-----------------------------------------------------------------------+
| Nome             Cultura   Período                    Situação    [..]|
| Soja 2025/26     Soja      01/09/2025 a 30/04/2026    Em andamento    |
| Milho 2026       Milho     01/02/2026 a 31/08/2026    Em andamento    |
| Soja 2024/25     Soja      01/09/2024 a 30/04/2025    Encerrada       |
+-----------------------------------------------------------------------+
| 1-20 de 9                                                             |
+-----------------------------------------------------------------------+
```

- **Columns:** Nome (link to the detail), Cultura, Período (`dd/MM/yyyy a dd/MM/yyyy`), Situação (computed on the client from today in Brasília: "Futura" (`starts_on` after today), "Em andamento", "Encerrada" (`ends_on` before today); `StatusBadge`: outline `CalendarClock` / info `CalendarRange` / muted `CalendarCheck`; a display aid, not a stored state), row actions.
- **Order:** the API's (`starts_on` desc).
- **Filters** (URL): `crop` (`Combobox` of crops, searchable), `date` ("Contém a data", `DateInput`, sent as `yyyy-MM-dd`). No default filter.
- **Row actions** (`DropdownMenu`, "Ações da safra {nome}"): "Ver custos" (the detail), "Ver saldos" (`/estoque/saldos?harvest_id=`, `stock_balance:read`, grain only), "Editar" (`harvest:update`), "Excluir" (`harvest:delete`, destructive, last).
- **`base`:** cards with name, crop, period, status badge.
- **Keyboard:** `n` opens "Cadastrar safra"; `j`/`k`, Enter.
- `?nova=1` in the URL opens the create dialog (used by the movement form's "Cadastrar safra").

## Form: register and edit (`ResponsiveDialog`, `Dialog` 28rem on `lg`, bottom `Drawer` on `base`)

```
Cadastrar safra
Cultura     [Soja                          v]
Início      [01/09/2025]      Fim  [30/04/2026]
Nome        [Soja 2025/26                    ]
            Sugerido pela cultura e pelas datas. Você pode mudar.
[Cancelar]  [Cadastrar e adicionar outra]  [ Cadastrar safra ]
```

| Label | Component | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Cultura | `Combobox` of crops (searchable, "soj" finds Soja) | yes | none (the `crop` filter of the list, if set) | "Escolha a cultura." | `crop` |
| Início | `DateInput` | yes | empty | "Informe a data de início." | `starts_on` |
| Fim | `DateInput` | yes | empty | "Informe a data de fim." / "O fim não pode ser antes do início." | `ends_on` |
| Nome | `Input`, trimmed | yes | suggested | "Informe o nome." | `name` |

- **Name suggestion:** when Cultura and both dates are set and the user hasn't typed a name: "{Cultura} {ano}" when start and end fall in the same year, else "{Cultura} {aaaa}/{aa}" ("Soja 2025/26"). Typing a name stops the suggestion. Just a convenience; the name is free.
- **Overlap is the API's rule:** two harvests of the same crop can't overlap; harvests of different crops can. The form doesn't pre-check; the API answers `harvest_overlap`.
- **Edit:** title "Editar safra", primary "Salvar". Cultura is read-only text with the lock icon and "Não pode ser alterada depois de criada." Only changed fields are sent (`PATCH`). Help under the dates on edit: "Mudar as datas não move o estoque que já está na safra." (module doc).
- "Cadastrar e adicionar outra": keeps Cultura, clears dates and name, focus on Início.

| Action | What it does |
|---|---|
| Cadastrar safra | `POST /harvests`. 201: toast "Safra cadastrada.", dialog closes, list refetches, new row highlighted. |
| Salvar | `PATCH /harvests/{id}`. 200: toast "Safra salva." |
| Excluir | `ConfirmDialog` level 1: "Excluir a safra {nome}?" / "Ela deixa de aparecer nas listas e nas novas operações. Os movimentos que já a usaram continuam no histórico." (**proposed copy**) / "Cancelar", "Excluir". `DELETE /harvests/{id}`. Toast "Safra excluída." |

| Status / code | Placement |
|---|---|
| 422 `invalid` + `field` `name`, `crop`, `starts_on`, `ends_on` | under the field |
| 422 `name_in_use` | under Nome |
| 422 `harvest_overlap` | under Início and Fim (one message, shown once under the dates group, both inputs `aria-invalid`) |
| 422 `harvest_has_stock` (remove) | toast with the message and the action "Ver saldos" (`/estoque/saldos?harvest_id=`); the confirm dialog closes |
| 409 `conflict` | `Alert` in the dialog with "Recarregar" |
| 403, 404 | toast with the message; list refetches on 404 |

## Detail `/estoque/safras/[id]`

```
< Safras
Soja 2025/26   [Em andamento]                        [Editar] [...]
Soja · 01/09/2025 a 30/04/2026

[ Custos ] [ Estoque ]                                  (Tabs)

Custos da safra
Itens usados nesta safra: saídas e perdas com "Usado na safra", menos os estornos.
+--------------------------------------------------------------+
| Produto        Categoria        Quantidade       Custo (R$)  |
| Diesel S10     Combustíveis     1.200 L          7.320,00    |
| Ureia 46%      Fertilizantes    8.000 kg         22.400,00   |
+--------------------------------------------------------------+
| Total                                            29.720,00   |
+--------------------------------------------------------------+
[Ver movimentos desta safra]
```

- Header: name, situation badge, crop and period; actions "Editar" (`harvest:update`) and `DropdownMenu` "Mais ações" with "Excluir".
- **Tab Custos** (`GET /harvests/{id}/costs`): one row per product (name, category from `useEntityNames`), quantity with the product's unit, cost (`Money`); footer "Total" from `total` (the API's sum, not the client's). Each row links to `/estoque/movimentos?used_in_harvest_id={id}&product_id={product}`. The button "Ver movimentos desta safra" links to `/estoque/movimentos?used_in_harvest_id={id}` (no period).
- **Tab Estoque** (grain stock held in this harvest): `GET /stock-balances?harvest_id={id}` in the same columns as `balances.md` minus Safra, Valor, Custo médio; link "Ver todos os saldos". Shown only with `stock_balance:read`; else the tab is hidden.
- Default tab: Custos. Tab in the URL (`?aba=estoque`).
- Costs are not paginated by the API: the whole list shows.

## States

| State | Text |
|---|---|
| Loading | list: table skeleton; detail: header and table skeletons |
| Empty, never had | `Empty` icon `Sprout`, "Nenhuma safra ainda", "Cadastre as safras para separar o estoque de grãos e somar o custo do que foi usado em cada uma.", "Cadastrar safra" (`harvest:create`) |
| Empty, filtered | "Nada encontrado" / "Nenhum resultado para os filtros escolhidos." / "Limpar filtros" |
| Costs empty | "Nenhum custo nesta safra" / "Quando uma saída ou perda de um insumo indicar esta safra, o custo aparece aqui." / "Registrar saída" (`movement:create`, form with `tipo=exit` and `used_in_harvest_id` prefilled) |
| Stock tab empty | "Nenhum grão nesta safra." |
| Error | `ErrorState`, "Tentar de novo" |
| Not found (detail) | "Não encontramos esta safra" / "Voltar para a lista" |
| No permission | "Você não tem acesso a esta tela" |

## Responsive and accessibility

- 360 px: dialog as a bottom `Drawer`, dates stacked; detail tabs scroll horizontally; the costs table becomes cards (product, quantity, cost) with the total in a sticky footer card.
- Date inputs have visible labels "Início" and "Fim"; the overlap error is announced with `role="alert"`.
- Situation badges are text + icon; costs table caption "Custos da safra {nome}"; the footer row is a `<tfoot>` with `scope="row"` "Total".

## Acceptance criteria covered

No feature spec. Follows `crates/inventory/CLAUDE.md`: name unique; one crop, fixed after creation; `ends_on` not before `starts_on`; no overlap of the same crop; changing dates doesn't move stock; remove blocked while any balance is not zero; costs from exits and losses with `used_in_harvest_id`, minus reversals.

## Questions

Q19 (names by ids), Q22 (purge not offered), A1.
