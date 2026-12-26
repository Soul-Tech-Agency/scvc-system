# Mudar o número do contrato (dialog)

**Opened from:** the contract's page (`contract.md`, the row "Número" of "O contrato") · **Route:** none · **Users:** the grain trader (renumbers a contract to the buyer's number after it is signed), the owner (gives the contracts already registered their real numbers) · **Permission:** owner or `contract:update` · **Company kinds:** farm and grain merchant

Rules: `backend/crates/finance/docs/contracts.md` (Contract number, Contract usecases: contract update, Routes, Errors), `docs/product/features/contract-number.md` (AC-3, AC-4, AC-8, AC-9). Patterns: `design-system.md` 6.4, 8, 9.

## Purpose

Change a contract's number, **at any time, also on a closed contract** (the module allows it: a contract is renumbered to the buyer's number after it is signed). One field, one action. It is a dialog (6.4) because it is one short task, and it is the way to renumber a **closed** contract, whose edit page is read-only (`contract-form.md`, Q103); on an open contract the same field is in the form, and the dialog is also there for the person who only wants to fix the number.

Two cases, told apart by whether the contract has a number:

- **It has one.** The field starts with it. The number can be replaced but **never cleared**: once a contract has a number, the API refuses `null` (AC-8).
- **It has none** (a contract registered before numbers existed). The field starts **empty**, with no suggestion: their real numbers are on paper, and a generated one would contradict them (AC-9). The person types the number the contract has. A number in the system's format (`NNN/AAAA`) typed here moves the sequence: the next suggestion of that kind and year is at least the next one.

## Layout

```
+--------------------------------------------------------------+
| Mudar o número do contrato                              [x]  |
| Contrato de venda 004/2026 · Empresa B · Soja 2025/26        |
|                                                              |
| Número do contrato                                           |
| [ 004/2026 ]                                                 |
| Pode ser o número do comprador. Não pode ficar em branco     |
| depois de definido.                                          |
|                                                              |
|                       [ Cancelar ] [ Salvar número ]         |
+--------------------------------------------------------------+
```

`sm:max-w-md`. Focus starts on the field, with its text selected. The title is **"Mudar o número do contrato"** when the contract has one and **"Dar um número ao contrato"** when it has none (then the line under the contract reads "Contrato de venda · Empresa B · Soja 2025/26: sem número" and the helper "Digite o número que ele tem no papel."). Phone (360 px): full width at the bottom, with rounded top corners, a stacked footer with the confirm on top (6.4), the field at 44 px.

## Components

`Dialog`, `Field`, `Input`, `Button`, `Alert`, `Spinner`.

## Fields

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Número do contrato | `Input`, text, max 30 characters, `autocomplete="off"`, `autocapitalize="characters"` is **not** set (the number is kept as typed); `tabular-nums` | yes (the API takes no `null` once a contract has a number; for a contract without one the person fills it to save, since "Dar um número" with nothing is no change) | the current number, or empty | "Informe o número do contrato." (empty) · "Use no máximo 30 caracteres." · "O número tem caracteres inválidos." (a control character; the API's own message shows when it differs) · from the API (409 `contract_number_in_use`, no `field`) under the field: "Já existe um contrato de {compra\|venda} com o número {número}." | `number` |

The number is **trimmed** before it is sent (the API trims too, and compares without case: `004/2026` and ` 004/2026 ` are the same). Nothing else about it is checked on the screen: the format `NNN/AAAA` is the system's own suggestion, and the buyer's number (`CT-7781`) is as valid.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the dialog | takes the contract it was opened from (its id, `kind`, `number`, `partner_name`, `product_name`, `harvest_name`), all from the contract's own response; no call of its own | none |
| Salvar número (submit; Enter; pending "Salvando…") | on 200 the dialog closes, the toast says "Número do contrato alterado." (or "Número do contrato definido." for a contract that had none), and the contract is read again; a number that did not change closes the dialog with no request | `PATCH /contracts/{id}` `{ number }` (`finance_contract_update`; only the number goes) |
| Cancelar, `X`, Esc | closes with no question | none |

## States and texts

| State | What the user sees |
|---|---|
| Submitting | "Salvando…" with `Spinner`; the field disabled |
| 409 `contract_number_in_use` | under the field, with the focus on it: the API's message, "Já existe um contrato de venda com o número 004/2026." Nothing is renumbered by itself: the person types another |
| 422 `invalid` on `number` | under the field: the API's message |
| 404 `not_found` | the dialog closes and the page shows its not-found state |
| 409 `conflict` | `Alert` destructive inside the dialog with the API's message and "Atualizar", which reads the contract again |
| Network failure | toast "Sem conexão com o servidor. Confira a internet e tente de novo."; what was typed stays |
| Success | the toasts above |

## Accessibility

- `role="dialog"` with the title and the description (the contract's name); focus on the field and back to the button that opened it ("Mudar o número" or "Dar um número"), or to the page heading when that button is gone; Esc and `X` close it. The helper is tied to the field by `aria-describedby`; the 409 is the field's error and is read with it.

## Acceptance criteria covered

From `docs/product/features/contract-number.md`:

| AC | Where |
|---|---|
| AC-3 (a typed number, such as `CT-7781`, is kept; one typed `010/2026` makes the next suggestion `011/2026`) | no check of the format on the screen |
| AC-4 (a number already used by another contract of the same kind, not removed, is 409 `contract_number_in_use`, compared trimmed and without case; the other kind accepts it) | the trim, and the 409 under the field |
| AC-8 (a closed contract's number changes with the same rules; empty, past 30 characters, or with a control character is `invalid`; `null` is not accepted once it has one) | the dialog on a closed contract; the required field and its messages |
| AC-9 (a contract in production has no number until the user types one) | the empty field and the title "Dar um número ao contrato" |

## Open points

- The message for a control character is the API's (`invalid` on `number`); the screen's own sentence above is a fallback.
