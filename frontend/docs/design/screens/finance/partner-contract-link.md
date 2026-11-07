# Ligar uma carga a um contrato de sócio

**Not a route.** A dialog and a line added to three existing screens:
- **The withdrawal page:** `withdrawal.md`, `/comercial/retiradas/{id}`.
- **The withdrawals list:** `withdrawals.md`, `/comercial/retiradas`.
- **The outbound ticket:** `weighing/ticket.md`, `/balanca/tickets/{id}`.

**Users:** the scale operator or the finance clerk who knows which truck went to which buyer, and the office clerk · **Permission to link and unlink:** owner, `partner_contract:update` or `withdrawal:update` (AC-10, AC-32) · **Company kinds:** grain merchant only

Rules: `docs/product/features/shareholder-contracts.md` AC-8 to AC-13, AC-25, AC-32. Calls and names follow ADR 0019 Decisions 3 and 4 (`build/arch-partner-contracts` @ 9ca8111a; see `partner-contracts.md`). Patterns: `design-system.md` 6.4, 6.9, 6.15, 7.2, 8, 9.

## Purpose

A load of a partner contract is the sócio's ordinary withdrawal:
- **In the stock:** the ticket posts out of his balance first, and it may leave the balance below zero, with the ADR 0013 warning and never a refusal (AC-12).
- **In finance:** the withdrawal makes his fee receivable as always (AC-8).

Only then does someone say which of his contracts the load belongs to. That link is all this dialog does. **It never touches the stock, the fee or any conta** (AC-9, AC-12), and it says so.

## Who sees what (AC-25, AC-31, AC-32)

| Member | On the withdrawal and the ticket | In the dialog | In the withdrawals list |
|---|---|---|---|
| Owner, or `partner_contract:read` | "Contrato de sócio {número}", as a link to its page | number, sócio, buyer, product, harvest and "a entregar" of each open contract | the line "Contrato de sócio {número}" under the load, the number as a link |
| `withdrawal:update` without `partner_contract:read` | "Contrato de sócio {número}", as text, with no link | the same, **never the price, the notes, the files, the quantity or the delivered** (AC-32) | the same line, as text |
| `partner_contract:update` alone (neither of the above) | see open point 1 below | the same as the row above | as today |
| None of these | the withdrawal as today, with no line about a contract | — | as today |

The API decides (ADR 0019 Decision 3): the withdrawal's `partner_contract` is `{ id, number, label }` for the owner, `partner_contract:read` or `withdrawal:update`, and `null` for anyone else, who cannot tell "not linked" from "not allowed". `partner_contract_linkable` is `null` for a member without a link permission. The screen never hides a field it received, and never asks for more than the member may read. The withdrawal carries no buyer name, so the screens name the linked contract by its number only.

## Where the action is

**When it shows:**
- **Owner or link permission:** the member is the owner, or holds `partner_contract:update` or `withdrawal:update`.
- **An eligible withdrawal:** `partner_contract_linkable` is true: its producer is the seller of at least one **open**, not removed partner contract of the same product, and it is not `Reverted`. A withdrawal whose fee was not charged (`Canceled` by a member) **is** eligible and counts as delivered (AC-8). The flag does not check older reversals, so a rare withdrawal may show the action and the dialog then explains it cannot be linked (below).
- **Or an existing link:** the withdrawal is already linked, so it can be changed or unlinked.

**Where it sits:**

| Screen | Not linked | Linked |
|---|---|---|
| `withdrawal.md`, section "A retirada" | a new row **"Contrato de sócio"** with "Nenhum" and the `link` button **"Ligar a contrato de sócio"** | the row with the contract's name and the `link` buttons **"Trocar"** and **"Desligar"** |
| `withdrawal.md`, menu "Mais ações" | "Ligar a contrato de sócio" | "Trocar o contrato de sócio", "Desligar do contrato de sócio" |
| `withdrawals.md`, row menu | "Ligar a contrato de sócio" | "Trocar o contrato de sócio", "Desligar do contrato de sócio" |
| `weighing/ticket.md`, an outbound ticket **No estoque** whose producer is a sócio | inside the status block, under its sentence, the line "Esta saída é uma retirada de {sócio}." and the `outline` button **"Ligar a contrato de sócio"** | the line "Carga do contrato de sócio {número}." (the number a link with `partner_contract:read`) and the `link` buttons "Trocar" and "Desligar" |

- **The ticket** finds its withdrawal, with `partner_contract` and `partner_contract_linkable`, through `GET /withdrawals?ticket_id={id}` (ADR 0019 Decision 3). This needs `withdrawal:read`; without it, the ticket draws nothing here. The read is made only when the ticket is outbound and **No estoque**. The "is a sócio" part of the condition is `partner_contract_linkable` or an existing link: the ticket does not read the settings.
- **The ADR 0013 warning stays as it is.** A ticket that left the sócio below zero keeps that alert in the status block (`inventory/negative-balance.md`, on build/design-negative-stock). The link line goes **under** it.

## The dialog

