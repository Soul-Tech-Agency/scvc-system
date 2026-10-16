# Perfil fiscal dos parceiros

**Route:** `/fiscal/perfis/parceiros` · **Layout:** App · **Users:** the owner and the clerk who prepares the sales for invoicing; read-only for anyone with only `partner_tax_profile:read` · **Permission to open:** owner or `partner_tax_profile:read`; "Mudar perfil" needs `partner_tax_profile:update`, and the profiles to choose from need `tax_profile:read`; finding a partner to look up needs `partner:read` · **Company kinds:** farm and grain merchant

Rules: `backend/crates/fiscal/docs/tax-rules.md` (PartnerTaxProfile, CustomerTaxProfile, Choosing a note's tax rule, Usecases: partner tax profile get / list / update, Routes). Contract: `src/infra/http/partner_tax_profile.rs` (`fiscal_partner_tax_profile_list`, `fiscal_partner_tax_profile_get`, `fiscal_partner_tax_profile_update`). Feature: `docs/product/features/tax-rules.md` (AC-2, AC-4). Patterns: `design-system.md` 6.1, 6.2, 6.4, 6.9 (fiscal), 6.12, 8.

## Purpose

Show the partners whose customer profile somebody **chose**, and let the owner look up and change the profile of any partner. The profile of a partner is **one of two things**, and the page says which:

- **Automático:** the system chooses it from the partner's document and state registration: a CPF with a numeric IE is `Produtor rural`; a CNPJ with a numeric IE is `Empresa contribuinte do ICMS`; no IE, or `ISENTO`, is `Não contribuinte`. A partner in this case has no record here.
- **Definido:** someone chose another profile for that partner (a `Cooperativa`, for example). It stays until it is cleared, which goes back to Automático.

The page lists the **Definidos**: they are the exceptions, and they are what `tax_profile_in_use` protects. To see or change the profile of a partner that is Automático, the person picks the partner at the top of the page. This is how the API is built: the list answers only the partners with a profile set, and the profile of any partner is read one partner at a time (see "What changed to fit the API" and Q77).

The note's `indIEDest` is not affected by the profile: it always comes from the state registration (AC-9 of `tax-rules.md`). The page never says it does.

This page is in the Fiscal group, and not in the partner's form, so that `party` and `fiscal` do not depend on each other and the permission is its own (`partner_tax_profile:*`).

## Layout

```
+------------------------------------------------------------------------------------------+
| Perfil fiscal dos parceiros                                                              |
| 3 parceiros com perfil definido                                                          |
| Perfis | Parceiros                                                   (SectionNav)         |
| Por padrão, o sistema escolhe o perfil de cada parceiro pelo documento e pela inscrição  |
| estadual. Aqui estão os parceiros em que alguém escolheu outro perfil.                   |
|                                                                                          |
| Ver ou mudar o perfil de um parceiro                                                     |
| [ Escolha o parceiro                                                                  v ] |
|                                                                                          |
| [ Perfil: Todos v ]                                                      Limpar filtros  |
| +--------------------------------------------------------------------------------------+ |
| | Parceiro                  Inscrição estadual   Perfil definido    Sem a escolha  [..] | |
| |--------------------------------------------------------------------------------------| |
| | Cooperativa Vale          987654321            Cooperativa        Empresa contribuinte| |
| | 12.345.678/0001-95                             [Definido]         do ICMS             | |
| | Fazenda Três Irmãos       123456789            Cooperativa        Produtor rural      | |
| | 123.456.789-09                                 [Definido]                         [..] | |
| +--------------------------------------------------------------------------------------+ |
| 1–3 de 3                                                                                 |
+------------------------------------------------------------------------------------------+
```

"Sem a escolha" is the profile the system would pick for that partner if nobody had chosen (`derived_profile_name`); it answers "what changes if I clear it". The order is the API's (by the partner's id, which carries no meaning for the reader); the screen requests `per_page=100` and sorts the page by the partner's name, with the pager only past 100 rows. The list is small by nature: it holds exceptions.

Phone (360 px): the picker first, the filter below it. Each partner is a list item: the name, the masked document, "Perfil: Cooperativa [Definido]", "Sem a escolha: Produtor rural", and the actions button at the top right.

## Components

