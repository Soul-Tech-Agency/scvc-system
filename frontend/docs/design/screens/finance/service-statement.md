# Uma medição (and its estorno)

**Route:** `/comercial/contratos/servico/{id}/medicoes/{medicao}` (`{id}` is the contract, `{medicao}` the statement; a statement of another contract is the "not found" state) · **Layout:** App · **Users:** the office clerk (checks what was billed, estorna a wrong one), the owner or manager · **Permission to open:** owner or `service_statement:read`; "Estornar medição" needs `service_statement:delete`; "Gerar nova medição" needs `service_statement:create`; the links need `service_contract:read`, `title:read`, `ticket:read` · **Company kinds:** grain merchant only

Rules: `docs/product/features/service-contracts.md` (AC-13, AC-14, AC-17, AC-18, AC-21; US-4), `docs/adr/0034-service-contracts.md` (D5: reverse, titles of origin `service_statement`) and `.openapi.yaml` (`finance_service_statement_get`, `finance_service_statement_reverse`), `backend/crates/finance/docs/service-contracts.md` (ServiceStatement, Usecases: statement reverse). Patterns: `design-system.md` 3.5, 6.5 (Estorno), 6.7, 6.9, 7.1, 7.2, 8, 9. The model for the page is `withdrawal.md` (a record and its conta); for the estorno, `settlement-dialog.md` and `purchase.md`.

## Purpose

A statement is the frozen bill of a set of tickets. This page shows what was billed (each ticket, each service, the value), the conta a receber it created, and whether it is still in force. It is **never edited** (AC-14): a wrong statement is estornada while its conta has no baixa, and billed again. An estornada statement stays on the page, marked, so the history is whole.

```mermaid
stateDiagram-v2
    direction LR
    state "Confirmada" as C
    state "Estornada" as R
    [*] --> C: Confirmar medição
    C --> R: Estornar medição (a conta sem baixa)
    R --> [*]: os tickets voltam a poder ser cobrados
```

## Layout

Desktop, a confirmed statement:

```
+------------------------------------------------------------------------------+
| Contratos de serviço / 001/2026 / Medição de 24/11/2026                      |
|                                                                              |
| Medição de 24/11/2026 · Contrato de serviço 001/2026 · Porto Cereais         |
| [Confirmada]                                  [ Estornar medição ] [Mais v]  |
| 30 tickets · 15.230,00 sc · R$ 22.845,00                                     |
|                                                                              |
| (!) 1 ticket desta medição foi alterado depois dela.                         |
|     Ticket 48213. Estorne a medição e cobre de novo.                         |
|                                                                              |
| A medição                                                                    |
|   Data             24/11/2026                                                |
|   Contrato         Contrato de serviço 001/2026 · Porto Cereais              |
|   Peso cobrado     Peso líquido, antes dos descontos                         |
|   Categoria        Receita de limpeza                                        |
|   Total            R$ 22.845,00                                              |
|                                                                              |
| Conta a receber                                                              |
|   Prestação de serviço de Soja em 24/11/2026   [Em aberto]                   |
|   Vence em 24/12/2026 · Recebido R$ 0,00 de R$ 22.845,00                     |
|   Ver a conta a receber                                                      |
|                                                                              |
| Tickets cobrados (30)                                                        |
| +--------------------------------------------------------------------------+ |
| | Ticket  Pesagem      Peso       Umidade        Limpeza    Secagem  Total  | |
| | 48213   12/11 09:41  30.120 kg  18,5% (4,5 pt) R$ 753,00  R$ 1.356,75 ... | |
| |                      502,00 sc                 502,00 sc × R$ 1,50 ...    | |
| |         [Ticket alterado depois da medição]                              | |
| +--------------------------------------------------------------------------+ |
| Ver o histórico desta medição                                                |
+------------------------------------------------------------------------------+
```

`max-w-3xl` for the blocks; the table may use the full width. The amounts and prices are examples (what the user typed on the contract and on the tickets), never defaults.

An **estornada** statement, after the reverse:

```
| Medição de 24/11/2026 · Contrato de serviço 001/2026 · Porto Cereais         |
| [Estornada]                                                                  |
|                                                                              |
| (i) Esta medição foi estornada em 25/11/2026 14:05. Os 30 tickets estão livres |
|     para uma nova medição.                          [ Gerar nova medição ]   |
| ...                                                                          |
| Conta a receber                                                              |
|   Removida com o estorno.                                                    |
```

