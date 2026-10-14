# Perfil fiscal dos parceiros

**Route:** `/fiscal/perfis/parceiros` · **Layout:** App · **Users:** the owner and the clerk who prepares the sales for invoicing; read-only for anyone with only `partner_tax_profile:read` · **Permission to open:** owner or `partner_tax_profile:read`; "Mudar perfil" needs `partner_tax_profile:update`, and the profiles to choose from need `tax_profile:read` · **Company kinds:** farm and grain merchant

Rules: `backend/crates/fiscal/CLAUDE.md` (PartnerTaxProfile, CustomerTaxProfile, Choosing a note's tax rule, Usecases: partner tax profile get / list / update). Feature: `docs/product/features/tax-rules.md` (AC-2, AC-4). Patterns: `design-system.md` 6.1, 6.2, 6.4, 6.9 (fiscal), 8.

## Purpose

Show, for each partner, the customer profile his notes will use, and let the owner change it when the profile the system derived is wrong (or when the partner is, say, a cooperativa).

The profile of a partner is **one of two things**, and the page says which:

- **Automático:** the system chooses it from the partner's document and state registration: a CPF with a numeric IE is `Produtor rural`; a CNPJ with a numeric IE is `Empresa contribuinte do ICMS`; no IE, or `ISENTO`, is `Não contribuinte`.
- **Definido:** someone chose another profile for that partner. It stays until it is cleared, which goes back to Automático.

The note's `indIEDest` is not affected by the profile: it always comes from the state registration (AC-9 of `tax-rules.md`). The page never says it does.

This page is in the Fiscal group, and not in the partner's form, so that `party` and `fiscal` do not depend on each other and the permission is its own (`partner_tax_profile:*`).

## Layout

```
+------------------------------------------------------------------------------------------+
| Perfil fiscal dos parceiros                                                              |
| 134 parceiros                                                                            |
| Perfis | Parceiros                                                   (SectionNav)         |
| O perfil decide quais regras fiscais as notas de cada parceiro usam.                     |
|                                                                                          |
| [ (lupa) Buscar por nome ou documento (x) ] [ Perfil: Todos v ] [ Origem: Todas v ]      |
| +--------------------------------------------------------------------------------------+ |
| | Parceiro                  Inscrição estadual   Perfil fiscal                    [..] | |
| |--------------------------------------------------------------------------------------| |
| | João da Silva             123456789            Produtor rural                        | |
| | 123.456.789-09                                 [Automático]                      [..] | |
| | Cooperativa Vale          987654321            Cooperativa                           | |
| | 12.345.678/0001-95                             [Definido]                        [..] | |
| | Transportes Alfa          Sem inscrição        Não contribuinte                      | |
| | 98.765.432/0001-10                             [Automático]                      [..] | |
| +--------------------------------------------------------------------------------------+ |
| 1–20 de 134      Linhas por página [20 v]               < Anterior 1 2 3 Próxima >       |
+------------------------------------------------------------------------------------------+
```

Phone (360 px): the search and the "Filtros" sheet (two filters, so they stay inline: Perfil and Origem stacked). Each partner is a list item: the name, the masked document, the profile, the badge, and the actions button at the top right.

## Components

`PageHeader`, `SectionNav`, `FilterBar` (`SearchInput`, `Select`), `DataTable` with `mobileRow` and the pager, `Badge` (6.9, fiscal), `Document`, `DropdownMenu`, `Dialog` (change the profile), `TaxProfileSelect`, `Alert`, `Empty`, `Skeleton`, `Button`, `RequirePermission`.

## Filters

| Control | Label | Options | URL | API parameter |
|---|---|---|---|---|
| Busca | `SearchInput`, label hidden "Buscar parceiro", placeholder "Buscar por nome ou documento" | the standard search of 6.2 | `busca` | `search` (assumed, Q50) |
| Perfil | "Perfil: Todos" | Todos; each profile of the company | `perfil` (the id) | `profile_id` (assumed) |
| Origem | "Origem: Todas" | Todas; Automático (`derived`); Definido (`set`) | `origem` | `source` (assumed) |

The default view is every partner, ordered by the API.

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Parceiro | the name as a link to `/parceiros/{id}` (with `partner:read`; plain text otherwise); below, the masked document in `text-muted-foreground` | left | `partner.name`, `partner.document` |
| Inscrição estadual | the number as stored, "Isento" for `ISENTO`, or "Sem inscrição" in `text-muted-foreground`. Hidden below 1024 px | left, `tabular-nums` | `partner.state_registration` |
| Perfil fiscal | the profile's name; below it, the badge "Automático" (`Wand2`) or "Definido" (`PencilLine`) | left | `profile.name`, `source` |
| (Ações) | `MoreHorizontal` menu | right | — |

The menu button is named "Ações de {parceiro}".

## Row actions

| Item | Visible when | What it does |
|---|---|---|
| Mudar perfil | owner or `partner_tax_profile:update` | opens the dialog below |
| Voltar ao perfil automático | the profile is Definido, owner or `partner_tax_profile:update` | clears it after a `simple` confirmation: title "Voltar ao perfil automático?", text "O sistema volta a escolher o perfil de {parceiro} pelo documento e pela inscrição estadual. Hoje isso dá {perfil derivado}.", buttons "Cancelar" and "Voltar ao automático"; toast "Perfil automático restaurado." |
| Abrir parceiro | owner or `partner:read` | goes to `/parceiros/{id}` |
| Ver histórico | owner or `change_record:read` | goes to `/auditoria/alteracoes?entidade=partner_tax_profile&registro={id}` |

The profile the system would derive is shown in the confirmation and in the dialog only if the response carries it (`derived_profile`, Q49); otherwise the sentence omits the "Hoje isso dá …".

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

`sm:max-w-md`. The `Select` lists "Automático ({perfil derivado})" first, then the company's profiles by name; a profile removed meanwhile is not offered.

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Perfil | `TaxProfileSelect` with the first option "Automático" | yes | the current choice: "Automático" or the profile set | "Escolha o perfil." | `profile_id` (the id of a profile, or `null` for "Automático") |

Without `tax_profile:read` the select is replaced by the text "Você não tem permissão para ver os perfis de cliente." and "Salvar" stays disabled; "Voltar ao perfil automático" still works.

## Actions

Routes follow the API's standard and are assumed until `openapi.json` has them (Q50).

| Action | What it does | Call |
|---|---|---|
| Open the list | loads each partner with his profile, the set one or the derived one, marked as such | `GET /partner-tax-profiles?page=1&per_page=20&search=&profile_id=&source=` (fiscal, partner tax profile list) |
| Salvar (the dialog) | on 200 it closes, toast "Alterações salvas.", the row updates | `PATCH /partner-tax-profiles/{partner_id}` `{ profile_id }` (fiscal, partner tax profile update) |
| Voltar ao perfil automático | the confirmation above | `PATCH /partner-tax-profiles/{partner_id}` `{ profile_id: null }` |

## What the response must carry

Designed with the recommended option of Q49.

| Part | Needed |
|---|---|
| Item | `partner: { id, name, document, state_registration }`, `profile: { id, name, system_key }`, `source` (`set` or `derived`), `derived_profile: { id, name }` (the profile the system would choose) |

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header; 8 skeleton rows (5 list items on a phone) |
| Empty, nothing yet | `Empty` with `Handshake`, title "Nenhum parceiro cadastrado", text "Os parceiros aparecem aqui com o perfil fiscal que as notas deles vão usar.", and, with `partner:create`, the button "Cadastrar parceiro" |
| Empty, filtered | `Empty` with `SearchX`, title "Nada encontrado", text "Nenhum parceiro corresponde à busca ou aos filtros.", button "Limpar filtros" |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| 404 `not_found` (a partner or a profile removed meanwhile) | `Alert` destructive inside the dialog with the API's message; the list reloads |
| Saving | "Salvando…" on the button, the select disabled |
| Success | the toasts above |

## Responsive

360 px as above; the dialog is full width with a stacked footer, the select opens as a bottom `Sheet`.

## Accessibility

- Table `caption` "Perfil fiscal dos parceiros"; "Automático" and "Definido" are words with icons; the row's link is named after the partner.
- The dialog's focus starts on the select and returns to the actions button; the dialog's help text is tied to the select with `aria-describedby`.
- A changed row is announced politely ("Perfil de João da Silva: Cooperativa.").

## Acceptance criteria covered

From `docs/product/features/tax-rules.md`:

| AC | Where |
|---|---|
| AC-2 (a profile `Cooperativa` set on a partner is used for his notes) | "Mudar perfil" and the badge "Definido" |
| AC-4 (a CPF with a numeric IE is `Produtor rural`; a CNPJ with a numeric IE, `Empresa contribuinte do ICMS`; `ISENTO` or none, `Não contribuinte`) | the column "Automático" shows the derived profile beside the state registration that explains it |

## Open points

- The list's parameters (`search`, `profile_id`, `source`) and the fields the list embeds are assumed (Q49, Q50).
- The partner's own page (`/parceiros/{id}`) does not show the fiscal profile: `party` does not know `fiscal`. A link from it to this page can be added by `party` with the permission `partner_tax_profile:read`, and is not specified here.
