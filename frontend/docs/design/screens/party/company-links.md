# Vínculos entre companhias (fazenda ↔ cerealista)

**Route:** a section of `/companhia` (`company-settings.md`), placed after "Dados" and before "Sua participação"; no new route and no sidebar entry · **Layout:** App · **Users:** the owner of a cerealista who is also a member of the farm stored there (creates); the owner of either side (removes); every member (reads) · **Permission to open:** any member of the active company (the list is open to every member, with a user; an integration key gets 403 and never reaches this page) · **Company kinds:** farm and grain merchant

Rules: `backend/crates/party/docs/company-links.md`, `docs/adr/0002-company-links.md` (API slice 1), `docs/product/features/farm-balance-at-grain-merchant.md` (slice 1, AC-1 to AC-8). Patterns: `design-system.md` 6.1, 6.4, 6.5, 6.6, 6.8, 6.12, 8, 9.

## Purpose

Join a farm to its own record (cadastro) as a producer in the cerealista where it stores grain, so that the farm reads there its own grain: the balance in "Posição da safra", the inbound tickets in the colheita, and what left, in "Saídas na cerealista" (`farm-exits.md`). It is set once and rarely touched, so it lives in "Dados da companhia" with the company's other settings, not in the menu.

- **On a cerealista:** the section lists the farms linked to it, with the partner record each one points to, and the owner links a new farm.
- **On a farm:** the section lists the cerealistas the farm is linked to, **by name only** (AC-8): nothing of the cerealista's data. The farm's owner may remove a link but never creates one (the cerealista owns the data that crosses).

## Layout

On a cerealista, desktop, owner:

```
| Fazendas vinculadas                               [ Vincular fazenda ] |
| A fazenda vinculada vê o próprio grão nesta cerealista: o saldo, os    |
| tickets de entrada e as saídas (dia, produto, peso e número do         |
| ticket).                                                               |
| Nada de outro produtor, nem comprador ou preço.                        |
| Só vê quem também tem acesso a esta cerealista, e esse acesso mostra   |
| os dados de todos os produtores daqui.                                 |
| Quando a fazenda escolhe um ticket numa colheita, o número, o dia e os |
| pesos ficam lá, para quem vê as colheitas dela.                        |
| +--------------------------------------------------------------------+ |
| | Fazenda             Cadastro na cerealista    Desde        [..]    | |
| | Fazenda Boa Vista   Fazenda Boa Vista         27/10/2026   [Desfazer]| |
| | Sítio Santa Rita    Sítio Santa Rita [Cadastro removido] 02/11/2026 [Desfazer]| |
| +--------------------------------------------------------------------+ |
```

On a farm, desktop, owner:

```
| Cerealistas vinculadas                                                 |
| Esta fazenda vê o próprio grão nestas cerealistas: o saldo, os tickets |
| de entrada e as saídas.                                                |
| Só vê quem também tem acesso à cerealista. O ticket já escolhido numa  |
| colheita aparece para quem vê as colheitas, mesmo sem esse acesso.     |
| Quem cria o vínculo é o dono da cerealista. Ele precisa ser membro     |
| desta fazenda, mesmo sem nenhuma permissão.                            |
| +--------------------------------------------------------------------+ |
| | Cerealista             Desde        [..]                           | |
| | Cerealista Central     27/10/2026   [Desfazer]                     | |
| +--------------------------------------------------------------------+ |
```

The dialog "Vincular fazenda" (cerealista owner):

```
+--------------------------------------------------------------+
| Vincular fazenda                                             |
| Escolha uma fazenda da qual você é membro e o cadastro dela  |
| nesta cerealista.                                            |
| A fazenda vinculada vê o próprio grão nesta cerealista: o    |
| saldo, os tickets de entrada e as saídas (dia, produto, peso |
| e número do ticket). Nada de outro produtor, nem comprador   |
| ou preço. Quando a fazenda escolhe um ticket numa colheita,  |
| o número, o dia e os pesos ficam lá, para quem vê as         |
| colheitas dela.                                              |
|                                                              |
| Fazenda                                                      |
| [ Fazenda Boa Vista · CPF 529.982.247-25        v ]          |
| Cadastro da fazenda nesta cerealista                         |
| [ Fazenda Boa Vista · CPF 529.982.247-25        v ]          |
| Precisa ter o mesmo CPF ou CNPJ da fazenda.                  |
|                                                              |
|                         [ Cancelar ] [ Vincular fazenda ]    |
+--------------------------------------------------------------+
```

The lines under the heading say everything that crosses to the farm: whatever makes another data cross changes them, the window that creates the link (the same sentences, but the one about the access), the empty list, and the confirmation of "Desfazer", in the same delivery. On the cerealista the third line says what the access of the farm's people opens there, so that nobody gives it only for the farm to see its own grain, and the last one what the farm keeps of a ticket picked in a colheita, for its members without that access too. On the farm the second line says the same exception, and the last one what the cerealista's owner needs before creating the link: to be a member of the farm.

