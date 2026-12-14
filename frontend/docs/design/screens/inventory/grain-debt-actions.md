# Dívida de grão: Cobrar, Não cobrar e Abater (#127, S2 to S4)

**Where:** three `Dialog`s opened from `grain-debts.md` (the inline button and the row menu); no route of their own · **Users:** the owner and the office clerk ("Cobrar", "Abater"); the owner only ("Não cobrar" and its estorno) · **Permission:** "Cobrar" and "Abater": owner or `movement:create` (Q-8 (a)); a charge **below the lousa of the day, or with no lousa**: the owner only (pending R2-Q1, below); "Não cobrar": the company's owner, no permission grants it · **Company kinds:** both · **Contract:** ADR 0046 (D3.3 to D3.5, R2.1, R2.13, R3.1) and its route fragment; the generated `schema.ts` is final

Feature: `docs/product/features/inventory-reality.md` AC-8 to AC-15, `docs/product/features/waive-charges.md` AC-1 to AC-6, AC-19, AC-20. Rules: `backend/crates/inventory/docs/stock-balances.md` (Grain debts), `transfers-and-reversals.md`, `backend/crates/finance/docs/stock-and-pricing.md` (Pricing). Patterns: `design-system.md` 6.3, 6.4, 6.5, 7.1, 7.2, 8, 9. Models it follows: `finance/service-contract-waiver.md` and `weighing/scale-removal-reason.md`.

All three: `Dialog` `sm:max-w-md`; full width with 16 px margins below 640 px, footer stacked with the confirm on top (6.4); Esc and `X` close with no question while idle, blocked while pending; the dialog stays open on any error (6.5) and keeps what was typed. The description line is always the debt: **"{dono} · {produto} · {safra} · deve {x} sc"**. Quantities are typed in sacas with the kilos shown beside as a helper; the API takes grams (7.2).

**Every request carries `expected_open_quantity`**: the open quantity the list showed when the dialog opened (grams). If the debt changed meanwhile the API answers 409 `grain_debt_changed`; the screen never decides on a number the person did not see. The three writes answer **201** (the dialog reads any 2xx as success); the waiver's estorno answers 200.

