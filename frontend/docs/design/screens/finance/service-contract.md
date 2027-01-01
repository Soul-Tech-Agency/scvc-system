# Um contrato de serviço

**Route:** `/comercial/contratos/servico/{id}` · **Layout:** App · **Users:** the office clerk (links the tickets, bills, keeps the signed copy), the owner or manager (what was billed, received, and is still owed) · **Permission to open:** owner or `service_contract:read`; the actions need `service_contract:update` (edit, close, link and unlink tickets, signed copies), `service_contract:delete` (remove), being the owner (reopen), `service_statement:create` (bill), `service_statement:read` and `service_statement:delete` (the statements and their estorno); the links to other pages need `ticket:read` and `title:read` · **Company kinds:** grain merchant only

Rules: `docs/product/features/service-contracts.md` (AC-5 to AC-10, AC-14, AC-15, AC-17, AC-20, AC-24, AC-27), `docs/adr/0034-service-contracts.md` (D1, D3, D5, D6) and `.openapi.yaml` (`finance_service_contract_get`, `finance_service_ticket_link_list`, `finance_service_ticket_link_remove`, `finance_service_contract_close`, `finance_service_contract_remove`, `finance_service_statement_list`), `backend/crates/finance/docs/service-contracts.md`. Patterns: `design-system.md` 3.5 (Detail), 6.1, 6.5, 6.7, 6.9, 6.17, 6.18, 7.1, 7.2, 8, 9. The models are `contract.md` and `partner-contract.md`; the signed copies are `contract-signed-copies.md`. Naming: `service-contracts.md`.

## Purpose

One page for the whole life of a service contract: what was agreed, which of the client's tickets are in it, what was billed in each statement, what was received, and where the signed paper is. The page links the tickets (through `service-contract-ticket-suggestions.md`), starts a statement (`service-statement-form.md`), closes the contract, and removes it while nothing happened to it.

Nothing here moves stock or money by itself, and **linking or billing a ticket never changes the ticket, the stock, or the client's balance** (AC-10): the client keeps what the ticket posted, its final weight after the scale's discounts. The page says so once, in the section of the tickets.

```mermaid
stateDiagram-v2
    direction LR
    state "Aberto" as Open
    state "Encerrado" as Closed
    [*] --> Open: Cadastrar
    Open --> Open: vincular, desvincular, medir, estornar
    Open --> Closed: Encerrar contrato
    Closed --> Closed: estornar medição, vias assinadas, número
    Closed --> Open: Reabrir contrato
    Open --> [*]: Remover (sem tickets nem medições)
```

## Layout

Desktop, open, with two statements:

