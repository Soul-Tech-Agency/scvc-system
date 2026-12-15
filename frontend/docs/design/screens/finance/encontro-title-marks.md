# Encontro de contas: as marcas na conta (#126, E0-UX)

**Route:** none of its own. It changes the conta's page (`title.md`, `/financeiro/contas-a-pagar/{id}` and `/financeiro/contas-a-receber/{id}`), whose “Parcelas” and “Baixas” are the only places a parcela is shown (there is no page of a parcela) · **Layout:** App · **Users:** everyone who can open the conta reads the marks; the owner also reverses; the clerk with `settlement:create` opens the dialog · **Company kinds:** farm and grain merchant · **Status:** proposed; texts marked (proposed) wait for the user

Feature: `docs/product/features/offset-settlement.md` (AC-14, AC-17, AC-18, AC-19, AC-20, AC-20c, AC-26, AC-28). Contract: ADR 0048 D10.2 (each settlement answers `kind` and `offset`) and `.openapi.yaml` (`SettlementOffset`). Related: `encontro-dialog.md`, `encontro-reverse-dialog.md`, `contract-barter.md` (“Compensado na troca” is unchanged), `not-charged-dialog.md` (the same page gets its own section there; the two do not mix).

## Purpose

Anyone reading a conta must see, without a question, that part of it was settled by an encontro de contas, against which other conta, why, and, if it was undone, who undid it and why. The page must never read as a payment: no account, no money moved.

## 1. Layout (a conta a pagar with an encontro of R$ 49.185,00)

```
+------------------------------------------------------------------------------+
| Contas a pagar / Compra de milho em 23/09/2026                               |
|                                                                              |
| Compra de milho em 23/09/2026  [A pagar] [Paga] [Encontro de contas: R$ 49.185,00] |
|                                       [ Dar baixa ] [ Editar ] [Mais ações v]|
|                                                                              |
| A conta                                                                      |
|   Pagar a            João Pereira                                            |
|   Total              R$ 49.185,00                                            |
|   Pago               R$ 49.185,00                                            |
|     dos quais por encontro de contas   R$ 49.185,00                          |
|   Em aberto          R$ 0,00                                                 |
|                                                                              |
| Parcelas                                                                     |
| | Nº  Vencimento   Valor          Pago                    Em aberto  Situação | |
| | 1   23/10/2026   R$ 49.185,00   R$ 49.185,00            R$ 0,00    [Paga]   | |
| |                                 inclui R$ 49.185,00 por encontro            | |
|                                                                              |
| Baixas                                                                       |
| | Data        Parcela  Conta                  Valor         Juros e multa ... | |
| | 25/09/2026  1        [Encontro de contas]   R$ 49.185,00  —  —  —  [Estornar] | |
| |   Compensado com a conta a receber “Adiantamento para a colheita”,       | |
| |   parcela 1 · Motivo: Acordo de 25/09: milho abatido do adiantamento     | |
| | 26/09/2026  1        [Encontro de contas]   R$ 1.000,00    …   [Estornado] | |
| |   Compensado com a conta a receber “Adubo de setembro”, parcela 2 …      | |
| |   Estornado por Carlos Lima em 27/09/2026: Valor digitado errado.        | |
| Encontro de contas não movimenta conta bancária nem caixa.                   |
| Ver o histórico desta conta                                                  |
+------------------------------------------------------------------------------+
```

(The reversed row above is an illustration of the “Estornado” state; a conta normally has one or two encontros.)

## 2. What changes on the page

### 2.1 Header

| Part | Content |
|---|---|
| Selo | `Badge` `secondary` with `ArrowLeftRight`: “Encontro de contas: {R$}” (proposed), the sum of the **live** encontros of the conta, from `settlements[]` where `kind` is `offset`, `offset.purpose` is `encontro` and `offset.reversed` is null. It comes after the situation badge and before the mark Vencida. No selo when there is no live encontro. The reason is never in the selo |
| Menu “Mais ações” | the item “Encontro de contas” (`encontro-dialog.md` section 1) |

The situation badge is the API's (`Paga`, `Parcial`, `Em aberto`); a conta settled only by an encontro reads `Paga` (receivable: `Recebida`), because the encontro is a real baixa (AC-1, AC-19). The `Não cobrado` status of #140 does not apply.

### 2.2 “A conta”

Under “Pago” (a receivable: “Recebido”) a muted line “dos quais por encontro de contas: {R$}” (proposed), only when the live sum is above 0, so the figures “Pago” and “Em aberto” stay the API's, and the part that was not money is visible. The same words in the reports are “Pago por encontro de contas” and “Recebido por encontro de contas” (`category-report.md` and `expense-report.md` change in the report's own slice, E5; not here).

### 2.3 “Parcelas” (there is no page of a parcela: this is the place)

The “Pago” cell keeps `settled` right-aligned and tabular. When a live encontro settled that parcela, a second line, muted and also right-aligned: “inclui {R$} por encontro” (proposed), the sum of the live encontros whose `installment_number` is the parcela's. On the phone, each parcela block gains the line “Pago por encontro de contas: {R$}” under “Pago”. The “Situação” badge stays the parcela's. “Dar baixa” on the parcela stays as today.

