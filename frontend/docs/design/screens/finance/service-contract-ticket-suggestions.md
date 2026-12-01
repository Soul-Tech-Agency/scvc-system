# Sugerir tickets (link the client's tickets to a service contract)

**Route:** `/comercial/contratos/servico/{id}/sugerir-tickets` · **Layout:** App · **Users:** the office clerk · **Permission to open:** owner or `service_contract:update` (it links; the suggestions need `service_contract:read`, which that member has) · **Company kinds:** grain merchant only

Rules: `docs/product/features/service-contracts.md` (AC-8, AC-9, AC-10), `docs/adr/0034-service-contracts.md` (D3: the suggestions, the keyset cursor, "Linkable"; D5: link and its errors) and `.openapi.yaml` (`finance_service_contract_ticket_suggestions`, `finance_service_ticket_link_register`), `backend/crates/finance/docs/service-contracts.md` (ServiceTicketLink). Patterns: `design-system.md` 6.1, 6.5, 6.6, 7.2, 8, 9. Names: `service-contracts.md`.

## Purpose

Link to the contract the tickets that belong to it. The system **suggests** the client's inbound tickets of the contract's product, already posted in the stock, weighed in the contract's period, and not in any service contract. The clerk looks at them, checks the ones that belong, and confirms. **Nothing is linked until he confirms** (AC-9), and linking changes neither the ticket, the stock, nor the client's balance (AC-10): the page says so.

It is a page and not a sheet because a month of one client can be hundreds of tickets: a table with a selection, a counter that stays in view, and room for the keyboard.

```mermaid
flowchart TD
    A["Abre a página: primeira leva de sugestões"] --> B{"Há sugestões?"}
    B -->|"não, e há mais para ler"| C["Lê a leva seguinte sozinha"]
    C --> B
    B -->|"não, e acabou"| D["Estado vazio"]
    B -->|"sim"| E["O clerk marca os tickets"]
    E -->|"Carregar mais tickets"| F["Próxima leva (next_cursor)"]
    F --> E
    E -->|"Vincular N tickets"| G["POST /service-contracts/id/tickets"]
    G -->|"201"| H["toast e volta ao contrato"]
    G -->|"422 de um ticket"| I["nada foi vinculado: a linha do ticket mostra o motivo"]
    I --> E
    G -->|"409 conflict"| J["alguém vinculou antes: Atualizar"]
```

## Layout

Desktop:

```
+--------------------------------------------------------------------------------+
| Contratos de serviço / 001/2026 / Sugerir tickets                              |
|                                                                                |
| Sugerir tickets · Contrato de serviço 001/2026 · Porto Cereais                  |
| Entradas de Soja de Porto Cereais, já lançadas no estoque, pesadas de 01/11/2026 |
| a 31/12/2026 e que ainda não estão em nenhum contrato de serviço.              |
| Nada é vinculado até você confirmar. Vincular não muda o ticket, o estoque nem |
| o saldo do cliente.                                                            |
|                                                                                |
| +----------------------------------------------------------------------------+ |
| | [ ] Ticket   Pesagem         Peso líquido  Peso final   Umidade             | |
| |----------------------------------------------------------------------------| |
| | [x] 48213    12/11 09:41     30.120 kg     29.580 kg    18,5%               | |
| | [x] 48240    14/11 15:02     28.400 kg     27.950 kg    16,0%               | |
| | [ ] 48271    15/11 08:10     31.000 kg     30.410 kg    —                   | |
| +----------------------------------------------------------------------------+ |
| 100 tickets carregados                              [ Carregar mais tickets ]  |
|                                                                                |
|------------------------------------------------------------------------------- |
| 2 selecionados · 58.520 kg · 975,33 sc     [ Cancelar ] [ Vincular 2 tickets ] |  <- sticky
+--------------------------------------------------------------------------------+
```

