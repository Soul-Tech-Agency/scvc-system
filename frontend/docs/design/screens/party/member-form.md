# Adicionar ou editar membro

**Routes:** `/membros/novo` (add) and `/membros/{id}` (edit) · **Layout:** App · **Users:** owners, and members with `member:create` (add) or `member:update` (edit) · **Permission to open:** the one for the mode; a member with only `member:read` sees the edit page read-only

Rules: `backend/crates/party/docs/companies-and-members.md` (Member register, update), `backend/crates/party/CLAUDE.md` (This module's permissions, Against privilege escalation), `docs/product/features/add-member.md`. Patterns: `design-system.md` 6.3, 6.10, 7.8, 8, 9.

## Purpose

Give a person access to the company and choose how much. There is no invitation: the person must already have a confirmed account, and the owner identifies them by e-mail or celular. Editing changes the role and the permissions of someone already in.

One primary action per mode: "Adicionar membro" or "Salvar".

## Layout (add)

```
+------------------------------------------------------------------+
| Membros / Adicionar membro                                       |
|                                                                  |
| Adicionar membro                                                 |
|                                                                  |
| E-mail ou celular da pessoa                                      |
| [____________________________________________]                   |
| A pessoa precisa ter uma conta confirmada. Se ainda não tem,     |
| peça para ela se cadastrar primeiro. Quem não tem e-mail usa só  |
| o celular.                                                       |
|                                                                  |
| Perfil                                                           |
| +--------------------------+  +--------------------------+       |
| | ( ) Dono                 |  | (o) Restringido          |       |
| | Tem todas as permissões  |  | Só acessa o que você     |       |
| | e decide quem mais é     |  | marcar abaixo.           |       |
| | dono.                    |  |                          |       |
| +--------------------------+  +--------------------------+       |
|                                                                  |
| Permissões          (PermissionsField, section 6.10)             |
| ...matrix...                                                     |
|                                                                  |
|                        [ Cancelar ] [ Adicionar membro ]         |
+------------------------------------------------------------------+
```

Edit mode: instead of the contact field, a block with the person's name, e-mail, and celular as `LabeledValue`s (they cannot be changed here). A member without e-mail (`email` is `null`) reads "Sem e-mail" in the e-mail row, in `text-muted-foreground`. Title: the person's name. The rest is identical, and the button is "Salvar".

When "Dono" is selected, the matrix is replaced by an `Alert` info: "Donos têm todas as permissões." The values chosen before in the matrix are kept in the form state in case the person goes back to "Restringido".

### Read-only view

Who may open `/membros/{id}` but not change it (only `member:read`, or a restricted member looking at an owner) sees the same page without a form: the `Alert` info "Você pode ver estes dados, mas não pode alterá-los." and a `dl` of `LabeledValue`s. There are no buttons; the breadcrumb leads back to the list.

```
+------------------------------------------------------------------+
| Membros / Ana Souza                                              |
|                                                                  |
| Ana Souza                                                        |
|                                                                  |
| (i) Você pode ver estes dados, mas não pode alterá-los.          |
|                                                                  |
|   Nome          Ana Souza                                        |
|   E-mail        ana@fazenda.com.br   ("Sem e-mail" when none)    |
|   Celular       (14) 99999-2222                                  |
|   Perfil        [Restringido]                                    |
|   Permissões    Parceiros: Ver, Criar                            |
|                 Produtos: Ver                                    |
+------------------------------------------------------------------+
```

- **Perfil** is the role badge of the list ("Dono" or "Restringido").
- **Permissões** by role: an owner reads "Todas"; a restricted member with none reads "Nenhuma"; otherwise one line per resource, "{Recurso}: {Ação}, {Ação}", with the resource name and the action words of the matrix (6.10: "Parceiros: Ver, Criar"; "Chaves de integração: Ver, Revogar"). A resource that is not in the table of 6.10 shows its code, as in the matrix. The lines follow the order of the permissions the API sent, and a permission code the screen cannot read is left out.

- **Contador (accountant-tax-rules AC-5).** Above the matrix, shown only to an owner and only when `GET /permissions` lists the whole set: the button "Contador" (`outline`; 44 px high and full width on a phone), described by "Marca o que o contador precisa para configurar os impostos: regras fiscais, perfis fiscais de cliente e dados fiscais dos produtos, além de ver os produtos e o perfil fiscal. Não desmarca nada, e você pode mudar depois." One click ticks `ACCOUNTANT_PERMISSIONS` (`lib/permissions.ts`) and announces "Permissões do contador marcadas."; every cell can be changed afterwards.
- **Owner-granted permission (#78).** Below the matrix, in the same step or section, the `Checkbox` "Usar conta de outra companhia" (`shared_account:use`): rules in `screens/finance/intercompany-payment.md` section 5. In the read-only view it is one more line under "Permissões", after the resource lines.
- **Owner-granted permissions of the bank statement (#129 Q-32, PER-09; both kinds).** "Enviar extrato" (`bank_statement:create`) and "Conciliar extrato" (`bank_statement:reconcile`), after those of the sócios, with the helps of 6.10 and the same rules: only an owner ticks them, whoever may edit the member can take them away, "Marcar tudo" and "Limpar" never touch them, and the read-only view shows one line for each.
- **Undoing a linked ticket (#173, grain merchant only).** "Desfazer ticket ligado a nota, contrato ou conta" (`linked_ticket:manage`), right after "Aprovar ticket manual", with the help of 6.10. Only an owner ticks it. An editor who is not an owner sees it too: unavailable, with "Só um dono pode dar esta permissão.", when the member doesn't have it, even if the editor has; enabled when the member has it, so it can be taken away. "Marcar tudo" and "Limpar" never touch it, and the read-only view shows its line.
- **Manual ticket (grain merchant only) and payroll guides (both kinds).** "Criar ticket manual" (`manual_ticket:create`) and "Aprovar ticket manual" (`manual_ticket:manage`) before the linked ticket, and "Registrar as guias de encargos da folha" (`payroll_guide:manage`) after it, with the same rules: an editor who is not an owner sees the three and can only take them away.
- **Owner-granted permissions of the sócios (#128 S0, grain merchant only).** Two more `Checkbox` `Field`s in the same `FieldSet`, after "Usar conta de outra companhia" and in this order, drawn only when the active company is a grain merchant and `GET /permissions` lists them: **"Ver conta corrente de sócios"** (`shareholder_account:read`; help "Ver quanto cada sócio deve à Cerealista e quanto ela deve a ele.") and **"Lançar na conta corrente de sócios"** (`shareholder_account:post`; help "Marcar contas pagas em nome de um sócio. Exige também Ver conta corrente de sócios e Ver em Contas a pagar."). The rules are those of `intercompany-payment.md` section 5, rules 1 to 10: the owner role replaces the matrix and draws none; an editor who is not an owner sees them visible, unavailable when unchecked with the line "Só um dono pode dar esta permissão." (`aria-disabled`), enabled when checked so it can be removed; "Marcar tudo", "Limpar", row and column buttons never touch them; integration keys never show them. The screen enforces no link between the two: choosing "Lançar…" without "Ver…" is allowed, and the help says what is missing (the API requires both to mark, so it would be refused). Read-only view: two more lines after "Usar conta de outra companhia", each only the label; in the members list each counts as one permission in "{n} permissões". Tab order: after "Usar conta de outra companhia", "Ver conta corrente de sócios", then "Lançar na conta corrente de sócios", then the form's buttons.

## Components

`PageHeader` with `Breadcrumb`, `FieldGroup`, `Field`, `ContactInput` (without the code helper), `LabeledValue`, `FieldSet` with `RadioGroup` (cards, as in `company-create.md`), `PermissionsField`, `Alert`, `FormActions`, `Spinner`.

## Fields

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| E-mail ou celular da pessoa (add only) | `ContactInput` (7.8): a value with "@" is an e-mail, anything else a phone (Q62). Adding by the celular is the normal way for a person without e-mail (an employee): the notice then goes by WhatsApp only | phone `(00) 00000-0000`, only while the text has no "@" and no letters | yes | empty; autofocus | "Informe o e-mail ou celular da pessoa." · with "@" and not an e-mail: "Confira o e-mail. Exemplo: nome@empresa.com.br." · without "@" and with no digits or too few ("+" alone included): "Informe o celular com DDD. Exemplo: (14) 99999-9999." · without "@" and anything else that is not a phone (7.7 and 7.8): "Confira o celular. Exemplo: (14) 99999-9999." | `contact` (`RegisterMemberBody`; the e-mail lowercased or the phone `+55…`; the API accepts a masked phone too) |
| Perfil | `RadioGroup`: "Dono" (`owner`), "Restringido" (`restricted`) | none | yes | "Restringido" (add); the current role (edit) | none | `role` |
| Permissões | `PermissionsField`; only when "Restringido" | — | no | none checked (add); the current ones (edit) | none from the screen; the API's message if it refuses | `permissions` (list of `resource:action`) |

**Rules shown by the screen** (the API enforces them all):

- "Dono" is available only to an owner. For anyone else the card is disabled, with the text "Só um dono pode tornar alguém dono."
- A restricted member with `member:create` or `member:update` can tick only the permissions they hold themselves; the others are disabled in the matrix (6.10) with the helper "Você só pode liberar permissões que você mesmo tem."
- Editing an owner's row is possible only for an owner; a restricted member who opens `/membros/{id}` of an owner sees it read-only.
- A person with no permission ticked is allowed by the screen (the API decides); see the open points.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page (edit) | loads the member | `GET /members/{id}` (`party_member_get`) → `{ data: { id, user_id, name, email, phone, role, permissions, created_at } }` |
| Adicionar membro (submit; add) | on 201: toast "Membro adicionado.", back to `/membros` | `POST /members` `{ contact, role, permissions }` (`party_member_register`) → 201 with the member (`MemberData`, without name, e-mail, or phone). Finds the person by e-mail or phone; the account must be confirmed. For "Dono" the body has no `permissions` (an owner has them all and the API stores none); whatever was ticked in the matrix before is not sent |
| Salvar (submit; edit) | sends only what changed; toast "Alterações salvas."; back to `/membros`. A save with nothing changed sends nothing and still shows the toast and goes back | `PATCH /members/{id}` `{ role?, permissions?, current_role, current_permissions }` (`party_member_update`), the last two with the values the form opened with, → 200 with the member (`MemberData`: the page keeps the name, e-mail, and celular it already has from `GET /members/{id}`). Any other field is a 400 `bad_request`. `role` is sent only when it differs from the current one; `permissions` only for a restricted member and only when the set differs (the order does not matter). Making someone "Dono" therefore sends `role: "owner"` as the only change |
| Cancelar | back to `/membros`; with unsaved changes, asks "Descartar as alterações?" | none |

The success toast does not promise a message to the person: the notification that the person was added is sent by the system (feature #1), not by this screen.

## States and texts

| State | What the user sees |
|---|---|
| Loading (edit) | skeleton of the identity block and the matrix |
| Submitting | "Adicionando…" or "Salvando…" on the button; the form disabled |
| 422 `user_not_found` | under the contact field: the API's "Nenhuma conta confirmada com este e-mail ou telefone. Peça para a pessoa se cadastrar primeiro." Focus goes to the field |
| 422 `invalid` | the API's message under the field in `field` |
| 409 `member_already_exists` (add only; the 409 has no `field`) | under the contact field, with the focus on it: the API's message, "Esta pessoa já é membro da companhia.", and the link "Ver membros" |
| 409 `conflict` (the member was changed after the form opened, or the company at the same time) | `Alert` destructive at the top: the API's message with the button "Atualizar", which loads the member again into the form |
| 403 `forbidden` (privilege escalation, making an owner) | `Alert` destructive with the API's message "Você não tem permissão para esta ação." The matrix and the role are refreshed from the server |
| 403 `forbidden` with a text of its own, on a "Restringido" (a permission only an owner gives; permissions that show each person's pay, given by who doesn't see it, #158) | the same `Alert`, with the API's message and the focus, right above the matrix instead of at the top. What was ticked stays, and nothing is read again |
| Error loading (edit) | `Alert` destructive with "Tentar de novo" |
| Not found (edit) | the not-found state (6.7), "Voltar para membros" |
| No permission | `ForbiddenState`; with only `member:read` in edit mode, the read-only view (above) with `Alert` info "Você pode ver estes dados, mas não pode alterá-los." |
| 422 `last_owner` (edit: the last owner would be demoted) | `Alert` destructive at the top with the API's message, "A companhia precisa ter pelo menos um dono."; the role card goes back to "Dono" |

## Responsive

360 px: single column; the role cards stacked; the matrix switches to the stacked-blocks form (6.10); `FormActions` sticky at the bottom with the two buttons side by side. The contact field is `inputMode="email"` always: it opens the e-mail keyboard and does not switch to the phone keypad when the person types a number (7.8, Q62); the digits are on that keyboard.

## Accessibility

- The role is a `fieldset` with a legend "Perfil"; a disabled option has its reason in text, not only in a tooltip.
- Every checkbox in the matrix is named "{ação} {recurso}".
- After a failed submit, focus goes to the first invalid field or to the `Alert`.
- Changing the role announces the area it opens or hides through a polite live region ("Permissões escolhidas pela pessoa" or "Donos têm todas as permissões").

## Acceptance criteria covered

From `docs/product/features/add-member.md`, as far as the screen is concerned:

- **AC-1** adding by e-mail with a chosen permission: fields `contact`, `role`, `permissions`; 201 and the toast.
- **AC-2** adding by a masked phone: the `ContactInput` mask (applied while the text has no "@") and the `+55` normalization.
- accounts-without-email **AC-6** (an owner adds a person without e-mail by his phone; he becomes a member and gets the notice by WhatsApp only): the same field and call; the helper now says that a person without e-mail uses only the celular.
- **AC-3** a contact with no confirmed account: the `user_not_found` message under the field.
- **accounts-without-email AC-27 and AC-34** a contact that is an account's e-mail or celular not confirmed answers the same `user_not_found`, with the same message under the field; the screen does not tell the two apart (it cannot, and it must not reveal that the contact exists). AC-28 and AC-35: once proven, the contact adds the person with nothing else to do.
- **AC-4** a restricted member cannot grant more than they hold: disabled cells in the matrix; the API's refusal is shown if it happens anyway.
- **AC-5** a restricted member cannot add an owner: the "Dono" card is disabled for them.
- **AC-6** adding an existing member: the 409 `member_already_exists` under the contact field.

AC-7 to AC-9 (messages sent to the person, the audit) are not screen behavior.

## When the form is converted to steps (6.20)

Adding a member has 6 questions by the count of 6.20 (the contact, the perfil, and the permissions matrix, a big block of 4), so the **add form is a step form** with `StepForm` (`components/shared/step-form.tsx`); editing a member stays one page, now with the sections of the steps. The form values are the ones of `member-schema.ts` (`contact`, `role`, `permissions`).

| # | `id` | `title` | `fields` | `appliesWhen` | `optional` | `sensitive` | What the step shows |
|---|---|---|---|---|---|---|---|
| 1 | `pessoa` | A pessoa | `contact`, `role` | always | no | none | "E-mail ou celular da pessoa" (add only) with its helper, and "Perfil" (the two role cards). With "Dono" chosen, the `Alert` (info) "Donos têm todas as permissões." shows here, under "Perfil", because step 2 is gone |
| 2 | `permissoes` | Permissões | `permissions` | `role === "restricted"` | no | none | the `PermissionsField` (6.10), with its loading skeleton and its error `Alert` with "Tentar de novo", as built |

- **Props.** `mode="steps"`, `formId="membro"`, `draftVersion=1`, `submitLabel="Adicionar membro"`, `pendingLabel="Adicionando…"`, no `review` (two data steps and nothing worked out), no `another` (the spec has no "adicionar outro"), `hasPreset` false (the route takes no parameter). `onCancel` goes back to `/membros`.
- **Opening.** The contact is empty on a new form, so step 1 fails validation and the form always opens on step 1. Step 2 can never fail (a restricted member with no permission ticked is allowed by the screen, and the API decides, Q14), so it is never the step the form opens on.
- **"Dono" drops step 2** (`appliesWhen`): the progress goes away, step 1's button becomes "Adicionar membro", and two polite statuses are read, the role's own ("Donos têm todas as permissões", as built) and the component's "Agora é uma etapa só.". Choosing "Restringido" again brings step 2 back with what was ticked before: the matrix values stay in the form state and are not sent for an owner, as today.
- **Sensitive:** none. The contact is the person's e-mail or celular, which 6.20 keeps in the draft.
- **`apiErrors`.** `user_not_found` and `member_already_exists` go to `contact` (step 1; the link "Ver membros" stays the field's hint); `forbidden`, `conflict`, and `network` go to `"alert"`, the destructive `Alert` that `StepForm` draws at the top of the step where the person is (privilege escalation: the matrix and the role are read again, as today; a 409 `conflict` has nothing to "Atualizar" while adding, so the person tries again). `last_owner` exists only when editing.
- **Edit (`/membros/{id}`)**: `mode="page"` with the same two definitions as sections (`h2` "A pessoa" and "Permissões", a `Separator` between). "A pessoa" shows the identity `LabeledValue`s (Nome, E-mail, Celular: the contact cannot change) and "Perfil" (`fields: ["role"]`); "Permissões" (`fields: ["permissions"]`, only for "Restringido"). The buttons are "Cancelar" and "Salvar", sending only what changed, as today. The `FocusedAlert`s of the edit (`conflict` with "Atualizar", `forbidden`, `last_owner` putting the card back on "Dono") stay as built. No draft in page mode, and the read-only view does not change.

## Open points

- The editor's own permissions come with the company (`membership { member_id, role, permissions }` on `GET /company`, Q1, answered). The catalog of permissions for the matrix is `GET /permissions` (Q2, answered and in `openapi.json`); it lists every module's codes whatever the company's kind, and the matrix hides the resources of modules the active company's kind does not serve (6.10, Q66 decided): a farm's matrix has no Balanças, Tickets, or codes of the scale.
- In edit mode the person's name, e-mail, and celular come from `GET /members/{id}` (flat `name`, `email`, `phone`, Q3, answered).
- Whether a `Restricted` member with no permission at all is valid is not in the docs; the screen lets it through and the API decides (Q14).
- Whether an editor may remove a permission they do not hold themselves (from someone else's list) is not in the docs; the screen keeps such permissions checked and disabled (Q14).
