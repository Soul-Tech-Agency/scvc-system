# Dívida de grão: Cobrar, Não cobrar e Abater (#127, S2 to S4)

**Where:** three `Dialog`s opened from `grain-debts.md` (the inline button and the row menu); no route of their own · **Users:** the owner and the office clerk ("Cobrar", "Abater"); the owner only ("Não cobrar") · **Permission:** "Cobrar" and "Abater": owner or `movement:create` (Q-8 (a)); "Não cobrar": the company's owner (Q-4 (a)); no permission grants it · **Company kinds:** both

Feature: `docs/product/features/inventory-reality.md` AC-8 to AC-15, `docs/product/features/waive-charges.md` AC-1 to AC-6, AC-19, AC-20. Rules: `backend/crates/inventory/docs/stock-balances.md` (Grain debts), `transfers-and-reversals.md`, `backend/crates/finance/docs/stock-and-pricing.md` (Pricing). Patterns: `design-system.md` 6.3, 6.4, 6.5, 7.1, 7.2, 8, 9. Models it follows: `finance/service-contract-waiver.md` (a decision with a reason and a preview line) and `weighing/scale-removal-reason.md`.

All three: `Dialog` `sm:max-w-md`; full width with 16 px margins below 640 px, footer stacked with the confirm on top (6.4); Esc and `X` close with no question while idle, blocked while pending; the dialog stays open on any error (6.5) and keeps what was typed. The description line is always the debt: **"{dono} · {produto} · {safra} · deve {x} sc"**. Quantities are typed in sacas (the unit of the business) with the kilos shown beside as a helper; the API takes grams (7.2).

## 1. Cobrar

```
+--------------------------------------------------------------+
| Cobrar a dívida de P1                                   [x]  |
| P1 · Milho · Milho 2025/26 · deve 300,00 sc                  |
|                                                              |
| Quantidade a cobrar                                          |
| [ 300,00 ] sc                                                |
| 18.000 kg. No máximo 300,00 sc.             [ Cobrar tudo ]  |
|                                                              |
| Preço por saca                                               |
| [ R$        ] por saca                                       |
| Lousa de hoje: R$ 62,00 por saca.        [ Usar a lousa ]    |
|                                                              |
| Será vendido do estoque da companhia para P1:                |
| 100,00 sc × R$ 60,00 = R$ 6.000,00 a receber.                |
| P1 continua devendo 200,00 sc.                               |
|                                                              |
|                       [ Cancelar ] [ Cobrar ]                |
+--------------------------------------------------------------+
```

The numbers are illustrative.

