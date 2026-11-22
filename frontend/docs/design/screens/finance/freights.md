# Freights (fretes)

## Purpose, users, route

- **Purpose:** the freight of a trip: who carried it, CIF or FOB, and, when the company pays, how it is charged (per km, per ton, per hour, or a closed value), which creates the payable to the carrier. When the buyer or seller pays, the value the carrier informed can be kept for reference.
- **Users:** the office clerk (after the scale ticket, or for a trip without a ticket); the owner checks freight costs.
- **Route:** `/financeiro/fretes`, detail `Sheet` `?frete=<id>`, create and edit in a `ResponsiveDialog` (up to 8 fields). Assumed, A2. Menu: Financeiro > Fretes, owner or `freight:read`. Both company kinds (a Fazenda has no tickets: the ticket field is hidden).
- **API:** `GET /freights?page&per_page&ticket_id&carrier_id&company_pays&from&to` (`from`/`to` date-time `[from, to)`, assumed on `created_at`: Q50), `POST /freights` (`ticket_id`?, `carrier_id`?, `terms`, `company_pays`?, `payment`? {`method`, `rate`, `measure`?, `due_on`}, `informed_value`?), `GET /freights/{id}`, `PATCH /freights/{id}` (any field but `ticket_id`; absent = keep; `payment` and `informed_value` cleared with `null`), `DELETE /freights/{id}`. Ticket lookup: `GET /tickets` (weighing, Cerealista with `ticket:read`; `screens/weighing/`).
- `FreightData`: `id`, `ticket_id`, `carrier_id`, `terms` (`cif`, `fob`), `company_pays`, `payment` (`method`, `rate`, `measure` as a decimal string, `value`, `due_on`), `informed_value`, `created_at`, `deleted_at`.

## List

```
Fretes                                                     [+ Registrar frete]
+-------------------------------------------------------------------------------+
| [Transportadora v] [Quem paga: Todos v] [De 01/11] [Até 21/11] [Limpar]       |
+-------------------------------------------------------------------------------+
| Data        Transportadora    Ticket   Termo  Quem paga     Cobrança              Valor (R$)  [..]|
| 21/11/2026  Transp. Rota Sul  12345    CIF    A empresa     32,5 t × R$ 45,00/t   1.462,50        |
| 20/11/2026  José Caminhões    12340    FOB    Outra parte   –                     (inf.) 900,00   |
| 18/11/2026  Transp. Rota Sul  –        CIF    A empresa     Valor fechado         2.000,00        |
+-------------------------------------------------------------------------------+
```

