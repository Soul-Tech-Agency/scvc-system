# Patterns: dialogs, sheets, and confirmations (sections 6.4 and 6.5)

### 6.4 Dialogs and sheets

| Use | Component |
|---|---|
| Confirm a destructive or irreversible step | `AlertDialog` (6.5) |
| One short task or a result the user must read (a new key) | `Dialog` |
| Filters and pickers on phones | `Sheet` side `bottom` |
| Everything else (long forms, anything with a permissions matrix or an address) | its own page; a new record with 6 questions or more has steps (6.20) |

- **Below 640 px a `Dialog` slides up from the bottom**, full width, with its top corners rounded, and scrolls inside. An `AlertDialog` stays in the center on every width: a confirmation asks for a pause. There is no drag handle, because dragging does not close it.
- Every dialog has a title, a one-line description (`DialogDescription`), content, and a footer. Footer buttons: the dismiss on the left or top (`outline`), the confirm on the right or bottom (`default`, or `destructive`). Below 640 px the footer stacks and the confirm is on top.
- Esc and the close button close a `Dialog`; an `AlertDialog` closes only by its buttons and Esc. A dialog whose closing loses something that cannot be recovered (the new integration key) closes only by its explicit button.
- **Back** (the phone's button or gesture, the browser's button) does what Esc does while a dialog or a sheet is open, and the page stays: the same questions about what was not saved, and nothing closes when Esc closes nothing. One place does it for every dialog, `BackClosesDialog` in the root layout, with the browser's Navigation API; a new dialog needs nothing. **Limits, set by the browser:** it lets a page hold Back once after each touch or key, so a second Back in a row leaves; and it can't be held when the page before is outside the system (a form with changes then gets the browser's own question), or in a browser without that support (Safari's engine, checked on 2026-12-26), where Back leaves as before.
- Focus goes to the first control (or to `Cancelar` in an `AlertDialog`, which is Radix's default), stays inside, and returns to the button that opened it. A dialog opened from a menu keeps the focus while the menu closes (`DropdownMenu` does it), so no field is validated before the person leaves it.
- A dialog never opens another dialog.
- **Two steps in one dialog** are allowed when the second step needs the first one's answer and both are short (type a contact, then the code that arrived). The title names the step ("Alterar e-mail", then "Confirme o novo e-mail"); the footer changes with the step; focus moves to the first control of the new step; a visually hidden `aria-live="polite"` text announces "Passo 2 de 2". A link inside the second step ("Corrigir o e-mail") goes back to the first. Never more than two steps: a longer flow is a page, with steps from 6 questions (6.20). The dialog says "Passo" and the page says "Etapa" until the dialog changes to "Etapa" in the conversion task (Q113, decided). Closing the dialog (Esc, the close button, "Cancelar") is allowed in any step and asks nothing, as long as what was typed can be typed again. A second step may also follow a first that **already saved**. Then closing the dialog in step 2 is allowed and means "keep", the toast says what was saved, and the safe choice takes the focus.

### 6.5 Confirmations

Two variants of `ConfirmDialog`:

**simple**: for removals the system can live with.

```
+------------------------------------------+
| Remover o parceiro João da Silva?        |
| Ele sai da lista de parceiros. Esta ação |
| não pode ser desfeita.                   |
|                                          |
|              [ Cancelar ] [ Remover ]    |
+------------------------------------------+
```

- Title: the verb as a question + the object's name. Body: the consequence, in one or two sentences, and "Esta ação não pode ser desfeita." only when it is true. Buttons are named by the action (`Cancelar` and `Remover`), never "Sim" and "Não" or "OK".
- While the request runs: the confirm button shows `Spinner` + "Removendo…", both buttons disabled. On success the dialog closes and a toast says "{Objeto} removido." On error the dialog stays open (section 9): the business-rule codes its spec names (`category_in_use`, `last_owner`...) show as an `Alert` inside it with the API's message; any other error is a toast.

**strong**: for the steps that end a company's access or an account. The same, plus a field: "Para confirmar, digite {texto}" with an `Input`; the confirm button stays disabled until the text matches exactly (case-insensitive, trimmed). The text is the company's name or the word shown in the spec.

**Estorno** (reversing a posted record; used by later modules): a `simple` `ConfirmDialog` titled "Estornar {registro}?", explaining that the original stays in the history and a reversing record is created, with the consequence written in the body and the confirm button "Estornar" (`destructive`). The estorno of a purchase of grain asks the required "Motivo do estorno", with the `reason` of `ConfirmDialog` (`screens/inventory/movement.md`); so will the estorno of a purchase of supplies and of one receipt, when `INPUT_PURCHASE_UNDO_ASKS_REASON` is turned on (#107). The others have no field: the estorno of a sale or a purchase of supplies takes no reason (`POST /movements/{id}/reverse` with no body, Q20, kept for them by the user's Q-FE-2), and the baixa's takes none either (`screens/finance/settlement-dialog.md`); the audit record still holds who did it and when. The result is shown by a toast "{Registro} estornado." and the original row gains the `Estornado` badge.

If a module's API ever takes a reason, the estorno becomes a `Dialog` (not an `AlertDialog`, because it has a field) with a `Textarea` "Motivo" whose rules come from that module's spec. **Inventory does for manual movements (#83):** the estorno of a manual exit, loss, or adjustment is that `Dialog`, with a summary of what is undone, the optional "Motivo do estorno" (a single-line `Input`, 0/200, because the API refuses line breaks; Enter does not submit), initial focus in the field, and, when a partner's balance would go below zero, the #82 confirmation step inside the same dialog (`screens/inventory/movement.md`, Estorno of a manual movement). It is the same shared `ReverseMovementDialog`, so pending, errors, and focus return behave as in the `simple` variant.

Where a confirmation has a button that is also called "Cancelar" in the business (cancel a sale, cancel a withdrawal, cancel a nota, cancel a task, an application, or a payment to an employee), the dismiss button is "Voltar", so the two words never sit side by side. In the page of a purchase request "Cancelar" means only the cancelation of the request, so **every** dialog opened there dismisses with "Voltar" (`screens/procurement/`).
