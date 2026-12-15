# Resíduo da limpeza (#127, S5)

**Where:** a new settings page, `/estoque/residuo-da-limpeza`, and changes to four existing screens: `weighing/discount-aliases.md` (the mark "É impureza"), `weighing/ticket.md` (the residue of a ticket), `inventory/movements.md` and `movement.md` (the origin "Resíduo da limpeza"), `inventory/stock-balances.md` and `negative-balance.md` (a negative residue balance) · **Users:** the owner or manager (chooses the residue product, reads the balance), the office clerk (marks the discount code, checks tickets), the scale operator (reads a ticket on a phone) · **Permission:** the settings page: read with owner or `product:read`, change with owner or `product:update` (proposed, Q-R1); the mark: owner or `discount_alias:update` (AC-16) · **Company kind:** grain merchant only (the farm gets the "not available" state, 6.7, without calling the API) · **Sidebar:** none: reached from the button "Resíduo da limpeza" in the header of Produtos and from the notice on the ticket (`navigation.md`) · **Status:** proposed; texts marked (proposed) wait for the user

Feature: `docs/product/features/inventory-reality.md` S5, AC-16 to AC-23a, decisions Q-9 to Q-13. Rules: `backend/crates/inventory/docs/tickets-and-purchases.md` (Residue from cleaning), `backend/crates/weighing/docs/linking.md` (DiscountAlias `impurity`), `stock.md`. Patterns: `design-system.md` 6.1, 6.3, 6.6, 6.9, 6.12, 7.2, 8, 9. The page follows `discount-aliases.md` and `product-form.md`.

## Purpose