`max-w-6xl`. The bar at the bottom is `sticky bottom-0` on every width (`bg-background`, `border-t`, the phone's safe-area inset): the count stays in view while the clerk scrolls a long list.

Phone (360 px): each ticket is a row with a 44 px checkbox, the code and the weighing time on the first line, the two weights and the moisture under it in `text-sm text-muted-foreground`. The bar shows "{n} selecionados" over the two buttons, `Cancelar` and the primary, side by side, `h-11`.

## Components

`PageHeader` with `Breadcrumb`, `Table` with a selection column (`Checkbox`), `Quantity`, `DateTime`, `Button`, `Alert`, `Empty`, `Skeleton`, `Spinner`, `ConfirmDialog` (`simple`, the leave guard of 6.3 when a selection exists), `RequirePermission`. A shared `StickyActionBar` is not created: it is `FormActions` of 6.3 with a count on its left (`FormActions` takes an optional `summary`).

## What the page shows

The header says, in one sentence tied to the contract: "Entradas de {produto} de {cliente}, já lançadas no estoque, pesadas de {início} a {fim} e que ainda não estão em nenhum contrato de serviço." The dates are the contract's period (Brasília dates). Under it: "Nada é vinculado até você confirmar. Vincular não muda o ticket, o estoque nem o saldo do cliente."

| Column | Content | API field (`TicketSummary`) |
|---|---|---|
| (selection) | `Checkbox` named "Selecionar o ticket {código}"; the header checkbox is "Selecionar os tickets carregados" (three states, `aria-checked="mixed"` when some) | none |
| Ticket | the scale's code, a link to `/balanca/tickets/{id}` with `ticket:read`, opened in a new tab (`target="_blank"`, `rel="noopener"`, hidden text "abre em outra aba") so the selection in this page is not lost; plain text otherwise | `scale_code`, `id` |
| Pesagem | "dd/mm/aaaa hh:mm" of the second weighing | `second_weighing_at` |
| Peso líquido | `Quantity` in kg (whole), sacas under it; "(cobrado)" in the header when the contract bills on it | `net_weight_kg` |
| Peso final | `Quantity` in kg (decimal string from the grams), sacas under it; "—" when `null`; "(cobrado)" when the contract bills on it | `final_weight_grams` |
| Umidade | only when the contract has a Secagem line: "18,5%"; "—" with the hidden text "sem umidade"; the marks of `service-contract.md` ("Sem umidade"; and, for a ticket that cannot be billed, the reason "Há mais de um desconto marcado como umidade." or "A umidade está fora de 0 a 100%." with the badge **Não cobrável**) under it. The marks are warnings: they never stop a ticket from being linked, but the line "Este ticket só poderá ser cobrado depois de corrigido na balança." is added under a **Não cobrável** one | `moisture_values[]` |

- **Sorted** by the weighing time, oldest first (the API's `(second_weighing_at, id)`).
- **Pages by cursor.** The first call asks `limit=100`. "Carregar mais tickets" asks the next one with `after={next_cursor}`; the new rows join the list and the selection is kept. The button shows only while `next_cursor` is not `null`; pending "Carregando…". The footer line counts what is loaded: "{n} tickets carregados" ("1 ticket carregado" for 1; and "Todos os tickets foram carregados." at the end). **A page may be short** (the API drops the tickets that are already linked) **and may even be empty with `next_cursor` set**: while the list has no row and a cursor exists, the page asks the next one by itself, one at a time, with the skeleton and `aria-busy`, and stops at the first row or at the end.
- **Selection.** Up to 500 at a time (the API's limit). At 500 the other checkboxes are disabled and the bar says "Máximo de 500 tickets por vez. Vincule estes e volte para os outros." The header checkbox selects the loaded tickets up to 500. There is no "select everything not loaded". "Limpar seleção" (`link` button) in the bar.
- **The counter** in the bar: "{n} selecionados · {kg} kg · {sc} sc" (the sum of the weight the contract bills on, in kilos and sacas; display only). The status is polite, updated at most once per second.
- **A ticket's weight and moisture** are shown to a member with `service_contract:read` without `ticket:read` (accepted, ADR 0034 security I4); the "Ticket" link needs `ticket:read`.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | reads the contract (its header and period) and the first suggestions | `GET /service-contracts/{id}` and `GET /service-contracts/{id}/ticket-suggestions?limit=100` (`finance_service_contract_ticket_suggestions`; 422 `invalid` on `after` for a bad cursor, which the page answers by starting again from the first leva) |
| Carregar mais tickets | the next leva | the same call with `after` |
| **Vincular {n} tickets** (primary; pending "Vinculando…"; disabled with none selected) | links the selection, all or none | `POST /service-contracts/{id}/tickets` with `{ ticket_ids }` (`finance_service_ticket_link_register`; 201 with `data[]`) |
| Cancelar | back to the contract; asks "Descartar a seleção?" ("Você marcou {n} tickets. Eles não serão vinculados.", for 1 "Você marcou 1 ticket. Ele não será vinculado.", "Descartar" / "Continuar escolhendo") when something is selected | none |

**On 201:** the toast "{n} tickets vinculados." (singular: "1 ticket vinculado."), with the second line "Taxas de retirada a cobrar: {n} cancelada(s), {m} reduzida(s). O saldo voltou." when the answer reports pending charges canceled or reduced (Q-W15) (#84 AC-20k, `service-contract-waiver.md` section 3) and the page goes to `/comercial/contratos/servico/{id}#tickets`. Focus goes to the "Tickets vinculados" heading.

**The refusals** (`service-contract-messages.md` has every text). The link is **all or none**: the API answers the first refused ticket's code with `error.ticket_id`, so on any 422 about a ticket **nothing was linked**, and the page says so.

| Answer | What the page does |
|---|---|
| 422 `ticket_not_linkable`, `ticket_already_linked` with `ticket_id` | an `Alert` destructive at the top of the list: "Nenhum ticket foi vinculado. O ticket {código}: {a mensagem da API}" with the buttons "Tirar o ticket {código} da seleção" and "Atualizar a lista". The row of that ticket gets the line "{mensagem}" under its code, `text-destructive` with `XCircle`, and scrolls into view with the focus on its checkbox. The selection stays, so the clerk takes the ticket out and links again. `{código}` is found in the loaded rows by `ticket_id`; a ticket not on the page reads "um ticket da seleção" |
| 422 `service_contract_closed` | `Alert` destructive: the API's message and the button "Voltar ao contrato"; the selection is lost |
| 409 `conflict` (the same ticket linked meanwhile by someone else) | `Alert` destructive: "Algum ticket da seleção foi vinculado por outra pessoa. Nada foi vinculado. Atualize a lista e tente de novo." with "Atualizar a lista" (reads the suggestions again from the start; the selection keeps the tickets that are still on the list) |
| 422 `invalid` on `ticket_ids` | `Alert` with the API's message ("Escolha de 1 a 500 tickets.") |
| 403 | toast with the API's message and the permissions are refreshed |
| network failure | `Alert` "Sem conexão com o servidor. Confira a internet e tente de novo." with what was selected kept |

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the header and the sticky bar (disabled), then 8 skeleton rows (5 on a phone) |
| Loading more | the rows stay; the button shows "Carregando…" |
| Empty, nothing to suggest | `Empty`, icon `SearchX`, title "Nenhum ticket para sugerir", text "Não há entrada de {produto} de {cliente} lançada no estoque, pesada de {início} a {fim}, fora de outro contrato de serviço. Confira se o ticket está lançado no estoque e se o código do produtor e do produto estão vinculados na balança." Buttons "Voltar ao contrato" and, with `participant_alias:read` or `product_alias:read`, the link "Ver códigos da balança" (`/balanca/codigos`) |
| Everything loaded | the line "Todos os tickets foram carregados." under the table |
| Closed contract | the page is not offered (no button leads to it); by address: `Alert` info "Este contrato de serviço está encerrado e não recebe mais tickets." and "Voltar ao contrato" |
| Error loading | `Alert` destructive with the API's message and "Tentar de novo" |
| Not found | 6.7, "Voltar para contratos de serviço" |
| A farm (by address) | `NotAvailableState`, no API call |
| No permission | `ForbiddenState` |

## Responsive

360 px as above: the list is rows with 44 px checkboxes; the sticky bar has the count above two buttons of `h-11`; "Carregar mais tickets" is full width. From 768 px the table; the bar's count is on its left and the two buttons on its right. No sideways scroll at 320 px.

## Accessibility

- The table has the caption "Tickets sugeridos para o contrato de serviço {número}" (hidden); every checkbox is named by its ticket; the header checkbox is a real tri-state control.
- Space toggles a row's checkbox; **Shift+click selects a range** (an accelerator for the mouse; the header checkbox and the individual boxes do the same job by keyboard). The count and "Máximo de 500" are polite statuses.
- The refusal `Alert` is `role="alert"`; the row's own line is tied to its checkbox by `aria-describedby`.
- Focus: on opening, the page's `h1`; after "Carregar mais tickets", the first new row's checkbox; after an error, the refused ticket's checkbox (or the `Alert` when it is not on the page).
- The loading of more is `aria-busy`; the auto-reading of an empty leva says "Procurando mais tickets…" in a polite region.

## Acceptance criteria covered

AC-8 (the tickets that can be linked; the refusals with the ticket named; one call links 1 to 500, all or none), AC-9 (the suggestions in the period, a page at a time, by cursor; nothing linked until the user confirms), AC-10 (the line that says linking changes nothing), AC-27 ("Sugerir tickets" on the contract's detail).

## Open points

- The suggestion does not show the **client's name on each ticket** (all are the client's by construction) nor the product.
- **Selecting by period or "all of the month":** the 500-ticket limit and the cursor mean a month of more than 500 tickets takes two rounds. A "Vincular todos até 500" shortcut would be the same as the header checkbox with all loaded; none other is designed.
- The ticket's own page opens in another tab so the selection is not lost; if the build prefers the same tab, the selection must be kept in the URL or in `sessionStorage` (never in `localStorage`): not designed.
