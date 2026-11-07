# Ligar uma carga a um contrato de sócio

**Not a route.** A dialog and a line added to three existing screens:
- **The withdrawal page:** `withdrawal.md`, `/comercial/retiradas/{id}`.
- **The withdrawals list:** `withdrawals.md`, `/comercial/retiradas`.
- **The outbound ticket:** `weighing/ticket.md`, `/balanca/tickets/{id}`.

**Users:** the scale operator or the finance clerk who knows which truck went to which buyer, and the office clerk · **Permission to link and unlink:** owner, `partner_contract:update` or `withdrawal:update` (AC-10, AC-32) · **Company kinds:** grain merchant only

Rules: `docs/product/features/shareholder-contracts.md` AC-8 to AC-13, AC-25, AC-32. Calls and names are proposals for the ADR (`partner-contracts.md`). Patterns: `design-system.md` 6.4, 6.9, 6.15, 7.2, 8, 9.

## Purpose

A load of a partner contract is the sócio's ordinary withdrawal:
- **In the stock:** the ticket posts out of his balance first, and it may leave the balance below zero, with the ADR 0013 warning and never a refusal (AC-12).
- **In finance:** the withdrawal makes his fee receivable as always (AC-8).

Only then does someone say which of his contracts the load belongs to. That link is all this dialog does. **It never touches the stock, the fee or any conta** (AC-9, AC-12), and it says so.

## Who sees what (AC-25, AC-31, AC-32)

| Member | On the withdrawal and the ticket | In the dialog | In the withdrawals list |
|---|---|---|---|
| Owner, or `partner_contract:read` | the linked contract's full name, as a link to its page | number, sócio, buyer, harvest and "a entregar" of each open contract | the line "Contrato de sócio {número}" under the load |
| `withdrawal:update` or `partner_contract:update` without `partner_contract:read` | the linked contract's number and buyer, as text, with no link | the same five things, **never the price, the notes or the files** (AC-32) | nothing more than today |
| Neither | the withdrawal as today, with no line about a contract | — | as today |

The API sends only what the member may see (proposal). The screen never hides a field it received, and never asks for more than the member may read.

## Where the action is

**When it shows:**
- **Owner or link permission:** the member is the owner, or holds `partner_contract:update` or `withdrawal:update`.
- **An eligible withdrawal:** it is not undone, not canceled by the stock, and its producer is the seller of at least one **open** partner contract of the same product. The API says so in `partner_contract_linkable` (proposal).
- **Or an existing link:** the withdrawal is already linked, so it can be changed or unlinked.

**Where it sits:**

| Screen | Not linked | Linked |
|---|---|---|
| `withdrawal.md`, section "A retirada" | a new row **"Contrato de sócio"** with "Nenhum" and the `link` button **"Ligar a contrato de sócio"** | the row with the contract's name and the `link` buttons **"Trocar"** and **"Desligar"** |
| `withdrawal.md`, menu "Mais ações" | "Ligar a contrato de sócio" | "Trocar o contrato de sócio", "Desligar do contrato de sócio" |
| `withdrawals.md`, row menu | "Ligar a contrato de sócio" | "Trocar o contrato de sócio", "Desligar do contrato de sócio" |
| `weighing/ticket.md`, an outbound ticket **No estoque** whose producer is a sócio | inside the status block, under its sentence, the line "Esta saída é uma retirada de {sócio}." and the `outline` button **"Ligar a contrato de sócio"** | the line "Carga do contrato de sócio {número} · {comprador}." (a link with `partner_contract:read`) and the `link` buttons "Trocar" and "Desligar" |

- **The ticket** finds its withdrawal with `GET /withdrawals?ticket_id={id}` (the list already takes `ticket_id`). This needs `withdrawal:read`; without it, the ticket draws nothing here. The read is made only when the ticket is outbound and **No estoque**.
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