When a ticket of grain arrives with an **impurity** discount (the scale's code for "Impureza"), the grain's weight is reduced and the impurity is what the cleaning takes out. The company keeps that impurity as **residue** (quirera): it enters the company's own stock, in its own product, so that residue sales leave a real balance and no producer's balance goes negative (finding F7).

Two small settings make it happen, and the screens only have to make them hard to forget:

1. **Which discount code is the impurity** (a mark on the scale's code, like the moisture).
2. **Which product holds the residue**, for each grain (milho, soja…).

Nothing is created by hand per ticket: the system posts the residue entry with the ticket and shows it. A grain without a residue product generates none, and the ticket says so.

```mermaid
flowchart LR
    A[Marcar o código Impureza] --> C[Ticket de entrada com desconto de impureza]
    B[Definir o produto do resíduo de cada grão] --> C
    C --> D[Entrada no estoque do depositante, pelo peso final]
    C --> E[Entrada de resíduo no estoque da companhia, pelo peso do desconto]
    E --> F[Movimento Resíduo da limpeza e saldo do produto do resíduo]
    C -.sem produto do resíduo.-> G[Ticket avisa: Resíduo não lançado]
```

## 1. Mark the code "É impureza" (`discount-aliases.md`)

The discounts page gets one more column and one more filter, built like "É umidade" (the same `Switch`, applied at once, no Save button). A code is **never both** moisture and impurity (AC-16).

Desktop table (the new column is the last):

```
| Desconto          Código   Balança            É umidade     É impureza    |
| Umidade           1        Balança da matriz  (o ) Sim      (o ) Não *    |
| Impureza          2        Balança da matriz  (o ) Não *    (o ) Sim      |
| Quebra técnica    3        Balança da matriz  (o ) Não      (o ) Não      |
```

`*` disabled: a switch whose sibling is on is disabled with the helper in `text-muted-foreground` under it, **"Já é umidade."** / **"Já é impureza."** (a code never carries both; the person turns the other off first). On a phone the item has two lines at the end: "É umidade" with its switch, "É impureza" with its switch, each line a 44 px target; the helper under the disabled one.

| Part | Content |
|---|---|
| Column | **É impureza**: with `discount_alias:update` a `Switch` and beside it "Sim" or "Não"; without it only the word. Accessible name: "É impureza: {desconto} (código {código})" (as "É umidade") |
| Toast | on: **"Desconto marcado como impureza."**; off: "Desconto desmarcado." (as the moisture's) |
| Filter | **"Impureza: Todos"** (Todos; "Só os marcados como impureza" `true`; "Só os não marcados" `false`), URL `impureza`, API `impurity` (proposed) |
| Call | `PATCH /discount-aliases/{id}` with `{ impurity: true|false }` (`weighing_discount_alias_update`); a 422 when the code is marked as moisture shows the API's message as a toast and the switch goes back |
| Helper under the page description (proposed) | "Marque também qual desconto é a impureza: o que a limpeza tira do grão vira resíduo no estoque da companhia. Vale para os próximos tickets de entrada; os que já estão no estoque não geram resíduo." |

**The notice** (`info`, `role="status"`, as the moisture's) is generalized so two notices never stack. When the company has discount codes and some of the two marks is missing, **one** `Alert` lists what is missing:

- title: **"Falta marcar um desconto."** (when only one is missing: "Nenhum desconto está marcado como umidade." / "Nenhum desconto está marcado como impureza.", as the moisture's own title, unchanged);
- list: "Umidade: sem ela, o custo da secagem não conta nenhum grão no secador." and "Impureza: sem ela, a limpeza não gera resíduo no estoque."
- without `discount_alias:update`, the existing sentence "Peça a um dono da companhia ou a quem pode editar os descontos para marcar." follows.

Read from `GET /discount-aliases?moisture=true&per_page=1` and `…?impurity=true&per_page=1` (`meta.total`). A failed read draws no notice.

## 2. The page "Resíduo da limpeza" (`/estoque/residuo-da-limpeza`)

**Layout:** App · **Reached from:** the button **"Resíduo da limpeza"** (`outline`, icon `Recycle`) in the header of `/estoque/produtos` (grain merchant only; any member who opens Produtos), and from the ticket's notice. It is not a sidebar entry: it is set up once and rarely visited.

```
+------------------------------------------------------------------------------+
| Estoque / Produtos / Resíduo da limpeza                                      |
| Resíduo da limpeza                                                           |
| O que a limpeza tira do grão fica com a companhia. Escolha, para cada grão,  |
| o produto onde esse resíduo (quirera) entra no estoque.                      |
|                                                                              |
| (i) Soja não tem produto do resíduo: a limpeza de soja não gera estoque.     |
|                                                                              |
| Grão              Produto do resíduo                      Saldo do resíduo   |
| Milho             [ Quirera de milho                  v ]  1.250 kg          |
| Soja              [ Escolha o produto                 v ]  —                 |
|                                                                              |
|                                       [ Cancelar ]  [ Salvar ]               |
+------------------------------------------------------------------------------+
```

- A row per **grain product** of the company (`product_category = grain`), alphabetical; the column "Saldo do resíduo" is the company's own balance of the chosen product (`GET /stock-balances?product_id=&company_stock=true`; the sum of its harvests, kilos; "—" when none or no product; the value is a link to `/estoque/saldos?produto={id}&dono=companhia` with `stock_balance:read`).
- **Components:** `PageHeader` with `Breadcrumb`, `Alert` (`info`), `Table` (a form table: each row a `Field`), `ProductCombobox` (6.12), `FormActions` (6.3: "Cancelar" and "Salvar"; a read-only member sees no buttons), `Skeleton`, `Empty`, `RequirePermission`.

| Label | Type | Required | Default | Validation message | API field (proposed) |
|---|---|---|---|---|---|
| Produto do resíduo (one per grain) | `ProductCombobox` that offers **only products measured in kilograms** and that are **not grain** (a residue is not the grain itself: the same product would mix both); the option the grain itself is shown disabled with "Escolha um produto diferente do grão." Each other not-kg product is disabled with "Medido em {litros\|unidades}: o resíduo entra em quilos." (as `link-alias-dialog.md`). A first option **"Sem produto do resíduo"** clears it | no (a grain with none generates no residue) | the saved choice; empty | "Escolha um produto medido em quilos." (422 `product_not_in_kilograms`) | `residue_product_id` of each grain product (`null` clears) |

- The helper under the combobox when empty: "Sem produto, a limpeza deste grão não gera resíduo. Cadastre o produto em Produtos se ele ainda não existe." with the link "Cadastrar produto" (new tab, `product:create`, as 6.12). **The system never creates the product** (Q-11 (a)).
- A changed row is marked: the row gets a "Alterado" `text-muted-foreground` word beside the combobox until saved (never only color).
- **Warning on change** (`Alert` `warning`, inside the form, only when the person changes a product that already holds residue): "Mudar o produto do resíduo vale para os próximos tickets. O resíduo que já está no estoque fica no produto de antes." (proposed; the doc says nothing about moving the old balance, Q-R2).
- **Salvar** (`default`; pending "Salvando…") → toast **"Produto do resíduo salvo."**; the page is read again. Only the rows that changed are sent.
- The `info` notice at the top is drawn while some grain has no residue product, one sentence per grain (the list above); disappears when none is missing. Without `product:update`: "Peça a um dono da companhia para definir." is added.

| Action | Call (ADR 0046 D7.1, R2.9; `schema.ts` is final) |
|---|---|
| Open | `GET /residue-settings` (owner or `product:read`) → one row per grain product: `grain_product_id`, `grain_product_name`, `residue_product_id`, `residue_product_name`; and, per row, the balance read above |
| Salvar | `PUT /residue-settings` with `[{ grain_product_id, residue_product_id\|null, expected_residue_product_id }]`: only the changed rows, at most 100, no grain twice; `expected_residue_product_id` is the value the page showed (compare-and-set). One transaction, all or nothing (owner or `product:update`) |

Other refusals shown under the row's combobox, the API's message: 422 `residue_product_crop_mismatch` (a grain product as residue must be of the same crop), 422 `product_not_in_kilograms`, and "the residue product has no residue of its own / is not the grain itself" as `invalid`. A product that is some grain's residue product cannot be removed in Produtos (422 `product_is_residue_product`, "Este produto é o resíduo da limpeza de {grão}. Tire-o da configuração antes de remover."): `products.md` shows that message in its removal dialog.

| State | What the user sees |
|---|---|
| Loading | the header and 3 skeleton rows (3 blocks on a phone) |
| Empty (no grain product) | `Empty` (`Wheat`): "Nenhum grão cadastrado", "O resíduo é definido para cada grão. Cadastre o primeiro grão em Produtos.", button "Ir para Produtos" |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| Save refused | 422 under the combobox of its row with the API's message; 409 `conflict` (someone changed a row since the page opened) "Alguém mudou estas configurações. Atualize e tente de novo." with "Atualizar" (nothing was saved: all or nothing) |
| No permission to open | `ForbiddenState`; farm: `NotAvailableState` |
| Read-only | the same table with the choices as text, no buttons |
| Success | the toast above |

Phone (360 px): each grain is a block: its name as the heading, the combobox full width (opens as a bottom sheet with search, 6.12), "Saldo do resíduo" under it; the `FormActions` are sticky at the bottom (stacked, "Salvar" on top). Accessibility: the table has the caption "Produto do resíduo de cada grão"; each combobox is named "Produto do resíduo de {grão}"; the unsaved-changes word is text; leaving with changes asks "Sair sem salvar?" as `patterns-forms.md` says.

## 3. The ticket page (`ticket.md`): the residue of a ticket

Only for an **inbound** ticket of a grain product whose discounts include a code marked "Impureza" (the API says which: `discounts[].impurity`, ADR D7.3).

**Descontos table:** the discount's name gets the badge **Impureza** (`outline` neutral, `Recycle`) beside it. "Umidade" is not badged (it is not a new mark here).

**Block "No estoque":** one more pair, after "Peso lançado":

| Label | Content | API field (ADR D7.3) |
|---|---|---|
| Resíduo gerado | "{600,0 kg} de {produto do resíduo}" (AC-18; `Quantity` in kg from the decimal string, 7.2; never rounded) and the link "Ver o movimento do resíduo" (`/estoque/movimentos/{id}`, `movement:read`) | `residue.weight_kg`, `residue.product_name`, `residue.movement_id` |

A ticket whose impurity weight is 0 or whose code is not marked has no such pair (a moisture or any other discount generates no residue, AC-18).

**Notice "Resíduo não lançado"** (AC-17): drawn from the ticket's `residue_skipped` (the main posting never fails because of residue). With `no_residue_product` (the grain has **no residue product**), an `Alert` `info` inside the status block: **"Resíduo não lançado: defina o produto do resíduo de {produto}."** (the feature's text) with the link button **"Definir o produto do resíduo"** (to `/estoque/residuo-da-limpeza`, `product:update`). Without the permission: the same sentence and "Peça a um dono da companhia." The notice stays after the product is defined, because the ticket was already posted: it then says "Resíduo não lançado neste ticket. O produto do resíduo foi definido depois; só os próximos tickets geram resíduo." (proposed; the no-back-fill rule of Q-27). With `residue_skipped = residue_product_unavailable` (the chosen product was removed or is not in kg): the same place, **"Resíduo não lançado: o produto do resíduo de {produto} não está disponível. Escolha outro."** (proposed) and the same link. Both go away when the ticket is reverted and posted again with a working product.

**Ticket reversed** (AC-20, AC-21): the "Desfazer lançamento" confirmation (`ticket.md`) gains one sentence **when the ticket generated residue**: "O resíduo de {600,0 kg} de {produto} também é estornado do estoque da companhia." and, when the residue was already sold (`residue.would_go_negative`: the company's own residue balance is below what this ticket put in): an `Alert` `warning` "Este resíduo já foi vendido. O saldo de {produto} da companhia ficará negativo até o ticket ser lançado de novo ou uma entrada cobrir a falta." The action is **not** blocked (Q-13 (a)). After a correction of the discount and a repost the block simply shows the new "Resíduo gerado".

## 4. Movements and balances

- **`movements.md` and `movement.md`:** the origin **"Resíduo da limpeza"** (a link to `/balanca/tickets/{origin_id}` with `ticket:read`, as "Ticket") in the column "Origem", in the chip "Origem: Resíduo da limpeza", and in the detail. The movement is an **Entrada** of the residue product, owner "Estoque da companhia", no harvest unless the ticket's grain harvest is kept (API). The title is "Entrada de {produto do resíduo}".
- **`movement.md`, "Como corrigir"**, a new row: "Resíduo da limpeza (origin of a ticket)": "Este resíduo veio de um ticket da balança. Para desfazer ou corrigir, desfaça o lançamento do ticket ou corrija o desconto: o resíduo acompanha." (proposed) with the link "Ver o ticket" (with `ticket:read`); no "Estornar" button (the API refuses a manual reversal with `movement_not_reversible`; the residue is reversed only with its ticket, together with the ticket's own movement or not at all).
- **Balances** (`stock-balances.md`): the residue balance is an ordinary row of the company's own stock. A negative one (AC-20: the only case where the company's own stock goes below zero) shows the badge **Saldo negativo** (`warning`, `TriangleAlert`, the existing badge) beside "Estoque da companhia", the quantity with "−" (U+2212), `text-destructive`, and the hidden word "negativo". A line under the row on phones (a second line in the cell on desktop): "Um ticket com resíduo já vendido foi estornado." (proposed).
- **The notice** of `negative-balance.md` (section 2) counts it (AC-20 says the notice of #72 AC-19 counts it). Its generic text "Algum parceiro tirou mais do que tinha…" does not fit the company's own stock, so when the negative balances include one of the company's own, the notice adds a second paragraph: **"O estoque da companhia de {produto} está negativo: um ticket com resíduo já vendido foi estornado. O saldo volta ao normal quando o ticket é lançado de novo ou uma entrada cobre a falta."** (proposed). Requires that `GET /stock-balances?negative=true` includes the company's own (Q-R3).
- **Sócio and quirera** (AC-23a) and the sale of residue (AC-22): the residue is sold as any product (`movement-form.md` transfer with purpose "Venda", or a ticket from `own_stock`); the receivable may be waived with the general "Não cobrar" (#140). Nothing new is drawn here.

## Acceptance criteria covered

AC-16 (the mark "É impureza", never with moisture), AC-17 (the residue product per grain; the ticket's "Resíduo não lançado" text), AC-18 (the ticket shows "Resíduo gerado"; moisture and other discounts generate none), AC-19 (a service client's or sócio's ticket: nothing different on screen), AC-20 (reversal with the warning when sold; "Saldo negativo" on the company's residue balance and the notice), AC-21 (correction reposts, the block shows the new value), AC-22 (a sale from the residue balance: the existing sale screens), AC-23 (the movement "Resíduo da limpeza" in the movements list; the export is the module's), AC-23a (a sale to a sócio, charged as any sale).

## Questions

- **Q-R1.** Who may change the residue product: **recommended** owner or `product:update` (it is a product setting). Options: that / owner only / `discount_alias:update`.
- **Q-R2.** Changing the residue product of a grain: the old balance stays in the old product (this design says so). Does the user want to move it? **Recommended:** no, one `Correction`/adjustment by hand if ever needed. Options: stays (recommended) / the system moves the balance.
- **Answered by ADR 0046:** Q-R1 (owner or `product:update`), Q-R2 (no move), Q-R3 (`negative=true` includes the company's own rows; `company_stock=true&negative=true` lists them), Q-R4 (stored on the grain product, edited on this page), Q-R6 (the ticket's harvest when the residue product is grain, else none). Q-R5 stays "later". **Rollout:** the ADR requires each grain's residue product to be configured in production before "Cobrar" is enabled, so the owner uses this page first.
- **Q-R5.** Should the grain-with-no-residue-product case also raise a count in the tickets strip ("{n} tickets de entrada com impureza não geraram resíduo"; "1 ticket de entrada com impureza não gerou resíduo")? It needs a list filter (`residue_status`); this design leaves it out: the notice on each ticket and the page's own notice are enough, but a ticket posted before the product was defined is silent in the list. **Recommended:** add the strip line later if the owner asks.
- **Q-R6.** The harvest of the residue entry (the ticket's grain harvest or none): the module decides; the screen shows what the API sends.