```
+------------------------------------------------------------------------------+
| Contratos de serviço / 001/2026                                              |
|                                                                              |
| Contrato de serviço 001/2026 · Prado Cereais  [Serviço] [Aberto] [Sem via assinada] |
|                              [ Gerar medição ] [ Editar ] [Mais ações v]     |
| Soja · Soja 2025/26 · 01/11/2026 a 31/12/2026                                |
|                                                                              |
| (!) 2 tickets foram alterados depois da medição.                             |
|     Ticket 48213 · medição de 14/11/2026   [ Ver medição ]                   |
|     Estorne a medição e cobre de novo.                                       |
|                                                                              |
| O contrato                                                                   |
|   Número           001/2026                          [ Mudar o número ]      |
|   Cliente          Prado Cereais                                             |
|   Produto · Safra  Soja · Soja 2025/26                                       |
|   Período          01/11/2026 a 31/12/2026                                   |
|   Serviços         Limpeza · R$ 1,50 por saca                                |
|                    Secagem · R$ 1,00 por saca por ponto acima de 14%         |
|   Peso cobrado     Peso líquido, antes dos descontos                         |
|   Pagamento        Cada medição é cobrada 30 dias depois dela.               |
|   Estimativa       5.000,00 sc  (300.000 kg)                                 |
|   Observações      —                                                         |
|                                                                              |
| Andamento                                                                    |
|   Volume cobrado   1.200,00 de 5.000,00 sc   [barra]  24%                    |
|   Valor cobrado    R$ 1.800,00                                               |
|   Recebido         R$ 0,00                                                   |
|   A receber        R$ 1.800,00                                               |
|                                                                              |
| Isenção da taxa de secagem e limpeza (service-contract-waiver.md, section 1) |
|   Sacas medidas                  1.500,00 sc  (90.000 kg)                    |
|   Sacas retiradas isentas    1.280,00 sc  (76.800 kg)                    |
|   Saldo de isenção                 220,00 sc  (13.200 kg)                    |
|   Isenção vale até               30/12/2026                                  |
|                                                                              |
| Taxas de retirada a cobrar  (section 2; only when there is one)          |
|                                                                              |
| Tickets vinculados (48)                          [ Sugerir tickets ]         |
| Cobrar não muda o ticket, o estoque nem o saldo do cliente.                  |
| +--------------------------------------------------------------------------+ |
| | Ticket   Pesagem          Peso líquido  Peso final  Umidade  Situação [..]| |
| | 48213    12/11 09:41      30.120 kg     29.580 kg   18,5%    [Cobrado] [Ticket alterado…] | |
| | 48240    14/11 15:02      28.400 kg     27.950 kg   16,0%    [Não cobrado]  | |
| +--------------------------------------------------------------------------+ |
| 1–20 de 48                                                                   |
|                                                                              |
| Medições (2)                                         [ Gerar medição ]       |
| +--------------------------------------------------------------------------+ |
| | Data         Tickets  Total           Conta a receber      Situação  [..] | |
| | 14/11/2026   30       R$ 1.200,00     vence 14/12  [Em aberto] [Confirmada]| |
| | 20/11/2026   18       R$ 600,00       vence 20/12  [Em aberto] [Confirmada]| |
| +--------------------------------------------------------------------------+ |
|                                                                              |
| Vias assinadas (0)                                    [ + Adicionar vias ]   |
| ...                                                                          |
| Ver o histórico deste contrato                                               |
+------------------------------------------------------------------------------+
```

`max-w-3xl` for the blocks; the two tables may use the full width (`max-w-6xl`). The prices and the amounts in the wireframe are examples: they are what the user typed, never defaults.

**Order of the sections** follows the work: notices, "O contrato", "Andamento", "Isenção da taxa de secagem e limpeza", "Taxas de retirada a cobrar", "Tickets vinculados", "Medições", "Vias assinadas".

Phone (360 px): the pairs stack; the title area takes two lines (the name, then the badges); the primary button goes under it at full width, with "Editar" and the menu side by side below it; each table becomes blocks, one per row.

## Components

`PageHeader` with `Breadcrumb`, `Badge` (6.9), `Alert`, `LabeledValue` (`dl`), `Progress`, `Table`, `Quantity`, `Money`, `DateTime`, `Button`, `DropdownMenu`, `Dialog` (the number), `ConfirmDialog` (`simple`), `Empty`, `Skeleton`, `RequirePermission`. Files: the documents variant of `FileInput` (6.17), the `Sheet` and the queue of `contract-signed-copies.md`, `MediaViewer` (6.18).

## Header

