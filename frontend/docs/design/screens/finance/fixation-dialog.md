# Registrar fixação

**Route:** none of its own: a `Dialog` opened from the contract's page (`contract.md`, header and "Fixações") and from the contracts list (`contracts.md`, row menu), only for a **sale contract a fixar** that is open · **Layout:** App · **Users:** the grain buyer and the office clerk · **Permission:** owner or `fixation:create` · **Company kinds:** farm and grain merchant

Rules: `backend/crates/finance/docs/contracts.md` (Contract, Fixation, Contract, Fixation, and ContractLink usecases), `docs/product/features/contract-payment-modalities.md` (AC-9, AC-10), `backend/crates/finance/docs/stock-and-pricing.md` (Items, Later, Titles). Contract: `src/infra/http/fixation.rs` (`finance_fixation_register`). Patterns: `design-system.md` 6.4, 7.1, 7.2, 7.5, 9.

## Purpose

In a sale contract a fixar the buyer closes the price in parts: "fixo 1.000 sacas a R$ 130,00 hoje". The clerk registers that moment here, with the buyer's price, typed. The grain of a sale contract a fixar leaves before it has a price, so a fixation does two things at once: it prices the sales that were waiting, oldest first, and it makes one conta a receber for what it priced.

A **purchase** contract has no fixation of this kind: its fixation is a purchase, priced by the lousa of that moment plus the adicional, never typed. For a purchase contract the screens offer "Registrar fixação" as a link to the purchase form (`purchase-form.md`), never this dialog (AC-10).

```mermaid
sequenceDiagram
    participant P as Pessoa
    participant F as Fixação
    participant V as Vendas do contrato
    participant R as Conta a receber
    P->>F: registra 1.000 sc a R$ 130,00
    F->>V: dá o preço às vendas sem preço, da mais antiga à mais nova (600 sc entregues)
    V->>R: uma conta a receber de R$ 78.000,00
    Note over F,R: sobram 400 sc da fixação
    V-->>F: uma nova entrega de 400 sc usa o que sobrou
    F->>R: a mesma conta cresce R$ 52.000,00
```

## Layout

```
+--------------------------------------------------------------+
| Registrar fixação                                       [x]  |
| Contrato de venda 004/2026 com Empresa B · Soja 2025/26      |
| Falta fixar 9.000,00 sc de 10.000,00 sc.                     |
|                                                              |
| Quantidade fixada                                            |
| [ 1.000,00 ] [ sc v ]                    Usar o que falta    |
| Preço por saca (do comprador)                                |
| [ R$ 130,00 ] por saca                                       |
| Data da fixação                                              |
| [ 10/03/2026 ] [cal]                                         |
|                                                              |
| (i) Valor da fixação: R$ 130.000,00.                         |
|     Hoje há 600,00 sc entregues sem preço: R$ 78.000,00      |
|     viram uma conta a receber que vence 10 dias depois da    |
|     fixação (20/03/2026). As próximas entregas usam o que    |
|     sobrar desta fixação.                                    |
|                                                              |
|                       [ Cancelar ] [ Registrar fixação ]     |
+--------------------------------------------------------------+
```

`sm:max-w-lg`. Below 640 px it is full width at the bottom, with rounded top corners and a stacked footer, the confirm on top (6.4).

## Components

`Dialog`, `Field`, `FieldLabel`, `FieldDescription`, `FieldError`, `QuantityInput`, `MoneyInput`, `DateInput`, `Button` (`link`: "Usar o que falta"), `Alert`, `Spinner`.

The dialog's contract line is the sentence-like name of `contract.md`, "How a contract is named" ("Contrato de venda 004/2026 com Empresa B"; "Contrato de venda com Empresa B" without a number). The dialog takes the contract (its id, `number`, `partner_name`, `product_name`, `harvest_name`, `quantity`, `fixed`, `unpriced_delivered`, and the payment fields), all from the contract's own response.

