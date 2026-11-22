# Tickets (tickets da balança)

## Purpose, users, route

- **Purpose:** the trucks weighed at the company's scales, as the scale automation sent them, and whether each one reached the stock. The place to find a ticket, see why it didn't reach the stock, link what is missing, and relançar or desfazer o lançamento.
- **Users:** the scale operator on a tablet (first class, 768 and 1024 px, touch): looks up today's tickets, checks their stock status; the office clerk on desktop: fixes links and rejections; the scale's responsible gets the WhatsApp alert ("Confira os vínculos de produtor e produto") and lands here.
- **Route:** `/balanca/tickets` (assumed, A2), detail in a `Sheet` (`?ticket=<id>`). Menu: Balança > Tickets, owner or `ticket:read`. **Cerealista only**: for a Fazenda the group doesn't exist and a typed URL shows "Esta tela não existe para Fazenda." (6.6).
- **API:** `GET /tickets?page&per_page&scale_id&from&to&scale_code&direction&stock_status&product_alias_id&participant_alias_id&product_id&partner_id&partner_type`, `GET /tickets/{id}`, `POST /tickets/{id}/repost` (`{ harvest_id }`), `POST /tickets/{id}/revert`, `DELETE /tickets/{id}`, `POST /tickets/{id}/purge`. Tickets are created only by the scale automation (`POST /tickets` with an integration key); there is no "create" in the UI.
- `TicketData`: `id`, `scale_id`, `external_id`, `scale_code`, `direction` (`inbound`, `outbound`), `tare_weight_kg`, `gross_weight_kg`, `net_weight_kg`, `final_weight_kg`, `first_weighing_at`, `second_weighing_at`, `tractor_plate`, `trailer_plates[]`, `product` (`name`, `alias_id`) or null, `participants[]` (`partner_type`, `name`, `alias_id`), `discounts[]` (`name`, `alias_id`, `measured_value`, `discount_percentage` as decimal strings, `weight_kg`), `stock_status`, `stock_movement_id`, `stock_rejection`, `harvest_id`, `alerted_at`, `third_party`, `corrected`, `created_at`, `deleted_at`. Weights are whole kg.
- **Names on a ticket are the scale's**, as sent ("MARCO", "MILHO"); the system's partner and product come through the aliases (`scale-codes.md`). The list shows the scale's names; the detail shows both.
- **Not in this spec:** correcting a ticket (#7, `ticket-correction.md`: `PATCH /tickets/{id}` is not in the API yet) and marking a pesagem avulsa by hand (#8). Their places are reserved below (action "Corrigir ticket", badges "Corrigido" and "Avulsa").

## Labels

`stock_status` uses the design system's 6.3 badges ("Situação no estoque"):

| `stock_status` | Label | Variant | Icon |
|---|---|---|---|
| `skipped` | Não vai ao estoque | muted | `Ban` |
| `awaiting_links` | Aguardando vínculos | warning | `Link2Off` |
| `requested` | Lançando no estoque | info | `Loader` (spins; static under reduced motion) |
| `posted` | Lançado | success | `CheckCircle2` |
| `rejected` | Rejeitado | destructive | `XCircle` |
| `reversal_requested` | Desfazendo | info | `Loader` |
| `reverted` | Desfeito | muted | `Undo2` |

Other marks: `third_party` true: `Badge` outline "Avulsa" (`Truck`); `corrected` true: `Badge` outline "Corrigido" (`Pencil`). `direction`: "Entrada" (`ArrowDownToLine`) / "Saída" (`ArrowUpFromLine`), text + icon. Partner types: 13.4.

**Why it is `skipped`** (computed from the ticket, shown in the detail): `third_party` → "Pesagem avulsa: não movimenta o estoque."; no `product` → "O ticket veio sem produto."; `net_weight_kg` 0 → "O peso líquido é zero."

**Rejection texts** (`stock_rejection` is a code without a message, design system Q2; these are **proposed texts**, to approve with board questions 11 and 29) and their next action:

| Code | Text (proposed) | Next action in the detail |
|---|---|---|
| `insufficient_stock` (**only a product outside Grãos** measured in kg, since #32; a grain exit beyond the balance is `posted` with a negative balance, see "Saldo negativo" below. Old rejections of grain tickets, from before #32, keep this code and text until reposted, AC-8) | O produtor não tem saldo suficiente deste produto para esta saída. | "Ver saldo do produtor" (`/estoque/saldos?product_id=&owner_id=`), then "Relançar" (after an entrada of the item is registered). No "Registrar venda para o produtor": it is no longer the fix, and a sale only applies to grain |
| `product_not_found` | O produto vinculado a este código foi excluído. | "Alterar vínculo do produto", then "Relançar" |
| `product_unit_not_kilogram` | O produto vinculado não é medido em quilos. | "Alterar vínculo do produto" |
| `owner_not_found` | O produtor vinculado a este código não está mais cadastrado. | "Alterar vínculo do produtor" |
| `harvest_not_found` | A safra escolhida para o ticket foi excluída. | "Relançar" (choose another harvest) |
| `invalid_quantity` | A quantidade do ticket é inválida. (board 29) | none; "Fale com o suporte" text |
| `counterparty_not_found` | O cliente do ticket não está cadastrado nesta empresa. (board 29) | "Alterar vínculo do cliente" |
| `movement_not_found` (reversal refused) | Não encontramos o lançamento deste ticket no estoque. | none |

A `posted` ticket with a `stock_rejection` means a **desfazer refused** (the ticket went back to Lançado): the detail shows a warning `Alert` "Não foi possível desfazer o lançamento." + the text above.

## Layout

```
Tickets                                                    (no primary action)
[!] 3 tickets aguardando vínculos há mais de 24 horas. [Ver tickets]          (warning Alert)
[!] 1 ticket rejeitado pelo estoque. [Ver tickets]                            (destructive Alert)
+------------------------------------------------------------------------------------+
| [Código do ticket  /] [Balança v] [Situação v] [Sentido v] [Produto v] [Parceiro v] |
| [De 21/11] [Até 21/11]   Filtro: Hoje (x)                         [Limpar filtros]  |
+------------------------------------------------------------------------------------+
| 2ª pesagem   Código   Sentido   Produtor (balança)  Produto (balança)  Líquido (kg)  Final (kg)  Situação no estoque      [..]|
| 21/11 15:05  004512   Entrada   MARCO               MILHO              33.000        31.515      [Lançado]                   |
| 21/11 14:40  004511   Saída     COOP VALE           SOJA               28.200        28.200      [Aguardando vínculos]       |
| 21/11 14:02  004510   Entrada   JOAO S              MILHO              31.120        29.900      [Rejeitado]                 |
| 21/11 13:30  004509   Entrada   –                   –                  12.400        12.400      [Não vai ao estoque] [Avulsa]|
+------------------------------------------------------------------------------------+
| 1-20 de 64                       [20 v] por página       [<] 1 2 3 4 [>]           |
+------------------------------------------------------------------------------------+
```

- **Summary alerts** (above the filters, independent of them): `GET /tickets?stock_status=awaiting_links&per_page=1` and `...=rejected&per_page=1` (no period) give the totals; shown only when greater than 0. "Ver tickets" sets that status filter and clears the period. The awaiting text says "há mais de 24 horas" only when the oldest is older than 24 hours (from the first item of the list, `created_at`); else "{n} tickets aguardando vínculos."
- **Columns:** 2ª pesagem (`second_weighing_at`, `dd/MM HH:mm`, year shown when not the current one; the cell is the link to the detail), Código (`scale_code`, monospace), Balança (only when the company has more than one scale), Sentido, Produtor (balança) (the `producer` participant's name as sent; `–` when none), Produto (balança), Líquido (kg) and Final (kg) (`.num`), Situação no estoque (badge, plus "Avulsa"/"Corrigido" badges), row actions.
- **Order:** the API's (`second_weighing_at` desc).
- **Filters** (URL, names as the API):
  - `scale_code`: "Código do ticket" `Input` (monospace, `/` focuses it). Exact code, as the operator reads it from the paper ticket; Enter applies; clears the period while set (a code is looked up across all dates).
  - `scale_id`: `Select` of scales (`GET /scales`), shown when more than one.
  - `stock_status`: "Situação no estoque" `Select` with the 7 labels.
  - `direction`: "Sentido" `Select` Entrada / Saída.
  - `product_id`: `EntityCombobox` of products (tickets whose product code is linked to it).
  - `partner_id` + `partner_type`: "Parceiro" `EntityCombobox` of partners, then "Como" `Select` (Qualquer papel, Produtor, Cliente, Transportadora, Motorista, Cerealista).
  - `product_alias_id`, `participant_alias_id`: set only by links from the scale codes screen; chips "Do código {código} · {nome}".
  - Period on `second_weighing_at`: `PeriodFilter` (14.2). **Default: Hoje** (the operator's day; 5.1).
- **Totals:** footer "Total da página" of Líquido and Final, only when a product filter is set (one product).
- **Row actions** (`DropdownMenu`, "Ações do ticket {código}"), by status, only with owner or `ticket:update` unless noted:

| Status | Actions |
|---|---|
| `awaiting_links` | "Vincular" (opens the detail at the Vínculos section; `participant_alias:update` or `product_alias:update`), "Excluir" (`ticket:delete`) |
| `rejected` | "Relançar", "Excluir" (`ticket:delete`) |
| `reverted` | "Relançar", "Excluir" (`ticket:delete`) |
| `posted` | "Desfazer lançamento", "Ver movimento" (`/estoque/movimentos?movimento=<stock_movement_id>`, `movement:read`) |
| `skipped` | "Excluir" (`ticket:delete`) |
| `requested`, `reversal_requested` | none (waiting) |

  "Apagar definitivamente" is in the detail's "Mais ações" only (owner, same statuses as Excluir).
- **Polling:** while any visible row is `requested` or `reversal_requested`, the list refetches every 5 s and stops when none is (5.6). A transition seen by the polling shows a toast only for the ticket the user acted on ("Ticket 004510 lançado no estoque." / "Ticket 004510 rejeitado: {texto}.").
- **`base`:** cards: code (monospace) + status badge; direction icon, producer, product; net and final weight `text-lg`; time.
- **`md`** (tablet, first class): 2ª pesagem, Código, Produtor, Líquido, Situação; 48 px rows; the status badge and the row's main action are reachable without hover (the main action is a visible `ghost` button: "Relançar", "Vincular", or "Desfazer").
- **Keyboard:** `/` focuses the code; `j`/`k`, Enter opens the detail.

## Detail (`Sheet` right, 560 px; full width on `base`)

```
Ticket 004510 · Entrada                       [Lançado]   [Desfazer lançamento] [...]
Balança da matriz · 2ª pesagem 21/11/2026 14:02

Situação no estoque
  [Rejeitado] O produtor não tem saldo suficiente deste produto para esta saída.
  [Ver saldo do produtor] [Relançar]

  (an outbound grain ticket posted beyond the balance:)
  [Lançado] Lançado no estoque em Soja 2025/26.
  [!] O produtor está com saldo negativo neste produto: -12.000 kg (-200,00 sc).  [Ver saldos do produtor]

Pesos
  Bruto 48.000 kg   Tara 15.000 kg   Líquido 33.000 kg
  Descontos: Umidade 18,000 · 4,500% · 1.485 kg
  Final 31.515 kg (525,25 sc)

Vínculos                                          (what the stock uses)
  Produto    MILHO (código 12)        → Milho                 [Alterar]
  Produtor   MARCO (código 15)        → [Sem vínculo] [Vincular]
  Cliente    –
  Transportadora  TRANSP ROTA (código 3) → Transp. Rota Sul   [Alterar]
  Motorista  JOSE (código 44)         → [Sem vínculo] [Vincular]

Caminhão
  Placa do cavalo   ABC1D23
  Placas da carreta XYZ9K87, QWE4R56
  1ª pesagem        21/11/2026 13:20

Estoque
  Safra            escolhida pelo sistema pela data | Soja 2025/26 (escolhida)
  Movimento        Ver movimento (link)

Na balança
  ID na balança    88231 (copy)       Recebido em 21/11/2026 14:03
  Último aviso     21/11/2026 15:00   (alerted_at, when set)
```

- **Header:** "Ticket {scale_code} · {Entrada|Saída}", status badge, "Avulsa"/"Corrigido" badges; the primary action for the status (Relançar / Desfazer lançamento / Vincular); "Mais ações" `DropdownMenu`: "Excluir", "Apagar definitivamente" (owner), and, reserved for #7, "Corrigir ticket".
- **Situação no estoque** block: the badge and one line of explanation per status: `awaiting_links` lists what is missing ("Falta vincular: produto, produtor."); `requested` "Enviado ao estoque. Isso leva alguns segundos."; `posted` "Lançado no estoque em {safra}." with "Ver movimento" (plus the negative-balance note below, when it applies); `rejected` the rejection text and its next actions (table above) in an `Alert` destructive; `reversal_requested` "Desfazendo o lançamento no estoque."; `reverted` "O lançamento foi desfeito. O ticket não conta no estoque." with "Relançar"; `skipped` the reason. A ticket without a `producer` participant: `Alert` warning "Este ticket veio sem produtor e não pode entrar no estoque. Exclua-o se não for usado." (module doc: it never completes).
- **Saldo negativo** (#32, AC-10; **provisional text, for user approval**): in the "Situação no estoque" block, under "Lançado em {safra}.", only for a `posted` outbound ticket whose producer's balance of that product and harvest is negative **now** (not at posting time: the note disappears when later deliveries cover it). An `Alert` `warning` (not destructive: the ticket is fine), icon `TrendingDown`, text "O produtor está com saldo negativo neste produto: {quantidade}." (quantity with the minus sign, in kg and sacas, e.g., "-12.000 kg (-200,00 sc)") and the link "Ver saldos do produtor" (`/estoque/saldos?product_id=&owner_id=&harvest_id=`). Shown only with `stock_balance:read`; without it nothing is shown (never an error). Data: the harvest is the one of the ticket's movement line (`GET /movements/{stock_movement_id}`, `lines[0].harvest_id`, since the system may have chosen it and `harvest_id` on the ticket is only the user's choice), then `GET /stock-balances?product_id=&owner_id=&harvest_id=`; the balance with `quantity` < 0 triggers the note. Skeleton while it loads; on error the note is simply omitted. The list shows no such badge (the note lives in the detail only, N9). Inbound tickets never show it.
- **Pesos:** gross, tare, net, each discount (name as sent; `measured_value` and `discount_percentage` in pt-BR decimals, `–` when null; weight), final; grain sacas of the final weight as a muted line (Q4). The discounts never change the stock (help under Final, `muted`: "O estoque usa o peso líquido.").
- **Vínculos:** for the product and each participant, the scale's name and code (from the alias: `GET /product-aliases/{id}`, `GET /participant-aliases/{id}`), an arrow, and the system's record (product or partner name via `useEntityNames`; "Estoque próprio" when `own_stock`; `Badge` warning "Sem vínculo"). "Vincular"/"Alterar" opens the shared `AliasLinkDialog` (`scale-codes.md`), shown with `product_alias:update` or `participant_alias:update`. Only product and producer complete the links (and the customer becomes the buyer on an exit); the others are informative, with the help "Opcional para o estoque."
- After linking from here: toast "Código vinculado. Os tickets aguardando este vínculo entram no estoque em até 1 minuto." (the job runs every minute); the detail refetches with polling every 5 s for up to 2 minutes while the ticket stays `awaiting_links` and its links are complete.
- Linking never changes a posted ticket: when the user changes the link of a `posted` ticket's product or producer, the dialog adds: "Este ticket já foi lançado com o vínculo antigo. Para corrigir o estoque, desfaça o lançamento e relance o ticket." (module doc, Stock).
- **Caminhão:** plates in monospace (personal data; not in the list), first weighing time.
- **Estoque:** the chosen harvest (`harvest_id`) or "Escolhida pelo sistema pela data"; "Ver movimento" when `stock_movement_id`.
- **Na balança:** `external_id` (copy), `created_at` ("Recebido em"), `alerted_at` ("Último aviso de atraso").
- Link "Ver histórico de alterações" (owner or `change_record:read`) per `change-records.md`.

## Actions

### Relançar (`rejected`, `reverted`)

`ResponsiveDialog` (one choice, not destructive):

```
Relançar o ticket 004510 no estoque?
Safra
(o) Escolher pela data do ticket (21/11/2026)
( ) Escolher a safra:  [Soja 2025/26 v]
[Cancelar]  [Relançar]
```

- Grain product (from the linked product): the harvest `RadioGroup`; the combobox lists the harvests of the product's crop, most recent first, with the most recent preselected when the user picks "Escolher a safra" (module doc: "the frontend suggests the most recent harvest"). Non-grain or unlinked product: no harvest choice; the dialog is a plain confirmation.
- `POST /tickets/{id}/repost` with `{ harvest_id }` (null for "pela data"). 200: toast "Ticket enviado ao estoque." The ticket becomes `requested` (or `awaiting_links`/`skipped`, with their texts in the toast: "O ticket aguarda vínculos." / "O ticket não vai ao estoque."); polling starts.
- For an `insufficient_stock` rejection (items only, or an old grain rejection), the dialog shows the current balance of the producer (when `stock_balance:read`) so the user sees whether the entry was registered. A reposted old grain ticket is checked by the new rule: it is posted even if the balance does not cover it (N11), and the detail then shows the note below.

### Desfazer lançamento (`posted`)

`ConfirmDialog` level 1 (5.6, asynchronous estorno):

- Title: "Desfazer o lançamento do ticket {código}?"
- Body: summary (direction, product, producer, net weight, harvest) and inbound "Os {peso} kg desta entrada saem do estoque de {produtor}.", outbound "Os {peso} kg desta saída voltam ao estoque de {produtor}.", then "O ticket fica como Desfeito e pode ser relançado depois." For an inbound grain ticket: "Se o produtor já retirou este grão, o saldo dele fica negativo." (#32 N6: the reversal is written, AC-14; **provisional text**); for an inbound ticket of a product outside Grãos: "Se o produtor já retirou este produto, o estoque pode recusar." (`insufficient_stock`, the refused alert below).
- Buttons "Cancelar" / "Desfazer lançamento" (`destructive`).
- `POST /tickets/{id}/revert`. 200: toast "Desfazendo o lançamento...", status `reversal_requested`, polling. Final: "Lançamento do ticket {código} desfeito." or the refused alert in the detail.

### Excluir and Apagar definitivamente

- Shown only when the status is `skipped`, `awaiting_links`, `rejected`, or `reverted` (the API blocks the others with `ticket_in_stock`; the detail says "Desfaça o lançamento antes de excluir." for a `posted` one).
- "Excluir" (`ticket:delete`): level 1. "Excluir o ticket {código}?" / "Ele deixa de aparecer nas listas. Se a balança enviar este ticket de novo, ele será recusado." (module doc: `external_id` stays unique among removed tickets) / "Cancelar", "Excluir". `DELETE /tickets/{id}`. Toast "Ticket excluído."
- "Apagar definitivamente" (owner only): level 2, type the ticket code. "Apagar o ticket {código} para sempre?" / "O ticket é apagado e a balança poderá enviá-lo de novo. Esta ação não pode ser desfeita." `POST /tickets/{id}/purge`. Toast "Ticket apagado." (Q31.)

## Error mapping

| Status / code | Placement |
|---|---|
| 422 `ticket_not_repostable` | toast with the message; detail refetches |
| 422 `ticket_not_posted` | toast with the message; detail refetches |
| 422 `ticket_in_stock` (remove, purge) | toast with the message; the confirm closes |
| 404 `not_found` on repost with a harvest | `Alert` in the dialog with the message; the harvest list refetches |
| 404 `not_found` (ticket) | toast, list refetches |
| 403 `forbidden` | toast with the message |
| 409 `conflict` | toast with "Recarregar" |

## States

| State | Text |
|---|---|
| Loading | table skeleton, 8 rows; cards on `base`; detail block skeletons; alias names `Skeleton` |
| Empty, never had | `Empty` icon `Scale`, "Nenhum ticket ainda", "Os tickets chegam da automação da balança. Quando ela enviar o primeiro, ele aparece aqui.", for owners (or `scale:read`) a link "Configurar a balança" (`/balanca/balancas`) |
| Empty today (default period) | "Nenhum ticket hoje" / "Escolha outro período para ver tickets anteriores." / "Ver últimos 7 dias" |
| Code not found | "Nenhum ticket com o código {código}." / "Confira o código no papel do ticket." / "Limpar" |
| Empty, filtered | "Nada encontrado" / "Nenhum resultado para os filtros escolhidos." / "Limpar filtros" |
| Error | `ErrorState`, "Tentar de novo" |
| No permission | "Você não tem acesso a esta tela" |
| Not available (Fazenda) | "Esta tela não existe para Fazenda." / "Voltar ao início" |
| Detail not found | inside the `Sheet`: "Não encontramos este ticket." and "Fechar" |
| Offline | banner (6.4); actions disabled with "Sem conexão" |

## Responsive and accessibility

- Designed and tested at 768x1024 and 1024x768 (tablet) first, then 360x640 and 1280.
- 360 px: cards; the code search stays visible; other filters in the bottom "Filtros" sheet; the detail full screen with the primary action fixed at the bottom.
- Status badges are icon + text; the spinning icon of transient states is static under `prefers-reduced-motion`, and the text says the state. Status changes by polling are announced once in a polite live region ("Ticket 004510: lançado.").
- Table caption "Tickets de {De} a {Até}". Weights read with units in words.
- The Vínculos section is a `<dl>`; "Sem vínculo" is a text badge, not color only.
- Touch targets 44 px on `md`; row actions never hover-only.

## Acceptance criteria covered

[negative-grain-balance](../../../../../docs/product/features/negative-grain-balance.md): AC-5 to AC-8 (an outbound grain ticket is posted even beyond the balance; `insufficient_stock` only for items; old rejections stay until reposted), AC-10 (the note), N7 (no forced sale). The ticket screen never offers "Registrar venda para o produtor"; the optional sale stays in the movement form (transfer · Venda).

#6 rules in `crates/weighing/CLAUDE.md`: tickets only from the automation; list order and filters; stock statuses and their transitions; `repost` only `rejected`/`reverted`, with an optional harvest (most recent suggested); `revert` only `posted`, asynchronous; remove/purge blocked while in the stock; links complete with product and producer (or own stock); linking doesn't change posted tickets; discounts don't change the stock; a ticket without producer never completes; alerts after 24 hours.

## Questions

N-ticket-note (the text of the negative-balance note is provisional, #32), Q2 (rejection texts; proposed here), Q4 (sacas), Q19 (names by ids), Q31 (ticket purge exposure), Q32 (ticket list filters for `third_party` and `corrected` come with #7/#8), board questions 26 and 29.