| Part | Content |
|---|---|
| Breadcrumb | "Contratos de serviço / {número}" (the first crumb links to the list); below 640 px a single link "Contratos de serviço" |
| Title | the full form: "Contrato de serviço 001/2026 · Prado Cereais" |
| Badges | **Serviço**, the situation (**Aberto** / **Encerrado**), and the signed mark (**Assinado** / **Sem via assinada**, a link to `#vias-assinadas`; `contract-signed-copies.md`) |
| Description | "{produto} · {safra} · {período}" |
| Primary button (one at most) | **"Gerar medição"** (owner or `service_statement:create`; open; goes to `/comercial/contratos/servico/{id}/medicoes/nova`) when the contract has at least one linked ticket (the links list's `meta.total` is above 0); otherwise **"Sugerir tickets"** (owner or `service_contract:update`; open), because there is nothing to bill before the tickets are linked |
| Button "Editar" | `outline`; owner or `service_contract:update`; open only; goes to `/comercial/contratos/servico/{id}/editar` |
| Menu "Mais ações" | "Sugerir tickets" or "Gerar medição" (the one that is not the primary); "Encerrar contrato" (owner or `service_contract:update`; open); "Reabrir contrato" (owner only; closed); "Ver histórico" (the history shows who closed and who reopened the contract: the audit's actor) (owner or `change_record:read`); a `Separator`; "Remover" (owner or `service_contract:delete`, `text-destructive`) |

**Remover is not disabled in advance:** the page knows whether the contract has linked tickets (the links total) and statements (the statements list), so the item is **disabled** with the second line "Tem tickets ou medições." when either exists, and enabled otherwise. The API still decides (`service_contract_in_use`).

On a closed contract there is no "Gerar medição", no "Sugerir tickets", no "Editar", no "Encerrar", and "Reabrir contrato" appears (in the menu and in the notice; to bill again, reopen first). What stays: "Mudar o número", the waiver balance and the approval or dismissal of its charges (`service-contract-waiver.md`), the signed copies, and the estorno of each statement.

## Notices

Above "O contrato", only the ones that apply (each an `Alert`, `role="status"`, none dismissible):

| Notice | Shown when | Text |
|---|---|---|
| Closed | `status` is `closed` | `info`: "Este contrato foi encerrado em {data}. Ele não recebe mais tickets nem medições. As medições já feitas continuam aqui e podem ser estornadas. Para cobrar de novo, o dono precisa reabrir o contrato." For the owner, the `outline` button "Reabrir contrato" |
| Tickets changed after billing | `flagged_tickets` has entries (AC-17) | `warning`, title "{n} ticket(s) alterado(s) depois da medição". Text "Estorne a medição e cobre de novo. A medição já feita não muda sozinha." Under it one line per flagged ticket (up to 5, then "e mais {n}"): "Ticket {código} · medição de {data}" with the link "Ver medição" (`/comercial/contratos/servico/{id}/medicoes/{statement_id}`) |
| The check stopped early | `flagged_truncated` is `true` | `info`, under the previous (or alone): "Só os primeiros 1.000 tickets cobrados foram conferidos." |
| Without a statement permission | the member has no `service_statement:read` | the "Medições" section shows its own line (States); no notice |

"Ticket alterado depois da medição" is the exact text of AC-17. The flag is for billed tickets only; an unbilled ticket in that state is refused in the preview (`ticket_not_linkable`).

## O contrato

`LabeledValue`s in a `dl`:

| Label | Content | API field |
|---|---|---|
| Número | the number, `tabular-nums`, with the `outline` button "Mudar o número" (below) | `number` |
| Cliente | the name as a link to `/parceiros/{partner_id}` with `partner:read`; "Parceiro removido" when `null` | `partner_id` |
| Produto · Safra | names, as links with `product:read`, `harvest:read` | `product_id`, `harvest_id` |
| Período | "dd/mm/aaaa a dd/mm/aaaa"; with the contract open and past `delivery_until`, the muted line "O período do contrato passou." | `delivery_from`, `delivery_until` |
| Serviços | one line per service: "Limpeza · R$ 1,50 por saca" · "Limpeza · R$ 95,00 por tonelada" · "Secagem · R$ 1,00 por saca por ponto acima de 14%" | `lines[]` |
| Peso cobrado | "Peso líquido, antes dos descontos" or "Peso final, depois dos descontos" | `billing_basis` |
| Pagamento | the payment sentence of `service-contract-form.md`, "How the payment is told" | `payment_modality`, `payment_term_days`, `payment_due_on` |
| Estimativa | `Quantity` in sc with the kilos in parentheses; "—" when none | `estimated_quantity` |
| Observações | the text, or "—" | `notes` |

### Mudar o número (dialog)

The dialog of `contract-number-dialog.md`, with these differences: the title is always "Mudar o número do contrato" (a service contract always has a number: the suggestion or the typed one, AC-7a); the line under the title is the full form "Contrato de serviço 001/2026 · Prado Cereais"; the helper is "Pode ser o número do papel. Não pode ficar em branco."; the 409 text is "Já existe um contrato de serviço com o número {número}." (`service_contract_number_in_use`, under the field, focus on it); the call is `PATCH /service-contracts/{id}` with `{ version, number }` (`finance_service_contract_update`). A 409 `conflict` shows the `Alert` of that dialog with "Atualizar". Owner or `service_contract:update`, also on a closed contract. Toast "Número do contrato alterado."

## Andamento (AC-15)

All of it comes from the API, computed and never stored.

| Row | Content | API field |
|---|---|---|
| Volume cobrado | `Quantity` in sc (kilos in the `title`); with an estimate "de {estimado} sc" and a `Progress` bar (`aria-hidden`) and the percentage in words ("24% da estimativa"); each billed ticket's weight counts once, even when it was billed on two lines | `figures.billed_grams`, `estimated_quantity`, `figures.progress` |
| Valor cobrado | `Money`: the confirmed statements | `figures.billed_amount` |
| Recebido | `Money`: what was settled on their contas | `figures.received` |
| A receber | `Money` | `figures.open` |

## Isenção da taxa de secagem e limpeza and Taxas de retirada a cobrar (AC-20g to AC-20l)

The two sections of `service-contract-waiver.md` (sections 1 and 2): the waiver balance (sacas medidas, retiradas com isenção, saldo, até quando), always shown, open or closed; and the shortfall charges with "Aprovar" and "Dispensar" (owner or `withdrawal:update`; list with `withdrawal:read`). There is no "Taxa de retirada" row, no "Mudar a isenção", and no "Isenta até" badge (W1).

## Tickets vinculados (AC-8, AC-9, AC-17)

`h2` with `id="tickets"`, "Tickets vinculados ({n})" with the links' total. The line under it, in `text-muted-foreground`: "Cobrar não muda o ticket, o estoque nem o saldo do cliente: o cliente fica com o que o ticket lançou, o peso final depois dos descontos da balança." Button **"Sugerir tickets"** (`outline`, or the header's primary; owner or `service_contract:update`; open).

A `Table`, caption "Tickets vinculados ao contrato de serviço {número}" (hidden), in the API's order, 20 per page, with the pager (100 at most; `tickets_pagina` in the URL):

| Column | Content | API field |
|---|---|---|
| Ticket | the scale's code, a link to `/balanca/tickets/{id}` with `ticket:read`, plain text otherwise; "Ticket removido" with `outline` neutral when `ticket` is `null` | `ticket.scale_code`, `ticket_id` |
| Pesagem | "dd/mm/aaaa hh:mm" of the second weighing | `ticket.second_weighing_at` |
| Peso líquido | `Quantity` in kg (whole kilos), with the sacas under it in `text-muted-foreground`; the header carries "(cobrado)" when the contract bills on it | `ticket.net_weight_kg` |
| Peso final | `Quantity` in kg (the grams as a decimal, `"29.580"`), with the sacas under it; "(cobrado)" when the contract bills on it; "—" when `null` | `ticket.final_weight_grams` |
| Umidade | shown only when the contract has a Secagem line: the value with "%" ("18,5%"); "—" with the hidden text "sem umidade" when none. The marks of the next paragraph sit under it | `ticket.moisture_values[]` |
| Situação | **Cobrado** (`success`, `Receipt`; links to the statement), **Não cobrado** (`outline` neutral, `CircleDashed`), or **Não cobrável** (`warning`, `Ban`; a ticket with a moisture the system cannot bill, see the marks below; it replaces "Não cobrado"); with **Ticket alterado depois da medição** (`warning`, `TriangleAlert`; `title` "Estorne a medição e cobre de novo.") when `changed_after_billing` is true | `statement_id`, `changed_after_billing` |
| (Ações) | `MoreHorizontal` menu named "Ações do ticket {código}": "Ver ticket" (`ticket:read`), "Ver medição" (when billed; `service_statement:read`), "Desvincular" (owner or `service_contract:update`; open; **disabled** with the second line "Já foi cobrado." when billed) | |

- **Weights are kilos first** (the scale's number the clerk compares with the paper), sacas under, because these are tickets and not the fee's totals; the totals ("Volume cobrado") are sacas first, as finance writes them (7.2).
- **Marks under the moisture, only for a contract with a Secagem line** (they warn before the preview does; the preview and the confirm are the authority). They are words with an icon, in this order of severity:
  - no moisture value on a per-point line: **Sem umidade** (`warning`);
  - **not billable** (final rule, AC-12, #84 Q-2 and Q-7): more than one discount marked as moisture carrying a value, or a moisture outside 0 to 100 (negative included, Delta 10). The ticket is not billed (on the drying line nor on the contract's other lines, since a ticket goes in one statement) until the clerk fixes it at the scale. The ticket shows the badge **Não cobrável** (`warning`, `Ban`) in "Situação", and under the moisture the reason in plain text: "Há mais de um desconto marcado como umidade." or "A umidade está fora de 0 a 100%." (the value is shown as it came, "104,0%"). The `title` of the badge is "Corrija na balança para cobrar a secagem."
  - The badge appears only on a ticket that is **not yet billed**; a billed ticket keeps **Cobrado**.
  - These marks never block linking or anything else on this page: the clerk fixes the ticket or the scale's codes and the mark goes away on the next read.
- **Empty:** `Empty`, icon `Link2`, title "Nenhum ticket vinculado", text "Os tickets do cliente entram no contrato quando você os vincula. O sistema sugere os de {produto} do período, e você confirma." Button "Sugerir tickets" (`service_contract:update`, open). On a closed contract: text "Este contrato foi encerrado sem tickets vinculados.", no button.

### Desvincular (`simple`)

Title "Desvincular o ticket 48213?". Text "Ele sai deste contrato e deixa de poder ser cobrado nele. O ticket, o estoque e o saldo do cliente não mudam." Then the waiver line or warning of `service-contract-waiver.md`, section 3 ("O saldo de isenção fica em {x} sc." or "O saldo de isenção ficará negativo em {x} sc. Será criada uma cobrança pendente…", AC-20h). Buttons "Cancelar" and "Desvincular" (pending "Desvinculando…"). Success: toast "Ticket desvinculado." (or "Ticket desvinculado. Cobrança pendente de {x} sc criada." when the answer's `data.shortfall_charge` is not null) and the page reads the links, the contract, and the charges again. Errors: `ticket_billed` shows its message in an `Alert` inside the dialog and the dialog stays open; a 404 (already unlinked) closes it and reads the list again. v1 unlinks one ticket at a time (the API has no bulk call; a question in `service-contract-messages.md`).

## Medições (AC-11 to AC-14)

`h2` with `id="medicoes"`, "Medições ({n})" with the statements' total. Button **"Gerar medição"** (the header's primary when it is not; owner or `service_statement:create`; open). Without `service_statement:read` the section is the line "Você não tem permissão para ver as medições." and no table.

A `Table`, caption "Medições do contrato de serviço {número}" (hidden), newest first (`issued_on DESC`):

| Column | Content | Alignment | API field |
|---|---|---|---|
| Data | `issued_on`, a link to `/comercial/contratos/servico/{id}/medicoes/{statement_id}` | left | `issued_on`, `id` |
| Tickets | how many tickets the items hold (distinct `ticket_id`) | right | `items[]` |
| Total | `Money` | right, `tabular-nums` | `total` |
| Conta a receber | with `title:read`: the situation badge of the conta (Em aberto, Parcial, Recebida, with **Vencida**), "vence {data}", as a link to `/financeiro/contas-a-receber/{title_id}`; "Sem conta: o total é R$ 0,00." for a zero total; "Desfeita com o estorno." once reversed | left | `title_id` + the conta's situation (**API addition**, `service-contract-messages.md`) |
| Situação | **Confirmada** (`success`, `CheckCircle2`) or **Estornada** (`secondary`, `Undo2`) | left | `status` |
| (Ações) | menu "Ações da medição de {data}": "Ver medição", "Ver a conta a receber" (`title:read`; confirmed with a conta), "Estornar medição" (owner or `service_statement:delete`; confirmed; after a `Separator`, `text-destructive`) | | |

Empty: `Empty`, icon `Receipt`, title "Nenhuma medição", text "Cada medição cobra os tickets que você escolher e cria uma conta a receber do cliente." Button "Gerar medição" (permission; open; **disabled** with "Vincule tickets primeiro." while the contract has no linked ticket).

The estorno is the confirmation of `service-statement.md`, opened here from the menu.

## Vias assinadas (AC-7)

The section `contract-signed-copies.md` ("The section", "Open and download", "Adding files", "The state of a file", "Messages", "Removing a file"), with these differences:

| Part | Here |
|---|---|
| Heading | `h2` `id="vias-assinadas"`, "Vias assinadas ({n})", after "Medições" |
| Who | to see: owner or `service_contract:read`; to add and remove: owner or `service_contract:update`; on a closed contract only the owner removes |
| File name | the system's, `contrato-<número>-<n>.<ext>` (the API's `file_name`); the device's name is never shown |
| The mark | **Assinado** / **Sem via assinada** in the header and in the list, as for contracts; **no home counter** and no card on the "Resumo" (S17) |
| Calls | `POST /service-contracts/{id}/attachments`, `GET …/{attachment_id}` (and `/preview`), `DELETE …/{attachment_id}` |
| A closed contract | still receives and shows files; only the owner removes one, with the same line and texts |
| Removing | the text of `contract-signed-copies.md`, "Remover esta via?" |

## Confirmations

**Encerrar contrato (`simple`):** title "Encerrar o contrato de serviço 001/2026 com Prado Cereais?". Text "Ele não recebe mais tickets nem medições. Os tickets vinculados que ainda não foram cobrados ficam sem cobrança. As medições já feitas continuam e podem ser estornadas. Para cobrar de novo, o dono precisa reabrir o contrato." (the same text as the list's; the API allows closing with unbilled tickets, so this sentence is the warning, and the page does not count them). Buttons "Cancelar" and "Encerrar contrato" (pending "Encerrando…"). Success: toast "Contrato encerrado."

**Reabrir contrato (`simple`) (AC-5a):** title "Reabrir o contrato de serviço 001/2026 com Prado Cereais?". Text "Ele volta a receber tickets e medições, e os tickets vinculados que ainda não foram cobrados podem ser cobrados. Ficam registrados quem o reabriu e o motivo." The reason "Motivo da reabertura" is required, at least 10 characters, with no limit shown (5.000 at most; above it, "O motivo é grande demais para guardar.") ("Informe o motivo da reabertura, com pelo menos 10 caracteres."; a 422 `invalid` on `reason` shows the API's message under the field), as in the grain contract. Buttons "Cancelar" and "Reabrir contrato" (pending "Reabrindo…"). Success: toast "Contrato reaberto." and the page reads the contract again; focus on the `h1`. Call `POST /service-contracts/{id}/reopen` with `{ version, reason }`; only the owner (item 166, 2026-12-31). **Who reopened, and why,** is in the history ("Ver histórico", `finance.service_contract.reopen`, the actor); the page itself shows no "reaberto por" line, because after the reopen the contract is simply open.
- **422 `service_contract_open`** (someone reopened it first): the dialog closes, the page reads the contract again, and a toast says "Este contrato de serviço já está aberto."
- **409 `conflict`:** the `Alert` of the stale page, inside the dialog, with "Atualizar".
- A statement made on a closed contract is refused with 422 `service_contract_closed`, whose text says to reopen (`service-contract-messages.md`).

**Remover (`simple`):** title "Remover o contrato de serviço 001/2026 com Prado Cereais?". Text "Ele sai da lista, com as vias assinadas. Esta ação não pode ser desfeita." Buttons "Cancelar" and "Remover" (pending "Removendo…"). Success: toast "Contrato removido." and the page goes to the list. `service_contract_in_use` shows its message in an `Alert` inside the dialog; the page reads the contract again so the item becomes disabled. A 403 also shows there, with only "Fechar" left; for a closed contract with signed copies, which only the owner removes: "Este contrato está encerrado e tem via assinada, que seria apagada de vez. Só o dono pode removê-lo, pela tela do contrato." (also in the list).

**A stale page (409 `conflict`)** on any action of the page: "Este contrato de serviço foi alterado por outra pessoa. Atualize para ver o que mudou e tente de novo." with "Atualizar" (reads the contract, the links, and the statements again). As the contract's `version` changes with every link, unlink, statement, and close, the page reads the contract again after each of its own actions and does not poll.

## Actions

| Action | Call |
|---|---|
| Open the page | `GET /service-contracts/{id}` (`finance_service_contract_get`: the contract, `figures`, `signed`, `flagged_tickets`, `flagged_truncated`, `attachments[]`, `version`); `GET /service-contracts/{id}/tickets?page=&per_page=` (`finance_service_ticket_link_list`); `GET /service-statements?service_contract_id=` (`finance_service_statement_list`, with `service_statement:read`) |
| Mudar o número | `PATCH /service-contracts/{id}` `{ version, number }` |
| Encerrar contrato | `POST /service-contracts/{id}/close` |
| Reabrir contrato | `POST /service-contracts/{id}/reopen` with `{ version, reason }` (ADR 0034 D13.7) |
| Aprovar / Dispensar cobrança | `POST /waiver-shortfall-charges/{id}/approve` `{ version, fee_per_sack?, due_on }`; `POST /waiver-shortfall-charges/{id}/dismiss` `{ version, reason }`; the list `GET /waiver-shortfall-charges?service_contract_id={id}&status=` (`service-contract-waiver.md`) |
| Remover | `DELETE /service-contracts/{id}` |
| Desvincular | `DELETE /service-contracts/{id}/tickets/{ticket_id}` (`finance_service_ticket_link_remove`; 200 `{ data: { shortfall_charge } }`, `null` when the unlink created no charge) |
| Vias assinadas | as above |
| Sugerir tickets, Gerar medição, Estornar medição | `service-contract-ticket-suggestions.md`, `service-statement-form.md`, `service-statement.md` |

## States and texts

| State | What the user sees |
|---|---|
| Loading | the breadcrumb and title area, then the skeleton of two `dl`s and two tables of 3 rows |
| Not found | 6.7: "Registro não encontrado", "Voltar para contratos de serviço" |
| A farm (by address) | `NotAvailableState`, no API call |
| Error loading | `Alert` destructive with the API's message and "Tentar de novo"; the tables fail apart from the contract (each section shows its own error with "Tentar de novo") |
| No permission | `ForbiddenState`; a member with only `contract:read` lands here too (S14) |
| Without `service_statement:read` | the "Medições" section is "Você não tem permissão para ver as medições."; the figures of "Andamento" still show |
| A name the member may not open | plain text instead of the link |
| A ticket that no longer exists | the row "Ticket removido", **Cobrado** or **Não cobrado**, and, when billed and `changed_after_billing`, the changed mark |

## Responsive

360 px as above. Both tables are blocks below 768 px: the ticket's code and the situation on top, the weights and the moisture under it, the menu button at 44 px (the row is not a tap target, 6.1); a statement's date, total, and situation on top, the conta under it. The notices stack above "O contrato". No sideways scroll at 320 px.

## Accessibility

- **Headings:** the `h1` is the full form of the name; "O contrato", "Andamento", "Tickets vinculados", "Medições", and "Vias assinadas" are `h2`. The `<title>` is "Contrato de serviço 001/2026 · {APP_NAME}".
- **Notices** are text with an icon (`role="status"` at load only). States are words and icons, never color alone ("Cobrado", "Ticket alterado depois da medição", "Estornada"). The progress bar is hidden from screen readers; the percentage is written.
- **Tables** have captions; the first column is the link; every row menu names its row ("Ações do ticket 48213", "Ações da medição de 14/11/2026").
- **Focus:** a confirmation returns the focus to the menu button, or to the section heading when the row is gone ("Tickets vinculados", "Medições"); after "Encerrar" or "Reabrir" it goes to the `h1`. After removing a signed copy, to the "Vias assinadas" heading. The header mark is a link named "Assinado: ir para as vias assinadas" or "Sem via assinada: ir para as vias assinadas".

## Acceptance criteria covered

AC-5 (close and remove; what the page allows after a statement), AC-5a (reopen, who reopened in the history), AC-12 (a ticket that cannot be billed for its moisture is shown as "Não cobrável" with the reason), AC-7 (number dialog, signed copies, the mark), AC-8 and AC-9 (the linked tickets, paged by 100 at most, unlink only while not billed), AC-10 (the line that says linking and billing change nothing), AC-14 (the statements, their estorno, allowed on a closed contract), AC-15 (the four figures, never computed here), AC-17 (the exact text, the check bounded at 1.000 billed tickets and its notice), AC-20g to AC-20l (the waiver balance, the unlink warning, the charges: `service-contract-waiver.md`), AC-21 (the conta of each statement is a link to the ordinary contas a receber), AC-24 (the permissions per section), AC-27 (the detail's parts: linked tickets, statements, receivables, flagged tickets, signed copies).

## Open points

- The `reopen` route is in the finance doc and ADR 0034 (D13.7) but was not yet in the OpenAPI file when this was written.
- API additions the page needs: names and lines in the list item; `scale_code` and `statement_id` on `flagged_tickets`; the conta's situation on the statement; a `billed` filter on the links list (`service-contract-messages.md`).