| Label | Type and mask | Required | Default | Validation message | API field (proposed) |
|---|---|---|---|---|---|
| Quantidade a cobrar | `QuantityInput` in sc, 2 decimals (7.2), the kilos in the helper | yes | the open quantity (a quantity is a fact; only the price is never prefilled) | "Informe a quantidade." · "Informe uma quantidade maior que zero." · "A quantidade passa da dívida em aberto: {x} sc." (AC-9) | `quantity` (grams) |
| Preço por saca | `MoneyInput` with the addon "por saca" (7.1) | yes | **empty, always** (AC-8: the price is the owner's choice) | "Informe o preço por saca." · "Informe um valor maior que zero." | `price_per_sack` (cents) |

- **The lousa suggestion** (AC-8, AC-9): under the price, the line "Lousa de hoje: R$ 62,00 por saca." with the `link` button **"Usar a lousa"**, which only fills the price field (the person may still change it); read from the lousa of the debt's product in effect today (`GET /board-prices`, as `finance/board-prices.md`; needs `board_price:read`). Without a lousa in effect, or without the permission: the line "Sem lousa para hoje." and no button; the charge is still allowed. The lousa read failing shows the same line, never an error.
- **"Cobrar tudo"** (`link`, `sm`): sets the quantity to the open quantity again.
- **The preview** (live, `aria-live="polite"`, not announced on every key: updated after the field loses focus or 600 ms of rest): "Será vendido do estoque da companhia para {dono}: {q} sc × {preço} = {valor} a receber." and "{dono} continua devendo {resto} sc." (or "A dívida de {dono} fica quitada." when the quantity is all). It is computed by `valueOf` (7.1) for display; the API values the sale. No markup is shown: the charge carries the typed price, nothing added (AC-8, C-1).
- **No due date field and no payment terms in this dialog:** the spec does not say how the receivable's due date is set; see Q-A1. The preview says only "a receber".
- A sócio's debt is never charged here (AC-15): the dialog is not offered; the row says where it is charged.
- Initial focus: the price field (the quantity has a sensible default). Enter submits.

| Action | What it does | Call (proposed) |
|---|---|---|
| Cobrar (submit; pending "Cobrando…") | on 200 the dialog closes, toast **"Dívida cobrada. Conta a receber de {valor} criada."** (a `link` button in the toast "Ver conta" with `title:read`); the list, the summary, and the history are fetched again | `POST /grain-debts/charge` with `{ owner_id, product_id, harvest_id, quantity, price_per_sack, board_price_per_sack_shown }` → one `Sale` transfer from the company's own stock to the partner, priced as typed, no markup (AC-8); the lousa shown goes in the audit (AC-11) |
| Cancelar, `X`, Esc | closes | none |

Errors:

| Case | What the user sees |
|---|---|
| 422 `insufficient_stock` (the company's own stock of the product in that harvest is short, AC-10) | `Alert` destructive inside the dialog: **"O estoque da companhia não tem {x} sc de {produto} em {safra} para cobrir esta dívida. Registre as entradas que faltam ou compre o grão antes de cobrar."** (the spec's text; {x} is the quantity asked). Links: "Ver o saldo da companhia" (to `/estoque/saldos?produto=&dono=companhia`, `stock_balance:read`) and "Registrar movimento" (`movement:create`). Nothing is written; the form keeps its values |
| 422 `invalid` on `quantity` or `price_per_sack` | under the field, the API's message |
| 409 `conflict` (the debt changed meanwhile, for example a delivery covered part of it) | `Alert` destructive: "Esta dívida mudou desde que você abriu. Atualize e tente de novo." with "Atualizar", which closes the dialog and reads the list |
| 404 (the debt no longer exists: the balance is no longer negative) | the dialog closes; toast "Esta dívida já foi resolvida."; the list is read |
| 403 | `Alert` destructive with the API's message; permissions are refreshed (section 8) |
| Network failure | `Alert` destructive "Sem conexão com o servidor. Confira a internet e tente de novo."; the values stay |

## 2. Não cobrar (owner only)

Same dialog as the "Não cobrar" of every charge and debt of #140 (`waive-charges.md`): the same words, the same reason rule, the same order of fields; here the amount is a quantity. A `Dialog` and not an `AlertDialog` because it has a field. The action is **hidden** for anyone but the owner (AC-2 of #140, AC-12 here); a hand-made request gets 403 `forbidden` and nothing is written.

```
+--------------------------------------------------------------+
| Não cobrar a dívida de P2                               [x]  |
| P2 · Soja · Soja 2025/26 · deve 120,00 sc                    |
|                                                              |
| Quantidade que não será cobrada                              |
| [ 120,00 ] sc                                                |
| 7.200 kg. No máximo 120,00 sc.              [ Tudo ]         |
|                                                              |
| Motivo                                                       |
| [                                                          ] |
| [                                                          ] |
| Obrigatório. Fica registrado com o seu nome.        0/200   |
|                                                              |
| (!) O estoque da companhia diminui 120,00 sc de Soja: é a   |
|     perda da empresa. Nada é cobrado de P2 e nenhuma conta   |
|     é criada. Valor de referência: R$ 7.440,00 (lousa de     |
|     hoje, R$ 62,00 por saca), só para o relatório.           |
|                                                              |
|                  [ Cancelar ] [ Não cobrar ]                 |
+--------------------------------------------------------------+
```

| Label | Type | Required | Default | Validation message | API field (proposed) |
|---|---|---|---|---|---|
| Quantidade que não será cobrada | `QuantityInput` in sc, 2 decimals | yes | the open quantity | "Informe a quantidade." · "A quantidade passa da dívida em aberto: {x} sc." | `quantity` (grams) |
| Motivo | `Textarea`, 3 rows, counter "{n}/200", trimmed | yes, 1 to 200 characters (#140 AC-3; Q-D4) | empty | **"Informe o motivo para não cobrar."** (the text proposed in #140) · "Use no máximo 200 caracteres." | `reason` |

- There is **no date field**: the waiver is dated today (the grain-debt record of AC-12 has no date to type; #140's "typed date" is for money titles).
- **The warning** is an `Alert` `warning` (icon `TriangleAlert`), not red: it tells the consequence; it is always visible (not a tooltip). "Valor de referência" is drawn only when the lousa of today is known (same read as "Cobrar"); otherwise the sentence ends at "…nenhuma conta é criada." and a second line says "Sem lousa para hoje: o valor de referência fica em branco." The reference value is what the API records with the lousa of the day (Q-5 (a)); the screen's number is a preview.
- The reason is personal data (it may name a person): never in a toast, an `aria-live` message, or the URL; it goes to the audit as a personal field (AC-13).
- Confirm **"Não cobrar"** (`destructive`; pending "Salvando…"); initial focus: the reason when the quantity is the default.

| Action | What it does | Call (proposed) |
|---|---|---|
| Não cobrar (submit) | on 200 the dialog closes, toast **"Dívida não cobrada. Registrado com o motivo."**; the list is read again; the history shows the line | `POST /grain-debts/waive` with `{ owner_id, product_id, harvest_id, quantity, reason }` → one `DebtWaived` transfer from the company's own stock to the partner, no sale and no title (AC-12); the lousa of the day is recorded as reference |
| Cancelar, `X`, Esc | closes; if the reason has text, nothing is asked (it can be typed again) | none |

Errors: 422 `insufficient_stock` as in "Cobrar", with the closing sentence adapted: **"O estoque da companhia não tem {x} sc de {produto} em {safra} para absorver esta perda. Registre as entradas que faltam antes de não cobrar."** (proposed; the feature repeats the charge text for the waiver, and "cobrir" does not fit a loss; Q-A2). 422 `invalid` on `reason`: under the field. 403 `forbidden`: `Alert` "Só o dono da companhia pode não cobrar." (proposed), and the action disappears after the permissions refresh. 409, 404, network: as in "Cobrar".

## 3. Abater com o saldo de outra safra

For a partner who has grain in another harvest (after a delivery, for example): one correction of the same owner moves it over, so the debt is covered. The clerk confirms; it is never automatic (Q-3 (a)).

```
+--------------------------------------------------------------+
| Abater a dívida de P1 com grão                          [x]  |
| P1 · Milho · Milho 2025/26 · deve 300,00 sc                  |
|                                                              |
| Usar o saldo de                                              |
| (o) Milho 2024/25      180,00 sc  (10.800 kg)                |
| ( ) Sem safra           60,00 sc  (3.600 kg)                 |
|                                                              |
| Quantidade                                                   |
| [ 180,00 ] sc                                                |
| No máximo 180,00 sc (o menor entre a dívida e o saldo).      |
|                                                              |
| 180,00 sc passam de Milho 2024/25 para Milho 2025/26.        |
| P1 continua devendo 120,00 sc.                               |
|                                                              |
|                      [ Cancelar ] [ Abater ]                 |
+--------------------------------------------------------------+
```

- The options are the partner's **positive** balances of the same product in other harvests (and "Sem safra"), read when the dialog opens: `GET /stock-balances?owner_id=&product_id=` (needs `stock_balance:read`, which the page already needs). A `RadioGroup` (each option a 44 px target on phones) with the harvest's name and the quantity (sc and kg); one option is preselected (the one with the larger balance); with a single option the group is shown as text, not a choice. Sorted by the harvest's start, oldest first.
- **Quantidade:** `QuantityInput` in sc, default the smaller of the debt and the chosen balance; at most that number: "A quantidade passa do saldo de {safra}: {x} sc." / "A quantidade passa da dívida em aberto: {x} sc."
- **The preview** line follows the choice and the quantity; "A dívida de {dono} fica quitada." when it covers everything.
- When he has no positive balance elsewhere: the dialog opens in its empty state, `Empty` (`PackageSearch`): title "Sem saldo em outra safra", text "{dono} não tem {produto} em outra safra para abater. Quando ele entregar grão, o saldo aparece aqui.", button "Fechar". (A delivery into the debt's own harvest already covers it by itself and needs no action, AC-14.)
- A sócio's debt: the same dialog (AC-15 lists AC-14 among those that apply to him).
- Initial focus: the first option of the group. Enter submits.

| Action | What it does | Call (proposed) |
|---|---|---|
| Abater (submit; pending "Abatendo…") | on 200 the dialog closes, toast **"Dívida abatida com {x} sc de {safra}."**; the list and the history are read again (the line is "Quitada com grão") | `POST /grain-debts/offset` with `{ owner_id, product_id, harvest_id, from_harvest_id (null for Sem safra), quantity }` → one `Correction` transfer of the same owner, from the chosen harvest to the debt's (AC-14). Not a movement the person sees as a price: no money |
| Cancelar, `X`, Esc | closes | none |

Errors: 422 `insufficient_stock` ("O saldo de {safra} mudou e já não tem {x} sc. Atualize e tente de novo.", with "Atualizar"); 409 and 404 as in "Cobrar".

## States, shared

| State | What the user sees |
|---|---|
| Ready | as in the layouts |
| Submitting | the confirm shows `Spinner` and the verb in the gerund; every field and both buttons disabled |
| Success | the dialog closes, the toast above, focus as in `grain-debts.md` (Accessibility) |
| Loading the lousa or the balances | the line shows a skeleton of one line; the form works; "Cobrar" and "Não cobrar" do not wait for the lousa (the price is typed), "Abater" waits for its list |

## Accessibility

- `role="dialog"` with the title as its name and the description line as its description. The consequence `Alert` of "Não cobrar" is inside the description region, so it is read when the dialog opens. The `Alert` of an error uses `role="alert"` (the person just caused it).
- The radio group has the legend "Usar o saldo de"; each option's name is "{safra}, {x} sacas".
- Money and quantities are tabular numbers with their unit in the same text (R$, sc, kg); the sign of the preview's "continua devendo" is in words, not a symbol.
- Focus returns to the button that opened the dialog; if that row is gone, to the next row's action, then to the tab (as in `grain-debts.md`).
- Targets 44 px on phones; the footer is stacked.

## Acceptance criteria covered

`inventory-reality.md`: AC-8 (typed price, the lousa as a suggestion only, no markup, the receivable), AC-9 (the validations and "Sem lousa para hoje"), AC-10 (the refusal text), AC-11 (the audit shows what the dialog showed), AC-12 (owner only, quantity, mandatory reason, reference value, no date), AC-13 (the reason as a personal field), AC-14 (Abater), AC-15 (the sócio is not charged here). `waive-charges.md`: AC-1 (the sentence), AC-2 (hidden for non-owners), AC-3 (reason rule, with the date left out), AC-19.

## Questions

- **Q-A1.** The due date of the receivable created by "Cobrar" (the spec says only "its receivable is R$ 6.000,00"). **Options:** (a) a field "Vencimento" in the dialog, default today plus the payment term of the Financeiro settings (like `service-contract-waiver.md`'s "Aprovar"), editable; (b) no field, the API decides (today, as any sale). **Recommended:** (a), because a charge without a date makes a receivable that is overdue or never due; needs the PO's answer on the default.
- **Q-A2.** The refusal text of AC-10 is written for a charge ("cobrir esta dívida"); for "Não cobrar" this design adapts it (above). Approve both.
- **Q-A3.** "Não cobrar": a typed date as #140's titles have? This design has none (the stock movement is dated today). **Recommended:** none.
- **Q-A4.** After "Cobrar", is the sale's receivable priced with the lousa kept as a reference (audit) only? The design shows what was typed and records the lousa shown (AC-11); no reference line in the dialog after the charge.
