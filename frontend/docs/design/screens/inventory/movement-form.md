# Registrar movimento

**Route:** `/estoque/movimentos/novo` · **Layout:** App · **Users:** the office clerk (opening stock, adjustments, corrections), the farm manager on a phone (what was used in each harvest), the owner · **Permission to open:** owner or `stock_entry_exit:create` (which `movement:create` includes); without `movement:create` the screen offers only Entrada, Saída, and the transfers Venda and Para outra companhia; a transfer to another company also needs `stock_entry_exit:create` (or ownership) in that company; a correction between a partner and the company's stock is only for the owner, with a reason

Rules: `backend/crates/inventory/CLAUDE.md` (Quantities, Stock and owners), `backend/crates/inventory/docs/movements.md` (Movement, MovementLine, Movement register), `backend/crates/inventory/docs/products-and-harvests.md` (Harvests), `backend/crates/inventory/docs/stock-balances.md` (Average cost), `backend/crates/inventory/docs/transfers-and-reversals.md` (Transfer purposes, Transfer between companies), `backend/crates/inventory/docs/integration.md` (Concurrency). Patterns: `design-system.md` 6.3, 6.12, 7.1, 7.2, 7.5, 8, 9.

## Purpose

Register something that happened to the stock and has no scale ticket or purchase behind it: the opening stock, a count that did not match, supplies used in the field, a loss, a stock moved to another owner or harvest, a sale of stored grain. Entries and exits of tickets come from the scale, and a purchase comes from finance; neither is made here.

One job, five kinds, and the form shows only the fields of the kind chosen. The farm manager's case is a "Saída" of a supply "usada na safra": the kind and the harvest come from the link on the harvest's costs page, so on the phone it is the product and the quantity.

The registered movement is never edited or deleted. If it was a mistake, the way out is in `movement.md`.

## Flow

```mermaid
flowchart TD
    A["/estoque/movimentos/novo (com ou sem tipo, produto, dono, safra, destino, quantidade na URL)"] --> B{"Tipo de movimento"}
    B -->|"Entrada"| E["produto, dono, safra (grão), quantidade, custo total (não grão)"]
    B -->|"Saída"| S["produto, dono, safra (grão), quantidade, usado na safra (não grão)"]
    B -->|"Transferência"| T{"Tipo de transferência"}
    T -->|"Correção"| T1["produto, quantidade, de (dono, safra), para (dono, safra)"]
    T -->|"Venda"| T2["produto, quantidade, safra, para (parceiro)"]
    T -->|"Para outra companhia"| T3["produto, quantidade, de (dono, safra), companhia de destino, produto, dono e safra no destino"]
    B -->|"Ajuste"| A1["direção, produto, dono, safra (grão), quantidade, custo total (não grão, aumento), motivo"]
    B -->|"Perda"| P["produto, dono, safra (grão), quantidade, usado na safra (não grão), motivo"]
    E --> R["POST /movements"]
    S --> R
    T1 --> R
    T2 --> R
    T3 --> R
    A1 --> R
    P --> R
    R -->|"201"| L["toast e volta para /estoque/movimentos"]
    R -->|"422 insufficient_stock"| Q["erro na quantidade, com o saldo disponível"]
    R -->|"422 companies_not_same_owner, invalid"| F["erro no campo"]
    R -->|"404 not_found (sem field)"| N["Alert no topo; atualiza as listas"]
```

## Layout

Exit of a supply, desktop:

```
+------------------------------------------------------------------+
| Movimentos / Registrar movimento                                 |
|                                                                  |
| Registrar movimento                                              |
|                                                                  |
| Tipo de movimento                                                |
| ( ) Entrada   (•) Saída   ( ) Transferência   ( ) Ajuste  ( ) Perda |
| Tira do estoque: venda, uso na lavoura ou outra retirada.        |
|                                                                  |
| Produto                                                          |
| [ Diesel S10  Combustíveis · Diesel S10 · L              v ]     |
| De quem é o estoque                                              |
| [ Estoque da companhia                                   v ]     |
| Quantidade                                  Disponível: 3.000 L  |
| [ 1.200____ ] L                                    Usar tudo     |
| Custo estimado: R$ 7.320,00 (custo médio de R$ 6,10 por L)       |
| Usado na safra (opcional)                                        |
| [ Soja 2025/26                                           v ]     |
|                                                                  |
| > Mais detalhes (opcional)                                       |
|   Data e hora · Comprador · Motivo                               |
|                                                                  |
|       [ Cancelar ] [ Registrar e adicionar outro ] [ Registrar saída ] |
+------------------------------------------------------------------+
```