| Action | What it does | Call (proposal) |
|---|---|---|
| Ligar (pending "Ligando…", both buttons disabled) | 200: the dialog closes with the toast "Carga ligada ao contrato de sócio {número}.", and the page reads the withdrawal (or the ticket's withdrawal) again | `PUT /withdrawals/{id}/partner-contract` with `{ partner_contract_id, version }` |
| Cancelar, `X`, Esc | closes, with no question | none |

**Errors**, each an `Alert` destructive inside the dialog with the API's message; the dialog stays open and the list is read again:

| Case | Text (AC-10) |
|---|---|
| The producer is not the seller | "Esta carga não é do vendedor deste contrato." |
| Another product | "Produto diferente do contrato." |
| Closed meanwhile | "O contrato está fechado." |
| The withdrawal was undone or canceled meanwhile | `withdrawal_undone`: "Esta retirada foi cancelada ou desfeita.", with "Atualizar" |
| 409 `conflict` | "Esta carga foi alterada por outra pessoa." with "Atualizar" |
| 403 | "Você não tem permissão para ligar esta carga." The permissions are refreshed |

The options come from `GET /partner-contracts/linkable?withdrawal_id={id}` (proposal). It returns, for each option, only the fields of "Who sees what". A failed read shows "Não foi possível buscar os contratos." with "Tentar de novo".

## Unlinking (`ConfirmDialog`, `simple`)

- **Title:** "Desligar a carga do contrato de sócio {número}?"
- **Text:** "A carga continua como retirada de {sócio}, com a taxa. Ela só deixa de contar como entregue no contrato."
- **Buttons:** "Cancelar" and "Desligar" (`outline`, not destructive, because nothing is lost; pending "Desligando…").
- **Success:** toast "Carga desligada do contrato."
- **Call:** `DELETE /withdrawals/{id}/partner-contract` (proposal).
- **Errors:** as in the dialog.
- **Who:** the same as linking.
- **When:** while the contract is open. On a closed contract the action is not drawn (see open point 3).

## The line in the withdrawals list (AC-25)

In the column "Retirada", a third line under the date, for a linked load and a member with `partner_contract:read`: the badge **Contrato de sócio** and the number ("004/2026"), the number as a link to the contract. Others see the row as today. There is no new filter.

## Accessibility

- **The dialog:** `role="dialog"`, named by its title and described by its description line.
- **The choice:** a `fieldset` with the legend "Contrato", each option labelled with its two lines.
- **Focus:** it starts on the chosen option, or on the first one. On close it returns to the button that opened the dialog, or to the section's heading when that button is gone.
- **The two alerts** are announced politely once when they appear, never on every change of choice.
- **The ticket's line** is plain text inside the status block; its buttons name the sócio ("Ligar a carga de Marco a contrato de sócio").

## Acceptance criteria covered

AC-8 (the load is the sócio's withdrawal, fee as today), AC-9 and AC-12 (the fixed line; nothing in stock or finance changes), AC-10 (who may link, the three refusals), AC-11 (the harvest notice), AC-13 (above the contract allowed, warned), AC-25 (the number in the withdrawals list and on the withdrawal, for those who may read it), AC-32 (the limited view of a clerk without `partner_contract:read`).

## Open points (the whole feature)

**For the Architect (the ADR in progress):**
1. **Every call and field name** in the four documents is a proposal: the list and its facets for former sócios, `next-number`, `seller-balance`, `linkable`, the link `PUT`/`DELETE`, `partner_contract_linkable` and `partner_contract` on the withdrawal, `seller_is_shareholder`, attachments with `load_id`, and the harvest position's `partner_contracts` (in `harvest-position.md`). The ADR wins. I will align the documents to it in one delta.
2. **The advisory balance (AC-6).** The figure is the sócio's stock balance. Today it needs `stock_balance:read`. Should the form show it to a member with only `partner_contract:create`? I designed it as shown, with the block hidden when the API sends `null`.

**For the PO:**
3. **Unlinking on a closed contract.** AC-4 says a closed contract takes no new links, and is silent on removing one. I do not offer "Desligar" on a closed contract (reopen first). Confirm.
4. **Notes on a closed contract.** AC-4 says it "keeps its attachments". I let it also **receive** notes, as company contracts do with signed copies (the note often comes after the last load). Confirm.
5. **"The sócio's statement" (AC-25).** I did not find a screen by that name. I put the number on the withdrawal, the withdrawals list and the ticket. If the statement is the stock balances or movements filtered by the sócio, which one?
6. **"Contratos de sócios" in the harvest position export (AC-29).** The page has no export today. The rule is kept for when one exists, and the print hides nothing beyond the section's own permission.

**Not designed here:**
- The **XML** of the sócio's note (slice 3, AC-17).
- The **accountant's** note question (AC-18).
- Q-A option (b) (AC-12): if the user picks it, the ticket refusal is a stock screen, and I revise the ticket part.