## Fields

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Quantidade fixada | `QuantityInput`, `sc` by default (7.2) | yes | what is left to fix (`quantity − fixed`) | "Informe a quantidade." · "A quantidade deve ser maior que zero." · "Use até 2 casas decimais." · "Passa do que falta fixar neste contrato: {x} sc." · from the API: `fixation_exceeds_contract` | `quantity` (grams) |
| Preço por saca (do comprador) | `MoneyInput` with the addon "por saca" | yes | empty | "Informe o preço por saca." · "Informe um valor maior que zero." | `price_per_sack` (cents) |
| Data da fixação | `DateInput` | yes | today | "Informe a data da fixação." · "Data inválida. Use dd/mm/aaaa." · "A data não pode ser no futuro." | `fixed_on` |

**The info line** (an `Alert`, info, `role="status"`, updated politely at most once per second) is worked out on the screen from what it knows; the API does the pricing and the receivable and has the last word.

- **Valor da fixação:** `valueOf(quantity, price)` (7.1), "R$ 130.000,00".
- **What it prices now:** with `unpriced_delivered` (the contract's response, Q42): "Hoje há {x} sc entregues sem preço: {valor} viram uma conta a receber…", where the value is the smaller of the fixation's quantity and `unpriced_delivered`, at the typed price. When `unpriced_delivered` is `null` (it is only given for a sale contract a fixar, which is the only contract this dialog opens on, so this is a defect) the line says "As entregas já feitas e ainda sem preço, da mais antiga à mais nova, recebem este preço e viram uma conta a receber."
- **When it falls due,** from the contract's payment (the table in `contract-form.md`): por fixação, the date of the fixation plus the contract's days; sobre rodas, the date of the fixation; a prazo, the date plus the days, or the contract's fixed date and never before the fixation (Q40). The line gives the date, in one of four forms:

  | Case | The line ends with |
  |---|---|
  | Days above 1 | "…que vence 10 dias depois da fixação (20/03/2026)." |
  | 1 day | "…que vence 1 dia depois da fixação (11/03/2026)." |
  | 0 days, sobre rodas, or a fixed date that is already before the fixation's date | "…que vence no dia da fixação (10/03/2026)." |
  | A fixed date that has not passed | "…que vence em 30/04/2026." |

  While the date of the fixation is empty or invalid the due part is left out and the sentence ends at "…viram uma conta a receber." The whole info line waits for a quantity and a price above zero.
- **What is left over:** "As próximas entregas usam o que sobrar desta fixação." It is always said, because the second half of the story (AC-9: "a later delivery of 400 sacas raises that receivable") is the one nobody expects.
- If nothing was delivered yet, the line says "Ainda não há entregas sem preço. A conta a receber nasce quando as próximas entregas usarem esta fixação."

"Usar o que falta" fills the quantity with what is left to fix. Autofocus: "Quantidade fixada". Enter submits.

## Actions

| Action | What it does | Call |
|---|---|---|
| Registrar fixação (submit) | on 201 the dialog closes, a toast says "Fixação registrada.", and the contract, its fixations, and its deliveries are read again. The answer is the fixation with `used_quantity`, `free_quantity`, and its receivable (`receivable_id`, `receivable_amount`, `receivable_status`, `null` when no sale was waiting) | `POST /fixations` with `contract_id`, `quantity` (grams), `price_per_sack` (cents), `fixed_on` (`yyyy-MM-dd`) (`finance_fixation_register`) |
| Cancelar, `X`, Esc | closes with no question (the values can be typed again) | none |

## States and texts

| State | What the user sees |
|---|---|
| Ready | as in the layout, with the focus in the quantity |
| Submitting | "Registrando…" with `Spinner`; the fields and both buttons disabled; the dialog does not close until the API answers |
| 422 `fixation_exceeds_contract` | under "Quantidade fixada": the API's message and "Falta fixar {x} sc." |
| 422 `invalid` | the API's message under the field in `field`; a field not in the form goes to an `Alert` at the top of the dialog |
| 422 `contract_closed` ("O contrato está encerrado e não recebe novas entregas, fixações ou ligações."), or 404 `not_found` because the contract was removed | `Alert` destructive: the API's message and the button "Atualizar", which reloads the contract; the confirm stays disabled |
| 422 `fixation_not_allowed` | not expected (the dialog is never offered on a purchase contract or a fixed one); if it appears, `Alert` destructive with the API's message |
| 409 `conflict` (the contract or a sale changed at the same time) | `Alert` destructive: the API's message and "Atualizar"; the typed values stay |
| 403 `forbidden` | `Alert` destructive with the API's message; the member's permissions are refreshed (section 8) |
| Lost answer (no response, a timeout, a 5xx) | `Alert` destructive at the top of the dialog, focused: "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado."; what was typed stays (see "Sending again") |
| Already saved (200), in the form that lost the answer of the key's first request | info toast "Este registro já tinha sido salvo. Nada foi duplicado.", then as a success |
| Already saved (200) in any other case, 422 `idempotency_key_reused`, `idempotency_record_removed` | `Alert` destructive at the top of the dialog, focused, with "Este registro já tinha sido salvo. Nada foi duplicado." or the API's message; under it, the link "Ver o contrato", in another tab, and the button "Registrar outro"; what was typed stays |
| Success | the dialog closes and the toast "Fixação registrada." |

## Sending again

The same rules as in `title-form.md`, "Sending again". What is particular here:

- The pending key is of the contract (`/fixations` and the contract's id), so another contract has its own.
- After a lost answer the contract is read again, and the line under the title shows what is left now. The fields keep the contract as it was when sent, so the same quantity goes again even when nothing is left: if the first try was saved, the API says so.
- After an earlier record, `fixation_exceeds_contract` or "Atualizar", the fields follow the contract as it is now. "Registrar outro" then refuses a quantity above what is left, before sending.
- The dialog doesn't close while the fixation is going. If the page itself is left, the answer comes in a toast.

## Responsive

360 px: a full-width dialog; fields at 44 px, with the unit `Select` beside the quantity; the date below; the info line in `text-sm`; the footer stacked with the confirm on top. With the keyboard open the dialog scrolls inside itself.

## Accessibility

- `role="dialog"` with the title as its name and the contract's line as its description; the info line is read after the description and is `role="status"`; an error `Alert` after a submit has `role="alert"`.
- Focus starts in the quantity and returns to the button or menu item that opened the dialog.
- "Usar o que falta" is named "Usar o que falta fixar: 9.000,00 sc". The primary button is "Registrar fixação", never "Salvar".
- After a lost answer or an earlier record found, focus lands on the `Alert`; the next stops are the link and "Registrar outro", when they are shown.

## Acceptance criteria covered

From `docs/product/features/contract-payment-modalities.md`:

| AC | Where |
|---|---|
| AC-9 (a fixation of 1.000 sacas at R$ 130,00 with 600 delivered prices the 600 and makes one receivable, due by the modality; a later delivery of 400 raises it) | the info line and the sequence above; the result is in `contract.md` ("Fixações": "Usada", "Conta a receber") |
| AC-10 (a fixation on a purchase contract is refused: a purchase contract's fixation is a purchase) | the dialog is never offered on a purchase contract |
| AC-11 (the due date by the modality) | the due date in the info line |

Fixation rules: the sum of a contract's fixations never exceeds its quantity (`fixation_exceeds_contract`); the date is not in the future; the price is the buyer's, typed.

## Open points

- `unpriced_delivered` (Q42, answered) makes the line exact; the due date when a fixed date has passed (Q40) is previewed as the default of that question.
- A fixation can be removed later (`contract.md`), also after loads used it: they go back to waiting for a price. Money received on its receivable, an encontro or a Não cobrado in force, and a closed month refuse it. The receivable goes with it, or stays as Estornada when it has a history.