```
+--------------------------------------------------------------+
| Ligar a carga a um contrato de sócio                    [x]  |
| Marco · 600,00 sc de Soja · 14/11/2026 · Ticket 48240        |
|                                                              |
| Contrato                                                     |
| (•) Contrato de sócio 004/2026 · Trading Y                   |
|     Soja 2025/26 · a entregar 3.800,00 sc                    |
| ( ) Contrato de sócio 006/2026 · Trading Z                   |
|     Soja 2024/25 · a entregar 1.000,00 sc                    |
|                                                              |
| (i) Esta carga foi lançada na safra Soja 2024/25. O contrato |
|     é da safra Soja 2025/26: a carga conta no contrato, e o  |
|     estoque não muda.                                        |
|                                                              |
| Ligar não muda o estoque, a taxa da retirada nem as contas.  |
|                                                              |
|                               [ Cancelar ] [ Ligar ]         |
+--------------------------------------------------------------+
```

`sm:max-w-lg`; below 640 px it is full screen with a fixed footer, the primary button on top (6.4).

- **Title:** "Ligar a carga a um contrato de sócio", or "Trocar o contrato de sócio" when the load is already linked.
- **Description:** "{sócio} · {quantidade} sc de {produto} · {data} · {Ticket código | Saída manual}".
- **The choice:** a `RadioGroup` of the **open** partner contracts whose seller is the withdrawal's producer and whose product is the withdrawal's.
  - **Each option:** the label is the full form of the name without the seller, who is the same for all ("Contrato de sócio 004/2026 · Trading Y"); its line is "{safra} · a entregar {x} sc". The rows are 44 px.
  - **Order:** the API's, the oldest delivery period first.
  - **Starting choice:** with one option, it is chosen. With several, nothing is chosen ("Escolha o contrato." on submit). When changing, the current contract is chosen and marked "(atual)".
- **Harvest differs** (AC-11): when the chosen contract's harvest is not the withdrawal's, an `Alert` `info` appears under the choice. Its text is "Esta carga foi lançada na safra {safra da carga}. O contrato é da safra {safra do contrato}: a carga conta no contrato, e o estoque não muda." It is not a block, only information.
- **Above the contract** (AC-13): when the load's quantity is greater than the chosen contract's "a entregar", an `Alert` `warning` reads "Com esta carga, o contrato fica {n} sc acima do combinado." It is allowed, and the button does not change.
- **The fixed line:** "Ligar não muda o estoque, a taxa da retirada nem as contas." (AC-9, AC-12), in `text-muted-foreground`.
- **No option:** the body is the line "{sócio} não tem contrato de sócio aberto de {produto}." With `partner_contract:create`, the button "Cadastrar contrato de sócio" goes to `/comercial/contratos-de-socios/novo?socio={id}&produto={id}&safra={id}`; without it there is only "Fechar".

