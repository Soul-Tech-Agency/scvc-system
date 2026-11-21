# Members and permissions (membros e permissões)

## Purpose, users, routes

- **Purpose:** the owner (or someone with permission) sees who works in the company, adds a person who already has an account, chooses what each person can do, and removes access.
- **Users:** the owner (most of the use); a member with `member:read`, `member:create`, `member:update`, or `member:delete`. Desktop first; usable at 360 px.
- **Routes (assumed, A2):**
  - `/configuracoes/membros`: list
  - `/configuracoes/membros/novo`: add a member
  - `/configuracoes/membros/[id]`: a member's detail and permissions (edit)
- **Menu:** Configurações > Membros, shown to the owner or a user with `member:read`.
- **Depends on A1/Q10:** the user's own permissions decide which buttons show and which boxes are disabled.
- **API:**

| Use | Call | In `openapi.json`? |
|---|---|---|
| List | `GET /members?page&per_page` | yes (no filters, no search) |
| Detail | `GET /members/{id}` | yes |
| Add | `POST /members` `{ contact, role, permissions }` (shape from the party doc) | **no** (Q9; slice #1) |
| Change role/permissions | `PATCH /members/{id}` `{ role?, permissions? }` | yes |
| Remove / leave | `DELETE /members/{id}` | yes |
| Purge | `POST /members/{id}/purge` | yes, **not offered** (Q14) |

`MemberData`: `id`, `user_id`, `name`, `email`, `phone` (absent unless the user is the owner, holds `member_contact:read`, or it is their own row), `role` (`owner`, `restricted`), `permissions` (empty for an owner), `created_at`.

## 1. List (`/configuracoes/membros`)

```
Membros                                             [+ Adicionar membro]
Quem trabalha em {Empresa} e o que cada pessoa pode fazer.
+-----------------------------------------------------------------------+
| Nome            E-mail            Telefone        Perfil     Acesso   [..]|
| Ana Souza (você) ana@exemplo.com  (14) 99999-9999 [Dono]     Tudo      ... |
| Bruno Lima      bruno@exemplo.com (14) 98888-7777 [Restringido] 8 permissões |
| Carla Dias      carla@exemplo.com –               [Restringido] 2 permissões |
+-----------------------------------------------------------------------+
| 1-3 de 3                           [20 v] por página      [<] [>]     |
+-----------------------------------------------------------------------+
```

- **Columns:** Nome (a link to the detail; "(você)" suffix as a `Badge` "Você" on the user's own row, found by `user_id` equal to `GET /me`'s id), E-mail, Telefone (**the column exists only when at least one item has `phone`**; a row without it shows `–` with `aria-label="Não informado"`), Perfil (`Badge`: "Dono" with `Crown` icon; "Restringido" with `Lock` icon; text always present), Acesso ("Todas as permissões" for an owner, "{n} permissões" for a restricted member, "Nenhuma permissão" at 0, in muted text), Desde (`created_at`, `dd/MM/yyyy`, `lg` only).
- **Filters:** none (the API has none). No search box. Pagination bar as design-system 5.1; state in the URL (`page`, `per_page`).
- **Row actions** (`DropdownMenu`, `aria-label="Ações de {nome}"`): "Ver e editar permissões" (opens the detail), "Remover da empresa" (destructive, last, separated) shown if the user can `member:delete` (or is the owner) and the row is not an owner when the user is restricted; on the user's own row the item reads "Sair da empresa" and is always shown.
- **Phone (`base`):** cards with name, e-mail, role badge, access text, chevron; actions inside the detail.
- **Row click** opens the detail page.
- **Primary action** "Adicionar membro": shown if the owner or `member:create`.

## 2. Add a member (`/configuracoes/membros/novo`)

Own page (more than 8 controls, with a section of permissions). Breadcrumb: Membros > Adicionar.

```
Adicionar membro
A pessoa precisa ter uma conta. Se ainda não tem, peça para ela se cadastrar primeiro.

Quem é a pessoa
E-mail ou celular
[ ana@exemplo.com                                   ]
help: O mesmo que ela usa para entrar no sistema.

Perfil
(o) Restringido  Acessa só o que você liberar.
( ) Dono         Acessa tudo e pode administrar a empresa.   (only if the user is an owner)

Permissões                                   (hidden when Dono)
+ Cadastros ---------------------------------+
| Parceiros        [ ] Ver [ ] Criar [ ] Editar [ ] Excluir |
+ Estoque ------------------------------------+
...
                                  [Cancelar]  [ Adicionar membro ]
```

### Fields

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| E-mail ou celular | `Input` with the same detector as login (e-mail lowercased; phone masked `(00) 00000-0000`, sent normalized) | see login spec | yes | empty | "Informe o e-mail ou o celular da pessoa." / "Informe um e-mail válido." / "Informe o celular com DDD." | `contact` |
| Perfil | `RadioGroup` Restringido / Dono (Dono option only for an owner; a restricted member sees only Restringido, fixed) | none | yes | Restringido | "Escolha o perfil." | `role` (`restricted`, `owner`) |
| Permissões | `PermissionMatrix` (design-system 13.5), only for Restringido | none | yes for Restringido (may be an empty list, see the note below) | none checked | none: the API accepts an empty set; a hint "Sem permissões, a pessoa entra na empresa mas não vê nenhuma tela." appears under the matrix when nothing is checked, as help, not an error | `permissions` (array of `resource:action`) |

(Whether a restricted member with no permission is allowed is not stated in the party doc; the API does not forbid it. Help text only; no rule of ours.)

### Actions

- **Adicionar membro** (primary): `POST /members`. 201: toast "Membro adicionado." plus a line in the toast "A pessoa recebe um aviso por e-mail e WhatsApp." (AC-7); navigate to the list with the new row highlighted for 2 s.
- **Cancelar**: back to the list; dirty-form guard (design-system 5.2).

### Error mapping

| Status / code | Placement |
|---|---|
| 422 `user_not_found` | under the contact field: "Nenhuma conta confirmada com este e-mail ou telefone. Peça para a pessoa se cadastrar primeiro." (AC-3) |
| 409 (already a member, AC-6) | top `Alert`, API message; nothing changes |
| 403 `forbidden` (privilege escalation, making an owner by a restricted member: AC-4, AC-5) | top `Alert`, API message. The UI already prevents both by disabling, so this is the safety net. |
| 422 `invalid`, field `contact` / `role` / `permissions` | under the field, or top `Alert` when the field is not on the form |
| 429 | not on this route |

## 3. Member detail and permissions (`/configuracoes/membros/[id]`)

```
Membros > Bruno Lima
Bruno Lima   [Restringido]                     [Remover da empresa]
bruno@exemplo.com · (14) 98888-7777 · na empresa desde 03/05/2026

Perfil
(o) Restringido   ( ) Dono

Permissões
[card per module, PermissionMatrix]

                           [Descartar]  [ Salvar alterações ]
```

- **Read-only data:** name, e-mail, phone (if the API sent it), since. They belong to the person's account: the owner can't change them here. A link "A pessoa altera em Minha conta" is not needed.
- **Editable:** role and permissions, if the user may `member:update`; otherwise the same screen is read-only (checkboxes disabled and no save).
- **Save:** `PATCH /members/{id}` sending only what changed. 200: toast "Permissões salvas." and the form shows the saved state.
- **Rules shown as UI:**
  - A restricted editor sees disabled boxes for permissions they lack, with "Você não tem esta permissão." (a box already granted that the editor lacks stays checked and disabled: they cannot remove it).
  - A restricted editor on an owner's page sees everything read-only and the note "Só um dono pode alterar outro dono." (help text of ours that mirrors the party rule "a Restricted member cannot change or remove an owner"; the API still refuses with 403).
  - Choosing Dono (owner only) hides the matrix and shows "Donos têm todas as permissões." Choosing Dono for a restricted member asks confirmation first (`ConfirmDialog` level 1): "Tornar {nome} dono?" "Donos acessam tudo, inclusive apagar a empresa e outros donos."; buttons "Cancelar" / "Tornar dono".
  - Demoting an owner (Dono to Restringido) by an owner: `ConfirmDialog`: "Tirar o perfil de dono de {nome}?" "A pessoa passa a acessar só o que você marcar." After the confirm, the matrix is shown to set permissions.
- **Remove:** `DELETE /members/{id}` through `ConfirmDialog` (level 1). Title "Remover {nome} da empresa?" Text "A pessoa perde o acesso a {empresa} na hora. A conta dela continua existindo e ela pode ser adicionada de novo." Buttons "Cancelar" / "Remover". Own row: "Sair da empresa {empresa}?" "Você perde o acesso. Para voltar, um dono precisa adicionar você de novo." / "Sair da empresa"; after success, active company cleared and the picker opens (or `/empresas/nova` if none).

### Error mapping (detail)

| Status / code | Placement |
|---|---|
| 422 `last_owner` | `Alert` at the top of the page (and inside the dialog for remove): "A empresa precisa ter pelo menos um dono." The dialog stays open. |
| 403 `forbidden` | top `Alert` with the API message |
| 409 `conflict` | top `Alert` "..." with the API message and the button "Recarregar" (someone changed it first; refetch and show the new state) |
| 404 | "Não encontramos este registro" page with "Voltar para a lista" |

## Permission labels (`lib/permission-labels.ts`)

The permission strings are `resource:action`. Columns: Ver `read`, Criar `create`, Editar `update`, Excluir `delete`. A cell exists only when that permission is in the catalog; the catalog today comes from the static list built from the backend docs (Q10). `purge` is not a permission.

| Card (module) | Resource | Row label | Notes |
|---|---|---|---|
| Cadastros | `partner` | Parceiros | |
| Estoque | `product` | Produtos | |
| Estoque | `harvest` | Safras | |
| Estoque | `stock_balance` | Saldos | |
| Estoque | `movement` | Movimentos | |
| Balança (Cerealista only) | `ticket` | Tickets | |
| Balança | `participant_alias` | Códigos de parceiros | |
| Balança | `product_alias` | Códigos de produtos | |
| Balança | `discount_alias` | Códigos de descontos | |
| Balança | `scale` | Balanças | |
| Financeiro | `title` | Contas a pagar e a receber | |
| Financeiro | `settlement` | Baixas | |
| Financeiro | `account` | Contas e lançamentos | |
| Financeiro | `purchase` | Compras | |
| Financeiro | `sale` | Vendas | |
| Financeiro | `withdrawal` | Retiradas | |
| Financeiro | `input_purchase` | Compras de insumo | |
| Financeiro | `board_price` | Lousa | |
| Financeiro | `freight` | Fretes | |
| Financeiro | `category` | Categorias | |
| Financeiro | `finance_report` | Relatório financeiro | read only: "Ver" |
| Auditoria | `change_record` | Registros de alteração | read only |
| Auditoria | `request_record` | Registros de requisição | read only |
| Configurações | `company` | Dados da empresa | only `update`: "Editar" |
| Configurações | `member` | Membros | |
| Configurações | `member_contact` | Telefone dos membros | only `read`: "Ver" |
| Configurações | `integration_key` | Chaves de integração | |

Fiscal (`invoice`) is not listed until its spec exists. Modules the company's kind doesn't serve are hidden (the Balança card for a Fazenda). A permission in the catalog without a label is shown in an extra card "Outras permissões" with its code in muted monospace, and a unit test fails (so the table is updated before release).

Card help (one line under each card title, pt-BR): Cadastros "Parceiros da empresa."; Estoque "Produtos, safras, saldos e movimentos."; Balança "Tickets e códigos vindos da balança."; Financeiro "Contas, compras, vendas e baixas."; Auditoria "Quem mudou o quê."; Configurações "Empresa, membros e chaves de integração."

## Components

`PageHeader`, `Breadcrumb`, `DataTable` (cards on `base`), `Badge`, `DropdownMenu`, `Field`, `Input`, `PhoneInput`, `RadioGroup`, `PermissionMatrix` (`Card`, `Checkbox`, `Collapsible`), `ConfirmDialog` (`AlertDialog`), `Alert`, `Skeleton`, `Empty`, `Pagination`, `sonner`.

## States

| State | Texts |
|---|---|
| Loading | table skeleton, 8 rows; detail: skeleton blocks |
| Empty list | not possible (the user is at least a member), but if it happens: "Nenhum membro" |
| Filter empty | n/a |
| Error | `ErrorState` "Não foi possível carregar" with "Tentar de novo" |
| No permission | `Empty` with `Lock`: "Você não tem acesso a esta tela" / "Peça ao dono da empresa para liberar." / "Voltar ao início" |
| Success | toasts above |
| Saving | button "Salvando..." |

## Responsive and accessibility

- 360 px: list as cards; the add and detail forms are one column; the matrix becomes one `fieldset` per resource with four labelled checkboxes in a 2x2 grid, 44 px targets; the action bar (Salvar / Adicionar) is fixed at the bottom.
- 768 px: table with Desde hidden; matrix as a table inside each card.
- Every checkbox has an accessible name "Ver Parceiros", "Criar Parceiros"... (action plus resource), not just "Ver". The card's "Marcar tudo" announces "Marcar tudo de Estoque".
- Disabled boxes keep their reason via `aria-describedby`, and are not `display: none`.
- Role and rules are conveyed in text and icon (Crown, Lock), not color.
- The user's own row is announced "Você".

## Acceptance criteria covered (feature `add-member.md`)

| AC | Where |
|---|---|
| AC-1, AC-2 (add by e-mail or phone, phone normalized) | Add form, detector and masks; the API normalizes |
| AC-3 `user_not_found` | under the contact field, the API's text |
| AC-4 privilege escalation | disabled boxes plus 403 safety net |
| AC-5 only an owner makes an owner | Dono option hidden for a restricted member |
| AC-6 already a member (409) | top `Alert` |
| AC-7 the person is told | line in the success toast |
| AC-8, AC-9 | backend only |

## Questions

Q1/Q10 (own permissions, catalog), Q9 (`POST /members`), Q14 (purge not offered), Q15 (leaving without `member:read`).