`PageHeader`, `SectionNav` (the same `nav` as `tax-profiles.md`, named "Perfis de cliente"; drawn only with both `tax_profile:read` and `partner_tax_profile:read`), `PartnerCombobox` (6.12, "Ver ou mudar o perfil de um parceiro"), `FilterBar` (`Select`), `DataTable` with `mobileRow` and the pager, `Badge` (6.9, fiscal), `Document`, `DropdownMenu`, `Dialog` (the profile of one partner), `TaxProfileSelect`, `Alert`, `Empty`, `Skeleton`, `Button`, `RequirePermission`.

## The picker

"Ver ou mudar o perfil de um parceiro" is a `PartnerCombobox` (needs `partner:read`; without it, the text "Você não tem permissão para ver os parceiros." replaces it and only the rows of the list can be opened). Choosing a partner opens the dialog below on him, whether he is Definido or Automático, after reading `GET /partner-tax-profiles/{partner_id}`. The picker returns to empty when the dialog closes.

## Filters

| Control | Label | Options | URL | API parameter |
|---|---|---|---|---|
| Perfil | "Perfil: Todos" | Todos; each profile of the company (`TaxProfileSelect`, needs `tax_profile:read`) | `perfil` (the id) | `profile_id` |

The API's list has **no search and no filter by origin** (every row is `set`), so the earlier "Buscar por nome ou documento" and "Origem" are gone; the picker above is the way to a partner by name or document. Changing the filter goes back to page 1; "Limpar filtros" clears it.

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Parceiro | the name as a link to `/parceiros/{partner_id}` (with `partner:read`; plain text otherwise); "Parceiro removido" when `partner_name` is `null` (`party` no longer finds him); below, the masked document in `text-muted-foreground` | left | `partner_id`, `partner_name`, `partner_document` |
| Inscrição estadual | the number as stored, "Isento" for `ISENTO`, or "Sem inscrição" in `text-muted-foreground`. Hidden below 1024 px | left, `tabular-nums` | `state_registration` |
| Perfil definido | the profile's name, with the badge "Definido" (`PencilLine`) below it | left | `profile_name` (`source` is always `set` here) |
| Sem a escolha | the profile the system would pick; "Sem perfil automático" in `text-muted-foreground` when `derived_profile_id` is `null` (the state registration is neither numeric nor ISENTO). Hidden below 768 px | left | `derived_profile_name` |
| (Ações) | `MoreHorizontal` menu | right | — |

The menu button is named "Ações de {parceiro}".

## Row actions

| Item | Visible when | What it does |
|---|---|---|
| Mudar perfil | owner or `partner_tax_profile:update` | opens the dialog below |
| Voltar ao perfil automático | owner or `partner_tax_profile:update` | clears it after a `simple` confirmation: title "Voltar ao perfil automático?", text "O sistema volta a escolher o perfil de {parceiro} pelo documento e pela inscrição estadual. Hoje isso dá {perfil automático}." (or, with no automatic profile: "…Hoje ele ficaria sem perfil, e as notas dele pediriam a correção da inscrição estadual."), buttons "Cancelar" and "Voltar ao automático"; toast "Perfil automático restaurado." and the row leaves the list |
| Abrir parceiro | owner or `partner:read` | goes to `/parceiros/{id}` |
| Ver histórico | owner or `change_record:read` | goes to `/auditoria/alteracoes?entidade=partner_tax_profile&registro={partner_id}` |

## Dialog: Mudar o perfil fiscal

```
+--------------------------------------------------------------+
| Perfil fiscal de João da Silva                          [x]  |
| O perfil decide quais regras fiscais as notas dele usam.     |
|                                                              |
| Perfil                                                       |
| [ Automático (Produtor rural)                            v ] |
|                                                              |
| Automático: o sistema escolhe pelo CPF ou CNPJ e pela        |
| inscrição estadual do parceiro.                              |
|                                                              |
|                       [ Cancelar ] [ Salvar ]                |
+--------------------------------------------------------------+
```

`sm:max-w-md`. Opened from a row, it uses the row's data; opened from the picker, it first reads the partner (a `Skeleton` in the select while it loads). The `Select` lists "Automático ({perfil automático})" first, then the company's profiles by name; a profile removed meanwhile is not offered. With no automatic profile (`derived_profile_id` is `null`), the first option reads "Automático (sem perfil)" and the dialog adds an `Alert` (warning): "A inscrição estadual deste parceiro não é um número nem ISENTO, então o sistema não consegue escolher o perfil dele. Corrija o cadastro do parceiro ou escolha um perfil." with the link "Abrir parceiro" (with `partner:update`).

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Perfil | `TaxProfileSelect` with the first option "Automático" | yes | the current choice: "Automático" or the profile set | "Escolha o perfil." | `profile_id` (the id of a profile, or `null` for "Automático"; the key is always sent) |

