# Um contrato de sócio

**Route:** `/comercial/contratos-de-socios/{id}` · **Layout:** App · **Users:** the office clerk (follows the loads, keeps the sócio's notes), the owner · **Permission to open:** owner or `partner_contract:read`; the actions need `partner_contract:update`; the loads' links to their pages need `withdrawal:read` and `ticket:read` · **Company kinds:** grain merchant only

Rules: `docs/product/features/shareholder-contracts.md` AC-4, AC-5, AC-7, AC-8, AC-9, AC-11, AC-13 to AC-17, AC-33. Calls and names follow ADR 0019 (`build/arch-partner-contracts` @ 7b30a0a8; see `partner-contracts.md`). Patterns: `design-system.md` 3.5 (Detail), 6.5, 6.7, 6.9, 6.17, 6.18, 7.1, 7.2, 8, 9. The model is `contract.md` for the page and `contract-signed-copies.md` for the files.

## Purpose

One page that answers three questions about a sócio's sale:
- **What was agreed:** seller, buyer, grain, quantity, price and period.
- **How much has left:** each load, which is the sócio's withdrawal (AC-8).
- **Where his note is:** the sócio's own invoice, kept as a file on the contract (5a, AC-15).

The page also closes, reopens and removes the contract.

```mermaid
stateDiagram-v2
    direction LR
    state "Aberto" as Open
    state "Encerrado" as Closed
    [*] --> Open: Cadastrar
    Open --> Open: cargas ligadas, notas anexadas
    Open --> Closed: Encerrar contrato
    Closed --> Open: Reabrir contrato
    Open --> [*]: Remover (sem cargas ligadas)
    Closed --> Closed: notas anexadas
```

## Layout

Desktop, open, with two loads and one note:

```
+------------------------------------------------------------------------------+
| Contratos de sócios / 004/2026                                               |
|                                                                              |
| Contrato de sócio 004/2026 · Marco para Trading Y   [Contrato de sócio] [Aberto]|
|                                              [ Editar ] [Mais ações v]       |
| Soja · Soja 2025/26 · 5.000,00 sc                                            |
|                                                                              |
| (i) Este contrato é do sócio. A venda e o dinheiro são dele: nada entra nas  |
|     vendas, nas contas nem no resultado da empresa. Cada carga é uma         |
|     retirada de Marco, com a taxa de secagem e limpeza, como sempre.         |
|                                                                              |
| O contrato                                                                   |
|   Número           004/2026                                                  |
|   Vendedor (sócio) Marco Antonio Martins Ramos                               |
|   Comprador        Trading Y                                                 |
|   Produto          Soja                                                      |
|   Safra            Soja 2025/26                                              |
|   Quantidade       5.000,00 sc  (300.000 kg)                                 |
|   Preço por saca   R$ 121,00                                                 |
|   Entrega          10/11/2026 a 30/11/2026                                   |
|   Observações      —                                                         |
|                                                                              |
| Andamento                                                                    |
|   Contratado       5.000,00 sc                                               |
|   Entregue         1.200,00 sc   [barra]                                     |
|   A entregar       3.800,00 sc                                               |
|                                                                              |
| Cargas (2)                                                                   |
| +--------------------------------------------------------------------------+ |
| | Data        Origem         Quantidade    Safra                       [..] | |
| | 12/11/2026  Ticket 48213   600,00 sc     Soja 2025/26                [..] | |
| | 14/11/2026  Ticket 48240   600,00 sc     Soja 2024/25                [..] | |
| |             Carga lançada na safra Soja 2024/25.                          | |
| +--------------------------------------------------------------------------+ |
| As cargas são ligadas na retirada ou no ticket de saída de Marco.            |
| Ver retiradas de Marco                                                       |
|                                                                              |
| Notas do sócio (1)                                    [ + Adicionar notas ]  |
| A nota do sócio fica guardada aqui, no contrato. Ela não entra nas notas da  |
| empresa. Envie o DANFE em PDF ou foto: até 10 arquivos de até 20 MB.         |
| +--------------------------------------------------------------------------+ |
| | [PDF] contrato-socio-004-2026-1.pdf                                 [ ⋯ ] | |
| |       PDF · 210 KB · Carga: ticket 48213 · enviado por Ana em 12/11/2026 | |
| +--------------------------------------------------------------------------+ |
|                                                                              |
| Ver o histórico deste contrato                                               |
+------------------------------------------------------------------------------+
```

`max-w-3xl`; the table may use the full width. On a phone (360 px) the pairs stack, the title takes two lines, and "Editar" and the menu sit side by side under it at 44 px. Each load becomes a block, and each note a row as in `contract-signed-copies.md`.

## Components

`PageHeader` with `Breadcrumb`, `Badge` (6.9), `Alert`, `LabeledValue` (`dl`), `Progress`, `Table`, `Quantity`, `Money`, `DateTime`, `Button`, `DropdownMenu`, `ConfirmDialog` (`simple`), `Empty`, `Skeleton`, `RequirePermission`. Files: the documents variant of `FileInput` (6.17), the `Sheet` and the queue of `contract-signed-copies.md`, and `MediaViewer` for photos (6.18).

## Header

| Part | Content |
|---|---|
| Breadcrumb | "Contratos de sócios / {número}"; below 640 px a single link "Contratos de sócios" |
| Title | the full form: "Contrato de sócio 004/2026 · Marco para Trading Y" |
| Badges | **Contrato de sócio** and the situation (**Aberto** / **Encerrado**) |
| Description | "{produto} · {safra} · {quantidade} sc" |
| Button "Editar" | `outline`; owner or `partner_contract:update`; open only |
| Menu "Mais ações" | "Encerrar contrato" (open) or "Reabrir contrato" (closed), both for the owner or `partner_contract:update`; "Ver retiradas de {sócio}" (with `withdrawal:read`); "Ver histórico" (owner or `change_record:read`); then a `Separator` and "Remover" (owner or `partner_contract:update`, `text-destructive`; **disabled** with the line "Tem cargas ligadas. Encerre o contrato." when a load is linked, AC-7) |

The page has **no primary button**: nothing is registered from here. The loads are linked on the withdrawal or the ticket (`partner-contract-link.md`), and the notes have their own section button. **No NF-e action exists** on this page or on its loads (AC-14): the withdrawal and the ticket have none today, and this feature adds none.

## Notices

Under the header, an `Alert` `info` (`Info`, `role="status"`, never dismissible): the box shown in the layout. **It is always there**, because this is the place where someone could take the sale for the company's.

Only when they apply, below it:

| Notice | Shown when | Text |
|---|---|---|
| Closed | `status` is closed | `info`: "Este contrato foi encerrado em {data}. Ele não recebe novas cargas. As notas do sócio continuam aqui e podem ser enviadas." With `partner_contract:update`, the `outline` button "Reabrir contrato" |
| Above the contract | `over_delivered` is above zero | `warning`: "Entregue acima do contrato: {n} sc.", where {n} is `over_delivered` (AC-13) |
| The sócio left the settings | `seller_is_shareholder` is false | `info`: "{nome} não é mais sócio nas configurações. Este contrato continua, com as cargas e as notas, e pode ser encerrado." (AC-5) |

## O contrato

| Label | Content | API field |
|---|---|---|
| Número | the number, `tabular-nums` (it changes on the edit page) | `number` |
| Vendedor (sócio) | the name as a link to `/parceiros/{seller_id}` (with `partner:read`); "Sócio removido" when `seller_name` is `null` | `seller_id`, `seller_name` |
| Comprador | the same for the buyer; "Comprador removido" | `buyer_id`, `buyer_name` |
| Produto, Safra | names, as links (`product:read`, `harvest:read`) | `product_id`, `product_name`, `harvest_id`, `harvest_name` |
| Quantidade | `Quantity` in sc, with the kilos in parentheses | `quantity` |
| Preço por saca | `Money`. There is no "Valor do contrato": nothing in R$ is added up on the company's screens (AC-9, AC-26) | `price_per_sack` |
| Entrega | "{de} a {até}"; when the period is over and the contract is open, the muted line "O prazo de entrega passou." | `delivery_from`, `delivery_until` |
| Observações | the text, or "—" | `notes` |

## Andamento (AC-13)

| Row | Content | API field |
|---|---|---|
| Contratado | `Quantity` in sc | `quantity` |
| Entregue | `Quantity` with a `Progress` bar (`aria-hidden`); the sum of its linked loads, including those whose fee was not charged (AC-8). A load whose stock movement is undone is unlinked by the system, so it never counts (ADR 0019 Decision 3) | `delivered` |
| A entregar | `Quantity`; "0,00 sc" when delivered is at or above the quantity | `to_deliver` |

## Cargas (AC-8, AC-11, AC-13)

A `Table` with the caption "Cargas do contrato de sócio {número}" (hidden), in the API's order, oldest first.

| Column | Content | API field |
|---|---|---|
| Data | `withdrawn_on` | `loads[].withdrawn_on` |
| Origem | "Ticket {código}" (a link to the ticket with `ticket:read`) or "Saída manual" | `ticket_id`, `ticket_scale_code` |
| Quantidade | `Quantity` in sc | `quantity` |
| Safra | the harvest the stock chose. When `harvest_differs` is true (the load's harvest differs from the contract's, or the load has none), a second line in `text-muted-foreground`: "Carga lançada na safra {safra}.", or "Carga lançada sem safra." when `harvest_name` is `null` (AC-11) | `harvest_id`, `harvest_name`, `harvest_differs` |
| (Ações) | menu "Ações da carga de {data}": "Ver retirada" (`withdrawal:read`), "Ver ticket" (`ticket:read`), and, for the owner or `partner_contract:update` or `withdrawal:update` on an **open** contract, "Desligar do contrato" (`partner-contract-link.md`). On a closed contract the item is not drawn: the API refuses it (422 `partner_contract_closed`; PO @ f9bd475e), and the member reopens first | — |

- **An undone load** (the movement was reversed, AC-13): the system unlinks it in the same step (actor `System`, audited with `reason: "reversal"`; ADR 0019 Decision 3). It **leaves this table** and stops counting as delivered; there is no "Desfeita" row. If the ticket is relaunched, the new withdrawal is not linked: someone links it again on the withdrawal or the ticket. The change is visible in "Ver o histórico deste contrato".
- **No fee and no conta here:** the fee belongs to the withdrawal (AC-8) and is seen on its page; this table never shows R$. The API's `loads[].fee_status` is not drawn.
- **Empty:** "Nenhuma carga ligada ainda." with the line "Ligue cada carga na retirada ou no ticket de saída de {sócio}." and the link "Ver retiradas de {sócio}" (`/comercial/retiradas?produtor={seller_id}&produto={product_id}&periodo=todos`, with `withdrawal:read`).
- **Under the table** (when it has rows): the same line and link.

## Notas do sócio (AC-15, AC-16)

The section of `contract-signed-copies.md` ("The section", "Open and download", "Adding files", "The state of a file", "Messages", "Removing a file") with these differences:

| Part | Here |
|---|---|
| Heading | `h2` `id="notas-do-socio"`, "Notas do sócio ({n})", after "Cargas" |
| Text under the heading | "A nota do sócio fica guardada aqui, no contrato. Ela não entra nas notas da empresa." (AC-16, exact), then "Envie o DANFE em PDF ou foto: até 10 arquivos de até 20 MB." |
| Add button | "Adicionar notas", opening the `Sheet` "Adicionar notas do sócio"; on a phone, "Fotografar a nota" and "Escolher PDF ou foto" |
| Who | to see: owner or `partner_contract:read`; to add and remove: owner or `partner_contract:update` (AC-15, in place of `contract:update`) |
| Read-only line | "Você pode ver as notas, mas não anexar nem remover." |
| The load a file covers (AC-15; `withdrawal_id`, ADR 0019 Decision 6) | in the queue, each file has an optional `Select` "Carga", with "Sem carga" first and then the contract's `loads` ("Ticket 48213 · 12/11/2026 · 600,00 sc"). After sending, the load changes from the row's menu, "Mudar a carga" (the same `Select` in a small `Dialog`; owner or `partner_contract:update`). The row's muted line names the load from `withdrawal_ticket_scale_code` and `withdrawal_linked` (ADR 0019 Delta 1, D1-2), as a link to `/comercial/retiradas/{withdrawal_id}` with `withdrawal:read`, plain text otherwise:<br>• linked (`withdrawal_linked` true) with a code: "Carga: ticket {código}";<br>• linked, no code (a manual withdrawal): "Carga: saída manual";<br>• unlinked later (false) with a code: "Carga: ticket {código} (desligada do contrato)";<br>• unlinked, no code: "Carga: retirada desligada do contrato";<br>• no `withdrawal_id`: no "Carga" part.<br>An unlinked load stays on the file as history; it may be a reversed load, and the screen does not tell the two apart. The API's refusal "Esta carga não está ligada a este contrato." (422 `invalid` on `withdrawal_id`) shows on the file's row in the queue, or in the dialog |
| Messages | the same, with "Envie a nota em PDF ou foto (JPG, PNG ou WEBP)." for a wrong type, and the limit "Este contrato já tem 10 arquivos." |
| Removing | title "Remover esta nota?"; text "O arquivo {file_name} é apagado de vez e não há como recuperá-lo. O contrato continua."; toast "Nota removida."; the row becomes "Nota removida por {nome} em {data}." |
| Empty, may add | `Empty` `FileText`, title "Nenhuma nota do sócio.", text "Quando {sócio} emitir a nota da venda, guarde aqui o DANFE em PDF ou foto.", button "Adicionar notas" |
| No "Assinado" mark, no home counter, no list filter | these belong to company contracts only |
| A closed contract | still receives, shows and loses files, as for signed copies: the note often arrives after the last load (confirmed by the PO @ f9bd475e; ADR 0019 Decision 6) |
| File name | the system's (`file_name` from the API); the device's name is never shown (6.17, documents variant) |

**The XML of the sócio's note** (AC-17) is slice 3. The `accept` list and the type message change then. This page does not offer it before that.

## Confirmations

**Encerrar** (`simple`):
- **Title:** "Encerrar o contrato de sócio 004/2026, de Marco para Trading Y?"
- **Text:** "Ele não recebe novas cargas. As cargas ligadas e as notas continuam. Você pode reabri-lo depois."
- **Buttons:** "Cancelar" and "Encerrar contrato" (pending "Encerrando…").
- **Success:** toast "Contrato encerrado."

**Reabrir** (`simple`):
- **Title:** "Reabrir o contrato de sócio 004/2026, de Marco para Trading Y?"
- **Text:** "Ele volta a receber cargas e pode ser alterado."
- **Buttons:** "Cancelar" and "Reabrir contrato" (pending "Reabrindo…").
- **Success:** toast "Contrato reaberto." (AC-4)

**Remover** (`simple`; only without loads):
- **Title:** "Remover o contrato de sócio 004/2026, de Marco para Trading Y?"
- **Text:** "Ele sai da lista de contratos de sócios, com as notas anexadas. Esta ação não pode ser desfeita."
- **Buttons:** "Cancelar" and "Remover" (pending "Removendo…").
- **Success:** toast "Contrato removido.", and the page goes to the list.
- **A load linked meanwhile:** the API's 422 `partner_contract_has_loads` message shows in an `Alert` inside the dialog, and the dialog stays open; the page reads the contract again so the item becomes disabled.
- **A stale page:** a 409 `conflict` (the `version` changed) shows "Este contrato foi alterado por outra pessoa." with "Atualizar", as in the form.

## Actions

| Action | Call |
|---|---|
| Open the page | `GET /partner-contracts/{id}` (the contract with `label`, `delivered`, `to_deliver`, `over_delivered`, `loads[]`, `attachments[]`, `seller_is_shareholder`, `version`) |
| Encerrar, Reabrir, Remover | `POST /partner-contracts/{id}/close` and `POST /partner-contracts/{id}/reopen` with `{ version }`; `DELETE /partner-contracts/{id}?version=` (204) |
| Notas do sócio | the list comes with the contract (`attachments[]`); `POST /partner-contracts/{id}/attachments` (multipart `file` and optional `withdrawal_id`; 201, or 200 for the same bytes), `GET …/attachments/{attachment_id}` (and `/preview`), `PATCH …/attachments/{attachment_id}` with `{ withdrawal_id: uuid \| null }` ("Mudar a carga"), `DELETE …/attachments/{attachment_id}` (204). Download names start with `contrato-socio-` |
| Desligar do contrato | `partner-contract-link.md` |

## States and texts

| State | What the user sees |
|---|---|
| Loading | the breadcrumb and title area, then the skeleton of the notice, two `dl`s and a table of 3 rows |
| Not found | 6.7: "Registro não encontrado", "Voltar para contratos de sócios" |
| Error loading | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState`. A member with only `contract:read` lands here too (AC-31) |
| A name the member may not open | plain text instead of the link |

## Responsive

360 px as above. The loads table is blocks below 768 px: the date and the origin on top, then the quantity, then the harvest and its line. The menu button is 44 px. No sideways scroll at 320 px.

## Accessibility

- **Headings:** the `h1` is the full form of the name; "O contrato", "Andamento", "Cargas" and "Notas do sócio" are `h2`. The `<title>` is "Contrato de sócio 004/2026 · {APP_NAME}".
- **The notice** is text with an icon (`role="status"` only at load, not re-announced).
- **States are words:** "Entregue acima" and "Encerrado" are words with icons, never color alone. The progress bar is hidden from screen readers.
- **Focus:** confirmations return the focus to the menu button, or to the `h1` when the item is gone. After removing a note, the focus goes to the "Notas do sócio" heading.

## Acceptance criteria covered

AC-4 (close, reopen, files kept on closed), AC-5 (former sócio notice, removed names), AC-7 (remove only without loads), AC-8 and AC-9 (the always-on notice; no R$ and no conta here), AC-11 (the harvest line), AC-13 (contracted, delivered, to deliver, above the contract, undone loads unlinked by the system), AC-14 (no NF-e action), AC-15 and AC-16 (the notes section and its exact sentence), AC-17 (XML not offered before slice 3), AC-31 (only `partner_contract:read`).