Phone (360 px): the title takes two lines, the badge under it; "Estornar medição" full width at 44 px, the menu beside "Gerar nova medição" when it applies; the tickets are blocks (the code and date, the weight, the moisture, one line per service, the ticket's total).

## Components

`PageHeader` with `Breadcrumb`, `Badge` (6.9), `Alert`, `LabeledValue` (`dl`), `Table`, `Money`, `Quantity`, `DateTime`, `Button`, `DropdownMenu`, `ConfirmDialog` (`simple`, the estorno), `Skeleton`, `RequirePermission`. The estorno is the `ConfirmDialog` `simple` of 6.5 in its "Estorno" form; it is not `ReverseMovementDialog` (that one is the stock's movement).

## Header

| Part | Content |
|---|---|
| Breadcrumb | "Contratos de serviço / {número do contrato} / Medição de {data}" (the first two crumbs link back); below 640 px one link "Contrato {número}" |
| Title | "Medição de {data} · Contrato de serviço {número} · {cliente}" |
| Badge | **Confirmada** (`success`, `CheckCircle2`) or **Estornada** (`secondary`, `Undo2`), never color alone |
| Description | "{n} tickets · {sc} sc · {total}" (the weight is the sum of the items' basis weights, each ticket once) |
| Button "Estornar medição" | `outline`, `Undo2`; owner or `service_statement:delete`; confirmed only. The page's one button; there is no primary because nothing is registered here |
| Menu "Mais ações" | "Ver o contrato"; "Ver a conta a receber" (`title:read`; confirmed with a conta); "Ver histórico" (owner or `change_record:read`: `/auditoria/alteracoes?entidade=service_statement&registro={id}`) |

## Notices

| Notice | Shown when | Text |
|---|---|---|
| Changed after billing | the contract's `flagged_tickets` has tickets of this statement (the page reads the contract's flags and keeps the ones whose `statement_id` is this one) | `warning`: "{n} ticket(s) desta medição foi(ram) alterado(s) depois dela. Estorne a medição e cobre de novo. Esta medição não muda sozinha." The tickets in the table carry **Ticket alterado depois da medição** (`warning`, `TriangleAlert`) |
| Reversed | `status` is `reversed` | `info`: "Esta medição foi estornada em {data e hora}. Os {n} tickets estão livres para uma nova medição." (one ticket: "O ticket está livre para uma nova medição.") With `service_statement:create` and an open contract, the button "Gerar nova medição" (goes to `/comercial/contratos/servico/{id}/medicoes/nova`). On a closed contract: "O contrato está encerrado: para cobrar de novo, reabra o contrato." (for whoever can reopen: owner or `service_contract:update`; for any other member "O contrato está encerrado: para cobrar de novo, alguém com permissão precisa reabrir o contrato."; RA-11, approved 2026-12-16; no variable parts) with "Reabrir contrato" (`service_contract:update`; **Provisório, #84 Q-5**; under (a) the "Gerar nova medição" button stays) |
| The conta has a baixa | confirmed, and the conta is `Parcial` or `Recebida` (the page knows it from the conta's situation) | `info`: "A conta a receber desta medição já tem baixa. Para estornar a medição, estorne antes as baixas." with "Ver a conta a receber" (`title:read`) and no "Estornar medição" button; the item is disabled with that line in the menu |

## A medição

`LabeledValue`s:

| Label | Content | API field |
|---|---|---|
| Data | `issued_on` | `issued_on` |
| Contrato | the full name as a link to `/comercial/contratos/servico/{id}` | `service_contract_id` |
| Peso cobrado | from the contract: "Peso líquido, antes dos descontos" or "Peso final, depois dos descontos" (shown as the contract has it now; a statement keeps the weights it billed in its items) | contract's `billing_basis` |
| Categoria | the category's name, a link to `/financeiro/categorias` is not drawn (plain text) | `category_id` |
| Total | `Money` | `total` |
| Estornada em | only when reversed, "dd/mm/aaaa hh:mm" | `reversed_at` |

### Conta a receber (AC-13, AC-18, AC-21)

The statement's value and **how it is paid are two separate things** (AC-18): this block is the only place the page talks about payment, and it reads the conta, not the statement.

| State | What the block shows |
|---|---|
| Confirmed, total above zero | the conta's description as a link to `/financeiro/contas-a-receber/{title_id}` ("Prestação de serviço de Soja em 24/11/2026", with `title:read`), the situation badge (Em aberto, Parcial, Recebida, and **Vencida**, 6.9), "Vence em {data}", "Recebido {R$} de {total}" |
| Confirmed, total zero | "Não há conta a receber: o total é R$ 0,00." |
| Reversed | "Removida com o estorno." |
| Without `title:read` | the situation line is "Você não tem permissão para ver a conta a receber." |

The conta's situation, due date, and received amount are **API additions** to the statement (`service-contract-messages.md`); without them, the block shows only the link.

## Tickets cobrados

A `Table`, caption "Tickets cobrados na medição de {data}" (hidden), grouped by ticket exactly as the preview of `service-statement-form.md` (the same columns, the same "how it was worked out" lines, no "Tirar da medição", the same total in the footer), in the order of the items. The weights and the moisture are **what was billed**, taken from the items; the page never recomputes them from the tickets as they are today. The ticket's code is a link to `/balanca/tickets/{id}` with `ticket:read`. A ticket changed after billing carries the mark above. Pages of 50 when there are more than 50 tickets (the pager of 6.1 on the items, client-side: the API sends the items whole).

## Estornar medição (the confirmation)

`ConfirmDialog` `simple`, the estorno form of 6.5 (the API takes no reason: no body).

- **Title:** "Estornar a medição de 24/11/2026, de R$ 22.845,00?"
- **Text:** "A conta a receber de R$ 22.845,00 é removida e a medição fica no histórico como Estornada. Os 30 tickets voltam a poder ser cobrados. Esta ação não pode ser desfeita." For a zero total: "A medição fica no histórico como Estornada. Os 30 tickets voltam a poder ser cobrados. Esta ação não pode ser desfeita." With one ticket the sentence is "O ticket volta a poder ser cobrado." (singular for 1, plural otherwise).
- **Under it, only on a closed contract:** "O contrato está encerrado. Para cobrar estes tickets de novo, será preciso reabri-lo."
- **Buttons:** "Cancelar" and "Estornar" (`destructive`; pending "Estornando…"). The dialog closes by its buttons and Esc.
- **Success:** toast "Medição estornada." and the page reads the statement and the contract again (the notice "Reversed" appears; the focus goes to the `h1`).
- **Errors, in the dialog (it stays open):**

| Answer | What the dialog shows |
|---|---|
| 422 `title_has_settlements` | `Alert` destructive with the API's message and the link "Ver a conta a receber"; the confirm button is disabled. The page reads the conta again so its notice appears |
| 422 `statement_reversed` | `Alert` with the API's message ("Esta medição já foi estornada.") and the button "Atualizar", which reads the page again and closes the dialog |
| 409 `conflict` (a baixa was registered meanwhile, or the contract changed) | `Alert` destructive: "A conta a receber desta medição mudou enquanto você estornava. Nada foi estornado. Atualize e tente de novo." with "Atualizar" |
| 404 | the dialog closes and the page shows the not-found state |
| 403 | toast with the API's message; the permissions are refreshed |
| network failure | toast "Sem conexão com o servidor. Confira a internet e tente de novo."; the dialog stays |

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | reads the statement, the contract (for its name, the basis, the flags, and the closed state), and, with `title:read`, the conta | `GET /service-statements/{id}` (`finance_service_statement_get`); `GET /service-contracts/{id}` |
| Estornar medição | the confirmation above | `POST /service-statements/{id}/reverse` (`finance_service_statement_reverse`; no body; 200 with the statement) |
| Gerar nova medição | goes to the form | none |
| Reabrir contrato (on the closed-contract notice, with `service_contract:update`) | the confirmation of `service-contract.md`, then the page reads the contract again | `POST /service-contracts/{id}/reopen` with `{ version }` |

## States and texts

| State | What the user sees |
|---|---|
| Loading | the breadcrumb and title, then the skeleton of two `dl`s and a table of 5 rows |
| Not found | 6.7: "Registro não encontrado", "Voltar para o contrato" |
| Error loading | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| A farm (by address) | `NotAvailableState`, no API call |
| A ticket that no longer exists | the row "Ticket removido" with the values billed |

## Responsive

360 px as above: blocks for the tickets, the buttons at 44 px, the dialog full width with a stacked footer (6.4). From 768 px the table; between 768 and 1279 px "Pesagem" goes under the ticket's code. No sideways scroll at 320 px.

## Accessibility

- The `h1` is the whole title; "A medição", "Conta a receber", and "Tickets cobrados" are `h2`. The badges are words with icons; a reversed statement is "Estornada" in words and in the `Alert`.
- The estorno dialog is an `AlertDialog` (focus on "Cancelar", Radix's default; back to the button that opened it, or the `h1` when the page changed). Its errors are `role="alert"`.
- The table has a caption; the first column is the link; the marks under a ticket are text.

## Acceptance criteria covered

AC-13 (a confirmed statement shows exactly what the preview showed; one conta per statement, none for a zero total), AC-14 (never edited; estorno only of a confirmed statement whose conta has no baixa, also on a closed contract; the tickets free again; the Estornada record kept), AC-17 (the flagged tickets and the way out: estornar and bill again), AC-18 (the conta apart from the statement's value), AC-21 (the conta is an ordinary conta a receber), AC-24 (`service_statement:read`, `:delete`).

## Open points

- The conta's situation, due date, and received amount on the statement, and the code and weighing time of each item, are API additions (`service-contract-messages.md`).