Without `tax_profile:read` the select is replaced by the text "Você não tem permissão para ver os perfis de cliente." and "Salvar" stays disabled; "Voltar ao perfil automático" still works.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the list | loads the partners with a profile set (the list takes `page`, `per_page`, and `profile_id` only) | `GET /partner-tax-profiles?page=1&per_page=100&profile_id=` (`fiscal_partner_tax_profile_list`; a 502 `gateway_error` means `party` could not be read: the list's error state) |
| Pick a partner | reads his profile, set or automatic, and opens the dialog | `GET /partner-tax-profiles/{partner_id}` (`fiscal_partner_tax_profile_get`; `profile_id` and `profile_name` are `null` for a derived one with no profile) |
| Salvar (the dialog) | on 200 it closes, toast "Alterações salvas.", the list is read again | `PATCH /partner-tax-profiles/{partner_id}` `{ profile_id }` (`fiscal_partner_tax_profile_update`; the answer is the partner's profile after the change) |
| Voltar ao perfil automático | the confirmation above | `PATCH /partner-tax-profiles/{partner_id}` `{ profile_id: null }` |

## What the response carries

As built: `partner_id`, `partner_name`, `partner_document`, `state_registration` (the last three `null` when `party` no longer finds the partner), `profile_id`, `profile_name`, `source` (`set` or `derived`), `derived_profile_id`, `derived_profile_name` (Q49 answered). A partner's page in `party` is not changed.

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header; 4 skeleton rows (3 list items on a phone) |
| Empty, nothing defined | `Empty` with `UserRoundCog`, title "Nenhum parceiro com perfil definido", text "O sistema escolhe o perfil de cada parceiro pelo documento e pela inscrição estadual. Se um parceiro precisa de outro perfil, como uma cooperativa, escolha o parceiro acima e defina o perfil dele." (the picker stays above it) |
| Empty, filtered | `Empty` with `SearchX`, title "Nada encontrado", text "Nenhum parceiro tem este perfil definido.", button "Limpar filtros" |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| 404 `not_found` (the partner or the profile was removed meanwhile) | `Alert` destructive inside the dialog with the API's message; the list reloads |
| 409 `conflict` (the profile was removed at the same time) | `Alert` destructive inside the dialog with the API's message and "Atualizar", which reads the profiles again |
| 502 `gateway_error` (`party` could not be read) | toast with the API's message; the dialog stays open |
| Saving | "Salvando…" on the button, the select disabled |
| Success | the toasts above |

## Responsive

360 px as above; the dialog is full width with a stacked footer, the select opens as a bottom `Sheet`, and the picker opens as one too (6.12).

## Accessibility

- Table `caption` "Parceiros com perfil fiscal definido"; "Definido" is a word with an icon; the row's link is named after the partner.
- The dialog's focus starts on the select and returns to the actions button (or to the picker, when it came from there); the dialog's help text is tied to the select with `aria-describedby`.
- A changed row is announced politely ("Perfil de João da Silva: Cooperativa."), and so is a row that leaves the list ("Perfil de João da Silva: automático.").

## Acceptance criteria covered

From `docs/product/features/tax-rules.md`:

| AC | Where |
|---|---|
| AC-2 (a profile `Cooperativa` set on a partner is used for his notes) | "Mudar perfil", the picker, and the badge "Definido" |
| AC-4 (a CPF with a numeric IE is `Produtor rural`; a CNPJ with a numeric IE, `Empresa contribuinte do ICMS`; `ISENTO` or none, `Não contribuinte`) | the dialog's "Automático ({perfil})" beside the state registration that explains it, and the column "Sem a escolha" |

## What changed to fit the API

The earlier version of this page listed **every** partner, with a search by name or document and a filter by origin. The API's list holds only the partners with a profile set (ordered by partner id) and filters by profile only; the profile of any other partner is read one partner at a time. So the page became the list of the exceptions plus a picker to reach any partner. The question of whether the API should offer all the partners with their effective profile is Q77 in `design-system.md`, 14.2.

## Open points

- The list of every partner with his effective profile (Q77). Until the API offers it, the clerk finds a partner with the picker.
- The partner's own page (`/parceiros/{id}`) does not show the fiscal profile: `party` does not know `fiscal`. A link from it to this page can be added by `party` with the permission `partner_tax_profile:read`, and is not specified here.
