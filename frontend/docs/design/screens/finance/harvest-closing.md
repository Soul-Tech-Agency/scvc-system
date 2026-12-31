# Fechamento da safra

**Route:** `/comercial/fechamentos-de-safra/{id}` · **Layout:** App · **Users:** the owner or manager (what did the harvest end at, exactly as it was closed; reopens it), the financial clerk (follows the sobra técnica and the tickets that became sales) · **Permission to open:** owner or `finance_report:read`; the links inside show only to those who may read their targets; **reopening (slice 2) is the owner's only**, with no permission code of its own · **Company kinds:** grain merchant only (on a farm the page shows the "not available" state, 6.7, without calling the API; company-kinds.md)

Rules: `backend/crates/finance/docs/harvest-position.md` (The sobra técnica, The closing: `HarvestClosing`, `SurplusStatus`, `OwnerGroup`, Usecases: closing get, Routes, Errors), `backend/crates/inventory/docs/tickets-and-purchases.md` (A harvest's sobra técnica: the adjustment is not reversible), `backend/crates/weighing/docs/stock.md` (the repost of the sobra's tickets), `docs/product/features/harvest-close.md` (#32, slice 1; slice 2, reopening, as the user decided it: the owner reopens, the sobra and its sales stay, only the figures are redone; the module's docs describe it in `harvest-position.md`, The closing, Reopening). Contract: `GET /harvest-closings/{id}` (`finance_harvest_closing_get`, confirmed when the backend is built) and `POST /harvest-closings/{id}/reopen`. Patterns: `design-system.md` 3.5 (Detail), 6.6, 6.7, 6.9, 6.13, 7.1, 7.2, 7.4, 8, 9; `HarvestProductFigures` (`harvest-position.md`).

## Purpose

A closing is a picture: what the harvest's position was at the moment the owner closed it, kept and never recomputed. This page shows it **exactly as it was kept**, and follows the one part that is still moving after the click: the sobra técnica, which the stock records and the scale reposts a moment later. One job: **read what was closed, and know whether the sobra reached the stock.**

The page is reached from Estoque > Safras (the list's row actions and the harvest's page) and from the stock movement of its sobra.

**Slice 2: reopening.** The user decided the owner can reopen a closing and close the harvest again, and that **reopening keeps the sobra and its sales** (the grain physically left, so nothing of it is undone) **and only redoes the figures**. So reopening here is small and honest: the closing leaves force and stays in the history with who reopened it, when, and why; the harvest can be closed again with the numbers of then; and the new closing adds only the loads refused after the earlier one, carrying the sobra already recorded as "Sobra já lançada". The page gets one new action ("Reabrir safra"), one dialog, a "reopened" state of the page, and the list of the harvest's closings.

## Layout

Desktop, the closing of the feature's example (AC-2), the sobra recorded:

```
+------------------------------------------------------------------------------+
| Safras / Soja 2025/26 / Fechamento                                          |
|                                                                              |
| Fechamento da safra Soja 2025/26                             [ Mais ações v]|
| Fechada em 30/04/2026 por Ana Souza.                                         |
|                                                                              |
| (i) Estes números ficaram guardados em 30/04/2026 e não mudam, mesmo que a   |
|     safra continue recebendo vendas e tickets da balança.                    |
|                                                                              |
| Resultado total                                                              |
| R$ 60.598,00                                                                 |
| Resultado bruto R$ 19.000,00  +  Sobra técnica R$ 41.598,00                  |
|                                                                              |
| Soja                                                                         |
| [ the result, the coverage and the owners of the position page, with the     |
|   numbers of AC-2: Comprado 4.000,00 sc a R$ 115,50 / sc, Vendido 4.000,00   |
|   sc a R$ 120,25 / sc, Ganho por saca R$ 4,75 / sc, Resultado bruto         |
|   R$ 19.000,00, A entregar 1.000,00 sc, A receber 500,00 sc, Faltam 500,00   |
|   sc para cobrir as vendas, Da casa 31.705,00 sc (Magno, Clovito),           |
|   Terceiros 2.000,00 sc (João, Pedro), Total no silo 33.705,00 sc ]          |
|                                                                              |
| Sobra técnica de Soja                      [Lançada no estoque]              |
| 346,65 sc (20.799 kg) × R$ 120,00 / sc = R$ 41.598,00                        |
| Ver o ajuste no estoque                                                      |
| +--------------------------------------------------------------------------+ |
| | Ticket    Quantidade                                                     | |
| | 1201      250,00 sc   15.000 kg     Ver o ticket                         | |
| | 1202       96,65 sc    5.799 kg     Ver o ticket                         | |
| +--------------------------------------------------------------------------+ |
| As cargas voltam para o estoque logo depois do ajuste e viram vendas aos     |
| compradores. Veja a situação de cada uma no ticket.                          |
|                                                                              |
| Cargas pesadas depois do fechamento não entram aqui: elas saem do estoque    |
| mesmo sem saldo. Se o estoque da companhia ficar negativo nesta safra,       |
| registre a entrada que falta ou um ajuste de estoque, ou reabra a safra e    |
| feche de novo. Compra e ticket manual só entram com a safra reaberta.        |
+------------------------------------------------------------------------------+
```

`max-w-3xl`, the Detail template (3.5). "Resultado total" is the page's first figure (`text-3xl`, as on the capacity panel), with its two parts under it. The figures of each product are `HarvestProductFigures` in `kept` mode: the words and layout of the position page, **without** the links to today's lists, and with the owners' totals added up from the kept balances (integers of grams, so the sums are exact). "Faltam {x} sc para cobrir as vendas" is `secondary` with `Info`, not a warning, while the harvest has a closing in force, this one or a later one (user, 2026-12-27); with none, it is the `warning` of the position page.

Phone (360 px): the title in two lines (the name, then the badge); the figures as the position's phone layout; the sobra as labelled pairs with the badge on its own line; the loads as blocks ("Ticket 1201", the quantity, "Ver o ticket" at 44 px).

## The sobra's situation

Each product with a sobra has a status block with a badge (6.9) that follows what the stock answered:

```mermaid
stateDiagram-v2
    direction LR
    state "Aguardando o estoque (requested)" as Requested
    state "Lançada no estoque (recorded)" as Recorded
    state "Não lançada no estoque (rejected)" as Rejected
    [*] --> Requested: Fechar safra
    Requested --> Recorded: o estoque registrou o ajuste
    Requested --> Rejected: o estoque recusou
```

| `surplus_status` | Badge | The block says |
|---|---|---|
| `Requested` | **Aguardando o estoque** (`info`, `Hourglass`) | "O estoque está registrando a sobra. Costuma levar poucos segundos." plus the wait of 6.13 |
| `Recorded` | **Lançada no estoque** (`success`, `CheckCircle2`) | "O estoque da companhia ganhou {346,65 sc} de {Soja}." with the link "Ver o ajuste" (`/estoque/movimentos/{surplus_movement_id}`, owner or `movement:read`) and the sentence about the loads (below) |
| `Rejected` | **Não lançada no estoque** (`destructive`, `XCircle`) | the cause and what to do, below |
| none (no sobra) | no badge | "Sem sobra técnica nesta safra." (when the closing took loads and the company's balance covered them: "Sem sobra técnica: o estoque da companhia já cobria as cargas.") |

**Nothing taken as sobra, of any grain** (`missing_quantity` not `null`): the block is titled "Cargas recusadas de {produto}" and has no badge. With something missing: "Falta entrada: {246,65 sc} ({14.799 kg})", "Quando a safra foi fechada, estas cargas estavam recusadas por falta de entrada e sem venda. Veja a situação de cada uma no ticket.", "Para virarem venda, registre a entrada que falta e relance cada ticket. O fechamento vai aparecer como desatualizado; para atualizar os números, reabra e feche de novo. Se a entrada for uma compra ou um ticket manual, ou se a carga for um ticket manual, um dono precisa reabrir a safra antes: registre a entrada e feche de novo, e as cargas são lançadas no fechamento." (who isn't an owner reads "… para atualizar os números, peça a um dono para reabrir a safra e feche de novo. …"), and the table of the loads with `refused` `lacks_entry` (hidden caption "Cargas que ficaram sem entrada, de {produto}"). The loads with `left_out` come after "Quando a safra foi fechada, estas cargas foram deixadas de fora." (somebody may have posted them again since: the ticket says it) in their own table (hidden caption "Cargas deixadas de fora, de {produto}"), with no entry asked. The loads posted again, beside any of these, come after "As outras cargas cabiam no estoque da companhia e foram lançadas de novo." in their own table. With no refused load kept, "O estoque da companhia já cobria as cargas." or, with no load, "Nenhuma carga ficou sem entrada.". With something missing and no load that lacks an entry (the company's own negative), the block is titled "Estoque negativo de {produto}" and says "Quando a safra foi fechada, o estoque da companhia estava negativo. O saldo volta ao certo quando a entrada que falta for registrada." A sobra with loads left out shows them in the same "Cargas deixadas de fora" table.

**A rejected sobra** (AC-9): an `Alert` `destructive` (`role="status"`) inside the block with the title "A sobra não foi lançada no estoque" and, by `surplus_rejection_code`:

| Code | Text |
|---|---|
| `invalid` | "O estoque não aceitou a quantidade da sobra." |
| `product_not_found` | "O produto {Soja} não existe mais no estoque." |
| `harvest_not_found` | "A safra {Soja 2025/26} não existe mais no estoque." |
| any other | "O estoque recusou a sobra." and, in `text-muted-foreground`, "Código: {código}" |

Then, always: "O fechamento continua guardado, mas as cargas continuam recusadas pelo estoque. Registre a sobra à mão com um ajuste de estoque e relance os tickets. Se a carga for um ticket manual, um dono precisa reabrir a safra antes." with the buttons "Registrar ajuste" (`outline`; owner or `movement:create`; goes to `/estoque/movimentos/novo?tipo=adjustment&produto={product_id}&dono=companhia&safra={harvest_id}`, the form opens with the kind, the product, the owner, and the harvest chosen) and, per load, "Ver o ticket".

**The loads** ("Sobra técnica" lists the closing's tickets of the product): a small real table with the hidden caption "Cargas que formaram a sobra de {produto}", the columns Ticket (`ticket_scale_code`), Pesado em (`second_weighing_at`), Comprador (`customer_name`, "—" when there is none), Quantidade (`Quantity`, sc and kg), and the link "Ver o ticket" (`/balanca/tickets/{ticket_id}`, owner or `ticket:read`). The sentence under the table, when the status is `Recorded`: "As cargas voltam para o estoque logo depois do ajuste e viram vendas aos compradores. Veja a situação de cada uma no ticket." The page does not read the tickets' own situation (one call per ticket would be the price of a column); the link is the way.

## Reopening (slice 2)

Reopening takes a closing out of force. Nothing the closing did to the stock or to the sales is undone: the sobra stays recorded and its loads stay sold. What reopening does is let the owner close the harvest again with the figures of that day.

```mermaid
flowchart TD
    A["Fechamento em vigor"] -->|"Reabrir safra (dono) e motivo"| B["Fechamento reaberto: fica no histórico"]
    B --> C["Safras: a safra não tem fechamento em vigor"]
    C -->|"Fechar safra"| D["Prévia: só o que saiu além do estoque e ainda não virou sobra"]
    D -->|"Confirmar"| E["Novo fechamento em vigor"]
    B -.->|"a sobra e as vendas das cargas continuam"| F["Estoque e vendas: sem mudança"]
```

**Who and when.** Only an owner (`ReopenHarvestClosingUseCase`: owner only; there is no new permission). Only a closing in force (`status` `closed`) can be reopened. While a sobra of the closing is still `Aguardando o estoque`, the menu item is disabled with its reason, because the closing is about to change on its own (the API refuses too: 422 `harvest_closing_surplus_pending`). A closing with a sobra `Não lançada no estoque` can be reopened, and its loads are proposed again by the next closing. Reopening publishes no event and touches nothing in the stock or in the sales.

**The dialog "Reabrir a safra" (`Dialog`, because it has a field).** Opened from "Mais ações > Reabrir safra".

```
+--------------------------------------------------------------+
| Reabrir a safra Soja 2025/26?                           [x]  |
| O fechamento de 30/04/2026 sai de vigor e fica no histórico. |
|                                                              |
| • A sobra técnica e as vendas das cargas continuam como      |
|   estão: o grão já saiu.                                     |
| • Você poderá fechar a safra de novo, com os números de      |
|   então. A sobra já lançada entra no resultado do novo       |
|   fechamento; só o que mais tiver saído além do estoque da   |
|   companhia pode virar sobra nova.                           |
| • Compras, retiradas e tickets digitados à mão, e o estorno  |
|   de uma compra ou de um movimento digitado à mão, voltam a  |
|   ser aceitos. Vendas e tickets da balança continuam como    |
|   antes.                                                     |
|                                                              |
| Motivo da reabertura                                         |
| [__________________________________________________]        |
|                                                      0/500   |
| Fica registrado com o seu nome, a data e o motivo.           |
|                                                              |
|                     [ Cancelar ] [ Reabrir safra ]           |
+--------------------------------------------------------------+
```

`sm:max-w-lg`; below 640 px full width at the bottom, with rounded top corners and a stacked footer, the confirm on top (6.4). The confirm button is `default`, not destructive: nothing is removed, the closing is kept. Pending "Reabrindo…", both buttons disabled; the dialog does not close until the API answers. Focus starts in the reason and returns to the "Mais ações" button, or to the page heading when the button is gone.

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Motivo da reabertura | `Textarea`, 3 rows, no counter | yes | empty; autofocus | "Informe o motivo da reabertura." · "Use pelo menos 10 caracteres." · "O motivo é longo demais. Resuma o texto." (only past the technical ceiling) (counted without the spaces at the ends, as in a ticket's correction) | `reason` |

The limits are the API's: at least 10 characters after trimming (user, 2026-12-29), with 500 as a technical ceiling that the screen does not show, line breaks allowed (so the field is a `Textarea` and Enter is a line break).

**Success** (200 with the closing now reopened): the dialog closes, the toast says "Safra reaberta.", and the page shows the reopened state below. **Errors:** 422 `invalid` on `reason` under the field; 422 `harvest_closing_reopened` ("Este fechamento já foi reaberto em {dd/mm/aaaa}."), 422 `harvest_closing_surplus_pending` ("O estoque ainda está lançando a sobra deste fechamento. Tente de novo em instantes."), and 409 `conflict` (a reopening and a closing at the same moment, by the closing's version) as an `Alert` destructive inside the dialog with the API's message and the button "Atualizar" (reads the closing again and closes the dialog); 404 `not_found` as the not-found state; 403 as a toast, with the member's permissions refreshed (section 8); network failure as an `Alert` destructive "Sem conexão com o servidor. Confira a internet e tente de novo." with what was typed kept.

**The reopened state of the page.** The closing stays readable, exactly as kept, with:

- the badge `Reaberto` (`secondary`, `Undo2`) in the header, beside `Parcial` when it applies;
- the notice (an `Alert` `warning`, `role="status"`) in place of the usual one: title "Este fechamento foi reaberto", text "Reaberto em {12/05/2026} por {Ana Souza}. Motivo: {texto}. Os números abaixo são os que ficaram guardados em {30/04/2026}; a sobra e as vendas das cargas continuam como estão." (`reopened_at`, `reopened_by_name`, `reopen_reason`; "Ex-membro" when the name is `null`). The reason is shown only on the page, never in a toast or a live message;
- "Fechar safra de novo" in the header (above), or, when the harvest already has another closing in force, the line "Esta safra já tem outro fechamento em vigor." with the link "Ver o fechamento em vigor";
- no "Reabrir safra" (it is already reopened);
- only what was kept, with nothing to do about it: the quantity missing, the loads and why the sobra was refused stay, without "Para virarem venda, …", "O saldo volta ao certo …", "O fechamento continua guardado, …", "Registrar ajuste" and the last line. What still lacks is proposed again by the next closing, and an entry typed from an old closing would count twice.

**The harvest's closings (history).** When the harvest has two or more closings, a section "Fechamentos desta safra" ends the page: a real table with the hidden caption "Fechamentos da safra {nome}" and the columns Fechada em (`DateTime`), Por, Situação (`status` `closed` is `Em vigor`, `success`, `CheckCircle2`; `reopened` is `Reaberto`, `secondary`, `Undo2`), Resultado total (`Money`, right-aligned), and the link "Ver" to each closing (the page's own row is plain text with `aria-current="page"`). The newest is first. It is the history the user asked to keep: no closing is ever overwritten or removed.

**A new closing after a reopening** is the same page as any (`harvest-closing-form.md`): it keeps the numbers of its own day. Its preview counts only what went out beyond the stock and isn't a sobra yet: the company's own balance below zero, which a load weighed after the closing leaves, and the loads still refused, the ones left out or without an entry included. The sobra the reopened closings already recorded comes in as **"Sobra já lançada"** (`carried_surplus_quantity`, `carried_surplus_value`): it is never recorded again, and it **counts in the new closing's "Resultado total"**, because its sales enter "Vendido" but the gross result counts only the sacas both bought and sold, so the harvest's result in force would otherwise lose the sobra's value. On the new closing's page the product's sobra block shows two lines: "Sobra já lançada: {346,65 sc} (20.799 kg) · {R$ 41.598,00}" (with the helper "Vem de um fechamento reaberto.") and, below it, the new "Sobra técnica" as any closing shows it.

**The API (settled in the module's docs).**

| Part | What it is |
|---|---|
| Route | `POST /harvest-closings/{id}/reopen` with `{ reason }`; `finance_harvest_closing_reopen` follows the module's pattern; owner only; no event |
| The closing | carries `status` (`closed`, the closing in force, or `reopened`), `reopened_at`, `reopened_by_name`, `reopen_reason`; `GET /harvest-closings?harvest_id=` answers every closing of the harvest, the one in force and the reopened ones, newest first, and filters by `status` |
| The position | `closing` is the one in force, or `null` after a reopening |
| Errors | 422 `harvest_closing_reopened`, 422 `harvest_closing_surplus_pending`, 409 `conflict` |
| Audit | the reopening is audited with who, when, and the reason; the reason is a text the user typed, so it is marked as personal data like any reason |

## Waiting for the stock (6.13)

While any product has `surplus_status` `Requested`, the page reads the closing again every 3 seconds, up to 40 times (2 minutes), paused while the tab is hidden. When each status settles, a hidden polite status says "Sobra de Soja: lançada no estoque." or "Sobra de Soja: não lançada no estoque." There is no second toast (the person got "Safra fechada." when they closed). When the time runs out the badge stays and the block adds "O estoque ainda não respondeu. Isso pode levar alguns minutos." with the `outline` `sm` button "Atualizar". The wait never blocks the page: the figures are final from the first second.

## Components

`PageHeader` with `Breadcrumb`, `Alert` (the notice, the rejection), `Badge` (6.9), `HarvestProductFigures` (`kept`), `Table`, `Money`, `Quantity`, `DateTime`, `Button`, `Skeleton`, `Spinner`, `Empty`, `RequirePermission`.

## Header

| Part | Content |
|---|---|
| Breadcrumb | "Safras / {safra} / Fechamento": the list (`/estoque/safras`) and the harvest (`/estoque/safras/{harvest_id}`); below 640 px a single link to the harvest. Hidden from who may not read the harvests |
| Title | "Fechamento da safra {harvest_name}" |
| Badge | `Parcial` (`warning`, `TriangleAlert`; title "Havia compras ou vendas sem preço quando a safra foi fechada.") when `partial`; `Desatualizado` (`warning`, `TriangleAlert`; title "O estoque da safra mudou depois do fechamento.") when `outdated`; absent otherwise |
| Description | "Fechada em {closed_at} por {closed_by_name}." with the date as `dd/MM/yyyy`; "Ex-membro" when the name is `null` |
| Menu "Mais ações" (`MoreHorizontal`, slice 2, **owner only**) | "Reabrir safra" (opens the dialog below), shown while the closing is in force. Disabled with the second line "Espere o estoque responder." while any sobra is `Aguardando o estoque`. Absent for anyone who is not an owner (the menu itself is then absent). The menu button is named "Mais ações do fechamento" |
| Button on a reopened closing (owner or `harvest_closing:create`) | "Fechar safra de novo" (`default`), only when the harvest has no closing in force; goes to `/comercial/fechamentos-de-safra/novo?safra={harvest_id}`. When another closing is already in force, the page says so with the link "Ver o fechamento em vigor" |

A closing is never removed. In slice 1 (until reopening ships) the page has no menu and only the first button.

## Content

| Block | Content | API field |
|---|---|---|
| The notice | `Alert` `info`: "Estes números ficaram guardados em {30/04/2026} e não mudam, mesmo que a safra continue recebendo vendas e tickets da balança." When `outdated`, in its place an `Alert` `warning` (`role="status"`): title "Este fechamento está desatualizado", text "O estoque da safra mudou depois do fechamento. Os números abaixo são os que ficaram guardados em {30/04/2026}. Para guardar os números de agora, reabra a safra e feche de novo." (who isn't an owner: "…, peça a um dono para reabrir a safra e feche de novo.") | `closed_at`, `outdated` |
| Resultado total | `Money` in `text-3xl`; below, "Resultado bruto {R$ 19.000,00} + Sobra já lançada {R$ 41.598,00} + Sobra técnica {R$ 10.000,00}", each part shown only when it exists (a closing with no sobra shows only the bruto; "Sobra já lançada" only after a reopening; with no result, only the sobras); "—" with the hidden text "não calculado" when none exists | `total_result`, and the products' `gross_result`, `carried_surplus_value`, `surplus_value` |
| Per product (an `h2` with its name) | the figures (`kept`), then the sobra block | `products[]` and `owners[]` filtered by `product_id` |
| Parcial explanation | when `partial`, under the notice: "Havia {n} sc sem preço quando a safra foi fechada: o resultado é parcial." per product with `bought_unpriced` or `sold_unpriced` above 0 (the figures show them too) | `bought_unpriced`, `sold_unpriced` |
| The sobra | after a reopening, first the line "Sobra já lançada: {quantity} · {value}" (the sobra the reopened closings recorded); then the quantity in sc and kg, the price per saca, the value; the status; the loads | `carried_surplus_quantity`, `carried_surplus_value`, `surplus_quantity`, `surplus_price_per_sack`, `surplus_value`, `surplus_status`, `surplus_movement_id`, `surplus_rejection_code`, `tickets[]` |
| The last line | "Cargas pesadas depois do fechamento não entram aqui: elas saem do estoque mesmo sem saldo. Se o estoque da companhia ficar negativo nesta safra, registre a entrada que falta ou um ajuste de estoque, ou reabra a safra e feche de novo. Compra e ticket manual só entram com a safra reaberta." (AC-10; who isn't an owner reads "… ou um ajuste de estoque, ou peça a um dono para reabrir a safra e fechar de novo. …"), shown when the company is a cerealista and the closing is in force. A scale load weighed after the closing enters whatever the balance (`harvest-position.md`, The sobra técnica); a purchase and a manual ticket dated in the harvest are refused until it is reopened | none |

The balances (owners) of a closing are kept "as before the sobra", and the sobra apart (the decision): the owners table never includes it, and the sentence under it says so: "Saldos de antes da sobra. A sobra fica à parte." The group "Da casa" is the one the sócios defined **at the closing**, not today's; the line under the owners therefore does not offer "Mudar os sócios".

A closing keeps no figure of contracts by value, which have no sacas. So, under the coverage of each product, every kept closing says it, with or without such contracts: "Contratos por valor não entram nestas sacas. O que falta neles hoje está em Contratos." It has no link, as the other figures of this page.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | reads the closing; asks again while a sobra is `Requested` (above) | `GET /harvest-closings/{id}` (`finance_harvest_closing_get`) → `id`, `status`, `harvest_id`, `harvest_name`, `harvest_starts_on`, `harvest_ends_on`, `closed_at`, `closed_by_name`, `reopened_at`, `reopened_by_name`, `reopen_reason`, `partial`, `total_result`, `products` (each with `product_name`, the figures from `bought` to `uncovered`, `carried_surplus_quantity`, `carried_surplus_value`, and the sobra's fields), `owners` (each with `product_id`, `owner_id`, `owner_name`, `quantity`, `group`), `tickets` (each with `ticket_id`, `product_id`, `quantity`, `ticket_scale_code`, `second_weighing_at`, `customer_name`); quantities in grams, money in cents. Owner or `finance_report:read` |
| Atualizar (after the wait ran out) | reads the closing again | the same call |
| Ver o ajuste, Ver o ticket, Registrar ajuste | navigate | none |
| Reabrir safra (slice 2, owner) | the dialog of "Reopening": on 200 it closes, the toast says "Safra reaberta.", and the page shows the reopened state; the position, the harvest's other pages, and the list of closings are asked again | `POST /harvest-closings/{id}/reopen` with `{ reason }` (`finance_harvest_closing_reopen`; owner only) |
| Fechar safra de novo (slice 2) | goes to the closing form of the same harvest | none |
| The history (slice 2) | reads every closing of the harvest to draw "Fechamentos desta safra" | `GET /harvest-closings?harvest_id=&per_page=100` (`finance_harvest_closing_list`, `finance_report:read`) |

## States and texts

| State | What the user sees |
|---|---|
| Loading | the breadcrumb and the title area at once; skeleton of the notice, the total, and one product block |
| Loaded | as in the layout |
| Waiting for the stock | the badge `Aguardando o estoque`, the live read, the settled state, and, after 2 minutes, the line and "Atualizar" |
| Sobra rejected | the `Alert` and the buttons above; the closing is complete otherwise |
| Reopened (slice 2) | the badge `Reaberto`, the warning notice with who, when, and why, "Fechar safra de novo" (or the link to the closing in force), and the history; the figures are the kept ones |
| Reopening in progress (slice 2) | the dialog's "Reabrindo…" with both buttons disabled; the page behind stays as it was |
| Reopening refused (slice 2) | the errors listed under "Reopening": a field message under the reason, or an `Alert` in the dialog with "Atualizar" |
| One closing only | no history section |
| Not found (another company's, or an id that does not exist) | `Not found` state (6.7): title "Fechamento não encontrado", text "Confira o endereço ou volte para as safras.", button "Voltar para safras" (`/estoque/safras`) |
| Error loading | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| A name the member may not open (a ticket, a movement) | plain text instead of the link |
| A partner that was removed | "Parceiro removido" in `text-muted-foreground` where `owner_name` is `null` |
| Network failure while waiting | the old state stays; the line "Não foi possível atualizar. Confira a internet e tente de novo." with "Atualizar"; no toast |
| Success | none: the page reads (the toast "Safra fechada." belongs to the form) |

## Responsive

360 px as above. The wait never changes the layout under the finger: the status block keeps its place and only its badge and text change.

## Accessibility

- `h1` "Fechamento da safra Soja 2025/26"; "Resultado total" and each product are `h2`; the sobra block is an `h3`; `<title>` "Fechamento da safra Soja 2025/26 · {APP_NAME}".
- Real tables with hidden captions; the sobra's equation ("346,65 sc (20.799 kg) × R$ 120,00 / sc = R$ 41.598,00") is one line of text; the status is a word with an icon, never color alone; the badge `Parcial` carries its explanation in `title` and, as text, in the "Parcial explanation" line, because a `title` alone does not reach everyone.
- The wait follows 6.13: hidden polite statuses when a status settles, `aria-busy` while reading again, no focus moved.
- A link's name says where it goes ("Ver o ticket 1201", "Ver o ajuste no estoque").
- Reopening (slice 2): the dialog has a title and a description, focus starts in the reason, the error under the reason is tied by `aria-describedby`; the disabled menu item keeps its reason as visible text ("Espere o estoque responder."); after "Safra reaberta." a hidden polite status says "Fechamento reaberto. Você pode fechar a safra de novo."; the badge `Reaberto` is a word with an icon; the history is a real table with `aria-current="page"` on the page's own row.

## Acceptance criteria covered

From `docs/product/features/harvest-close.md`:

| AC | Where |
|---|---|
| AC-2, AC-3 (what the closing keeps: balances, bought, sold, gain, result, coverage, sobra, "Resultado total", "Fechada em… por…") | the content table and the figures in `kept` mode |
| AC-4 (the adjustment and the reposted tickets) | the status `Lançada no estoque`, "Ver o ajuste", the loads and the sentence under them |
| AC-9 (the stock refuses the sobra: "Não lançada no estoque" with the cause; the tickets stay refused; the owner records it by hand) | the rejected block and "Registrar ajuste" |
| AC-10 (a load weighed after the closing is not in it) | the last line of the page |
| AC-11 (a later sale does not change the closing; the position shows today and "Safra fechada em…") | the notice of this page and the closed-harvest `Alert` of the harvest's page (`screens/inventory/harvest-form.md`) |
| AC-15 (the mark "Parcial") | the badge and its explanation |
| AC-17 (reading needs `finance_report:read`; 404 for another company's) | `ForbiddenState`, the not-found state |
| AC-1, AC-5 to AC-8, AC-12 to AC-14, AC-16, AC-18, AC-19 | `harvest-closing-form.md`, or no interface |

Slice 2 (reopening) has no acceptance criteria in `harvest-close.md` yet; the design follows the user's decision (the owner reopens; the sobra and its sales stay; only the figures are redone; the history is kept; a reason is given) and the module's docs. `product-owner` writes the criteria; this section is the screen side.

## Open points

- **Reopening** (slice 2) follows the user's decision and the module's docs, which now settle what the design had to propose before: the route and the fields (`status`, `reopened_*`), the limits of the reason (at least 10; 500 only as a technical ceiling), the two refusals, one closing in force per harvest, the loads of a `Rejected` sobra proposed again, and the new closing's "Resultado total" including the earlier sobra as "Sobra já lançada". Nothing about reopening is assumed any more; the generated `schema.ts` confirms the names.
- The confirmation of the closing form has two texts, one for slice 1 (a closing cannot be undone) and one for slice 2 (it can be reopened); both are written in `harvest-closing-form.md`. The module's docs already contain the reopening, so `frontend-dev` ships the second text if the two slices go out together.
- **The tickets' situation** is not on the page: a column would need one read per ticket. If the closing's response carried each ticket's stock situation, the loads table would show it with the badges of 6.9 and the sentence under it could be dropped.
- **A page that lists the company's closings** (every harvest) is not designed; the position reaches the closing of a harvest, and, from slice 2, the history section reaches the others of the same harvest.
- The export of the closing (`fechamentos_de_safra.csv`) and the print of the closing (PDF) are out of scope.
