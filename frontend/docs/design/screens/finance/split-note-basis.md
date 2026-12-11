# A nota de um ticket dividido: "Por ticket" ou "Por sacas"

**Route:** none: it changes two dialogs and one block that exist (`screens/fiscal/issue-invoice-dialog.md` for a sale's note, `screens/fiscal/invoice-attach-form.md` for a producer's note) and adds the cover line to the screens that list parts · **Users:** the finance clerk (issues and links the notes), the commercial clerk (sees which part has a note), the owner · **Permission:** `invoice:create` to issue or attach, `invoice:read` to open a note; the cover line needs no permission beyond the screen's own (number and basis come with the part) · **Company kinds:** sale side both kinds; purchase side grain merchant only · **Features:** `sale-allocations.md` (AC-8, AC-21 to AC-21c), `purchase-split.md` (AC-10, AC-11), ADR 0041 A3 and A4, ADR 0037 Delta 7 §7.3 and §7.4

Slices: FF1 (the sale's issue dialog), FF2 (linking a producer's note "por ticket"), F3 and FP3 (the cover line on the sale, contract and purchase screens). This file is written under `finance/` because it serves both sides; the owner of `screens/fiscal/` merges the two dialog changes into `issue-invoice-dialog.md` and `invoice-attach-form.md` when frontend-dev builds FF1 and FF2 (until then, this file wins where they differ).

## The rule in words (decided by the user, 2026-12-11)

A split ticket's notes follow **one basis**, chosen per ticket:

- **"Por ticket":** one note covers every part of the ticket.
- **"Por sacas":** one note per part (a contract's part, and on the sale side the priced part with no contract).

A ticket never mixes the two. The first live note sets the basis; the basis is free again only when every note of the ticket is canceled (sale) or unlinked or removed (purchase). **Every part shows its cover**: "NF {número} · por sacas", "NF {número} · por ticket", or "Sem nota" (`NoteCover`, 6.28.6). A sale or ticket **without a split** has one part and keeps one note, which reads "por ticket".

## Where the cover line is shown

| Screen | Where | Spec |
|---|---|---|
| Sale | the "Nota" column of "Contratos" and its "Não alocado" row; the block "Notas fiscais" | `sale.md` |
| Sales list | the "Nota" column | `sales.md` |
| Sale contract | the "Nota" column of "Entregas (vendas)" | `contract.md` |
| Sale split editor | the "Nota" column of the lines | `sale-split.md` |
| Purchase | the row "Nota" in "No financeiro e no estoque" and the block "Notas fiscais" | `purchase.md` |
| Purchases list, purchase contract | the "Nota" column | `purchases.md`, `contract.md` |
| Ticket | the "Nota" column of the panel "Para onde foram as sacas" | `weighing/ticket.md` |

## 1. Sale: the issue dialog with a basis (FF1)

### The block "Notas fiscais" of a split sale

The table of `issue-invoice-dialog.md` gains the column **Cobre** ("Ticket inteiro" for "por ticket"; "Contrato {número}" or "Parte sem contrato" for "por sacas") and the basis in the hidden header text. The rules of "The sale and its notes" change:

| The sale and its notes | What the block shows |
|---|---|
| Not Precificada **and no part priced** | as today: "Só uma venda precificada recebe nota fiscal." and the button disabled |
| A split sale with at least one priced part, no live note | "Esta venda ainda não tem nota fiscal." and "Emitir nota fiscal" (the dialog chooses the basis) |
| A live note "por ticket" | the table; the button is not shown (the whole ticket is covered) |
| Live notes "por sacas" and a part still without a note | the table, the line "Faltam notas: {contratos}." and "Emitir nota fiscal" (the dialog then offers only "por sacas", the parts without a note) |
| Live notes "por sacas" on every part | the table; the button is not shown |
| A note Rejeitada | as today (the alert and "Abrir a nota": a new note would leave a hole in the numbering); for a "por sacas" note the alert names its part |
| Only Denegada or Cancelada notes | the table and "Emitir nota fiscal"; the basis is free again |

A sale **without a split** (no allocation, or one allocation and no remainder) keeps today's dialog, with no basis step.

### The dialog

```
+--------------------------------------------------------------+
| Emitir nota fiscal                                      [x]  |
| Venda de 1.312,00 sc de Soja para Agro Comercial Ltda.       |
|                                                              |
| Base da nota                                                 |
| (•) Uma nota para o ticket inteiro  (por ticket)             |
|     Tem todos os contratos e todas as parcelas.              |
| ( ) Uma nota por contrato  (por sacas)                       |
|     Cada parte sai numa nota, com o preço e as parcelas dela.|
|                                                              |
| (!) Parte do ticket está sem contrato e sem preço: a nota    |
|     só sai com todo o peso precificado.                      |
|                                                              |
| Informações adicionais (opcional)                            |
| [__________________________________________________]        |
|                        [ Cancelar ] [ Emitir nota ]          |
+--------------------------------------------------------------+
```

With "Uma nota por contrato" the dialog adds the part list (a `RadioGroup`, one option per part):

```
| Qual parte vai nesta nota?                                   |
| (•) Contrato 007/2026 · 330,33 sc · R$ 39.639,60             |
| ( ) Contrato 008/2026 · 981,67 sc · R$ 119.763,74            |
|     NF 1201 · por sacas                          (já tem nota)|
| ( ) Contrato 010/2026 · 596,01 sc · a fixar                  |
|     Sem preço ainda: a nota sai quando a parte tiver preço.  |
```

| Field | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Base da nota | `RadioGroup` with the two options above; shown only for a split sale | yes | "por ticket" when every part is priced; "por sacas" when not; **fixed** to the basis of the live notes when there is one | "Escolha como a nota sai." | `basis` (`ticket`, `sacas`) |
| Qual parte vai nesta nota? | `RadioGroup` of the parts; shown with "por sacas" | yes (with "por sacas") | the first part with a price and without a note | "Escolha a parte da nota." | `part: { contract_id }` (`null` for the part with no contract) |
| Informações adicionais (opcional) | as `issue-invoice-dialog.md` | no | empty | the API's | `additional_info` |

**Disabled options and their visible reasons** (the dialog never hides an option it knows is refused; the API stays the judge):

| Case | Where | Reason (visible text) |
|---|---|---|
| "Por ticket" with a part unpriced (no contract and no price, or a contract a fixar not yet priced) | the option | "Parte do ticket está sem contrato e sem preço: a nota só sai com todo o peso precificado." |
| "Por ticket" when the buyer is not a buyer of every allocated contract | the option | "O comprador desta venda não é comprador de todos os contratos. Emita uma nota por contrato." (`contract_buyer_ids` is the intersection) |
| A basis other than the live notes' | the option | "Este ticket usa notas {por ticket\|por sacas}: a base é a da primeira nota. Cancele as notas da venda para mudar." |
| A part unpriced | the part | "Sem preço ainda: a nota sai quando a parte tiver preço." |
| A part with a live note | the part | its `NoteCover` and "já tem nota" |
| A part whose contract the buyer is not a buyer of | the part | "O comprador não é comprador do contrato {número}." |

**What the note carries** (a plain line under the choice, updated with it): "por ticket": "A nota leva todos os contratos: um item por preço e as parcelas de todas as contas." · "por sacas": "A nota leva só as {sc} sc do contrato {número}, com o preço e as parcelas dele." The CFOP and taxes stay the accountant's (nothing is asked here).

**Actions and errors.** The submit is `POST /invoices/issue` with `{ sale_id, additional_info, basis, part? }` (the default basis is `ticket`: a sale without a split sends none); the answers by status are those of `issue-invoice-dialog.md`. Errors, as an `Alert` inside the dialog, with the API's message:

| Code | Text (the API's; proposed pt-BR where the module has none yet) |
|---|---|
| 422 `sale_note_basis_conflict` | "Este ticket já tem notas {por ticket\|por sacas}. Use a mesma base ou cancele as notas dele." (the dialog also reloads the notes) |
| 422 `sale_part_already_invoiced` | "Esta parte já tem nota fiscal." |
| 422 `sale_already_invoiced` | "Esta venda já tem uma nota emitida em processamento ou autorizada." (the module's text; until the second index of ADR 0041 FX3 is in production, **a second "por sacas" note on one sale answers this**: the dialog shows it as is and the part list is not narrowed by the screen) |
| 422 `sale_changed` | "A divisão da venda mudou enquanto a nota era montada. Confira as partes e emita de novo." with "Atualizar" |
| 422 `nfe_not_buildable`, and the rest | as `issue-invoice-dialog.md` |

## 2. Purchase: linking a producer's note, per purchase or per ticket (FF2)

A producer's note is a received note linked to **one** operation (`invoice-attach-form.md`). For a purchase **with a ticket** the link has two meanings, chosen in the attach form:

```
+--------------------------------------------------------------+
| Esta nota cobre                                              |
| (•) Só esta compra  (por sacas)                              |
|     A compra de 100,00 sc do contrato 003/2026.              |
| ( ) Todas as compras do ticket 48213  (por ticket)           |
|     As 2 compras deste ticket ficam cobertas por esta nota.  |
+--------------------------------------------------------------+
```

| Field | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Esta nota cobre | `RadioGroup`, shown only when the purchase has a ticket (`ticket_id`) and the ticket has at least one other purchase not canceled; with one purchase only, no choice (the link is the purchase's) | yes | "Só esta compra" | "Escolha o que a nota cobre." | the operation: `purchase` + `operation_id` = the purchase, or `purchase_ticket` + `operation_id` = the ticket |

- A purchase **without a ticket** keeps today's rule, with no choice and no basis ("an operation can have several invoices").
- **The basis is the ticket's**: when the ticket already has a live "por ticket" note, the choice is replaced by the sentence "Este ticket já tem a nota {número} (por ticket): ela cobre todas as compras." and "Anexar nota" is disabled; when it has a live "por sacas" note, "Todas as compras do ticket" is disabled with "Este ticket usa notas por sacas: a base é a da primeira nota. Desligue as notas para mudar." and a purchase that already has its note shows "Esta compra já tem a nota {número}."
- **From the ticket's panel** the menu item "Anexar nota do ticket" opens the same form with `operacao=purchase_ticket&operacao_id={ticket}` (the cover is fixed, no choice).
- **Errors** (inside the form, an `Alert`; the API's message, with the proposed pt-BR where the module has none): `ticket_note_basis_conflict` "Este ticket já tem notas {por ticket\|por sacas}. Todas as notas dele seguem a mesma base." · `purchase_part_already_has_note` "Esta compra já tem nota." · 409 `conflict` (a link moved under the request) "Os dados do ticket mudaram. Atualize e tente de novo." with "Atualizar".
- The block "Notas fiscais" of the purchase (`OperationInvoices`, `operation="purchase"`) lists, besides the notes linked to the purchase, the ticket's note "por ticket", with the row text "Cobre as {n} compras do ticket {código}". The `NoteCover` line of the purchase sits above the block.
- A note issued **by the company** on a purchase (the entry note) waits for the accountant (AC-11): no screen offers it, and the cover line never shows one.
- Unlinking a producer's note, and the guard "the last purchase of a ticket with a 'por ticket' note cannot be unlinked" (`ticket_note_basis_conflict`), are on `purchase.md` ("Desligar do ticket").

## States and texts

| State | What the user sees |
|---|---|
| Loading the parts | skeleton of the part list; "Emitir nota" disabled |
| Part list empty (no priced part) | the dialog is not offered; the block says "Só uma venda precificada recebe nota fiscal." |
| Submitting | "Enviando para a SEFAZ…" (issue) or "Anexando…" (attach); controls disabled |
| Success | the toasts of `issue-invoice-dialog.md` / `invoice-attach-form.md`; the cover lines of every screen update (the ticket's parts are read again) |

## Responsive and accessibility

Dialogs full width with 16 px margins and stacked footers at 360 px; the options are at least 44 px high; each option is a labelled `radio` whose description (the sentence under it) is tied by `aria-describedby`; a disabled option keeps its reason as visible text. Basis and cover are words, never color. After success, focus returns to the heading of "Notas fiscais".

## Acceptance criteria covered

| AC | Where |
|---|---|
| Sale AC-8 (a ticket with an unpriced part is not invoiced "por ticket") | the disabled option and its reason |
| Sale AC-21, AC-21a | the basis step and the part list |
| Sale AC-21b, purchase AC-10 | the cover line on every screen of the table above; one basis, never mixed |
| Sale AC-21c | `sale-split.md` (covered lines locked) |
| Purchase AC-10 | "Esta nota cobre", the ticket panel's menu item |
| Purchase AC-11 | no entry note offered |

## Open points

- The texts marked "proposed" are for the PO to confirm with the module's messages (`sale_note_basis_conflict`, `sale_part_already_invoiced`, `ticket_note_basis_conflict`, `purchase_part_already_has_note`).
- **API needs:** the issue dialog needs, per part, `priced`, `note`, `buyer_ok` (the recipient is a buyer of the contract): `GET /sales/{id}` already carries `allocations[].note`, `unpriced_quantity`, and the contract's buyers; `buyer_ok` can be derived on the screen from `GET /contracts/{id}` `buyers`; a `POST /invoices/issue/preview` answer with the items and installments would let the dialog show what the note carries instead of a fixed sentence (not required).