**Which buttons exist** comes from the row's `actions: { charge, offset, waive }` (computed by the API for the caller and the row). A false action is not drawn, except that the list explains the two refusals the business cares about (residue and sócio), see `grain-debts.md`, "Row actions". The server checks every write again.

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
| Vencimento                                                   |
| [ 15/12/2026 ]                                               |
| Hoje, se você não mudar. No máximo daqui a 1 ano.            |
|                                                              |
| Será vendido do estoque da companhia para P1:                |
| 100,00 sc × R$ 60,00 = R$ 6.000,00 a receber,                |
| vencendo em 15/12/2026.                                      |
| P1 continua devendo 200,00 sc.                               |
|                                                              |
|                       [ Cancelar ] [ Cobrar ]                |
+--------------------------------------------------------------+
```

The numbers are illustrative.

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Quantidade a cobrar | `QuantityInput` in sc, 2 decimals (7.2), the kilos in the helper | yes | the open quantity (a quantity is a fact; only the price is never prefilled) | "Informe a quantidade." · "Informe uma quantidade maior que zero." · "A quantidade passa da dívida em aberto: {x} sc." (422 `grain_debt_exceeded`, `field: quantity`) | `quantity` (grams) |
| Preço por saca | `MoneyInput` with the addon "por saca" (7.1) | yes | **empty, always** (AC-8) | "Informe o preço por saca." · "Informe um valor maior que zero." | `price_per_sack` (cents) |
| Vencimento | `DateInput` (7.5); from today (Brasília) up to today + 365 days | yes (Q-1 (a), recommended; with (b) the field and its words in the preview go away) | today; helper "Hoje, se você não mudar. No máximo daqui a 1 ano." | "Informe o vencimento." · "O vencimento não pode ser antes de hoje." · "O vencimento passa de 1 ano. Escolha uma data até {data}." (proposed) | `due_on` |
| (hidden) | | | the open quantity when the dialog opened | | `expected_open_quantity` |

- **The lousa line** is a **hint** from the lousa read (`GET /board-prices`, `board_price:read`): "Lousa de hoje: R$ 62,00 por saca." with the `link` button **"Usar a lousa"**, which only fills the price. The screen **sends no lousa value**: the server reads the lousa itself, stores it as the action's reference price, and answers it (`reference_price_per_sack`), which is what the history shows. Without a lousa in effect, or without the permission to read it: "Sem lousa para hoje." and no button.
- **Below the lousa, or with no lousa (owner-only rule, pending R2-Q1).** The recommended answer (a): only the company's **owner** may charge below the lousa or when there is none. The design for (a), **built only after the user answers** (G2 waits; nothing narrower is built before, ADR R3.1):
  - for a member who is **not** the owner, as soon as the typed price is below the lousa read (or there is none): an `Alert` `warning` above the buttons, **"Preço abaixo da lousa de hoje (ou sem lousa): só o dono da companhia pode cobrar assim."** (the API's text, proposed), and the confirm "Cobrar" is disabled with `aria-describedby` on that alert;
  - for the owner, an `Alert` `info`, not blocking: **"Preço abaixo da lousa de hoje. Fica registrado com os dois preços."** (proposed);
  - the answer 422 `charge_below_board_price_owner_only` (the lousa moved between the read and the submit) shows the same text in an `Alert` `destructive` inside the dialog, plus "A lousa de hoje é R$ {x} por saca." from `error.reference_price_per_sack`;
  - if the user answers (b) or (c) the rule and these lines change. Until then **today's decided rule (any price, owner or `movement:create`) is what the screen implements** and these lines are not drawn.
- **"Cobrar tudo"** (`link`, `sm`): sets the quantity to the open quantity again.
- **The preview line** (live, `aria-live="polite"`, updated after the field loses focus or 600 ms of rest): "Será vendido do estoque da companhia para {dono}: {q} sc × {preço} = {valor} a receber, vencendo em {data}." and "{dono} continua devendo {resto} sc." (or "A dívida de {dono} fica quitada."). Display only, by `valueOf` (7.1); the API values the sale (`round_half_up(gramas × preço / 60.000)`). No markup is added (AC-8).
- A **sócio's** debt, a **residue product's** debt (quirera) and a product that is **not grain** are never charged here: the API refuses (`shareholder_debt_in_account` "A dívida de sócio é cobrada na conta corrente dele.", `residue_debt_grain_only` "A quirera é cobrada em grão, nunca em dinheiro.", `grain_debt_charge_not_grain` "Só dívidas de grão são cobradas em dinheiro."), and the row's `actions.charge` is false, so the dialog is never offered (the row says why). If one of these 422 arrives anyway (the screen was out of date), the dialog shows the API's message in an `Alert` `destructive` and the list is read again.
- Initial focus: the price field. Enter submits.

| Action | What it does | Call |
|---|---|---|
| Cobrar (submit; pending "Cobrando…") | on 201 the dialog closes, toast **"Dívida cobrada. Conta a receber de {valor} criada."** (with the `link` button "Ver conta" only when the answer already has the title and the member has `title:read`: the sale's title may appear a moment later, so the toast does not wait for it); the list, the summary, and the history are read again | `POST /grain-debts/charge` `{ owner_id, product_id, harvest_id, quantity, price_per_sack, expected_open_quantity, due_on }` → one `Sale` transfer from the company's own stock, priced as typed, no markup |
| Cancelar, `X`, Esc | closes | none |

Errors:

| Case | What the user sees |
|---|---|
| 422 `insufficient_stock` (own stock short, AC-10) | `Alert` destructive inside the dialog: **"O estoque da companhia não tem {x} sc de {produto} em {safra} para cobrir esta dívida. Registre as entradas que faltam ou compre o grão antes de cobrar."** Links: "Ver o saldo da companhia" (`/estoque/saldos?produto=&dono=companhia`, `stock_balance:read`) and "Registrar movimento" (`movement:create`). Nothing is written; the form keeps its values |
| 422 `grain_debt_exceeded` | under "Quantidade": "A quantidade passa da dívida em aberto: {x} sc." |
| 422 `invalid` on `price_per_sack` or `due_on` | under the field, the API's message |
| 409 `grain_debt_changed` | `Alert` destructive: **"Esta dívida mudou desde que você abriu. Atualize e tente de novo."** with "Atualizar", which closes the dialog and reads the list |
| 404 `grain_debt_not_found` | the dialog closes; toast **"Esta dívida já foi resolvida."**; the list is read |
| 403 | `Alert` destructive with the API's message; permissions are refreshed (section 8) |
| Network failure | `Alert` destructive "Sem conexão com o servidor. Confira a internet e tente de novo."; the values stay |

## 2. Não cobrar (owner only; two steps: conferir, then confirmar)

Aligned with the "Não cobrar" of every charge and debt of #140: the owner types the amount and the reason, the screen **asks the API for a preview** (the numbers the decision will use, read live), the owner reads them and confirms with the preview's token. One `Dialog` with two steps (6.4: the second step needs the first one's answer; the title names the step and a hidden `aria-live` says "Passo 1 de 2" / "Passo 2 de 2"). The action is **hidden** for anyone but the owner (`actions.waive`); a hand-made request gets 403 `forbidden` and nothing is written. There is **no date field**: the waiver is dated now.

**Step 1: Não cobrar a dívida de {dono}**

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
| De 10 a 200 caracteres. Fica registrado com o seu nome.      |
|                                                       0/200  |
|                                                              |
|                      [ Cancelar ] [ Conferir ]               |
+--------------------------------------------------------------+
```

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Quantidade que não será cobrada | `QuantityInput` in sc, 2 decimals | yes | the open quantity | "Informe a quantidade." · "A quantidade passa da dívida em aberto: {x} sc." | `quantity` (grams) |
| Motivo | `Textarea`, 3 rows, counter "{n}/200", trimmed (Unicode spaces included) | yes, **10 to 200 characters** (#140; ADR D3.4) | empty | **"Escreva o motivo para não cobrar (pelo menos 10 caracteres)."** (the shared text of #140); for the maximum "Use no máximo 200 caracteres." | `reason` |
| (hidden) | | | the open quantity when the dialog opened | | `expected_open_quantity` |

- "Conferir" (`default`; pending "Conferindo…") → `POST /grain-debts/waive/preview`. A control character in the reason is `invalid` on `reason`, shown under the field.
- The reason is personal data (it may name a person): never in a toast, an `aria-live` message, or the URL; the audit keeps it as a personal field (AC-13).

**Step 2: Confira antes de não cobrar**

```
+--------------------------------------------------------------+
| Confira antes de não cobrar                             [x]  |
| P2 · Soja · Soja 2025/26                                     |
|                                                              |
|   Dívida de P2 agora        120,00 sc                        |
|   Não será cobrado          120,00 sc  (7.200 kg)            |
|   Dívida depois             0,00 sc                          |
|   Estoque da companhia      3.000,00 sc  ->  2.880,00 sc     |
|   Valor de referência       R$ 7.440,00 (lousa R$ 62,00/sc)  |
|   Motivo                    «Acordo na entrega da safra»     |
|                                                              |
| (!) É a perda da companhia: o estoque dela diminui 120,00 sc.|
|     Nada é cobrado de P2 e nenhuma conta é criada. O valor   |
|     de referência é só para o relatório.                     |
|                                                              |
|              [ Voltar ] [ Cancelar ] [ Não cobrar ]          |
+--------------------------------------------------------------+
```

- All figures are **the preview's answer** (`open_quantity`, `quantity`, `open_after`, `own_balance_before`, `own_balance_after`, `reference_price_per_sack`, `reference_value`, the reason as it will be stored, `preview_token`, `expires_at`), shown as the server computed them: the screen does not recalculate. "Valor de referência" is drawn only when the server found a lousa; otherwise the row reads "Sem lousa hoje: fica em branco no relatório." The pairs are a `LabeledValue` `dl`.
- The `Alert` `warning` (icon `TriangleAlert`) always visible, not a tooltip, tells the consequence.
- **Own stock short** (`own_stock_sufficient: false`): the `Alert` becomes `destructive` with **"O estoque da companhia não tem {x} sc de {produto} em {safra} para absorver esta perda. Registre as entradas que faltam antes de não cobrar."** and the confirm is **not drawn**; "Voltar" stays (the person may lower the quantity).
- **Footer:** "Voltar" (`ghost`; back to step 1 with the values kept), "Cancelar" (`outline`), **"Não cobrar"** (`destructive`; pending "Salvando…"); on a phone stacked, the confirm on top. Initial focus in step 2: "Voltar" (the safe action, 6.5).
- The token is held in memory only and lasts 15 minutes (`expires_at`); it binds the exact values, the actor, and the channel.

| Action | What it does | Call |
|---|---|---|
| Conferir (step 1) | shows step 2 | `POST /grain-debts/waive/preview` `{ owner_id, product_id, harvest_id, quantity, reason, expected_open_quantity }` |
| Não cobrar (step 2) | on 201 the dialog closes, toast **"Dívida não cobrada. Registrado com o motivo."**; the list is read again; the history shows the line | `POST /grain-debts/waive` the same body plus `preview_token` → one `DebtWaived` transfer from the company's own stock to the partner, no sale and no title; `finance` writes nothing |
| Voltar, Cancelar, `X`, Esc | back / closes; a preview writes nothing | none |

Errors:

| Case | What the user sees |
|---|---|
| 409 `preview_stale` (a different, expired, or other-actor token: the numbers changed) | in step 2 an `Alert` `destructive` **"Os números mudaram desde a conferência. Confira de novo."** with the button "Conferir de novo", which asks for a new preview with the same values and shows the new step 2 (nothing is confirmed on numbers the person did not see) |
| 409 `grain_debt_changed`, 404 `grain_debt_not_found`, 422 `grain_debt_exceeded`, 422 `insufficient_stock`, network | as in "Cobrar" (the `insufficient_stock` text is the waiver's, above) |
| 422 `invalid` on `reason` | back in step 1, under the field |
| 403 `forbidden` | `Alert` "Só o dono da companhia pode não cobrar." (proposed); permissions are refreshed and the action disappears |

### Estornar o "Não cobrar" (owner only; from the history)

`Dialog` titled **"Estornar o «Não cobrar» de {x} sc?"**; body "A dívida de {dono} volta a ficar em aberto por {x} sc e o estoque da companhia recebe essas sacas de volta. O «Não cobrar» e este estorno ficam no histórico." Field **Motivo do estorno** (`Textarea`, 10 to 200, counter): **"Escreva o motivo do estorno (pelo menos 10 caracteres)."** Confirm "Estornar" (`destructive`; pending "Estornando…") → `POST /grain-debts/waivers/{action_id}/reverse` `{ reason }` (200). Toast "«Não cobrar» estornado." Errors: 422 `movement_not_reversible` (`already_reversed`): `Alert` "Este «Não cobrar» já foi estornado." with "Atualizar"; 403 as above. The generic movement reversal refuses a waiver (`use_grain_debt_route`: "Estorne este «Não cobrar» na tela Dívidas de grão."), so no other screen offers it.

## 3. Abater com o saldo de outra safra

For a partner who has grain in another harvest: one correction of the same owner moves it over, so the debt is covered. The clerk confirms; it is never automatic (Q-3 (a)). Only for grain (`actions.offset`); a sócio's debt too (AC-15).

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

- The options are the partner's **positive** balances of the same product in other harvests (and "Sem safra"), read when the dialog opens: `GET /stock-balances?owner_id=&product_id=` (`stock_balance:read`). A `RadioGroup` (44 px targets on phones) with the harvest's name and the quantity (sc and kg); one preselected (the larger balance); a single option is shown as text. Sorted by the harvest's start, oldest first. The chosen one is `from_harvest_id` (`null` for "Sem safra").
- **Quantidade:** `QuantityInput` in sc, default the smaller of the debt and the chosen balance; at most that number: "A quantidade passa do saldo de {safra}: {x} sc." / "A quantidade passa da dívida em aberto: {x} sc."
- The preview line follows the choice; "A dívida de {dono} fica quitada." when it covers everything.
- No balance elsewhere: the dialog opens in its empty state, `Empty` (`PackageSearch`): **"Sem saldo em outra safra"**, "{dono} não tem {produto} em outra safra para abater. Quando ele entregar grão, o saldo aparece aqui.", button "Fechar". (A delivery in the debt's own harvest already covers it with no action, AC-14.)
- Initial focus: the first option. Enter submits.

| Action | What it does | Call |
|---|---|---|
| Abater (submit; pending "Abatendo…") | on 201 the dialog closes, toast **"Dívida abatida com {x} sc de {safra}."**; the list and the history are read again (the line is "Quitada com grão") | `POST /grain-debts/offset` `{ owner_id, product_id, harvest_id, from_harvest_id, quantity, expected_open_quantity }` → one `Correction` of the same owner |
| Cancelar, `X`, Esc | closes | none |

Errors: 422 `insufficient_stock` (the source balance changed): **"O saldo de {safra} mudou e já não tem {x} sc. Atualize e tente de novo."** with "Atualizar"; 422 `grain_debt_offset_not_grain` (the API's message); 409 `grain_debt_changed` and 404 `grain_debt_not_found` as in "Cobrar".

## States, shared

| State | What the user sees |
|---|---|
| Ready | as in the layouts |
| Submitting / previewing | the confirm shows `Spinner` and the verb in the gerund; every field and both buttons disabled |
| Success | the dialog closes, the toast above, focus as in `grain-debts.md` (Accessibility) |
| Loading the lousa or the balances | the line shows a skeleton of one line; the form works; "Cobrar" and "Não cobrar" do not wait for the lousa, "Abater" waits for its list |

## Accessibility

- `role="dialog"` with the title as its name and the description line as its description. The consequence `Alert` of step 2 is inside the description region, so it is read when the step opens ("Passo 2 de 2" is announced first). An error `Alert` uses `role="alert"`.
- The radio group has the legend "Usar o saldo de"; each option's name is "{safra}, {x} sacas".
- Money and quantities are tabular numbers with their unit in the same text (R$, sc, kg); "continua devendo" is in words.
- Focus returns to the button that opened the dialog; if that row is gone, to the next row's action, then to the tab.
- Targets 44 px on phones; the footer is stacked. The disabled "Cobrar" of the below-lousa rule says why through `aria-describedby`, never only by looking disabled.

## Acceptance criteria covered

`inventory-reality.md`: AC-8 (typed price, lousa a hint only, no markup, the receivable with its due date), AC-9, AC-10, AC-11 (the audit records the server-read lousa), AC-12 (owner only, quantity, reason 10 to 200, preview, reference value, no date), AC-13, AC-14 (Abater), AC-15 (the sócio is not charged here). `waive-charges.md`: AC-1, AC-2, AC-3 (the reason rule and its shared text), AC-4 (the estorno with a reason), AC-19.

## Questions

- **R2-Q1 (pending, blocks "Cobrar").** A charge below the lousa of the day or with no lousa: the ADR recommends (a) only the owner. The design for (a) is above and **is not built before the user answers**. Options: (a) owner only (recommended); (b) anyone with `movement:create` down to a discount the user sets; (c) a new permission. Today's rule (any price) stays until then.
- **Q-1 (Q-A1).** The due date: designed as the field "Vencimento" (default today, up to 1 year), the recommended (a). With (b) the field goes away.
- **Closed by the ADR:** the lousa is read by the server (no client value); the waiver has a preview with token; the reason is 10 to 200; 201 on the three writes; the adapted refusal text of "Não cobrar"; no date on "Não cobrar".