### 2.4 “Baixas”

The table lists each baixa by date as today. For an encontro:

| Column | Content |
|---|---|
| Data | `settled_on` (the date of the agreement) |
| Parcela | `installment_number` |
| Conta | the `Badge` `outline` with `ArrowLeftRight` “Encontro de contas” (never an account name, never a link to lançamentos); a barter offset keeps its own “Compensado na troca”, an unknown `purpose` reads “Compensação” |
| Valor | `Money` |
| Juros e multa, Desconto | “—” (hidden text “não tem”): an encontro has none (AC-8) |
| Saiu da conta (a receivable: Entrou na conta) | “—” with the hidden text “não movimentou conta” (the API's `net` is not shown) |
| (Ações) | “Estornar” (`outline`, `sm`) **only for the owner** and only on a live encontro; its name carries the date and the amount: “Estornar o encontro de contas de 25/09/2026, R$ 49.185,00”. **No “Editar”** (AC-18) and no “Estornar” of the plain baixa for anyone else: an encontro's baixa is reversed only by the owner through `encontro-reverse-dialog.md`, which reverses both contas |

Under each encontro row, a second full-width row (the pattern of the “Comprovante” row, `title.md`), with:

1. **The line (Q-10, approved):** “Compensado com a conta a receber “{descrição}”, parcela {n}” (on the receivable: “a conta a pagar”). The description is a link to the other conta (`/financeiro/contas-a-receber/{id}` or `/contas-a-pagar/{id}`) when the member may open it (`title:read`); plain text otherwise. Data: `offset.counterpart` (`title_id`, `kind`, `description`, `installment_number`). When `counterpart` is null (the other conta is not readable by the member) the line is “Compensado com outra conta” (proposed), with no link.
2. **The reason:** “Motivo: {motivo}” (`offset.reason`), shown to whoever can read the conta; plain text, never as HTML. After a partner's data-deletion request it reads exactly “Removido a pedido do titular” (see section 6), shown as stored.
3. **When reversed:** the row keeps its text, gains the badge “Estornado” (`secondary`, `Undo2`) in place of the button, and a second line (never struck through, never joined by “—”): “Estornado por {quem} em {dd/MM/yyyy}: {motivo do estorno}” (`offset.reversed.by_name`, `.at`, `.reason`).

The settlement line has no comprovante row: an encontro never counts as “com comprovante” or “sem comprovante” (AC-15). It has, instead, the agreement when one was attached: a line “Acordo: ver ({n})” (a link to the document's viewer, `patterns-files.md` 6.18) and, for a member with `settlement:create`, “Anexar acordo” when none exists (**Shared change 4**).

The row has `id="encontro-{offset_id}"` so the review list and the notice of section 4 can link to it.

Reversed encontros **are listed** in this table, unlike a plain reversed baixa, because the owner's estorno with its reason must be readable on both contas (AC-17). **Shared change 1** confirms that `GET /titles/{id}` returns them.

Under the table, in addition to the existing note: “Encontro de contas não movimenta conta bancária nem caixa.” (proposed), only when the table has at least one encontro.

On the phone, and below 1280 px, each baixa is a block as today: first row “Encontro de contas” badge and `Money`; then the date and parcela; then the line, the reason and, when reversed, the second line; “Estornar” full width, 44 px.

### 2.5 “Remover” and “Editar” with a live encontro

“Remover” is disabled with the second line “Estorne o encontro de contas antes.” (proposed; the existing “Estorne as baixas antes.” stays when there is another baixa). “Editar” and the editing of parcelas follow the existing rule for a conta with a baixa (AC-19: a live encontro counts as settled). Revaluation of a generated conta shows the API's refusal.

### 2.6 The origin cannot be undone while the encontro lives (AC-20)

The pages that undo an origin (the purchase's, sale's, withdrawal's and input purchase's cancel and estorno dialogs, the ticket's revert and correction in `weighing`, the manual reversal in `inventory`) already show the API's refusal in their `Alert`; this feature adds one text to them: **“Estorne o encontro de contas primeiro.”** (approved by the user, 2026-12-10), shown as the API sends it. Those screens add nothing else: the API gives no link, so the person goes to the conta (the button “Ver a conta” is not offered because the refusal carries no id).

The user's voice rule of 2026-12-15 asks to say “antes”, not “primeiro”, for a prior action; this approved text predates it. **Question 1** in the report asks whether to change the API's text to “Estorne o encontro de contas antes.” for consistency with “Estorne o Não cobrado antes.”. The texts written by the screens in this spec already use “antes”.

## 3. History

“Ver o histórico desta conta” (`patterns-history.md` 6.27) shows two actions: `finance.offset.create` “Encontro de contas” and `finance.offset.reverse` “Estorno de encontro de contas”. Each entry has the amount, the typed date, both contas, the reason (to whoever can see the conta) and, for the estorno, the estorno's reason. The partner's data-deletion event has no entry on the conta (it is a record of the company, counts only).

## 4. The notice “operation undone, encontro alive” (AC-20c)

The conta of an operation that the stock undid in a race keeps its encontro. In the notices above “A conta” (`title.md`, “Operation undone”), when the conta has a live encontro, the text is:

“Operação desfeita no estoque com encontro de contas ativo: confira o encontro.” (proposed, the spec's)

as an `Alert` `warning`, `role="status"`, followed by the link “Ver o encontro” (anchor `#encontro-{offset_id}`) and, for an owner, nothing more: the owner reverses from the row. The existing text “…mas esta conta já tinha baixa e foi mantida. Estorne as baixas dela para fechar a conta.” is **not** used when the baixa is an encontro (it tells the person to estornar baixas, which the clerk cannot do for an encontro). The notice is also listed in `encontro-reviews.md`.

## 5. States

| State | What the user sees |
|---|---|
| Conta without an encontro | no selo, no “dos quais”, no “inclui”, no extra note |
| Live encontro | selo, figures, row with line and reason, “Estornar” for the owner |
| Reversed encontro | the row with “Estornado” and the second line; no selo for it (the selo is the live sum); the open amount grows back |
| Barter offset | unchanged (“Compensado na troca”, `contract-barter.md`) |
| Loading, error, not found, no permission | as `title.md` |
| Partner purged | see section 6 |
| Closed month | the row looks the same; the owner's reversal is refused with the dialog's Alert (`encontro-reverse-dialog.md` section 4) |

## 6. A partner who asked for his data to be deleted (Q-3 (encontro), AC-28)

- The conta still shows “Parceiro removido” where it shows the partner's name (`title.md`), as today.
- The encontro's reason, and its reversal reason when it has one, read “Removido a pedido do titular”. The screen shows the stored text exactly, with no special style, icon, or explanation: the amounts, dates, who recorded and who reversed it stay (legal retention) and the page needs nothing else. No screen action is involved.
- The item “Encontro de contas” is not drawn on that conta (`can_encontro` false); the owner may still reverse the encontro (`encontro-reverse-dialog.md` section 2).

## 7. Responsive

360 px as in sections 2.3 and 2.4: the selo wraps under the situation badge; the encontro's line and reason are text blocks at full width, with no horizontal scrolling; the buttons are 44 px; the “Baixas” table scroller (`role="region"`, named “Baixas da conta”) starts at 1280 px, below it each baixa is a block.

## 8. Accessibility

- The selo, the “Encontro de contas” badge and “Estornado” are words with icons; color is never the signal.
- The table cell of an encontro's “Saiu da conta” has the hidden text “não movimentou conta”; “—” is not read alone.
- Each “Estornar” names the encontro by date and amount; the second row of the encontro is part of the same row group (`aria-describedby` on the button points to the line) so the screen reader reads the line with the button.
- The anchor `#encontro-{offset_id}` receives focus (`tabIndex={-1}`) when reached through a link; the document's link is named “Ver o acordo do encontro de 25/09/2026”.
- Focus after a reversal goes to the heading “Baixas”; after the dialog's save, to the same heading.

## 9. Acceptance criteria covered

AC-14 (the label, the line, the date, the amount, the reason, no account), AC-15 (the agreement link; no comprovante row), AC-17 (reversed rows with who, when, why; the button owner only), AC-18 (no “Editar”), AC-19 (the guards: “Remover”, “Editar”), AC-20 (the origin's refusal text), AC-20c (the notice), AC-26 (barter unchanged), AC-28 (the stored text).

## 10. Texts marked “proposed”

“Encontro de contas: {R$}” (selo) · “dos quais por encontro de contas: {R$}” · “inclui {R$} por encontro” · “Pago por encontro de contas: {R$}” · “Compensado com outra conta” · “Encontro de contas não movimenta conta bancária nem caixa.” · “Estorne o encontro de contas antes.” · “Anexar acordo”, “Acordo: ver ({n})” · the notice's text comes from the spec (proposed there). Approved: the line “Compensado com a conta a receber “{descrição}”, parcela {n}” and “Motivo: {motivo}” (Q-10), “Encontro de contas” (the label), “Estorne o encontro de contas primeiro.”, “Removido a pedido do titular”.

## 11. Shared changes and gaps

1. **Reversed offset settlements** must be in `GET /titles/{id}` `settlements[]` (with `deleted_at` and `offset.reversed`), unlike a plain reversed baixa that is left out today. Otherwise the reversed rows cannot be shown and the table lists live encontros only.
2. **`can_encontro` and `can_reverse_encontro`** on the title read (ADR 0048 D10.2), already planned.
3. **The agreement's id** per encontro (the document linked to the two settlements) on the offset or the settlement, to draw “Acordo: ver”; otherwise documents are read by target as `document-attachments.md` does today.
4. **“Contrato” on a baixa of an encontro** in the Documentos section (`document-attachments.md`): the type must be offered there, and only there, for “Anexar acordo”.
5. **`title.md`**: its Baixas section, its “Operation undone” notice and the “Remover” second line gain the changes above; the owner of `title.md` folds them when the frontend task starts. This spec does not edit it.
6. **Audit labels** as in `encontro-reverse-dialog.md` section 10.