The section is a `section` with an `h2` and a `Separator` above it, as the other sections of `/companhia`. The table follows 6.1 (dense, no filters: a company has a handful of links). From 640 px down, each row becomes a block: the name in bold, then "Cadastro: {nome}" (cerealista side), then "Desde {data}", and the button "Desfazer vínculo" full width below.

## Components

`Table`, `Badge` (6.9, `warning` with `TriangleAlert` for "Cadastro removido"), `Button`, `Dialog` with `FieldGroup`, `Field`, `Select` (the farm), `PartnerCombobox` (6.12, the partner record), `Alert`, `ConfirmDialog` (`simple`), `Empty`, `Skeleton`, `DateTime` (date only), `RequirePermission`.

## Content

### On a cerealista ("Fazendas vinculadas")

| Column | Content | API field |
|---|---|---|
| Fazenda | the farm's name (plain text: the cerealista member may not be a member of the farm) | `farm.name` |
| Cadastro na cerealista | the partner's name as a link to `/parceiros/{id}` (with `partner:read`); when `partner_removed`, the name in `text-muted-foreground` plus the badge "Cadastro removido" and, in the row's second line, "O cadastro da fazenda na cerealista foi removido." (AC-7). **The column is not drawn** for a member without `partner:read` (the API answers `partner: null` to them; never shown as "—", which would read as "none") | `partner`, `partner_removed` |
| Desde | the date of `created_at` in Brasília time, `dd/mm/aaaa`, right-aligned, `tabular-nums` | `created_at` |
| (Ações) | "Desfazer" (`outline`, `sm`), owner only; accessible name "Desfazer o vínculo com {fazenda}" | — |

### On a farm ("Cerealistas vinculadas")

| Column | Content | API field |
|---|---|---|
| Cerealista | the cerealista's name, plain text; when `partner_removed`, the badge "Cadastro removido" and the second line "O cadastro da fazenda na cerealista foi removido." | `grain_merchant.name`, `partner_removed` |
| Desde | as above | `created_at` |
| (Ações) | "Desfazer" (`outline`, `sm`), owner only; accessible name "Desfazer o vínculo com {cerealista}" | — |

`partner` is always `null` on the farm side (AC-8): the farm never shows which record was chosen.

The side of the active company decides the columns: the active company's `id` equals `grain_merchant.id` → cerealista view; equals `farm.id` → farm view (the same as the company's `kind`).

## Fields (dialog "Vincular fazenda")

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Fazenda | `Select` of the user's companies of kind `farm`, not removed, from `GET /companies` (the switcher's list): "{nome} · {CPF\|CNPJ formatted}". A farm already linked to this cerealista is listed disabled with the second line "Já vinculada". | yes | the only farm not yet linked, when there is exactly one; else empty | "Escolha a fazenda." · 409 `company_link_exists` under the field: "Esta fazenda já está vinculada a esta cerealista." · 403 `forbidden` (no longer a member of the farm): `Alert` in the dialog, below | `farm_company_id` |
| Cadastro da fazenda nesta cerealista | `PartnerCombobox` (6.12) of the active company. **Choosing a farm searches by its document** (`GET /partners?search={document digits}`) and, when exactly one partner matches, picks it; with several, opens the list with them; with none, the field stays empty with the helper below. The person can still search by name. Helper: "Precisa ter o mesmo CPF ou CNPJ da fazenda." Disabled until a farm is chosen ("Escolha a fazenda primeiro."). | yes | the only partner whose document matches | "Escolha o cadastro da fazenda." · 422 `link_partner_not_company` under the field: "O cadastro escolhido na cerealista não tem o documento da fazenda." · 404 `not_found` (removed meanwhile): "Este cadastro não existe mais. Escolha outro." | `partner_id` |

No match for the farm's document: the helper becomes "Nenhum cadastro desta cerealista tem o CPF ou CNPJ {documento}. Cadastre a fazenda como parceiro antes." with the link "Cadastrar parceiro" (`/parceiros/novo`, opens in the same tab; owner has `partner:create`). The dialog does not create partners itself.

## Actions

| Action | Who | What it does | Call |
|---|---|---|---|
| Open the section | any member | lists the links of the active company, both sides | `GET /company-links?page=1&per_page=100` (`party_company_link_list`); a company has few links, so one page; when `meta.total` is above 100, the table pages with 6.1's pagination |
| Vincular fazenda | cerealista, `membership.role = owner` | opens the dialog; on open reads the user's companies | `GET /companies` (already cached by the switcher) |
| Vincular fazenda (submit) | as above | on 201: dialog closes, toast "Fazenda vinculada.", the list is read again, focus on the new row's farm name | `POST /company-links` `{ farm_company_id, partner_id }` (`party_company_link_register`) |
| Desfazer | owner of the active company (either side) | opens the confirmation below | — |
| Desfazer vínculo (confirm) | as above | on 200: toast "Vínculo desfeito.", the row leaves the list, focus on the section's `h2` | `DELETE /company-links/{id}` (`party_company_link_remove`) |

