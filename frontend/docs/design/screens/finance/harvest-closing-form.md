# Fechar safra

**Route:** `/comercial/fechamentos-de-safra/novo` (the harvest in `?safra={id}`, required) · **Layout:** App · **Users:** the owner (closes the harvest at its end); anyone who holds `harvest_closing:create` · **Permission to open:** owner or `harvest_closing:create`; the page also reads the harvest's closings with `finance_report:read` (a member with only `harvest_closing:create` can still preview and close, but the module hides the position and the closings from him, see the states) · **Company kinds:** grain merchant only (on a farm the page shows the "not available" state, 6.7, without calling the API; company-kinds.md) (the sobra técnica comes from the scale, so only a cerealista has one; a farm's page has no sobra section)

Rules: `backend/crates/finance/docs/harvest-position.md` (The position, The sobra técnica, The closing, Usecases, Routes, Errors), `backend/crates/finance/docs/integration.md` (Ports: `TicketDirectory.refused_own_stock_exits`, Events), `backend/crates/inventory/docs/tickets-and-purchases.md` (A harvest's sobra técnica), `backend/crates/weighing/docs/stock.md` (a harvest closing's sobra técnica), `docs/product/features/harvest-close.md` (#32, slice 1; slice 2 as the module's docs now describe it, `harvest-closing.md`). Contract: `GET /harvest-closings/preview?harvest_id=` and `POST /harvest-closings`; the operation ids follow the module's pattern (`finance_harvest_closing_preview`, `finance_harvest_closing_close`) and are confirmed when the backend is built. Patterns: `design-system.md` 3.5 (Form), 6.3, 6.4, 6.5, 6.8, 6.13, 7.1, 7.2, 8, 9; `HarvestProductFigures` (`harvest-position.md`).

## Purpose

"The harvest close is when it ends; in the system we click a button 'Fechar safra'." One job on this page: **see what the closing will keep, adjust the two things only the owner knows (which refused loads are really the sobra, and the price of the sobra), and confirm.** Nothing is saved until the confirmation.

The closing:

- keeps the harvest's position as it is at the moment of the confirmation (bought, sold, averages, gain, result, coverage, and the balance of every owner as it was before the sobra) and never recomputes it;
- finds the **sobra técnica** by itself, in the company's own loads that the stock refused for lack of balance (the grain that went out beyond the ledger), and records it as an increase of the company's own stock; then the refused loads are posted again and become sales to their buyers, like any sale;
- saves the closing as **Parcial** when some purchase or sale still has no price;
- refuses, until an owner reopens it, only what is typed by hand: a purchase (the fixação of a purchase contract included), a withdrawal of a partner's grain, a manual ticket and the undoing of a movement typed by hand. Scale tickets, sales and the fixações of sale contracts are accepted as before.

## Flow

```mermaid
flowchart TD
    P["Estoque > Safras, na lista ou na safra: Fechar safra"] --> V["Esta página: prévia do fechamento"]
    V --> C{"A safra já foi fechada?"}
    C -->|"sim"| F["Aviso e Ver o fechamento"]
    C -->|"não"| E["Conferir os números, tirar cargas, digitar o preço da sobra"]
    E --> B["Botão Fechar safra"]
    B --> D{"Hoje é antes do fim da safra?"}
    D -->|"sim"| G["Confirmação: A safra termina em dd/mm/aaaa. Fechar mesmo assim?"]
    D -->|"não"| H["Confirmação: Fechar a safra X?"]
    G --> I["POST /harvest-closings"]
    H --> I
    I -->|"201"| J["Página do fechamento: sobra Aguardando o estoque"]
    I -->|"422 harvest_already_closed"| F
    I -->|"409 conflict"| K["Aviso na confirmação e Ver a safra"]
    J -->|"HarvestSurplusRecorded"| L["Sobra lançada; tickets lançados de novo como vendas"]
    J -->|"HarvestSurplusRejected"| M["Sobra não lançada no estoque: o que fazer"]
```

The last two steps are on the closing's page (`harvest-closing.md`); the stock answers a moment after the closing is saved.

## Layout

Desktop, a cerealista, Soja 2025/26, with the example of AC-1 (two refused loads, a sobra of 20.799 kg) and 300 sc sold without a price:

```
+------------------------------------------------------------------------------+
| Safras / Soja 2025/26 / Fechar safra                                        |
|                                                                              |
| Fechar safra Soja 2025/26                                                    |
| 01/09/2025 a 30/04/2026                                                      |
|                                                                              |
| (i) O fechamento guarda a posição da safra como ela está agora, e o que foi  |
|     guardado não muda. Compras, retiradas e tickets digitados à mão, e o     |
|     estorno de uma compra ou de um movimento digitado à mão, são recusados   |
|     até um dono reabrir a safra. Vendas e tickets da balança continuam sendo |
|     aceitos.                                                                 |
|                                                                              |
| (!) Há 300,00 sc vendidas sem preço: o resultado fica parcial.               |
|     Ver vendas sem preço                                                     |
|                                                                              |
| Soja                                                                         |
| [ the result, the coverage and the owners: HarvestProductFigures, preview ]  |
|                                                                              |
| Cargas recusadas de Soja                                                     |
| As cargas abaixo saíram do estoque da companhia e o estoque recusou por      |
| falta de saldo. (...)                                                        |
| +--------------------------------------------------------------------------+ |
| | [x]  Ticket   Pesado em          Comprador         Quantidade            | |
| | [x]  1201     12/04/2026 08:12   Agro Comércio     250,00 sc  15.000 kg  | |
| | [x]  1202     15/04/2026 10:40   Agro Comércio      96,65 sc   5.799 kg  | |
| +--------------------------------------------------------------------------+ |
| 2 de 2 cargas incluídas. As que você tirar continuam recusadas pelo estoque. |
|                                                                              |
|   Cargas incluídas                                  346,65 sc   20.799 kg    |
|   Menos o estoque da companhia na safra               0,00 sc        0 kg    |
|   Saiu além do estoque                              346,65 sc   20.799 kg    |
|                                                                              |
| O que fazer com o grão de Soja que saiu além do estoque?                     |
| (•) Sobra técnica          ( ) Cobrir com entrada      (nothing preselected) |
|                                                                              |
| Preço da sobra                                                               |
| [ R$ 120,00 ] por saca                                                       |
| Começa pela lousa de agora (R$ 120,00 / sc). Entra no resultado do           |
| fechamento; o dinheiro de verdade vem das vendas das cargas.                 |
| Valor da sobra                                              R$ 41.598,00     |
|                                                                              |
| Resultado total                                                              |
| R$ 60.598,00                                                                 |
| Resultado bruto R$ 19.000,00  +  Sobra técnica R$ 41.598,00                  |
|                                                                              |
|------------------------------------------------------------------------------|
|                                         [ Cancelar ] [ Fechar safra ]        |
+------------------------------------------------------------------------------+
```

`max-w-3xl`, the Form template (3.5): the sections stacked with `gap-8`, the `FormActions` bar sticky at the bottom. The three groups of `HarvestProductFigures` are those of the position page, in `preview` mode: the same words and the same layout, so the owner reads here what he read there. A harvest with several products repeats the product section (figures, then its sobra) for each one, in the API's order, and "Resultado total" comes once, at the end, as the sum of the products' gross result, their "Sobra já lançada" (slice 2, when there is one: "Resultado bruto R$ 19.000,00 + Sobra já lançada R$ 41.598,00 + Sobra técnica R$ 10.000,00"), and their new sobra's value; each part is written only when it exists.

A farm, or a cerealista with no refused load, has no table:

```
| Cargas recusadas de Soja                                                     |
| Nenhuma carga da companhia foi recusada por falta de saldo.                  |
```

(On a farm the whole section is absent, unless the API answers a load or a negative stock: then the choice is asked, or the harvest couldn't close.)

Phone (360 px): one column at 44 px. The tickets become blocks: the checkbox and "Ticket 1201" on the first line (the label is one 44 px target), "12/04/2026 08:12 · Agro Comércio" below, the quantity on the right of a third line ("250,00 sc · 15.000 kg"); above them, outside the table, a three-state box with "Incluir todas as cargas" (the header it lives in is hidden); the three sums as labelled pairs; "Preço da sobra" full width with the addon "por saca"; "Resultado total" as the largest figure; the bar at the bottom has "Cancelar" and "Fechar safra" side by side. The figures of the product are those of the position's phone layout.

**Tickets left out by a review.** When the preview's `tickets_in_review` is above 0, one `Alert` warning line comes after the unpriced one, before the products: "{n} tickets ficaram de fora: podem ser os refeitos de tickets excluídos na balança que ainda não foram revisados." (one: "1 ticket ficou de fora: pode ser o refeito de um ticket excluído na balança que ainda não foi revisado."), with the link "Ver os tickets" ("Ver o ticket"), in a new tab, to `/balanca/revisao?aba=mes-fechado`, for who has `ticket:read`.

**Manual tickets waiting for approval.** When `tickets_awaiting_approval` is above 0, the same kind of line follows: "{n} tickets manuais desta safra esperam aprovação. Se você fechar agora, eles ficam fora do fechamento e só podem ser aprovados se um dono reabrir a safra." (one: "1 ticket manual desta safra espera aprovação. Se você fechar agora, ele fica fora do fechamento e só pode ser aprovado se um dono reabrir a safra."), with the same link words, to `/balanca/tickets?situacao=esperando_aprovacao&periodo=todos` (every harvest's: the list has no harvest filter). It blocks nothing.

**The company's grain outside this harvest** (`outside_stock` of each product). While the checked loads went beyond the stock and the list isn't empty, one `Alert` warning (`role="status"`) comes right above the sums, "Grão da companhia fora desta safra". It says how much there is and where, and never changes the sums, blocks the closing, or suggests letting the stock choose the harvest.

- Sem safra and earlier harvests (`earlier`): one line each, "Sem safra: {100,00 sc}" or "{Soja 2024/25}: {40,00 sc}", then "A conta abaixo não usa este grão. Se ele saiu nesta safra, passe para ela antes de fechar: o que saiu além do estoque diminui."
  - Who can register the correction (`movement:create`, with `product:read` and `harvest:read`) has, on each line, the link "Registrar correção de safra", in a new tab, to `/estoque/movimentos/novo?tipo=transfer&produto={id}&dono=companhia&safra={id}` (`sem-safra` without one), and reads "No movimento, escolha “Correção de dono ou safra” e, em “Para”, a safra {Soja 2025/26}. Passe no máximo o que saiu além do estoque e volte aqui: a conta se atualiza." When a line has a harvest: "Se a safra de origem já foi fechada, o fechamento dela vai aparecer como desatualizado." (a closed harvest takes the correction without being reopened: `backend/crates/inventory/docs/movements.md`, Closed harvests).
  - The others read "Peça a quem pode corrigir o estoque para passar este grão para a safra {Soja 2025/26}."
- Harvests that started later: one line each, with no link, then "De safra que começou depois: não passe para esta, a não ser que as cargas sejam desse grão."
- `null` (no `stock_balance:read`): nothing.

## The confirmation

`ConfirmDialog` (`simple`, an `AlertDialog`: it closes only by its buttons and Esc) opens from "Fechar safra". Its title and its list depend on the case; the buttons are always "Cancelar" and "Fechar safra" (`default`, not destructive: nothing is removed), pending "Fechando…" with both disabled.

```
+--------------------------------------------------------------+
| Fechar a safra Soja 2025/26?                                 |
| A posição de agora fica guardada e não muda mais.            |
|                                                              |
| • O estoque da companhia ganha 346,65 sc de Soja (sobra      |
|   técnica).                                                  |
| • Os tickets 1201 e 1202 voltam para o estoque e viram       |
|   vendas para os compradores.                                |
| • O resultado fica parcial: há 300,00 sc vendidas sem preço. |
| • Compras, retiradas e tickets digitados à mão, e o estorno  |
|   de uma compra ou de um movimento digitado à mão, são       |
|   recusados até um dono reabrir a safra. Vendas e tickets da |
|   balança continuam sendo aceitos.                           |
| • Por enquanto, um fechamento não pode ser desfeito. O ajuste|
|   da sobra não tem estorno; se estiver errado, corrija com   |
|   outro ajuste.                                              |
|                                                              |
|                        [ Cancelar ] [ Fechar safra ]         |
+--------------------------------------------------------------+
```

| Case | Title | Lines |
|---|---|---|
| Today (Brasília) is before the harvest's end (`harvest_ends_on` of the preview; AC-14) | "A safra termina em 30/04/2026. Fechar mesmo assim?" | the description is "Você está fechando antes do fim da safra." and then the same lines |
| Otherwise | "Fechar a safra Soja 2025/26?" | description "A posição de agora fica guardada e não muda mais." |

The list, with each line shown only when it applies:

- **Sobra above 0, per product:** "O estoque da companhia ganha {346,65 sc} de {Soja} (sobra técnica)."
- **Tickets taken** (included, whatever the sobra): "Os tickets {1201 e 1202} voltam para o estoque e viram vendas para os compradores." (up to three codes, then "e mais {n}"; one ticket: "O ticket 1201 volta para o estoque e vira venda para o comprador."). With tickets and a sobra of 0 (the company's balance covers them): "Os tickets {1201 e 1202} são lançados de novo e viram vendas: o estoque da companhia já cobre essas cargas." (one ticket: "O ticket 1201 é lançado de novo e vira venda: o estoque da companhia já cobre essa carga."; same cut at three codes, then "e mais {n}") These lines are absent when no load is included.
- **Unpriced** (AC-15): "O resultado fica parcial: há {300,00 sc} vendidas sem preço." and/or "…há {200,00 sc} compradas sem preço." When the closing has more than one product, each line names its product: "O resultado fica parcial: há {300,00 sc} de {Soja} vendidas sem preço." (one product: no name, the title already says it)
- **Always**, the same sentence as in the notice at the top of the page: "Compras, retiradas e tickets digitados à mão, e o estorno de uma compra ou de um movimento digitado à mão, são recusados até um dono reabrir a safra. Vendas e tickets da balança continuam sendo aceitos."
- **Always, about undoing: two texts, one per slice.** The wireframe above shows the first.

| Version | When it is shown | The sentence about undoing | When there is a sobra, it adds |
|---|---|---|---|
| Slice 1 | until reopening ships | "Por enquanto, um fechamento não pode ser desfeito." | "O ajuste da sobra não tem estorno; se estiver errado, corrija com outro ajuste." |
| Slice 2 | when reopening ships (`harvest-closing.md`, "Reopening") | "Um dono pode reabrir a safra depois: o fechamento fica no histórico, e a sobra e as vendas das cargas continuam como estão." | the same sentence about the adjustment (the reopening does not reverse it) |

The switch is made by the release of slice 2, not by a flag the person sees.
- **A closing after a reopening** (slice 2) adds the first line of the list: "Este fechamento inclui as cargas recusadas depois do fechamento de {30/04/2026} e as que ficaram sem entrada ou de fora. A sobra já lançada continua como está e entra no resultado total." (when the date of the earlier closing is not known, the sentence reads "…depois do fechamento anterior." instead of "…depois do fechamento de {data}."; shown when a product has `carried_surplus_quantity` above 0, or the harvest has an earlier closing that was reopened).

The same sentences appear in the order of the products. The dialog does not repeat the figures: the owner has just read them.

## Components

`PageHeader` with `Breadcrumb`, `Alert` (intro, unpriced warning, already closed, errors), `HarvestProductFigures` (`preview`), `Table` (the loads), `Checkbox`, `MoneyInput`, `Field`, `FieldLabel`, `FieldDescription`, `FieldError`, `Money`, `Quantity`, `Button`, `FormActions`, `ConfirmDialog` (`simple`), `Skeleton`, `Spinner`, `Empty`, `RequirePermission`.

## Fields

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Incluir (a checkbox per load; the header checkbox "Incluir todas as cargas de {produto}" is three-state) | `Checkbox`; the accessible name of a row is "Incluir o ticket {código}" | no | checked: every proposed load is in | none | the unchecked ones go in `products[i].excluded_ticket_ids` (the ticket ids) |
| Preço da sobra (por saca) | `MoneyInput` with the addon "por saca" (7.1); the price filled from the lousa is selected on the first click or tap, so what is typed replaces it (2026-12-24); shown only for a product whose sobra is above 0 | yes, while the sobra is above 0 | the lousa in effect now for the product (`price_per_sack` of the preview); empty when the product has no lousa | "Informe o preço da sobra por saca." · "Informe um valor maior que zero." | `products[i].surplus_price_per_sack` (cents); `i` is the product's position in the request |

- **The sobra is computed, never typed.** Its sacas and kilos are displayed from the loads that are checked and the company's balance, as the module does: the sum of the checked loads' quantities minus the product's `company_stock` (a negative one adds), when positive, otherwise 0 (AC-5, AC-6: 20.799 kg − 6.000 kg = 14.799 kg, 246,65 sc; leaving ticket 1202 out gives 15.000 kg, 250,00 sc). It is a preview of the API's number, and the line "Saiu além do estoque" is the one that changes when a box is ticked; a polite status says it at most once per second. The closing's response has the figure the API computed, and the closing's page shows that one.
- **The value of the sobra** is `quantity in grams × price in cents ÷ 60.000`, half up, as `valueOf` does (7.1, "Value of a quantity"); a preview, replaced by the API's number after saving. It updates as the price is typed. **Without a valid price** (empty, invalid, or 0; #113, built in code, not verified) "Valor da sobra" and "Resultado total" show "—" with the hidden text "não calculado", and under the total, in `text-sm text-muted-foreground`, the page says "Falta o preço da sobra de {produto}." (several: "Falta o preço da sobra de {produto A} e {produto B}."). A price above 0 brings both values back at once. A product with no sobra (no load, every load left out, or loads the company's balance covers) asks for no price. The page computes this from the form, never from the preview's `surplus_value` or `total_result`.
- **A price changed from the lousa** shows a `link` button under the field, "Voltar para a lousa (R$ 120,00)", that puts the lousa's price back. A product with no lousa in effect has the field empty and the helper "Não há lousa de {produto} em vigor. Digite o preço da sobra." (the field is required all the same).
- **A product whose loads are all left out** has no sobra: the price field disappears, the sums read 0, and the line "Nenhuma carga incluída." appears. The ids of its loads still go in `excluded_ticket_ids` (the closing takes no ticket of that product).
- **Which loads are proposed** is the API's rule (AC-7: the company's own stock only; not a producer's or sócio's refused withdrawal; not a pesagem avulsa; not a removed ticket; not a ticket refused for another reason; not a ticket weighed before the harvest's start); the page says it in one sentence under the description, in `text-sm text-muted-foreground`: "Entram só cargas de saída do estoque da companhia, pesadas desde {01/09/2025} e recusadas por falta de saldo. Retiradas de produtores e de sócios, pesagens avulsas e tickets recusados por outro motivo não entram."
- **What went out beyond the stock, for every grain (user, 2026-12-30).** The block is titled "Cargas recusadas de {produto}" ("Estoque negativo de {produto}" with a negative company stock and no load). Its sums are "Cargas incluídas", "Menos o estoque da companhia na safra" (or "Mais o estoque negativo da companhia na safra") and "Saiu além do estoque"; the polite status says "Saiu além do estoque, de {Soja}: {250,00 sc}.". Above 0, a radio group asks "O que fazer com o grão de {Soja} que saiu além do estoque?", with the helper "Saiu mais grão do que o estoque tinha. Escolha o que fazer com ele neste fechamento." and **nothing selected**:
  - "Sobra técnica": "Entra na sobra e no resultado da safra, ao preço da sobra. O saldo do estoque da companhia volta para 0,00 sc." For who isn't an owner it is disabled, with "Só o dono pode escolher: ela entra no resultado da safra sem entrada de dinheiro nem de grão.". Chosen, the price and "Valor da sobra" appear.
  - "Cobrir com entrada": "Não entra na sobra nem no resultado. As cargas continuam recusadas e sem venda até alguém relançar os tickets. Lance antes a entrada que faltou, senão o estoque da companhia fica negativo." (without a load: "Não entra na sobra nem no resultado. O saldo continua negativo até você lançar a entrada que faltou."). Chosen, no price; with loads, a line says how to solve it later (for a manual ticket, an owner reopens the harvest first).
  - Until every product has its choice, "Resultado total" shows "—" and "Falta escolher o que fazer com o grão que saiu além do estoque, de {Soja}."; "Fechar safra" focuses the group with "Escolha “Sobra técnica” ou “Cobrir com entrada”." and sends nothing.
  - At 0 there is no radio group. A load unchecked, also all of them, shows "Deixadas de fora: continuam recusadas e sem venda." and, in the confirmation, "Deixado de fora, de {Soja}: o ticket {1202} continua recusado e sem venda.".
  - The confirmation of "Cobrir com entrada": "Falta entrada de {346,65 sc} de {Soja}: os tickets {1201 e 1202} continuam recusados, sem venda, até alguém relançar." or, without a load, "Falta entrada de {100,00 sc} de {Soja}: o saldo da companhia continua negativo até você lançá-la.".
- **The loads' columns**: "Ticket" (the `ticket_scale_code` as a link that opens the ticket in a new tab, `target="_blank"` with `rel="noopener"` and the hidden words "abre em outra aba", so the price and the checks typed here are not lost), "Pesado em" (`DateTime` of the second weighing), "Comprador" (the buyer's name, "—" when the ticket has none), "Quantidade" (`Quantity` in sc with the kilos beside it, right-aligned). They come from the preview's tickets: `ticket_scale_code`, `second_weighing_at`, `customer_name` (`null` without a buyer, and also when `party` no longer finds him), and `quantity`; the module sends them so the owner can tell a load of the next harvest from the sobra by its date and its buyer.
- **The sobra already recorded** (slice 2, after a reopening): a product with `carried_surplus_quantity` above 0 shows, above its loads, the line "Sobra já lançada: {346,65 sc} (20.799 kg) · {R$ 41.598,00}" with the helper "Vem de um fechamento reaberto. Continua como está e não é lançada de novo; entra no resultado total." It is plain text (no field), and the proposal below it only holds loads refused since, because the module leaves out the loads of the reopened closings (those whose sobra was `Não lançada no estoque` are proposed again). The product's own sobra, price, and value are those of the new loads; "Resultado total" adds the bruto, "Sobra já lançada", and the new "Sobra técnica".
- The page keeps the checks and the prices in the form's state only (no draft in `sessionStorage`: the whole page is redone in a minute, and the loads can change by the next visit).

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | reads the preview. Opening writes nothing. When the preview answers 422 `harvest_already_closed` the page looks for the closing in force to offer the link (below). A member with `finance_report:read` also reads the harvest's closings (`per_page=1`), only to know whether the harvest was closed and reopened before (slice 2) | `GET /harvest-closings/preview?harvest_id=` → the same shape as a closing without `id`, `status`, `closed_at`, and the reopening: `harvest_id`, `harvest_name`, `harvest_starts_on`, `harvest_ends_on`, `partial`, `products` (the figures of the position, `carried_surplus_quantity` and `carried_surplus_value` for the sobra already recorded by reopened closings, `surplus_quantity`, and the lousa in effect: `board_price_id` and `price_per_sack`, both `null` without one; `missing_quantity` is what went beyond the stock, and above 0 `total_result` is `null`), `owners` (the balances per owner as before the sobra, each with `owner_name` and `group`; only for the owner or a member with `stock_balance:read`), `tickets` (the proposed loads, each with `ticket_id`, `product_id`, `quantity`, `ticket_scale_code`, `second_weighing_at`, and `customer_name`, `null` without a buyer); a harvest with a closing in force answers 422 `harvest_already_closed` ("A safra Soja 2025/26 já foi fechada em 30/04/2026. Reabra o fechamento para fechar de novo."). And, with `finance_report:read`, `GET /harvest-closings?harvest_id=&per_page=1` (`finance_harvest_closing_list`). Owner or `harvest_closing:create` |
| Fechar safra (the bar) | validates (a choice for every product with grain beyond the stock, and a price above 0 for every sobra), then opens the confirmation. With nothing wrong it does not call the API yet | none |
| Fechar safra (the dialog) | closes the harvest. On 201: the dialog closes, the person goes to the closing's page (`/comercial/fechamentos-de-safra/{id}`) and a toast says "Safra fechada." | `POST /harvest-closings` with `{ harvest_id, products: [{ product_id, beyond_stock, beyond_stock_quantity, surplus_price_per_sack, excluded_ticket_ids }] }` (`beyond_stock_quantity`: what "Saiu além do estoque" shows): one entry for each product that had proposed loads or a negative company stock; `beyond_stock` is the choice, `null` when nothing went beyond the stock; the price is sent when the product has a sobra; `excluded_ticket_ids` lists the unchecked ones. The API computes the position and the sobra again at that moment, saves the closing, and publishes `HarvestClosed` when it took tickets or has a sobra, in one transaction. Owner or `harvest_closing:create` |
| Cancelar | goes to the harvest, `/estoque/safras/{id}`; nothing was saved, so it asks nothing | none |
| Voltar para a lousa | puts the lousa's price back in the field | none |
| Ver vendas (ou compras) sem preço | opens the list already filtered, in a new tab | none |

The closing does not stop at the click: the stock and the scale answer a moment later, and the closing's page shows it (`harvest-closing.md`, 6.13).

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the breadcrumb and the title at once; skeleton of the figures (a table of 4 rows and one of 3) and of the loads (3 rows) |
| Ready | as in the layout |
| Already closed (the preview, or the close, answers 422 `harvest_already_closed`; a reopened closing does not count, slice 2) | no form: an `Alert` `info` (`role="status"`) with the API's message as its text ("A safra Soja 2025/26 já foi fechada em 30/04/2026. Reabra o fechamento para fechar de novo.") and the button "Ver o fechamento" (the id comes from the harvest's closings, `finance_report:read`; the owner finds "Reabrir safra" there). The 422 of the close, inside the dialog, shows the same message in an `Alert` and the same button, and the confirm is disabled. A member without `finance_report:read` sees the message and no button |
| A harvest closed and reopened before (slice 2) | an `Alert` `info` under the intro: title "Esta safra já foi fechada e reaberta", text "A sobra e as vendas do fechamento anterior continuam como estão e entram no resultado total como “Sobra já lançada”. Este fechamento guarda os números de agora e inclui as cargas recusadas depois do anterior e as que ficaram sem entrada ou de fora. Confira a lista." with the link "Ver o histórico de fechamentos" (to the latest closing, which lists the others). Known from `GET /harvest-closings?harvest_id=&per_page=1` (a total above 0, with the preview open, means every earlier closing was reopened); a member without `finance_report:read` sees the same alert only when a product has a "Sobra já lançada", without the link |
| Unpriced operations | `Alert` `warning` (`role="status"`) above the figures, one line per case: "Há {300,00 sc} vendidas sem preço: o resultado fica parcial." (singular and plural by the quantity, as the whole page writes sacas) and "Há {200,00 sc} compradas sem preço: o resultado fica parcial."; with more than one product the line names it, "Há {300,00 sc} de {Soja} vendidas sem preço: …", one line per product and case, each with the link "Ver vendas sem preço" or "Ver compras sem preço"; the closing is not blocked. The closing page then carries the badge `Parcial` |
| No refused load | the line "Nenhuma carga da companhia foi recusada por falta de saldo." (AC-8); the closing is saved with no sobra and nothing goes to the stock |
| Submitting | the dialog's button "Fechando…" with `Spinner`; both buttons disabled; the dialog does not close until the API answers |
| 422 `invalid` on `products.<i>.surplus_price_per_sack` | the dialog closes; the API's message under the price of that product, and focus on it |
| 422 `invalid` on `products.<i>.excluded_ticket_ids` | an `Alert` `warning` in the dialog: "As cargas propostas mudaram. A lista foi atualizada: confira e feche de novo." The page reads the preview again and resets the checks; the price typed stays |
| 422 `invalid` on `products.<i>.beyond_stock` or `products` (the stock changed since the preview) | the same `Alert`, with "O estoque da safra mudou. Os números foram atualizados: confira e feche de novo.", and every choice is asked again |
| 409 `conflict` (two closings at the same moment, or the harvest changed) | an `Alert` destructive in the dialog with the API's message and the button "Ver a safra" (goes to the harvest); the confirm is disabled |
| 404 `not_found` (the harvest was removed or is another company's) | `Not found` state (6.7): title "Safra não encontrada", text "Ela pode ter sido removida. Escolha outra safra.", button "Voltar para safras" (`/estoque/safras`) |
| Without `safra` in the URL | the person goes to `/estoque/safras`, where the harvest is chosen |
| The harvest has nothing to close (no product in the preview) | `Empty` with icon `Sprout`, title "Nada nesta safra ainda", text "Quando houver compras, vendas, contratos ou grão guardado nesta safra, você poderá fechá-la aqui."; no button to close |
| 403 `forbidden` on the preview | `ForbiddenState`; on the close, a toast with the API's message and the member's permissions are refreshed (section 8) |
| Without `finance_report:read` (a member with only `harvest_closing:create`; the module means the two to go together) | the preview and the close work and show the figures they keep; the position, the closing's page, and the history are hidden from him (the module answers 403 for them), so there is no "Ver o fechamento", no "Cancelar" back to the position (it goes to the previous page), and after closing the page shows a `Alert` `success` "Safra fechada." with the text "Peça a quem pode ver os relatórios financeiros para abrir o fechamento." instead of going to the closing |
| Error loading | `Alert` destructive with the API's message and "Tentar de novo" |
| Network failure on the close | an `Alert` destructive in the dialog "Sem conexão com o servidor. Confira a internet e tente de novo."; what was typed stays; the dialog stays open |
| Success | the toast "Safra fechada." and the closing's page |

## Responsive

360 px as above: the loads as blocks with 44 px checkboxes; the confirmation stays in the center, 16 px from the edges, with a stacked footer, the confirm on top (6.4); the sticky bar never hides the field in focus (`scroll-margin`).

## Accessibility

- `h1` "Fechar safra Soja 2025/26"; each product is an `h2` and its "Sobra técnica de Soja" an `h3`; the loads are in a real table with the hidden caption "Cargas recusadas por falta de saldo, de {produto}" and `th scope`; the header checkbox is named "Incluir todas as cargas de {produto}" and exposes `mixed` state; below 640 px it is the box above the loads, and the hidden header has no control.
- The sums are plain text; "Valor da sobra" and "Resultado total" update politely, at most once per second, with a hidden status that names the figure ("Resultado total: R$ 60.598,00."; while a price is missing, "Resultado total: não calculado. Falta o preço da sobra de Soja.").
- The dialog has a title and a description, focus goes to "Cancelar" (an `AlertDialog`) and returns to "Fechar safra" on close; the list inside is a real `ul`.
- The links that open another tab say so ("abre em outra aba"); the unpriced warning is `role="status"`.
- Errors tied to the price by `aria-describedby`, with an icon and words; the first invalid control takes focus.
- Colors: the warning and the info are alerts with icon and words, never color alone; the figures keep the position's contrast.

## Acceptance criteria covered

From `docs/product/features/harvest-close.md`:

| AC | Where |
|---|---|
| AC-1 (the preview proposes tickets 1201 and 1202, a sobra of 20.799 kg (346,65 sc), and the lousa as the price) | the loads table, the sums, and the price field with the lousa |
| AC-2, AC-3 (what the closing keeps, "Resultado total") | the figures in `preview` and "Resultado total"; the closing's page shows what was kept |
| AC-4 (the adjustment and the reposts) | the confirmation's lines; the result is on the closing's page |
| AC-5 (the company's own balance is discounted) | the line "Menos o estoque da companhia na safra"; a balance below zero discounts nothing and reads "0,00 sc", as the API computes |
| AC-6 (leave a ticket out) | the checkboxes and the recomputed sobra |
| AC-7 (what the proposal leaves out) | the sentence under the description; the API decides |
| AC-8 (no refused ticket, no sobra) | the line "Nenhuma carga…" and no stock call |
| AC-9 (the stock refuses the sobra) | `harvest-closing.md` |
| AC-13 (a second closing: 422 `harvest_already_closed`; two at once: 409 `conflict`) | the "Already closed" state and the 409 row |
| AC-14 (before the harvest's end date) | the dialog's title "A safra termina em 30/04/2026. Fechar mesmo assim?" |
| AC-15 (300 sc sold without a price: warn, keep, mark "Parcial") | the warning above the figures, the dialog's line, and the badge on the closing |
| AC-16 (a price above 0; a left-out id that is not proposed) | the price field's messages and the 422 rows |
| AC-17 (403 without `harvest_closing:create`; 404) | `ForbiddenState`, the not-found state; the "Fechar safra" button on the position is absent without the permission |
| AC-10 to AC-12, AC-18, AC-19 | no interface of their own (the closing is a picture; a closed harvest still takes movements, except a withdrawal typed by hand; the audit and the export are the API's) |

## Open points

- **Settled by the module's docs** (what was open before): the preview's tickets carry `second_weighing_at` and `customer_name`; the preview and the closing carry `harvest_starts_on` and `harvest_ends_on`, so the description, the explanation of the loads, and the early-closing question need no read of the harvest (and no `harvest:read`); the preview of a harvest with a closing in force answers 422 `harvest_already_closed`, as the close does.
- **Reopening** (slice 2) is designed on `harvest-closing.md` ("Reopening"), on the user's decision that the sobra and its sales stay. Until it ships the dialog says a closing cannot be undone; when it ships, the second text of the table in "The confirmation" replaces the first. After a reopening the preview proposes only the loads refused since (and those of a reopened closing whose sobra was `Não lançada no estoque`), and the sobra already recorded comes as "Sobra já lançada" and counts in "Resultado total".
- **Slice 1 and 2 are one backend**: the module's docs already contain the reopening (`harvest_closing_reopened`, `harvest_closing_surplus_pending`, `status`), so the texts of slice 2 can ship with the first release if `product-owner` and the user want it; the screens keep the two texts of the confirmation either way.
