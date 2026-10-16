# Perfis fiscais de cliente

**Route:** `/fiscal/perfis` · **Layout:** App · **Users:** the owner (adds a kind of customer the system does not have), the clerk who issues notes (reads); read-only for anyone with only `tax_profile:read` · **Permission to open:** owner or `tax_profile:read`; the actions need `tax_profile:create`, `tax_profile:update`, and `tax_profile:delete` · **Company kinds:** farm and grain merchant

Rules: `backend/crates/fiscal/docs/tax-rules.md` (CustomerTaxProfile, Choosing a note's tax rule, Usecases: tax profile register / get / list / update / remove, Routes, Errors). Contract: `src/infra/http/tax_profile.rs` (`fiscal_tax_profile_*`). Feature: `docs/product/features/tax-rules.md` (AC-1, AC-2, AC-3, AC-4). Patterns: `design-system.md` 6.1, 6.4, 6.5, 6.6, 6.9 (fiscal), 8. Same shape as `screens/finance/categories.md`.

## Purpose

A **perfil fiscal de cliente** is a kind of customer for taxes: `Produtor rural`, `Empresa contribuinte do ICMS`, `Não contribuinte`, and any other the company needs (`Cooperativa`, for example). The tax rules (`tax-rules.md`) are written per profile. A new kind is a new record, never a change in the system.

The company starts with the three profiles the system uses to choose a customer's profile by itself. They can be renamed and not removed. A profile the company adds reaches a partner only when someone sets it on that partner (`partner-tax-profiles.md`).

The page also says **how each profile is chosen**, because that is what the clerk wonders when a note comes out with an unexpected rule.

The sibling page `partner-tax-profiles.md` shows each partner's profile. A `SectionNav` ("Perfis" | "Parceiros") sits under the title when the member may open both (`tax_profile:read` and `partner_tax_profile:read`); the `nav` is named "Perfis de cliente" for a screen reader, since the two links alone do not say what they are about. The same `nav` is on `partner-tax-profiles.md`.

## Layout

```
+------------------------------------------------------------------------------+
| Perfis fiscais de cliente                              [ + Novo perfil ]     |
| 4 perfis                                                                     |
| Perfis | Parceiros                                        (SectionNav)       |
| O tipo de cliente decide qual regra fiscal a nota usa. Para um cliente com   |
| tributação especial, crie um perfil e escolha-o no parceiro.                 |
|                                                                              |
| +--------------------------------------------------------------------------+ |
| | Nome                         Como é escolhido                       [..]| |
| |--------------------------------------------------------------------------| |
| | Cooperativa                  Só nos parceiros em que você escolher       | |
| |                              este perfil.                            [..]| |
| | Empresa contribuinte do ICMS CNPJ com inscrição estadual numérica        | |
| | [Do sistema]                                                         [..]| |
| | Não contribuinte             Sem inscrição estadual, ou ISENTO.          | |
| | [Do sistema]                                                         [..]| |
| | Produtor rural               CPF com inscrição estadual numérica         | |
| | [Do sistema]                                                         [..]| |
| +--------------------------------------------------------------------------+ |
| Ver as regras fiscais                                                        |
+------------------------------------------------------------------------------+
```

The order is the API's (`name, id`). The list is small: `per_page=100`, with the pager only past 100. The "Como é escolhido" column is text the screen writes from `system_key`, using the module's derivation:

| `system_key` | Text |
|---|---|
| `rural_producer` | "CPF com inscrição estadual numérica." |
| `taxpayer` | "CNPJ com inscrição estadual numérica." |
| `non_taxpayer` | "Sem inscrição estadual, ou ISENTO." |
| none | "Só nos parceiros em que você escolher este perfil." |

A partner with a profile set on him always uses it, whatever his data say; the page for that is `partner-tax-profiles.md`.

Phone (360 px): list rows: the name, the badge "Do sistema" beside it, and the "Como é escolhido" sentence below; the actions button at the top right.

## Components

`PageHeader`, `SectionNav`, `DataTable` with `mobileRow`, `Badge` (6.9, "Do sistema"), `DropdownMenu`, `Dialog` (create and rename), `ConfirmDialog` (`simple`), `Alert`, `Empty`, `Skeleton`, `Button`, `RequirePermission`.

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Nome | the name; plain text (the row has no page: renaming is a dialog); the badge "Do sistema" beside it for a profile with a `system_key` | left | `name`, `system_key` |
| Como é escolhido | the text of the table above, in `text-muted-foreground` | left | `system_key` |
| (Ações) | `MoreHorizontal` menu | right | — |

## Row actions

The menu button is named "Ações do perfil {nome}".

| Item | Visible when | What it does |
|---|---|---|
| Renomear | owner or `tax_profile:update` | opens the dialog below |
| Ver regras deste perfil | owner or `tax_rule:read` | goes to `/fiscal/regras?perfil={id}` |
| Ver parceiros com este perfil | owner or `partner_tax_profile:read` | goes to `/fiscal/perfis/parceiros?perfil={id}`, which lists the partners in whom this profile was chosen (the ones that block its removal); the partners that get it automatically are not listed there |
| Ver histórico | owner or `change_record:read` | goes to `/auditoria/alteracoes?entidade=tax_profile&registro={id}` |
| Remover | owner or `tax_profile:delete`; after a `Separator`, `text-destructive`. Disabled with the second line "Usado pelo sistema." for a profile with a `system_key` | the confirmation below |

**Remover confirmation (`simple`):** title "Remover o perfil {nome}?"; text "Ele sai da lista de perfis. Só é possível se nenhuma regra fiscal nem parceiro o usa. Esta ação não pode ser desfeita."; buttons "Cancelar" and "Remover". Pending "Removendo…". Success: toast "Perfil removido." and the list reloads. If the API refuses with `tax_profile_in_use` (AC-3), its message shows in an `Alert` inside the dialog with the line "Mude as regras e os parceiros que o usam e tente de novo." and the links "Ver regras deste perfil" and "Ver parceiros com este perfil" (those the member may open). With `system_tax_profile` the message shows alone.

## Dialog: Novo perfil, Renomear perfil

```
+--------------------------------------------------------------+
| Novo perfil fiscal                                      [x]  |
| Um tipo de cliente com tributação própria, como uma          |
| cooperativa.                                                 |
|                                                              |
| Nome                                                         |
| [____________________________________________]              |
|                                                              |
|                         [ Cancelar ] [ Cadastrar perfil ]    |
+--------------------------------------------------------------+
```

When renaming, the title is "Renomear o perfil {nome}", the button "Salvar", and, for a profile of the system, an `Alert` info: "Este perfil é escolhido pelo sistema pelos dados do parceiro. Você pode mudar o nome, mas não removê-lo."

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Nome | `Input`, text, autofocus, max 200 characters (the API's limit) | yes | empty; the current name when renaming | "Informe o nome do perfil." · when it is taken (`tax_profile_name_in_use`, 409, no `field`): "Já existe um perfil fiscal com este nome nesta companhia." | `name` |

`sm:max-w-md`. Esc and the close button close it with no question. Only the name changes after the profile exists (the module's rule).

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the list | loads the profiles (created with the three of the system the first time they are read; ordered by name, then id; the list takes only `page` and `per_page`) | `GET /tax-profiles?page=1&per_page=100` (`fiscal_tax_profile_list`) |
| Novo perfil (`tax_profile:create`) | opens the dialog; on 201 it closes, toast "Perfil cadastrado.", the list reloads | `POST /tax-profiles` `{ name }` (`fiscal_tax_profile_register`) |
| Renomear | opens the dialog; on 200 it closes, toast "Alterações salvas." | `PATCH /tax-profiles/{id}` `{ name }`; any other field is a 400 (`fiscal_tax_profile_update`) |
| Remover | the confirmation above | `DELETE /tax-profiles/{id}` (`fiscal_tax_profile_remove`; 422 `system_tax_profile` or `tax_profile_in_use`) |

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header; 4 skeleton rows (3 list items on a phone) |
| Loaded | as in the layout |
| Empty | never: the three profiles of the system exist from the first read |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| 409 `tax_profile_name_in_use` | under "Nome": the API's message, with the focus on the field. The generic 409 `conflict` (two registrations at the same time) is a toast and the person tries again |
| Saving, removing | "Salvando…", "Cadastrando…", "Removendo…" on the buttons; the dialogs do not close until the API answers |
| Success | the toasts above |

## Responsive

360 px as above; the primary button goes under the title, full width. The dialogs are full width with a stacked footer (6.4).

## Accessibility

- Table `caption` "Lista de perfis fiscais de cliente"; "Do sistema" is a word in a badge with an icon.
- The dialog's focus starts on "Nome" and returns to the button or menu item that opened it; the rename of a system profile keeps its explanation as visible text.
- Focus after a removal goes to the page heading.

## Acceptance criteria covered

From `docs/product/features/tax-rules.md`:

| AC | Where |
|---|---|
| AC-1 (the three profiles exist from the first read, can be renamed and not removed: `system_tax_profile`) | the list shows them with "Do sistema"; "Remover" is disabled for them with its reason |
| AC-2 (a profile `Cooperativa` added by the owner and set on a partner is used in that partner's notes) | "Novo perfil" here; the choice on the partner is in `partner-tax-profiles.md` |
| AC-3 (a profile used by a rule or a partner is not removed: `tax_profile_in_use`) | the removal's `Alert` and its links |
| AC-4 (the derived profile by document and state registration) | the "Como é escolhido" column |

## Open points

- Whether the list can say how many rules and partners use each profile (it would help before a removal) is not in the module's docs; the page does not show a count.