`max-w-2xl`; a transfer with the "De" and "Para" blocks uses `max-w-3xl`. Until a kind is chosen, only the kind group shows, with the text "Escolha o tipo de movimento para continuar." The kind group is a `RadioGroup` of five bordered options (large rows from 768 px, a 2-column grid of 44 px options below, each with the kind's icon from 6.9), and a line under the group explains the chosen kind:

| Kind | One line shown under the group |
|---|---|
| Entrada | "Coloca no estoque. Use para o saldo inicial, por exemplo." |
| Saída | "Tira do estoque: venda, uso na lavoura ou outra retirada." |
| Transferência | "Muda o dono ou a safra do estoque, ou leva para outra companhia sua." |
| Ajuste | "Acerta o saldo depois de uma contagem. Precisa de um motivo." |
| Perda | "Tira do estoque o que se perdeu. Precisa de um motivo." |

Transfer, desktop (the "Correção" case; "Venda" shows one "Safra" and, under "Para", only the partner; "Para outra companhia" is below):

```
| Tipo de transferência                                            |
| ( ) Correção de dono ou safra  ( ) Transferência sem cobrança     |
| ( ) Venda                      ( ) Para outra companhia           |
| Muda o estoque de dono ou de safra dentro da companhia, por      |
| exemplo para consertar um lançamento errado.                     |
| Produto            [ Soja                              v ]       |
| Quantidade         [ 8.000 ] [ kg v ]       Disponível: 12.500 kg |
| De                                   Para                        |
| Dono   [ João da Silva v ]           Dono   [ Estoque da companhia v ] |
| Safra  [ Sem safra · 8.000 kg v ]    Safra  [ Soja 2025/26 v ]   |
```

"Para outra companhia": under "De" comes "Companhia de destino" (a `Select` of the person's other companies of the same owner), then "Produto no destino", "Dono no destino" (optional), and, for grain, "Safra no destino".

## Components

`PageHeader` with `Breadcrumb`, `FieldGroup`, `Field`, `RadioGroup` (kind and transfer type, bordered options), `ProductCombobox`, `PartnerCombobox` (with "Estoque da companhia"), `HarvestSelect` (with "Sem safra" and the available balance of each harvest), `QuantityInput`, `MoneyInput`, `DateInput`, `Input` (time), `Textarea`, `Select` (destination company, quantity unit), `Collapsible` ("Mais detalhes"), `Button` (`link`: "Usar tudo"), `FormActions`, `Alert`, `Skeleton`, `Spinner`.

## Fields

"Grain" below means the product's category is `grain`. The unit of the quantity is the product's own; for grain the suffix is a `Select` "kg" or "sc" (default kg, 7.2).

| Field | Kinds | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Tipo de movimento | all | `RadioGroup` | yes | none, unless the URL has `tipo` | "Escolha o tipo de movimento." | `kind` (`entry`, `exit`, `transfer`, `adjustment`, `loss`) |
| Tipo de transferência | transfer | `RadioGroup`: "Correção de dono ou safra", "Transferência sem cobrança", "Venda", "Para outra companhia" | yes | none (finance reads the purpose, so the person chooses) | "Escolha o tipo de transferência." | `transfer_purpose` (`correction`, also for "Transferência sem cobrança", `sale`); none for another company |
| Direção | adjustment | `RadioGroup`: "Aumentar o saldo", "Diminuir o saldo" | yes | none | "Escolha se o saldo aumenta ou diminui." | `direction` (`increase`, `decrease`) |
| Produto | all | `ProductCombobox` | yes | the URL's `produto`, else empty | "Escolha o produto." | the line's `product_id` |
| De quem é o estoque (transfers: "Dono" in "De" and in "Para") | all | `PartnerCombobox` with "Estoque da companhia" first | yes | "Estoque da companhia", or the URL's `dono`; with `destino` in the URL (the transfer that covers a balance below zero: `negative-balance.md`, section 6) that is "Para", and "De" is empty | "Escolha de quem é o estoque." | the line's `owner_id` (`null` for the company's own) |
| Safra (transfers: in "De" and in "Para") | grain only | `HarvestSelect` of the product's crop, with "Sem safra" last; each option shows the quantity available for the chosen owner (needs `stock_balance:read`) | yes (a harvest or "Sem safra") | the suggestion below, or the URL's `safra` | "Escolha a safra ou marque Sem safra." | the line's `harvest_id` |
| Quantidade | all | `QuantityInput` in the product's unit (7.2) | yes | the URL's `quantidade` (an integer in the smallest unit), else empty | "Informe a quantidade." · "A quantidade deve ser maior que zero." · "Use até 3 casas decimais." (2 for sc, "Use um número inteiro." for un) · from the API: `insufficient_stock` | the line's `quantity` (integer in the smallest unit) |
| Custo total | entry and adjustment "Aumentar", only for a product that is not grain | `MoneyInput` (7.1) | yes (zero is valid) | empty | "Informe o custo. Use R$ 0,00 se não houver." | the line's `cost` (cents) |
| Usado na safra (opcional) | exit and loss, only for a product that is not grain | `HarvestSelect` of any crop | no | the harvest in progress today when there is exactly one, else empty; the URL's `usada_na_safra` wins | none | `used_in_harvest_id` |
| Companhia de destino | transfer to another company | `Select` of the person's other companies of the same owner; its placeholder is "Escolha a companhia" | yes | empty | "Escolha a companhia de destino." · from the API: `companies_not_same_owner` | the destination line's `company_id` |
| Produto no destino | transfer to another company | `ProductCombobox` over the destination's products, limited to the same category, type, and unit; the one with the same name is preselected when it exists | yes | as said | "Escolha o produto no destino." | the destination line's `product_id` |
| Dono no destino (opcional) | transfer to another company | `PartnerCombobox` over the destination's partners, with "Estoque da companhia" | no | "Estoque da companhia" | none | the destination line's `owner_id` |
| Safra no destino | transfer to another company, grain | `HarvestSelect` over the destination's harvests of the same crop, with "Sem safra" | yes | "Sem safra" | "Escolha a safra ou marque Sem safra." | the destination line's `harvest_id` |
| Motivo | adjustment, loss, "Transferência sem cobrança" and a "Correção" between a partner and the company's stock: required; the others: optional (inside "Mais detalhes") | `Textarea`, 2 rows, no limit shown (10.000 at most) | in those four | empty | "Informe o motivo." · "Use no máximo 10.000 caracteres." (helper: "Explique em poucas palavras o que aconteceu.") | `reason` (cleaned before sending, see below) |
| Comprador (opcional) | exit | `PartnerCombobox` | no | empty | none | `counterparty_id` |
| Data e hora | all (inside "Mais detalhes") | a `fieldset` whose legend is "Data e hora", holding the two fields below side by side from 640 px (the time field 8 rem wide) and stacked under it | no | now | none of its own | `occurred_at` (one instant built from the two) |
| Data (inside "Data e hora") | `DateInput` | `dd/mm/aaaa` | no | today, in Brasília time | "Data inválida. Use dd/mm/aaaa." · "A data e a hora não podem ser no futuro." | the date part of `occurred_at` |
| Hora (inside "Data e hora") | `Input`, `inputMode="numeric"`, `autocomplete="off"`, placeholder "00:00" | `hh:mm`: typing keeps up to 4 digits and puts the colon after the second | no | the current time | "Hora inválida. Use hh:mm." | the time part of `occurred_at` |

The same table by kind, as the form shows it (R = required, o = optional, – = absent):

| Field | Entrada | Saída | Transferência | Ajuste | Perda |
|---|---|---|---|---|---|
| Produto, quantidade | R | R | R | R | R |
| Dono | R | R | in "De" and "Para" | R | R |
| Safra (grain) | R | R | in "De" and "Para" | R | R |
| Custo total (not grain) | R | – | – | R if "Aumentar" | – |
| Usado na safra (not grain) | – | o | – | – | o |
| Comprador | – | o | – | – | – |
| Motivo | o | o | R in "Transferência sem cobrança" and in a "Correção" between a partner and the company's stock, else o | R | R |
| Direção | – | – | – | R | – |
| Data e hora | o | o | o | o | o |

**Rules the screen follows (the API enforces them):**

- **Corrections of the transfer:** "Correção" needs the two sides to differ in owner, harvest, or both (message "Escolha outro dono ou outra safra para o destino."). "Venda" fixes "De" as "Estoque da companhia", asks for one "Safra" for both sides and for the partner who buys under "Para" ("Escolha o parceiro que comprou."); the line under it says "O financeiro cobra a última lousa lançada mais {R$ 10,00} por saca. Se não houver nenhuma lousa, a venda fica sem preço até alguém que pode editar vendas informar." where the amount is the acréscimo da retirada of the finance settings (any member can read it; the default is R$ 10,00), with the link "Ver as configurações" (`/financeiro/configuracoes`). The sale is made in the finance module (`screens/finance/sale.md`) and the conta a receber is the producer's. A "Compra" is never offered here: it comes only from finance.
- **The reason of a "Correção"** (EST-P8, user, 2026-12-29): once both owners are chosen and exactly one is "Estoque da companhia", "Motivo" is required and shown under "Para", and saving without it stops on the field ("Informe o motivo."). Between two partners, or in the company's stock from one harvest to another, it stays optional, inside "Mais detalhes". When a change (a side, the type or the kind) makes it optional again, its error goes away and a text already typed stays, with "Mais detalhes" open, so nothing is sent unseen. Only the owner registers it: anyone else gets the API's 403.
- **"Transferência sem cobrança"** (EST-13, user, 2026-12-29: a producer gives bags to the driver, with nothing in the finance): from one registered partner to another, never the company's stock ("Escolha o parceiro.", "Escolha outro parceiro para receber."), one "Safra" for both sides, the quantity and a required "Motivo", shown under "Para". It writes the same `correction` as "Correção", so the stock changes owner and no sale, title or withdrawal is created; the negative balance is confirmed the same way. The text under the choice: "Passa o estoque de um parceiro para outro. Não cria venda nem conta no financeiro."
- **"Preço por saca" of a "Venda" of grain** (EST-15, user, 2026-12-29), under the buyer, only for who has `sale:update`: a required `MoneyInput` ("Informe o preço por saca.", sent as `price_per_sack`) already filled with the lousa in effect at the sale's moment (`GET /board-prices?in_effect_at=`, needs `board_price:read`) plus the acréscimo. The line under it says "Última lousa mais {R$ 10,00}: {R$ 70,00} por saca.", or "Não há lousa lançada para este produto. Informe o preço." with the field empty. Another price shows the warning "Preço acima (or abaixo) da lousa mais o acréscimo. Fica registrado com os dois preços." and is never refused. The filled price follows the product and the date until the person types one. It replaces the price line below; without `sale:update` there is no field and the line stays.
- **When its conta falls due** (FIN-02; `../finance/default-term.md`), under "Preço por saca": "A conta a receber vence em {data}: {n} dias úteis depois da venda, o prazo padrão da companhia.", or "A conta a receber vence em {data da venda}." without a term, from `GET /finance/default-due?on={data do movimento}`. It follows "Data e hora", and adds "Essa data já passou: a conta nasce vencida. Confira." when that is so. "Calculando o vencimento…" while it loads; not drawn when it can't be read. It is tied to the price by `aria-describedby`, announced politely, and never holds the save.
- **The price line of "Venda"** is the sentence above, with the amount read from the finance settings: `GET /finance/settings` (`finance_settings_get`; any member of the company may read it, and it answers the defaults while nothing was saved) gives `withdrawal_markup_per_sack` in cents, shown as "R$ 10,00". The read starts when "Venda" is chosen and the line appears under the partner field when it answers; while it loads, the line is a short `Skeleton`. If the read fails (or the member's company has no finance module, which never happens today), the line is **not** drawn and nothing is guessed; the rest of the form works. The line is text tied to the partner field with `aria-describedby`. The sentence "Se não houver nenhuma lousa, a venda fica sem preço até alguém que pode editar vendas informar." is true by the finance rules: the sale stays Pendente and is priced when a lousa is posted (`screens/finance/board-prices.md`, `sale.md`).
- **Another company:** the person must hold `stock_entry_exit:create` (or be owner) in both companies; the screen lists only the companies of the same owner (same CPF, or CNPJ with the same first 8 characters), and the API has the last word (`companies_not_same_owner`, 403). Its products, partners, and harvests are read with the destination's company id (Q23). A person with no such company sees the option disabled with "Você não tem outra companhia do mesmo dono." Transfers of weighed grain are not made here: when the grain is weighed at both ends the tickets already record the exit and the entry.
- **What can go below zero (#72; EST-10; user, 2026-12-30):** a partner's balance of any product, on an exit, "Diminuir o saldo" and a "Correção"; and the company's own grain, on those and also on a loss and a "Venda". Always after a confirmation (`negative-balance.md`, section 4). Everything else is refused when the owner does not have the quantity (`insufficient_stock`, "Saldo insuficiente."): the company's other products, a partner's loss and a transfer to another company.
- **Cost:** an entry or an "Aumentar" of a product that is not grain carries the cost the person types, for the whole quantity ("Custo total", with the helper "O valor de toda a quantidade, não o preço de uma unidade. Pode ser R$ 0,00 no saldo inicial."). Under the field, a live line: "Custo por L: R$ 6,10" (the cost divided by the quantity, display only). An exit, loss, decrease, or transfer origin has no cost field: the system takes the average cost out. With the balance loaded (needs `stock_balance:read`), a line shows the estimate "Custo estimado: R$ 7.320,00 (custo médio de R$ 6,10 por L)"; it is an estimate, the system calculates it when it registers.
- **Not allowed here:** a movement of a ticket, a purchase, a reversal (those come from other screens and modules).
- **The harvest of grain is suggested**, and the person can change it. For an entry, as for tickets: the harvest of the product's crop whose period contains the movement's date, else "Sem safra". For an exit, a loss, or a decrease: the oldest harvest of the crop (earliest start, on or before the date; the lower id on the same start, as the server) in which the owner has the whole quantity (any balance while no quantity is typed), else the owner's stock "Sem safra" when it has the whole quantity or no started harvest has grain (user, 2026-12-29: the oldest harvest first, with a free choice). Otherwise nothing is suggested, an earlier suggestion is cleared, and the line under the empty field says "Nenhuma safra sozinha cobre essa quantidade. Escolha de qual safra sai." (proposed text), so the person chooses. Unlike a ticket, a line has one harvest: the suggestion never splits the quantity between harvests. The suggestion is marked "Sugerida" under the field. For a transfer's "De", it is the same as an exit; for "Para", the same as an entry. The suggestion needs the owner's balances (`stock_balance:read`); without that permission there is none, and the field stays empty. Changing the owner or the quantity recalculates the suggestion until the person chooses a harvest by hand, the suggested one too: chosen again in the list, it stays and "Sugerida" goes away.
- **"Disponível"** under the quantity is the balance of the chosen product, owner, and harvest (`GET /stock-balances` with `product_id`, `owner_id` or `company_stock=true`, and `harvest_id` or `without_harvest=true`; no row means 0); with "Usar tudo" (a `link` button) filling the quantity with it. Without `stock_balance:read` the line and the button are absent.
- **Only for the kinds that take stock out.** "Disponível", "Usar tudo", and the "Custo estimado" line exist for an exit, a loss, "Diminuir o saldo" of an adjustment, and the origin of a transfer (in a "Venda", the company's own stock). An entry and "Aumentar o saldo" add stock, so there is no balance to limit them: those kinds show none of the three, and the quantity has only its own messages.
- **"Data e hora"** is prefilled with today and the current time, so the person sees what would be recorded. While the person touches neither field, the request carries no `occurred_at` and the API uses the moment of registration. Touching either one sends both as one instant in Brasília time with its offset. An empty time with a date counts as 00:00. The instant can not be after the moment of the click, and the refusal is shown under "Data" with "A data e a hora não podem ser no futuro." (a time later today is also refused, so the message names both).
- **"Motivo"** takes up to 10.000 characters, counted as sent, with no counter and no stop while typing (the API refuses more, and refuses control characters). Before sending, each run of line breaks or other control characters becomes one space, repeated spaces collapse into one, and the text is trimmed; a text left empty is not sent. The text the person sees in the field is not changed, only what goes to the API.

## Actions

| Action | What it does | Call |
|---|---|---|
| Registrar {entrada, saída, transferência, ajuste, perda} (submit; Enter) | the button is named for the kind ("Registrar saída"). On 201: toast "{Entrada registrada.}" ("Saída registrada.", "Transferência registrada.", "Ajuste registrado.", "Perda registrada."), or, when it left the balance below zero, the one with the balance (`negative-balance.md`, section 4), back to `/estoque/movimentos` | `POST /movements` (`inventory_movement_register`) |
| Registrar e adicionar outro | registers, shows the toast, and keeps the kind, the owner (a transfer's "De" owner), and (for an exit or loss) "Usado na safra"; clears the product, the quantity, the cost, the harvest, and the details ("Data e hora" back to untouched, "Mais detalhes" closed, the unit back to kg); the type of a transfer and the direction of an adjustment are asked again, and a transfer's "Para" goes back to the company's stock; focus on "Produto" | `POST /movements` |
| Usar tudo | fills the quantity with the available balance | none |
| Cancelar | back to `/estoque/movimentos`; with unsaved changes, asks "Descartar as alterações?"; a new one without `movement:read` goes to `/`, and the list in the breadcrumb is not a link | none |

**The request** (`RegisterMovementBody`, confirmed in `openapi.json`). The screen builds one movement with `kind` (never `reversal`), `occurred_at` (defaults to now; it cannot be in the future), `reason`, `counterparty_id`, `used_in_harvest_id`, `transfer_purpose` (`correction` or `sale`; a `purchase` only comes from finance), `direction` (`increase` or `decrease`, only for an adjustment), and `lines`: one line, or two for a transfer, the origin first and the destination second. Each line has `product_id`, `owner_id` (`null` is the company's own stock), `harvest_id`, `quantity` (a positive integer in the smallest unit; the kind and `direction` give the sign), `company_id` (only on a destination line in another company), and `cost` (cents, 0 is valid; only on an entry or an increase of a product outside grain). The origin line is always in the active company. `201` answers the movement with its lines, costs, and names (`MovementBody`).

**Errors and where they go** (`POST /movements`):

| Answer | Where it shows |
|---|---|
| 422 `invalid` with `field` `lines.<i>.<campo>` | `lines.0` is the first line ("De", or the only line) and `lines.1` the destination ("Para"). `lines.<i>.quantity` goes under "Quantidade" (one field serves both lines); `lines.<i>.cost` under "Custo total"; `lines.<i>.product_id`, `.owner_id`, `.harvest_id`, `.company_id` under the picker of that side. `transfer_purpose` under the transfer type, `reason` under "Motivo", `occurred_at` under the date, `direction` under "Direção", `kind` under the kind group |
| 422 `insufficient_stock` (no `field`) | under "Quantidade", with "Disponível" when the balance is known |
| 422 `companies_not_same_owner` | under "Companhia de destino" |
| 422 `harvest_closing_in_force` (only an exit of a producer's grain) | the form's `Alert` with the API's message, which names the closed harvest; what was typed stays |
| 404 `not_found`, with **no `field`** (a product, harvest, partner, or the destination company does not exist where the request says) | the API does not say which one, so the screen does not guess and puts nothing under a field. An `Alert` (destructive) at the top of the form shows the API's message and the button "Atualizar listas"; the product, owner, harvest, and destination pickers are read again, and a chosen option that no longer exists is cleared. Focus goes to the `Alert` |
| 403 `forbidden` (no `stock_entry_exit:create` here or in the destination company, or a transfer between companies from an integration key) | `Alert` destructive at the top with the API's message |
| 409 `conflict` ("registered at the same time") | toast with the API's message; the form keeps what was typed |

## States and texts

| State | What the user sees |
|---|---|
| Opening | the kind group alone, with "Escolha o tipo de movimento para continuar."; with `tipo` in the URL, the form of that kind |
| Loading a prefilled product or owner | the field shows a `Skeleton` for the name |
| Loading the balance | "Disponível:" with a short `Skeleton`; the form is usable meanwhile |
| Submitting | "Registrando…" with `Spinner` on the button; the form disabled |
| 422 `insufficient_stock` | `FieldError` under the quantity: the API's message, then "Disponível: 12.500 kg." when the balance is known |
| 422 `companies_not_same_owner` | `FieldError` under "Companhia de destino": the API's message |
| 404 `not_found` (no `field`: a product, harvest, partner, or destination company that does not exist) | `Alert` destructive at the top with the API's message and "Atualizar listas"; not under any field, because the API does not say which one. The codes `product_not_found`, `harvest_not_found`, and `owner_not_found` belong to the ticket and purchase events, not to this route |
| 422 `invalid` | the API's message under the field in `field` (the table above maps `lines.<i>.<campo>`, `transfer_purpose`, `reason`, `occurred_at`); a field not in the form goes to an `Alert` at the top |
| 403 `forbidden` (for example, no `stock_entry_exit:create` in the destination company) | `Alert` destructive at the top with the API's message |
| 409 `conflict` | toast with the API's message |
| Lost answer (no response, a timeout, a 5xx) | `Alert` destructive at the top of the last step, focused: "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado."; what was typed stays (see "Sending again") |
| Already saved (200), in the form that lost the answer of the key's first request | info toast "Este registro já tinha sido salvo. Nada foi duplicado.", then as a success |
| Already saved (200) in any other case, 422 `idempotency_key_reused`, `idempotency_record_removed` | `Alert` destructive at the top of the last step, focused, with "Este registro já tinha sido salvo. Nada foi duplicado." or the API's message; under it, the link "Ver movimentos", in another tab (only with `movement:read`), and the button "Registrar outro"; what was typed stays |
| A picker without permission | the field says "Você não tem permissão para ver os produtos." (or partners, harvests); a required picker keeps the button disabled, with an `Alert` info at the top |
| No permission | `ForbiddenState` |
| Success | the toasts above; a member without `movement:read` goes to `/`, which opens the first page he can read |

## Sending again

The same rules as in `../finance/title-form.md`, "Sending again". What is particular here:

- The pending key is of the path `/movements`. It is stored apart from the draft of the steps; both stay after a lost answer, also when the member leaves the form before it comes.
- "Registrar outro" after "Registrar e adicionar outro" clears the form for another, opened on the first step with a required question empty; otherwise it goes to the movements.
- **Negative balance:** `confirm_negative_balance` is part of the request, so after the confirmed movement loses its answer, the same values go again already confirmed, and the dialog doesn't come twice. Any other answer, or a change in the form, makes the next request ask again. A form opened again doesn't know that it was confirmed: if the movement was saved, the answer is `idempotency_key_reused`; if not, the dialog asks again. The repeated answer brings no negative balances, so nothing is said about the partner's balance.
- When the member leaves before the refusal that would open the dialog, a toast shows the API's message: nothing was saved.
- After a lost answer or an earlier record the movements, the balances and the harvest costs are read again. "Disponível:" shows the new balance, but the harvests already in the form stay, also the suggested ones, so what goes again is the same movement.

## Responsive

360 px: one column, every field full width at 44 px; the kind options in a 2-column grid; "De" and "Para" stacked, each with its owner and harvest; "Mais detalhes" closed; `FormActions` is a sticky bottom bar with "Cancelar" and the primary button side by side; "Registrar e adicionar outro" moves to an `outline` button under the title. The pickers open as bottom sheets with the search at the top (6.12). The quantity field has `inputMode="decimal"` (`numeric` for `un`); the "Usar tudo" and "Mais detalhes" controls are 44 px high.

The farm manager's route: the link "Registrar uso" on a harvest's costs page opens this form with `tipo=exit` and `usada_na_safra` set, so on the phone the person picks the product and types the quantity: two fields and one tap.

## Accessibility

- Every field has a visible label; the kind and the transfer type are `fieldset`s with legends, and the options are real radios with their one-line explanation tied by `aria-describedby`. "Data e hora" is a `fieldset` too: its legend names the pair, "Data" and "Hora" keep their own labels, and the "00:00" in "Hora" is an example, not its label.
- When the kind changes, the fields that appear or go away are announced politely ("Campos de saída mostrados"), and focus stays on the radio the person used. The "Motivo" that the "Dono" of "Para" brings to a "Correção" is announced too ("Campo do motivo mostrado").
- "Disponível", "Custo por L", "Custo estimado", and "Sugerida" are plain text tied to their field with `aria-describedby`; the cost line updates politely, at most once per second.
- The disabled "Para outra companhia" says why in text, not only in a tooltip.
- After "Registrar e adicionar outro" focus lands on "Produto" and a polite status says "Saída registrada. Formulário limpo."
- After a lost answer or an earlier record, focus goes to the `Alert`, and "Ver movimentos" says that it opens in another tab.

## Acceptance criteria covered

None (no feature spec). Derived from the inventory rules: the five manual kinds; a transfer inside the company needs a purpose that matches its lines, and a `Purchase` never comes from here; a transfer to another company needs the same owner and permission in both; a balance goes below zero only after a confirmation, a partner's of any product or the company's own grain; adjustments and losses need a reason; the cost of an entry or an increase is typed and the cost of a decrease is calculated; grain is kept per harvest, with the suggestion rules of tickets; a movement can say which harvest a supply was used in; the date can not be in the future.

## When the form is converted to steps (6.20)

The largest regular branch (a transfer) has 8 or 9 questions, an exit 6, so this is a **step form** with `StepForm` (`components/shared/step-form.tsx`). A movement is never edited, so there is no edit page. The form values are those of `movement-schema.ts` (`kind`, `transferType`, `direction`, `product`, `productCategory`, `owner`, `harvest`, `quantity`, `cost`, `usedInHarvest`, `destinationCompany`, `destinationProduct`, `destinationOwner`, `destinationHarvest`, `reason`, `counterparty`, `date`, `time`, `whenChanged`).

The "Mais detalhes (opcional)" `Collapsible` stays closed inside the **last data step of each branch** (it counts 1 question there). Because a step's `fields` is a fixed list and a `date` error must never block a step that does not show the date, **the steps are separate definitions chosen by `appliesWhen`**, not one step whose content changes:

| # | `id` | `title` | `fields` | `appliesWhen` | `optional` | `sensitive` | What the step shows |
|---|---|---|---|---|---|---|---|
| 1 | `tipo` | Tipo | `kind`, `transferType`, `direction` | always | no | none | "Tipo de movimento" (the five options and the line under them); for a transfer, "Tipo de transferência"; for an adjustment, "Direção" |
| 2a | `produto` | Produto e quantidade | `product`, `owner`, `harvest`, `quantity`, `cost`, `usedInHarvest`, `reason`, `counterparty`, `whenChanged`, `date`, `time` | `kind !== "transfer"` | no | none | "Produto"; "De quem é o estoque"; "Safra" (grain); "Quantidade" with "Disponível", "Usar tudo", and "Custo estimado"; "Custo total" (an entry, or an increase, of a product that is not grain); "Usado na safra" (an exit or a loss of a product that is not grain); "Motivo" (an adjustment or a loss, outside the `Collapsible`); then "Mais detalhes (opcional)": "Comprador" (an exit), "Motivo" (the other kinds), "Data e hora" |
| 2b | `origem` | Produto e quantidade | `product`, `owner`, `harvest`, `quantity` | `kind === "transfer"` | no | none | the same fields for the side that gives ("De"): "Produto", "Dono" (not for a "Venda", whose "De" is the company's stock), "Safra" (grain; for a "Venda" it is the one "Safra" of both sides), "Quantidade" with "Disponível" and "Usar tudo" |
| 3 | `destino` | Para onde | `destinationOwner`, `destinationHarvest`, `destinationCompany`, `destinationProduct`, `reason`, `whenChanged`, `date`, `time` | `kind === "transfer"` | no | none | by the type of transfer: **Correção**, "Dono" and "Safra" under "Para", then "Motivo" when exactly one side is the company's stock; **Venda**, the partner who bought and the price line; **Para outra companhia**, "Companhia de destino", "Produto no destino", "Dono no destino", "Safra no destino"; then "Mais detalhes (opcional)": "Motivo", "Data e hora" |

So a non-transfer movement has 2 steps (`tipo`, `produto`) and a transfer has 3 (`tipo`, `origem`, `destino`). The worst branch of step 2a has 6 questions (an adjustment that increases a product that is not grain: product, owner, quantity, cost, reason, and the closed details); it is accepted because the `Collapsible` counts 1 and the quantity's helper lines are not questions.

- **Props.** `mode="steps"`, `formId="movimento"`, `draftVersion=1`, no `review` (the consequences, "Disponível" and "Custo estimado", are already on the step that asks the quantity). `submitLabel` is the verb of the kind chosen ("Registrar entrada", "Registrar saída", "Registrar transferência", "Registrar ajuste", "Registrar perda"; "Registrar movimento" while none is), `pendingLabel` "Registrando…". `hasPreset` is true when the URL carries any of `tipo`, `produto`, `dono`, `safra`, `usada_na_safra`, `destino`, `quantidade`, so a link's purpose is never replaced by an old draft.
- **`another`** (`label` "Registrar e adicionar outro", `pendingLabel` "Registrando…"): `announcement` is the kind's sentence plus "Formulário limpo." ("Entrada registrada. Formulário limpo.", "Saída registrada. …", "Transferência registrada. …", "Ajuste registrado. …", "Perda registrada. …"), built from the kind at render time. The submit handler, when `another` is true, resets the form to: the kind and the owner kept (a transfer's "De" owner), "Usado na safra" kept for an exit or a loss, everything else back to its default (product, quantity, cost, harvest, details with `whenChanged` false, the type of transfer and the direction null, a transfer's "Para" back to the company's stock, the unit back to kg). The component then reopens on the first step that fails validation: `produto` for an exit or a loss or an entry, `tipo` for a transfer or an adjustment (their type and direction are asked again), as the spec says.
- **Opening.** The first step whose `fields` fail validation. A link with `tipo=exit&usada_na_safra=…` (the farm manager's "Registrar uso") has a valid step 1, so the form **opens on `produto`**: the product and the quantity, then "Registrar saída", which is the same two fields and one tap as before. `tipo=transfer` or `tipo=adjustment` still opens on `tipo`, for the type or the direction.
- **The list of steps changes** when the kind moves between a transfer and anything else (the component says "Agora são {n} etapas."); values typed in a step that is dropped stay in the state and are not sent.
- **Sensitive:** none. "Motivo" is free text and stays in the draft; the product, owner, and harvest are ids.
- **`apiErrors`.** Keep the map of today (`lines.0.*` and `lines.1.*` to `quantity`, `cost`, `product`, `owner`, `harvest`, `destinationOwner`, `destinationHarvest`, `destinationProduct`, `destinationCompany`; `transfer_purpose` to `transferType`; `occurred_at` to `date`; `counterparty_id`; `used_in_harvest_id`; and the codes `insufficient_stock` to `quantity`, `companies_not_same_owner` to `destinationCompany`). The step that holds the field comes from `fields`, so the form goes back to it with the message under the field. `forbidden` is `"alert"` (the component's destructive `Alert` on the step where the person is). The 404 `not_found` with no field is `"none"` and keeps the screen's own `Alert` with "Atualizar listas": render it at the top of **both** last steps (`produto` and `destino`), since a save happens only there.
- **Details.** "Disponível" needs `stock_balance:read`. A required picker the member may not read stays empty, so the step's own validation ("Escolha o produto.") keeps the person on that step, and the `Alert` (info) of the states table shows at the top of the step; `StepForm` has no way to disable the save button, and none is needed. The unit `Select`, "Usar tudo", and the harvest suggestion work as in the spec, inside `produto` and `origem`. Phone: the kind options stay a 2-column grid of 44 px; the sticky bar and the "Registrar e adicionar outro" button (outline, at the end of the content) are the component's.

## Open points

- The request's body is confirmed in `openapi.json` (see Actions). Names and units (Q15) were answered by the API. How the form reads the destination's catalogs is Q23, still open in `design-system.md`, 14.2: the API accepts the destination's id in `X-Company-Id` for a user who belongs to both companies, and has no route for the destination's choices.
- The "Sale" transfer stays here: with the finance screens designed (#9, #10), it is the way a producer buys, at the lousa plus the acréscimo, the grain he wants to withdraw above his balance (`crates/finance/docs/purchases-sales-withdrawals.md`, The stock and the money). The finance screens do not create sales; they price the ones the stock makes (`screens/finance/sale.md`).
- A date cleared while the time is still filled sends no `occurred_at` at all (the API uses the moment of registration), so the time is ignored without a message. Whether the form should ask for the date instead ("Informe a data.") is open (Q74 in `design-system.md`, 14.2).
- The suggestion of the harvest for an exit asks the owner's balances by harvest; with many harvests it is one request (`GET /stock-balances?product_id=&owner_id=`, or `company_stock=true` for the company's own stock). The API hides balances at zero, so a harvest with no row has nothing available: "Disponível" reads 0 there, and the option shows "0 kg".

## Defensivos and fertilizantes in a Farm (FAZ-31)

Step "Produto e quantidade", kind "Saída", company Fazenda, product of category `agrochemical` or `fertilizer`, owner "Estoque da companhia": the field "Usado na safra" is not shown nor sent, and, while there is no buyer, under "Produto" an `Alert` (info, `role="status"`) "Defensivo e fertilizante só saem do estoque pela aplicação no talhão. Em venda ou devolução ao fornecedor, informe o comprador em “Mais detalhes”." with the link "Registrar aplicação" (`/lavoura/aplicacoes/nova`; without `field_application:create`, `harvest:read`, `field:read` and `product:read` the text has no link). Saving without a buyer is refused by the API (`application_required`), shown as the form's alert. In kind "Perda" (user, 2026-12-30) the field "Usado na safra" is not shown nor sent either, because the API refuses it, and there is no alert: a loss without a harvest is registered as always. With a partner as owner nothing changes.

## A Venda on a farm (2026-12-30)

A farm has no lousa and no finance settings, so its "Venda" reads neither and no text names them. With `sale:update`, "Preço por saca" of a grain opens empty, and the only line under it is when the conta falls due: the day of the sale, because a farm has no terms. Otherwise the line under the buyer says "A venda fica sem preço até alguém que pode editar vendas informar.", without the link to the settings.

## Last lousa (user, 2026-12-29)

The "Preço por saca" of a "Venda" is filled with the last lousa posted plus the markup, also for a backdated movement. The sentences read "O financeiro cobra a última lousa lançada mais {acréscimo} por saca. Se não houver nenhuma lousa, a venda fica sem preço até alguém que pode editar vendas informar." and "Última lousa mais {acréscimo}: {preço} por saca.".