The button "Vincular fazenda" is drawn only on a cerealista and only for its owner (8: hide what the role can never do). A restricted member, or any member of a farm, sees no create button. The dialog's submit is disabled while pending ("Vinculando…") so a double click never sends twice; a 409 from a race reads as the field error above.

### Desfazer o vínculo (`ConfirmDialog`, `simple`)

- Title: "Desfazer o vínculo com {fazenda|cerealista}?"
- Body on a cerealista: "A {fazenda} deixa de ver o saldo, os tickets e as saídas dela nesta cerealista. Os tickets já escolhidos em colheitas continuam na fazenda. Nada é apagado aqui, e o vínculo pode ser criado de novo."
- Body on a farm: "Esta fazenda deixa de ver o saldo, os tickets e as saídas dela na {cerealista}. Os tickets já escolhidos em colheitas continuam na fazenda. Para vincular de novo, peça ao dono da cerealista."
- Buttons: "Cancelar" and "Desfazer vínculo" (`destructive`); pending "Desfazendo…", both disabled; the dialog closes only when the API answers.
- 404 (the other side removed it first): the dialog closes, toast "Este vínculo não existe mais.", the list is read again. Any other error: toast with the API's message, dialog stays open (9).

## States and texts

| State | What the user sees |
|---|---|
| Loading | three `Skeleton` rows in the table area; the heading and the button are drawn |
| Empty, cerealista owner | `Empty` (small, inside the section): "Nenhuma fazenda vinculada." and "Vincule a fazenda de um produtor ao cadastro dela aqui para ela ver o próprio grão: o saldo, os tickets de entrada e as saídas. Nada de outro produtor, nem comprador ou preço." with the button "Vincular fazenda" |
| Empty, cerealista, not owner | "Nenhuma fazenda vinculada." and "Só o dono da cerealista vincula fazendas." |
| Empty, farm | "Nenhuma cerealista vinculada." and "Para ver o grão da fazenda numa cerealista (o saldo, os tickets de entrada e as saídas), peça ao dono dela para vincular esta fazenda." |
| Error loading | inline `Alert` (`destructive`) in the section: "Não foi possível carregar os vínculos." with "Tentar de novo"; the rest of `/companhia` keeps working |
| Dialog: the user is a member of no farm | the dialog shows, instead of the fields, `Empty` "Você não é membro de nenhuma fazenda." and "Para vincular, o dono da fazenda precisa adicionar você como membro dela." with only "Fechar" |
| Dialog: every farm already linked | the `Select` lists them all disabled ("Já vinculada") and the helper "Todas as suas fazendas já estão vinculadas a esta cerealista." |
| 403 on submit | `Alert` (`destructive`) at the top of the dialog: "Só o dono da cerealista que também é membro da fazenda pode vincular." (the API's 403 carries no field); the dialog stays open |
| 422 `invalid_company_kind` | `Alert` at the top of the dialog with the API's message, "O vínculo liga uma fazenda a uma cerealista." (normally unreachable: the list offers farms only and the button shows only on a cerealista) |
| Field errors (409, 422, 404) | under their fields, focus on the first one (6.3) |
| Success | toasts above |

## Responsive

From 640 px up, the table. Below, one block per link (above), 44 px buttons. The dialog becomes a bottom `Sheet` below 640 px as 6.4 says, with the buttons full width, "Vincular fazenda" on top.

## Accessibility

- The section is `section aria-labelledby` its `h2`; the table has a `caption` (`sr-only`) with the heading's text.
- "Cadastro removido" is a badge with text and icon, never color alone; the second line repeats it in words.
- The disabled farms in the `Select` carry "Já vinculada" in their accessible name.
- The partner field's helper is tied with `aria-describedby`; when the search by document picks a partner by itself, a polite live region says "Cadastro encontrado pelo documento: {nome}."
- Focus: after create, on the new row's farm name (`tabIndex={-1}`); after remove, on the section's heading; dialogs return focus to their trigger on cancel (6.4).

## Acceptance criteria covered

AC-1 (create from the cerealista, shown on both sides), AC-2 (`link_partner_not_company` under the partner), AC-3 (button only for the cerealista's owner; 403 message), AC-4 (`invalid_company_kind`), AC-5 (409 under the farm; several cerealistas listed on the farm), AC-6 (remove by the owner of either side), AC-7 (removed record badge and text; a purged one simply disappears), AC-8 (the farm sees the cerealista's name only). The audit (AC-1, AC-6) has no screen of its own: it shows in "Registro de alterações" as any action.

## Open points

- The partner column on the cerealista side follows the provisional L-1 (shown only with `partner:read`); if the user widens it back to "any member", the column is always drawn and nothing else changes.
