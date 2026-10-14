# Cadastrar ou editar regra fiscal

**Route:** `/fiscal/regras/nova` (with `operacao`, `perfil`, and `destino` to start from a cell of the grid) and `/fiscal/regras/{id}` · **Layout:** App · **Users:** the owner, with the accountant at his side · **Permission to open:** owner or `tax_rule:create` (new) and `tax_rule:update` (edit); with only `tax_rule:read` the same page is read-only; the profile field needs `tax_profile:read` · **Company kinds:** farm and grain merchant

Rules: `backend/crates/fiscal/CLAUDE.md` (TaxRule, CustomerTaxProfile, Choosing a note's tax rule, Usecases: tax rule register / update / get; Pending 1). Feature: `docs/product/features/tax-rules.md` (AC-5 to AC-8). Patterns: `design-system.md` 3.5 (Form), 6.3, 6.5, 6.12 (fiscal pickers), 7.11, 9.

## Purpose

Register what the accountant says for one kind of operation, for one kind of customer, in or out of the state: the natureza da operação, the CFOP, the taxes, and the legal text the note must carry. A rule is identified by its **scope**: the operation, the customer profile, the destination, and, optionally, an NCM. There is one rule per scope.

The form is short on purpose: the scope first, then what the accountant dictates. It suggests no value. The sections that depend on the accountant's data are marked on the page.

**Blocked by Pending 1:** the section "Tributos" (ICMS, PIS, COFINS, IBS and CBS) cannot be specified field by field yet: the module says its shape is set with the accountant during the homologation tests. This spec places the section and its order and leaves the fields to be specified then; the form is not released to users until it exists, and a rule with empty taxes must never be saved (Q51).

## Layout

```
+------------------------------------------------------------------+
| Regras fiscais / Nova regra                                      |
| Nova regra fiscal                                                |
|                                                                  |
| (i) Preencha com os dados do seu contador. O sistema não sugere  |
|     códigos nem alíquotas.                                       |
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
| (to be specified with the accountant: Pending 1)                 |
|   ICMS (com diferimento) · PIS · COFINS · IBS e CBS              |
|                                                                  |
|                       [ Cancelar ] [ Cadastrar regra ]           |
+------------------------------------------------------------------+
```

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
| Nome da regra | text | yes | filled by the scope while the person has not typed in it: "{Operação} a {tipo de cliente em minúsculas} {dentro do estado / fora do estado}", with "de {NCM}" before "a" when there is an NCM ("Venda a produtor rural dentro do estado") | "Informe o nome da regra." · when taken: "Já existe uma regra com este nome." | `name` |
| Natureza da operação | text | yes | empty | "Informe a natureza da operação." | `nature` |
| CFOP | text, `inputMode="numeric"`, 4 digits, `max-w-32` | yes | empty | "Informe o CFOP com 4 números." | `cfop` |
| Texto legal da nota (opcional) | `Textarea`, 3 rows | no | empty | — | `additional_info` |
| Tributos | `TaxRuleTaxesFields`: one `FieldSet` each for ICMS (with the deferral), PIS, COFINS, and IBS and CBS (with their classification); the CST or CSOSN, the rates | as the accountant says | — | to be specified | `taxes` (JSON; its shape is Pending 1) |

- **Starting from a cell** of the grid fills the operation, the profile, and the destination, and takes focus to "Natureza da operação"; the scope shows as `LabeledValue` text with "Trocar" so a click on the wrong cell is easy to correct.
- **The name** follows the scope until the person edits it; after that it stays. It is only a label for lists and for the `Alert` of a conflict.
- **The CFOP and the natureza** are the accountant's: the fields have no placeholder with a number and no list of codes.
- **"Tributos"** is a section of the form, one component, so that when the shape is known only that component is specified and built. It starts open and shows its own helper: "Preencha com os dados do seu contador."

## One rule per scope (AC-8)

A second rule for the same operation, profile, destination, and NCM is a conflict (409). The screen finds the rule that already holds the scope in the list it loaded and says so under the form's top: an `Alert` (destructive) "Já existe uma regra para {tipo de cliente}, {destino}{ e o NCM …}: {nome da regra}." with the link "Abrir a regra". When it is not in the list, the API's message alone shows ("Este registro já existe ou foi alterado por outra pessoa. Atualize e tente novamente.") with "Atualizar". The same 409 can come from the name; the API's message decides which one it was, and a specific code goes under "Nome da regra".

## Actions

Routes follow the API's standard and are assumed until `openapi.json` has them.

| Action | What it does | Call |
|---|---|---|
| Cadastrar regra (submit; Enter outside the text areas) | on 201: toast "Regra cadastrada.", back to `/fiscal/regras` | `POST /tax-rules` (fiscal, tax rule register) |
| Salvar (edit) | sends only what changed; toast "Alterações salvas."; back to the grid | `PATCH /tax-rules/{id}` (fiscal, tax rule update) |
| Remover regra (edit) | the confirmation of `tax-rules.md`; success: toast "Regra removida." and back to the grid | `DELETE /tax-rules/{id}` |
| Trocar (the scope from a cell) | turns the text back into the fields | none |
| Cancelar | back to the grid; a dirty form asks "Descartar as alterações?" (6.3) | none |

## States and texts

| State | What the user sees |
|---|---|
| Loading (edit) | the real title area, then skeleton blocks |
| Submitting | "Cadastrando…" or "Salvando…" on the button; the form disabled |
| 422 `invalid` | the API's message under the field in `field`; a field not in the form goes to an `Alert` at the top |
| 409 | as in "One rule per scope" |
| 404 `not_found` (the profile was removed meanwhile) | under "Tipo de cliente": the API's message; the picker is refreshed |
| Not found (edit) | `Not found` state (6.7): "Voltar para regras fiscais" |
| Read-only (without `tax_rule:update`) | the fields as `LabeledValue`s and the `Alert` info "Você pode ver estes dados, mas não pode alterá-los." |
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

## Open points

- The shape of `taxes` and the fields of "Tributos" (Pending 1, Q51); until then the form is not released.
- The profile's name on a rule and the embedded names (Q49).
- Whether the scope can change when the rule has already been used is not in the docs: the module says "a rule used by a note keeps its id, and a note keeps what was issued", so the form lets the scope change.
