# Cadastrar ou editar regra fiscal

**Route:** `/fiscal/regras/nova` (with `operacao`, `perfil`, and `destino` to start from a cell of the grid) and `/fiscal/regras/{id}` · **Layout:** App · **Users:** the owner, with the accountant at his side · **Permission to open:** owner or `tax_rule:create` (new) and `tax_rule:update` (edit); with only `tax_rule:read` the same page is read-only; the profile field needs `tax_profile:read` · **Company kinds:** farm and grain merchant

Rules: `backend/crates/fiscal/docs/tax-rules.md` (TaxRule, CustomerTaxProfile, Choosing a note's tax rule, Usecases: tax rule register / update / get; Routes; Errors), `backend/crates/fiscal/docs/pending.md` (Pending 1). Contract: `src/infra/http/tax_rule.rs` (`fiscal_tax_rule_register`, `fiscal_tax_rule_update`, `fiscal_tax_rule_get`). Feature: `docs/product/features/tax-rules.md` (AC-5 to AC-8). Patterns: `design-system.md` 3.5 (Form), 6.3, 6.5, 6.12 (fiscal pickers), 7.11, 9.

## Purpose

Register what the accountant says for one kind of operation, for one kind of customer, in or out of the state: the natureza da operação, the CFOP, the taxes, and the legal text the note must carry. A rule is identified by its **scope**: the operation, the customer profile, the destination, and, optionally, an NCM. There is one rule per scope.

The form is short on purpose: the scope first, then what the accountant dictates. It suggests no value. The sections that depend on the accountant's data are marked on the page.

**Blocked by Pending 1:** the section "Tributos" (ICMS, PIS, COFINS, IBS and CBS) cannot be specified field by field yet: the module says its shape is set with the accountant during the homologation tests. This spec places the section and its order and leaves the fields to be specified then. **While Pending 1 is open, a rule cannot be created:** the form opens (so the accountant and the owner can see what will be asked) but "Cadastrar regra" is disabled and an `Alert` (info, `role="note"`) at the top of the form says why: "Os campos dos tributos ainda estão sendo definidos com o contador. Até lá, não é possível cadastrar uma regra." A rule with empty taxes must never be saved (Q51). The section "Tributos" shows only its helper and the names of its four groups. Editing a rule that already exists works (the form never sends `taxes`). When Pending 1 is resolved, the notice and the disabled state go away and this spec gets the fields. Where the notice sits is Q96.

## Layout

```
+------------------------------------------------------------------+
| Regras fiscais / Nova regra                                      |
| Nova regra fiscal                                                |
|                                                                  |
| (i) Preencha com os dados do seu contador. O sistema não sugere  |
|     códigos nem alíquotas.                                       |
| (i) Os campos dos tributos ainda estão sendo definidos com o     |
|     contador. Até lá, não é possível cadastrar uma regra.        |
|                                                                  |
| A que se aplica                                                  |
| Operação                  Tipo de cliente                        |
| [ Venda            v ]    [ Produtor rural                    v ]|
| Destino                                                          |
| (•) Dentro do estado   ( ) Fora do estado                        |
| NCM (opcional)                                                   |
| [ 1005.90.10 ]                                                   |
| Deixe vazio para valer para todos os produtos. Preencha só       |
| quando o contador disser que esta cultura tem tributação         |
| diferente.                                                       |
| ---------------------------------------------------------------- |
| Nome da regra                                                    |
| [Venda a produtor rural dentro do estado____________]            |
| ---------------------------------------------------------------- |
| O que sai na nota                                                |
| Natureza da operação                     CFOP                    |
| [______________________________]        [ ____ ]                |
| Texto legal da nota (opcional)                                   |
| [__________________________________________________]            |
| ---------------------------------------------------------------- |
| Tributos                                                         |
| Preencha com os dados do seu contador.                           |
|   ICMS (com diferimento) · PIS · COFINS · IBS e CBS              |
|                                                                  |
|                  [ Cancelar ] [ Cadastrar regra ] (disabled)     |
+------------------------------------------------------------------+
```

The notice of Pending 1 is drawn in the wireframe at the top of the form, under the accountant's note, because that is where a person who is about to type looks first. The code as built draws it at the bottom, just above the buttons (a code gap, Q96).

`max-w-3xl`. In edit mode the title is the rule's name; "Remover regra" is an `outline` destructive button in the `PageHeader` actions (owner or `tax_rule:delete`), opening the confirmation of `tax-rules.md`. An `Alert` (info) in edit mode: "Mudar esta regra vale para as próximas notas. As notas já emitidas não mudam."

## Components

`PageHeader` with `Breadcrumb`, `FieldGroup`, `Field`, `Select` (operation), `TaxProfileSelect` (6.12, fiscal pickers), `RadioGroup` (destination), `NcmInput` (7.11), `Input`, `Textarea`, `TaxRuleTaxesFields` (the section of Pending 1), `FormActions`, `Alert`, `ConfirmDialog` (`simple`), `Skeleton`, `Spinner`, `LabeledValue` (read-only mode).

## Fields

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Operação | `Select`: "Venda" (`sale`) today; disabled with one option | yes | "Venda", or `operacao` of the URL | "Escolha a operação." | `operation` |
| Tipo de cliente | `TaxProfileSelect`: the company's profiles by name, with "Do sistema" beside the three the system derives | yes | `perfil` of the URL; none otherwise | "Escolha o tipo de cliente." | `profile_id` |
| Destino | `RadioGroup`: Dentro do estado (`in_state`), Fora do estado (`out_of_state`) | yes | `destino` of the URL; none otherwise | "Escolha o destino." | `destination` |
| NCM (opcional) | `NcmInput` (7.11): 8 digits shown as `0000.00.00` | no | empty | "NCM inválido. Use 8 números." | `ncm` |
| Nome da regra | text, max 200 characters (the API's limit) | yes | filled by the scope while the person has not typed in it: "{Operação} a {tipo de cliente em minúsculas} {dentro do estado / fora do estado}", with "de {NCM}" before "a" when there is an NCM ("Venda a produtor rural dentro do estado") | "Informe o nome da regra." · when taken (`tax_rule_name_in_use`, 409): "Já existe uma regra fiscal com este nome nesta companhia." | `name` |
| Natureza da operação | text, max 60 characters (the NF-e's limit, which the API enforces) | yes | empty | "Informe a natureza da operação." | `nature` |
| CFOP | text, `inputMode="numeric"`, 4 digits, `max-w-32` | yes | empty | "Informe o CFOP com 4 números." | `cfop` |
| Texto legal da nota (opcional) | `Textarea`, 3 rows, max 5.000 characters (the NF-e's limit for the additional information); emptying it on an edit sends `null`, which clears it | no | empty | — | `additional_info` |
| Tributos | `TaxRuleTaxesFields`: one `FieldSet` each for ICMS (with the deferral), PIS, COFINS, and IBS and CBS (with their classification); the CST or CSOSN, the rates | as the accountant says | — | to be specified | `taxes`: a JSON **object**, required in the register body, kept as given (up to 16 KB); its fields are Pending 1 |

- **Starting from a cell** of the grid fills the operation, the profile, and the destination, and takes focus to "Natureza da operação"; the scope shows as `LabeledValue` text with "Trocar" so a click on the wrong cell is easy to correct.
- **The name** follows the scope until the person edits it; after that it stays. It is only a label for lists and for the `Alert` of a conflict.
- **The CFOP and the natureza** are the accountant's: the fields have no placeholder with a number and no list of codes.
- **"Tributos"** is a section of the form, one component, so that when the shape is known only that component is specified and built. It starts open and shows its own helper, "Preencha com os dados do seu contador.", and, until the fields exist, the names of the four groups in a list ("ICMS (com diferimento)", "PIS", "COFINS", "IBS e CBS").

## One rule per scope (AC-8)

A second rule for the same operation, profile, destination, and NCM is a 409 `tax_rule_scope_in_use` ("Já existe uma regra fiscal para esta operação, perfil, destino e NCM. Altere a que existe."). The code is specific, so the screen no longer guesses: it finds the rule that already holds the scope in the list it loaded and says so under the form's top, in an `Alert` (destructive) "Já existe uma regra para {tipo de cliente}, {destino}{ e o NCM …}: {nome da regra}." with the link "Abrir a regra"; when the rule is not in the list, the API's message alone shows, with "Atualizar". A repeated name is a different code, `tax_rule_name_in_use`, and goes under "Nome da regra". The generic 409 `conflict` (the rule changed at the same time, or two registered at once) is an `Alert` with the API's message and "Atualizar".

## Actions

| Action | What it does | Call |
|---|---|---|
| Cadastrar regra (submit; Enter outside the text areas) | on 201: toast "Regra cadastrada.", back to `/fiscal/regras` | `POST /tax-rules` with `name`, `operation`, `profile_id`, `destination`, `ncm` (optional), `nature`, `cfop`, `taxes`, `additional_info` (optional) (`fiscal_tax_rule_register`) |
| Salvar (edit) | sends only what changed (`ncm: null` makes it a rule for every product, `additional_info: null` clears the text); toast "Alterações salvas."; back to the grid | `PATCH /tax-rules/{id}` (`fiscal_tax_rule_update`); any other field is a 400 |
| Remover regra (edit) | the confirmation of `tax-rules.md`; success: toast "Regra removida." and back to the grid | `DELETE /tax-rules/{id}` |
| Trocar (the scope from a cell) | turns the text back into the fields | none |
| Cancelar | back to the grid; a dirty form asks "Descartar as alterações?" (6.3) | none |

## States and texts

| State | What the user sees |
|---|---|
| Loading (edit) | the real title area, then skeleton blocks |
| Submitting | "Cadastrando…" or "Salvando…" on the button; the form disabled |
| 422 `invalid` | the API's message under the field in `field`; a field not in the form goes to an `Alert` at the top |
| 409 `tax_rule_scope_in_use`, `tax_rule_name_in_use`, `conflict` | as in "One rule per scope" |
| 404 `not_found` (the profile was removed meanwhile) | the API answers with no `field`; the only other record the form names is the profile, so the message goes under "Tipo de cliente" and the picker is refreshed (on an edit, a 404 can also mean the rule itself is gone: the not-found state below) |
| Not found (edit) | `Not found` state (6.7): "Voltar para regras fiscais" |
| Read-only (without `tax_rule:update`) | the fields as `LabeledValue`s (a profile that was removed reads "Perfil removido"), the `Alert` info "Você pode ver estes dados, mas não pode alterá-los.", and one `outline` button "Voltar" (to `/fiscal/regras`; full width on a phone) in place of the form's buttons |
| Pending 1 open (new rule) | the `Alert` info of the layout and "Cadastrar regra" disabled; the rest of the form works so it can be filled in and shown to the accountant (nothing is saved) |
| Picker without permission | "Você não tem permissão para ver os perfis de cliente." and, as the field is required, the button stays disabled with an `Alert` (info) |
| No permission | `ForbiddenState` |
| Network failure | toast "Sem conexão com o servidor. Confira a internet e tente de novo."; what was typed stays |
| Success | the toasts above |

## Responsive

360 px: one column, fields full width at 44 px; the two options of the destination stack; `FormActions` is a sticky bottom bar. The Tributos section stacks its fieldsets.

## Accessibility

- Each section is an `h2`; the destination is a `fieldset` with a legend and real radios; the NCM helper is tied to the field by `aria-describedby`.
- The conflict `Alert` is `role="alert"` and its link is real. When the scope fills the name, a polite status does not announce it (it is not news); only an error is announced.
- Focus goes to the first invalid control on submit.

## Acceptance criteria covered

From `docs/product/features/tax-rules.md`:

| AC | Where |
|---|---|
| AC-5 (the note takes the rule's CFOP and taxes without the user picking one) | the rule holds the CFOP and taxes; the note page shows the rule used |
| AC-6 (the rule with the NCM beats the one for every product) | the optional NCM and its helper |
| AC-8 (a second rule for the same scope is a conflict) | "One rule per scope" |
| AC-1, AC-2, AC-3, AC-4, AC-9, AC-10 | `tax-profiles.md`, `partner-tax-profiles.md`, `profile.md`, and the module |

## When the form is converted to steps (6.20)

A new rule has 8 questions and, when Pending 1 closes, a big block of 4 (the taxes), so it is a **step form** with `StepForm` (`components/shared/step-form.tsx`). **Do not convert it before Pending 1 is resolved**: today a rule cannot be saved at all (the button is disabled with the notice), and `StepForm` has no `submitDisabled`. Either the integration task adds that prop to the component, or this form waits and is converted together with the fields of "Tributos". The table is ready for that day. The form values are those of `tax-rule-schema.ts` (`operation`, `profile_id`, `destination`, `ncm`, `name`, `nature`, `cfop`, `additional_info`; the taxes are not in the form yet).

| # | `id` | `title` | `fields` | `appliesWhen` | `optional` | `sensitive` | What the step shows |
|---|---|---|---|---|---|---|---|
| 1 | `escopo` | A que se aplica | `operation`, `profile_id`, `destination`, `ncm` | always | no | none | "Operação", "Tipo de cliente", "Destino", "NCM (opcional)" with its helper. A scope that came from a cell of the grid shows as text with the link "Trocar" |
| 2 | `nota` | O que sai na nota | `name`, `nature`, `cfop`, `additional_info` | always | no | none | "Nome da regra" (filled from the scope of step 1 until the person types in it), "Natureza da operação", "CFOP", "Texto legal da nota (opcional)" |
| 3 | `tributos` | Tributos | none (`fields: []`) | always | no | none | `TaxRuleTaxesFields`: today its helper "Preencha com os dados do seu contador." and the names of the four groups; the fields of the accountant when Pending 1 is resolved (then its `fields` list the taxes' paths) |

- **Props.** `mode="steps"`, `formId="regra-fiscal"`, `draftVersion=1`, `submitLabel="Cadastrar regra"`, `pendingLabel="Cadastrando…"`, no `review`, no `another`. `hasPreset` is true when the URL carries `operacao`, `perfil`, or `destino` (a click on a cell of the grid).
- **Opening.** The first step that fails validation. A rule started from a cell has a valid scope (operation, profile, and destination are set; the NCM is optional), so the form **opens on step 2**, "O que sai na nota", as the spec says; without a preset it opens on step 1.
- **Sensitive:** none (a rule holds the accountant's codes and names, not personal data).
- **`apiErrors`.** `tax_rule_name_in_use` goes to `name` (step 2); `not_found` goes to `profile_id` (step 1, the profile was removed meanwhile); `tax_rule_scope_in_use` and `conflict` go to `"alert"`, and the screen's own `Alert` ("Já existe uma regra para {tipo de cliente}, {destino}…: {nome da regra}." with the link "Abrir a regra", or the API's message with "Atualizar") is rendered at the top of the last step, where the save happens; the sentence names the scope, so the person knows to go back to step 1.
- **The top notice of Pending 1** ("Os campos dos tributos ainda estão sendo definidos com o contador…") stays at the top of every step while the taxes are not defined.
- **Edit (`/fiscal/regras/{id}`)**: `mode="page"` with the three definitions as sections ("A que se aplica", "O que sai na nota", "Tributos"), the `Alert` (info) "Mudar esta regra vale para as próximas notas. As notas já emitidas não mudam." at the top, "Remover regra" in the header, and the buttons "Cancelar" and "Salvar", sending only what changed. Editing already works while Pending 1 is open (the update never sends `taxes`), so this part can be converted first. No draft in page mode; the read-only view does not change.

## Open points

- The shape of `taxes` and the fields of "Tributos" (Pending 1, Q51); until then a rule cannot be created and the form says so (Q96 asks where the notice goes). The module's route is in `backend/openapi.json`, where `taxes` is an open object.
- The profile's name on a rule comes as `profile_name` (Q49 answered).
- Whether the scope can change when the rule has already been used is not in the docs: the module says "a rule used by a note keeps its id, and a note keeps what was issued", so the form lets the scope change.
