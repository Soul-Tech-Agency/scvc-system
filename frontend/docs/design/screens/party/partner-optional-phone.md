# Parceiro sem telefone obrigatório

**Routes:** `/parceiros/novo`, `/parceiros/{id}/editar`, `/parceiros`, `/parceiros/{id}`, `/funcionarios/novo`, `/funcionarios/{id}`, and the places that need a number to send a message · **Layout:** App · **Users:** as the existing screens · **Company kinds:** farm and grain merchant

Feature: `docs/product/features/contract-and-partner-improvements.md`, "Phone no longer required" (AC-24 to AC-27; the old AC-17 to AC-20a still hold when the list is not empty). This spec **extends** `partner-form.md` ("Several phones"), `partners.md`, `employee-form.md`, `employee.md`, `employee-access-dialog.md`. Only the document stays required. Default assumed: **Q-PH1** (the partner of type `Funcionário` has an optional phone too).

## 1. The form (`partner-form.md`)

**The block "Telefones".** The `FieldSet` legend becomes "Telefones (opcional)". A new partner starts with **zero rows**: under the legend a line `text-sm text-muted-foreground` "Nenhum telefone cadastrado." and the button "Adicionar telefone" (`outline`, `Plus`). Nothing about the phone is required to save; the document stays ("Informe o documento." as today, 422 `invalid` on `document`).

- "Adicionar telefone" appends a row (label "Telefone"), which is principal when it is the only one; the polite status says "Telefone adicionado. 1 telefone."
- A row with a single phone shows no "Principal" radio (as today); from two rows the radio is drawn.
- **Remover** now exists on a single row too (`aria-label` "Remover telefone 1"); removing the last row returns to the empty line and the focus goes to "Adicionar telefone". A polite status says "Telefone removido. Nenhum telefone."
- With two or more rows, the rule "exactly one is principal" stays: "Escolha qual telefone é o principal." (AC-25). With zero rows there is no principal and no message.
- An **empty row on save** is still an error ("Informe o telefone com DDD."): the clerk fills it or removes it. The limit of 5 and the message "Um parceiro pode ter até 5 telefones." are unchanged. "Este telefone já está na lista." unchanged.
- **What is sent:** `phones: []` or omitted when there is none; on edit `phones` goes whole only when something changed, and `[]` is a valid value (removing the last one is allowed, AC-27).
- 422 `invalid` on `phones` for any other reason: the list-level error as today. The old message "Informe pelo menos um telefone." **never appears**; the frontend must not have a string for it.
- 360 px: unchanged, plus the empty line and a full-width 44 px "Adicionar telefone".

**Employee form, step 1.** "Celular" becomes "Celular (opcional)" **[Q-PH1 default]**, helper "O número do WhatsApp dele. Sem ele, não dá para dar acesso por mensagem." The error "Informe o celular com DDD." appears only when the field has something incomplete ("Confira o telefone. Exemplo: (14) 99999-9999."). A partner that already exists keeps what he has, read-only, as today.

## 2. Showing a partner with no phone (AC-26)

| Place | What it shows |
|---|---|
| `partners.md`, column "Telefone" | "—" with the hidden text "Sem telefone"; on phones the second line shows only the document |
| Partner page, row "Telefones" | "Nenhum telefone cadastrado." in muted text, with the link "Adicionar telefone" (to the edit page) for members with `partner:update` |
| `employee.md`, "A pessoa", row "Celular" | "—" and, for members with `partner:update` only, "Adicionar celular" linking to the partner's edit (the edit page is read-only without `partner:update`, so `employee:update` alone gets "—" and no link) |
| Partners search | unchanged; a partner without phone is found by name or document |
| Contract print | the phone line is left out (no empty label); not a screen of the web UI |
| CSV export | the phone column is empty (not shown in the UI) |

## 3. Where the old text said "Cadastre um telefone"

Today nothing in the specs says that text, because no partner could be without a phone. The places that **need** a number now say it (AC-26), in one standard string: **"Cadastre um telefone para enviar a mensagem."**

| Screen | Behavior |
|---|---|
| Employee page, "Acesso ao sistema" / `Dar acesso` | the dialog types the account's celular (`employee-access-dialog.md`), so it keeps working. When it offers "Enviar pelo WhatsApp" and the employee has no celular, the button is replaced by the muted line "Cadastre um telefone para enviar a mensagem." with the link "Adicionar celular" only for members with `partner:update` |
| Payment-account notice (`payment-accounts.md`, the owners are told by e-mail and WhatsApp) | not about the partner's phone (it goes to the owners), unchanged |
| Any "Enviar pelo WhatsApp" action on a partner (e.g. a contract or a notice sent to him) | disabled (`aria-disabled`, not `disabled`, so it keeps focus) with the line above tied by `aria-describedby`, and a link to add the phone; it never fails with an error after the click |

The text is a `FieldDescription`-style line (`text-sm text-muted-foreground`), not an `Alert`: a missing phone is a normal state now, not a problem.

## 4. States

| State | What the user sees |
|---|---|
| Empty (no phones) | the line "Nenhum telefone cadastrado." (form and page) |
| Loading (edit) | skeleton rows in the block, as today |
| Error 422 | per field/list as above; `Alert` at the top if the field is not in the form |
| Existing partners | unchanged (all have a phone) |

## 5. Accessibility

- The empty line and the "Adicionar telefone" button are in the `fieldset`; the legend says "(opcional)".
- Add/remove changes are announced politely (above); focus never lands on a removed element.
- Targets 44 px on phones; the muted text has the same contrast as other helpers.

## 6. Open points

- None new. Q-PH1 (the employee's phone optional) is assumed; if the user wants the employee's phone required, step 1 of the employee form goes back to "Celular" required and section 3 loses its first row.