- **Columns:** Data (`created_at` date; link), Transportadora, Ticket (code with link to `/balanca/tickets?ticket=`; `–`), Termo (badge CIF/FOB with `Tooltip` "o vendedor paga" / "o comprador paga"), Quem paga (see below), Cobrança ("{measure} {km|t|h} × R$ {rate}/{km|t|h}" or "Valor fechado"; `–`), Valor (R$) (`payment.value`; or "(informado) R$ {informed_value}" muted when the company doesn't pay; `–`), row actions.
- "Quem paga": `company_pays` true → "A empresa"; false → "Outra parte" (the counterpart's name is not in the freight).
- **Filters** (URL): `carrier_id` (partners, Transportadora first), `company_pays` (`Select` Todos, A empresa paga, Outra parte paga), `from`/`to` (default **Este mês**, chip). `ticket_id` only from links (chip "Deste ticket").
- **Row actions:** "Ver detalhes", "Editar" (`freight:update`), "Ver conta a pagar" (company pays; Q44), "Excluir" (`freight:delete`, destructive; hidden when its payable has baixas, else handled by the error).
- **`base`:** cards; **`md`:** Termo and Cobrança hidden.

## Form: register and edit (`ResponsiveDialog`, 32rem)

```
Registrar frete
Ticket (opcional)     [ 12345 · Soja · saída 21/11 · 32.500 kg  v]
Transportadora        [ Transp. Rota Sul                         v]   (from the ticket, editable)
Termo                 (o) CIF (o vendedor paga)  ( ) FOB (o comprador paga)
Quem paga o frete     A empresa   (from the ticket: saída + CIF)       | without ticket: (o) A empresa ( ) Outra parte
-- A empresa paga --
Cobrança              (o) Por km ( ) Por tonelada ( ) Por hora ( ) Valor fechado
Tarifa                [ R$ 45,00 ]/t
Toneladas             [ 32,500 ]  (do ticket, editável)
Valor                 R$ 1.462,50
Vencimento            [21/11/2026]
-- Outra parte paga --
Valor informado (opcional) [ R$ 900,00 ]
                                       [Cancelar]  [Registrar frete]
```

| Label | Component | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Ticket | `EntityCombobox` tickets (Cerealista with `ticket:read`; hidden otherwise), secondary line product, direction, date, net weight; label "Ticket (opcional)" | no | URL `ticket_id` (from a ticket's detail) | none | `ticket_id` (create only; locked on edit) |
| Transportadora | `EntityCombobox` partners (Transportadora first) + "Cadastrar parceiro" | yes without a ticket; with a ticket, defaults to the ticket's carrier | the ticket's carrier | "Escolha a transportadora." | `carrier_id` (omitted when the ticket's carrier is kept) |
| Termo | `RadioGroup` CIF / FOB with the meaning in the label | yes | none | "Escolha CIF ou FOB." | `terms` |
| Quem paga o frete | with a ticket: read-only text computed like the API (outbound + CIF or inbound + FOB → "A empresa"; else "Outra parte"), help "Definido pelo ticket e pelo termo."; without a ticket: `RadioGroup` | yes | | "Escolha quem paga o frete." | `company_pays` (sent only without a ticket) |
| Cobrança | `RadioGroup` Por km / Por tonelada / Por hora / Valor fechado | yes (company pays) | Por tonelada with a ticket, else none | "Escolha como o frete é cobrado." | `payment.method` |
| Tarifa / Valor | `MoneyInput` with suffix "/km", "/t", "/h"; label "Valor" for Valor fechado | yes (company pays) | empty | "Informe a tarifa." / "Informe o valor." | `payment.rate` |
| Quilômetros / Toneladas / Horas | `Input inputmode="decimal"`, up to 3 decimals; hidden for Valor fechado; Toneladas optional with a ticket (the API uses the ticket's net weight), help "Vazio usa o peso líquido do ticket ({t} t)." | yes for km and h; for t without a ticket | ticket net weight in t | "Informe com até 3 casas decimais." | `payment.measure` (decimal string, `,` converted to `.`) |
| Valor (computed) | read-only, live: rate × measure, half up (API rule) | | | | |
| Vencimento | `DateInput` | yes (company pays) | today | "Informe o vencimento." | `payment.due_on` |
| Valor informado | `MoneyInput`, label "Valor informado pela transportadora (opcional)" | no (other party pays) | empty | none | `informed_value` |

- Edit ("Editar frete", "Salvar"): sends only changed fields; switching "Quem paga" to Outra parte sends `payment: null`; clearing Valor informado sends `informed_value: null`. When the payable has baixas: payment fields read-only with "Estorne as baixas para mudar a cobrança." (board question 42 may extend the lock).
- Toasts: "Frete registrado." (+ " A conta a pagar foi criada." when the company pays), "Frete salvo.", "Frete excluído."
- Excluir: `ConfirmDialog` "Excluir o frete de {transportadora}?" / "A conta a pagar do frete também é excluída." (when company pays) / "Cancelar", "Excluir".

## Detail (`Sheet`, 480 px)

`<dl>`: Transportadora, Ticket (link), Termo, Quem paga, Cobrança (method, rate, measure), Valor, Vencimento, Conta a pagar (Q44), Valor informado, Registrado em, Código. Actions "Editar", "Mais ações" > "Excluir".

## Error mapping

| Status / code | Placement |
|---|---|
| 422 `invalid` + `field` (`ticket_id`, `carrier_id`, `terms`, `company_pays`, `payment`, `payment.method`, `payment.rate`, `payment.measure`, `payment.due_on`, `informed_value`) | under the field |
| 422 `title_has_settlements` (update, remove) | top `Alert` / toast + link to the title |
| 404 `not_found` (ticket or carrier) | under the field; on edit of a freight whose ticket was reverted, toast (board question 42) |
| 409 `conflict` | `Alert` "Recarregar" |
| 403 | toast |

## States

| State | Text |
|---|---|
| Loading | table skeleton |
| Empty, never had | `Empty` icon `Truck`, "Nenhum frete ainda", "Registre o frete das viagens. Quando a empresa paga, a conta a pagar da transportadora é criada.", "Registrar frete" (`freight:create`) |
| Empty in the default period | "Nenhum frete neste mês" / "Ver todos os períodos" |
| Empty, filtered | "Nada encontrado" / "Limpar filtros" |
| Error | `ErrorState` |
| No permission | "Você não tem acesso a esta tela" |
| Not found | in the `Sheet`: "Não encontramos este frete." |

## Responsive and accessibility

- 360 px: bottom `Drawer` full height; radio groups as stacked 44 px rows; numeric keyboards; fixed bottom primary.
- CIF/FOB always with their meaning in words; the computed value is a live region.
- Hidden sections (by who pays) are removed from the DOM, not just hidden, so the tab order stays short.

## Acceptance criteria covered

No feature spec. Follows `crates/finance/CLAUDE.md` Freight: optional ticket; carrier defaulting to the ticket's; CIF/FOB; who pays computed from the ticket's direction and terms, or chosen without a ticket; payment required when the company pays (method, rate, measure, value, due date), tons defaulting to the ticket's net weight; informed value only when the company doesn't pay; payable created and updated with it while it has no baixas; partial update semantics; remove only without baixas.

## Questions

Q44, Q50 (which column the period filters), board questions 30 (one active freight per ticket) and 42.