| Action | What it does | Call |
|---|---|---|
| Ligar (pending "Ligando…", both buttons disabled) | 200: the dialog closes with the toast "Carga ligada ao contrato de sócio {número}.", and the page reads the withdrawal (or the ticket's withdrawal) again | `PUT /withdrawals/{id}/partner-contract` with `{ partner_contract_id, version }` |
| Cancelar, `X`, Esc | closes, with no question | none |

**Errors**, each an `Alert` destructive inside the dialog with the API's message; the dialog stays open and the list is read again:

| Case | Text (AC-10) |
|---|---|
| The producer is not the seller | "Esta carga não é do vendedor deste contrato." |
| Another product | "Produto diferente do contrato." |
| Closed meanwhile | "O contrato está encerrado." |
| The load's movement was undone (also an older reversal) | `withdrawal_reversed`: "Esta carga foi estornada e não pode ser ligada.", with "Atualizar" |
| 409 `conflict` | "Esta carga foi alterada por outra pessoa." with "Atualizar" |
| 403 | "Você não tem permissão para ligar esta carga." The permissions are refreshed |

The options come from `GET /partner-contracts/linkable?withdrawal_id={id}` (the three screens all know the withdrawal's id; the route also takes `ticket_id`, unused here). It answers `withdrawal` (`id`, `ticket_id`, `ticket_scale_code`, `withdrawn_on`, `quantity`, `harvest_id`, `harvest_name`, the current `partner_contract`) for the description and "(atual)", and `contracts` (`id`, `number`, `label`, `seller_name`, `buyer_name`, `product_name`, `harvest_name`, `to_deliver`) for the options. It never has a price, notes, files, the contract's quantity or delivered, for anyone. The harvest notice compares the option's `harvest_name` with the withdrawal's. A failed read shows "Não foi possível buscar os contratos." with "Tentar de novo".

- **A reversed load:** when the answer has `reversed: true` (and `contracts: []`), the body is the line "Esta carga foi estornada e não pode ser ligada." and the footer has only "Fechar". This covers a withdrawal undone before ADR 0019, which can still show the action.

## Unlinking (`ConfirmDialog`, `simple`)

- **Title:** "Desligar a carga do contrato de sócio {número}?"
- **Text:** "A carga continua como retirada de {sócio}, com a taxa. Ela só deixa de contar como entregue no contrato."
- **Buttons:** "Cancelar" and "Desligar" (`outline`, not destructive, because nothing is lost; pending "Desligando…").
- **Success:** toast "Carga desligada do contrato."
- **Call:** `DELETE /withdrawals/{id}/partner-contract?version={version}` (200, the withdrawal). Unlinking an empty link is a 200 with nothing to say; the page reads the withdrawal again.
- **Errors:** as in the dialog.
- **Who:** the same as linking.
- **When:** while the contract is open (PO @ f9bd475e). On a closed contract the action is not drawn; the API refuses it with 422 `partner_contract_closed` ("O contrato está encerrado."), shown in the dialog if the contract closed meanwhile. The withdrawal and the ticket do not know the contract's state, so they draw "Desligar" and let the API answer; the contract page knows it and hides it.

## The line in the withdrawals list (AC-25)

In the column "Retirada", a third line under the date, whenever the row's `partner_contract` is not `null`: the badge **Contrato de sócio** (the API's `label`) and the number ("004/2026"), the number as a link to the contract with `partner_contract:read`, plain text otherwise. Others see the row as today. No filter is added to the screen: the API's `partner_contract_id` filter is not used in this slice.

## Accessibility

- **The dialog:** `role="dialog"`, named by its title and described by its description line.
- **The choice:** a `fieldset` with the legend "Contrato", each option labelled with its two lines.
- **Focus:** it starts on the chosen option, or on the first one. On close it returns to the button that opened the dialog, or to the section's heading when that button is gone.
- **The two alerts** are announced politely once when they appear, never on every change of choice.
- **The ticket's line** is plain text inside the status block; its buttons name the sócio ("Ligar a carga de Marco a contrato de sócio").

## Acceptance criteria covered

AC-8 (the load is the sócio's withdrawal, fee as today), AC-9 and AC-12 (the fixed line; nothing in stock or finance changes), AC-10 (who may link, the refusals), AC-11 (the harvest notice), AC-13 (above the contract allowed, warned), AC-25 (the number in the withdrawals list and on the withdrawal, for those who may read it), AC-32 (the limited view of a clerk without `partner_contract:read`).

## Decisions and open points (the whole feature)

**Settled** by ADR 0019 (9ca8111a) and the PO (`build/po-shareholder-contracts` @ f9bd475e); the four documents and `harvest-position.md` follow them:
- **Names (design Q1):** the ADR's API sketch. Changes from the first draft: former sócios come from `GET /partner-contracts/sellers`, not list facets; the file's load is `withdrawal_id` (was `load_id`) and is changed with `PATCH …/attachments/{attachment_id}`; the balance answers `{ balance, open_to_deliver, available } | null`; `DELETE` routes take `?version=`; `label` and `over_delivered` are added; the removal refusal is `partner_contract_has_loads`; the link refusal for an undone load is `withdrawal_reversed`.
- **The advisory balance (design Q2):** no for `partner_contract:create` alone. The figures need the owner or `stock_balance:read`; otherwise `null` and the block is not drawn (`partner-contract-form.md`).
- **Undone loads:** a reversal unlinks the load (ADR 0019 Decision 3), so no screen draws an undone load under a contract.
- **Unlinking on a closed contract:** not allowed; reopen first (PO).
- **Notes on a closed contract:** received and removed (PO).
- **"The sócio's statement" (AC-25):** the withdrawal page, the withdrawals list and the ticket page (PO).
- **Export of the harvest position (AC-29):** none is added; the rule applies when one exists (PO).

**Open:**
1. **For the Architect: `partner_contract:update` alone.** It may link and unlink, but the withdrawal's `partner_contract` is `null` for it, so the withdrawal and the ticket cannot show the current link. Recommendation: add `partner_contract:update` to the field's list in Decision 3; it discloses nothing the linkable read does not already show. Until then the screens draw, for that member, only the action "Ligar a contrato de sócio" when `partner_contract_linkable` is true, with no "Contrato de sócio" row, and the dialog marks the current contract "(atual)" from the linkable read.
2. **For the Architect: the ticket of an unlinked file's load.** A file keeps `withdrawal_id` after its load is unlinked, but `attachments[]` carries no ticket code, so the page writes "Carga: retirada desligada do contrato" (`partner-contract.md`). Recommendation: add `withdrawal_ticket_scale_code` to each attachment, so the line can keep "Ticket 48213".
3. **Wording: settled by the PO** (`build/po-shareholder-contracts` @ 639f16fc). User-visible text, API messages included, says ligar / desligar / ligada (never "vincular") and encerrar / encerrado for the contract (never "fechar" / "fechado"). The pinned messages are AC-7, AC-10 ("O contrato está encerrado."), AC-13 and AC-15; the screens quote them. The ADR's messages follow the PO.
4. **For the PO: AC-25 wording** (ADR 0019 Decision 3) now also names `withdrawal:update`; the screens follow the ADR.

**Not designed here:**
- The **XML** of the sócio's note (slice 3, AC-17).
- The **accountant's** note question (AC-18).
- Q-A is answered (a) (load bigger than the balance posts negative with the ADR 0013 warning); the ticket part stays as designed.
