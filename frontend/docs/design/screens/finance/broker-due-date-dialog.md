# Definir a data de pagamento ao corretor (dialog)

**Opened from:** the contract's page (`contract.md`, the section "Corretor e comissão") and the commissions list (`commissions.md`, the row menu) · **Route:** none · **Users:** the financial clerk, the owner · **Permission:** owner or `contract:update` · **Company kinds:** farm and grain merchant

Rules: `backend/crates/finance/docs/brokerage.md` (Brokerage, The payable, Changing a brokerage, Routes), `docs/product/features/contract-broker.md` (AC-4, AC-8). Patterns: `design-system.md` 6.4, 7.5, 8, 9.

## Purpose

Say when the broker is paid. Many brokers agree the date later (the end of the harvest, or whenever the contract settles), so a contract can have a broker and no date: the commissions are earned and wait, "a pagar, sem data". Setting the date is what **creates the conta a pagar** to the broker, with everything earned so far, due on that date (AC-4). Changing it moves that conta's due date.

One field, one primary action: "Salvar data". It is a dialog (6.4) because it is one short task.

The dialog is offered only while no payment was made on the brokerage's conta. After a payment, a new date starts a new brokerage for the deliveries from then on (AC-9), which is a bigger decision and is made in the contract's form, with its explanation (`contract-form.md`).

## Layout

```
+--------------------------------------------------------------+
| Data de pagamento ao corretor                           [x]  |
| Contrato de venda 004/2026 · Empresa B · Soja 2025/26        |
| Corretor: Valdemar · R$ 0,10 por saca                        |
|                                                              |
| Data de pagamento                                            |
| [ 30/06/2026 ] [cal]                                         |
|                                                              |
| (i) As comissões ganhas somam R$ 95,75. Elas viram uma       |
|     conta a pagar a Valdemar, com vencimento em 30/06/2026.  |
|                                                              |
|                       [ Cancelar ] [ Salvar data ]           |
+--------------------------------------------------------------+
```

`sm:max-w-md`. Focus starts on the date field. The title is "Data de pagamento ao corretor" when there is no date yet and **"Mudar a data de pagamento"** when there is one (and the field starts with it).

The `Alert` (info, `role="status"`, updated politely) says what the date does, from the contract's figures:

| Case | Sentence |
|---|---|
| No date yet, commissions earned | "As comissões ganhas somam {valor}. Elas viram uma conta a pagar a {corretor}, com vencimento em {data}." |
| No date yet, nothing earned | "Ainda não há comissão ganha. A conta a pagar nasce com a primeira, com vencimento em {data}." |
| A date and its conta exist | "A conta a pagar de {valor} passa a vencer em {data}." |
| The date field empty or invalid | the sentence waits until the date is valid |
| The contract has a fixed commission | the same sentences with "O valor fixo de {valor}" in place of "As comissões ganhas" |
| The member cannot read commissions (without `commission:read`: `commissions_total` and the `title_*` fields are `null`, Q121) | no amount and no "nothing earned": "Quando houver comissão ganha, ela vira uma conta a pagar a {corretor}, com vencimento em {data}." (with a date already set: "A conta a pagar do corretor, se houver e ainda não tiver pagamento, passa a vencer em {data}. Se já tiver, a data nova vale só para as cargas com data a partir de hoje."; with a fixed commission the last sentence is "Se já tiver, a data não muda.") |

A member without `commission:read` is also offered the dialog when the brokerage has a date, because `title_has_settlements` is `null` for them: the screen cannot tell whether a payment was made, so the sentence says both cases. If it was, the date starts a new brokerage for the loads from then on, or, with a fixed commission, the API refuses with `title_has_settlements` (the states table).

Phone (360 px): full width at the bottom, with rounded top corners, stacked footer with the confirm on top (6.4), fields at 44 px.

## Components

`Dialog`, `DateInput` (7.5), `Field`, `Alert` (info), `Button`, `Spinner`.

## Fields

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Data de pagamento | `DateInput` | `dd/mm/aaaa` | yes | the current date, or empty | "Informe a data de pagamento." · "Data inválida. Use dd/mm/aaaa." | `brokerage.due_on` (`yyyy-MM-dd`) |

A past date is allowed: a payment is sometimes agreed or registered late, and the module does not refuse it. The date is **not moved to a business day** (the module has no holiday calendar); the clerk moves the conta's date by hand, like any conta.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the dialog | reads the contract for its figures | `GET /contracts/{id}` (`finance_contract_get`): the brokerage (`broker_name`, `due_on`, and, only for a caller with `commission:read`, the commissions' total, `title_id`, `title_amount`, `title_has_settlements`; `null` otherwise) |
| Salvar data (submit; Enter; pending "Salvando…") | on 200 the dialog closes and the toast says "Data de pagamento definida." (or "Data de pagamento alterada."); the page or the list is read again | `PATCH /contracts/{id}` with the brokerage's `due_on` (`finance_contract_update`; the body carries only what changes, so only the date, never the broker or the rate) |
| Cancelar, `X`, Esc | closes with no question | none |

## States and texts

| State | What the user sees |
|---|---|
| Loading | the title and a skeleton for the contract line and the sentence |
| Submitting | "Salvando…" with `Spinner`; the form disabled |
| 422 `title_has_settlements` (a fixed commission whose conta has a payment: its date never changes, in the form either) | `Alert` destructive inside the dialog with the API's message and the line "A data só muda enquanto a conta do corretor não tem pagamento." |
| 422 `invalid` on `due_on` | the API's message under the field |
| 404 `not_found` | the dialog closes and the page shows its not-found state; from the list, a toast with the API's message and the list is read again |
| 409 `conflict` | `Alert` destructive with the API's message and "Atualizar", which reads the contract again |
| Network failure | toast "Sem conexão com o servidor. Confira a internet e tente de novo."; the date stays |
| Success | the toasts above |

## Accessibility

- `role="dialog"` with the title and the description (the contract and the broker); focus on the date field and back to the button that opened it (or to the page heading when the button is gone); Esc and `X` close it.
- The `Alert` is read politely when it changes.

## Acceptance criteria covered

| AC | Where |
|---|---|
| AC-4 (no date: commissions earned with no payable, "a pagar, sem data"; when the date is set, one payable of their total, due on it) | the whole dialog and its sentences |
| AC-8 (while the payable has no payment, a change of the date moves the payable) | the case "A date and its conta exist" |

## Open points

- **Closed contracts (Q120, decided).** The module lets the broker's terms change "at any time, also on a closed contract" (`contracts.md`, contract update), and closing a contract keeps its brokerages, so a broker who waits for the harvest to end may be paid after the contract is closed. The dialog is therefore offered on a closed contract too, although the rest of its page is read-only (`contract.md`, Q103).
- The PATCH's exact shape for a partial `brokerage` (only `due_on`) is the module's (`brokerage: { ... }` in `PATCH /contracts/{id}`); `frontend-dev` confirms it when the contract is built.
