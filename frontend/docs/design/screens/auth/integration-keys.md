# Integration keys (chaves de integração)

## Purpose, users, routes

- **Purpose:** create, review, edit, and revoke the keys that let a program (such as the scale automation) call the system with no person logged in. A key belongs to one company and carries a fixed list of permissions.
- **Users:** the owner, or a member with `integration_key:*`. Desktop; rare use, high stakes (a leaked key is access), so the screen is explicit about secrets.
- **Routes (assumed, A2):** `/configuracoes/chaves` (list), `/configuracoes/chaves/nova` (create, then the one-time key), `/configuracoes/chaves/[id]` (edit).
- **Menu:** Configurações > Chaves de integração, for the owner or `integration_key:read`. Both kinds.
- **API:** `GET /integration-keys`, `POST /integration-keys` (201, `{ data, key }`: `key` only this once), `GET /integration-keys/{id}`, `PATCH /integration-keys/{id}` (`name`, `permissions`), `DELETE /integration-keys/{id}` (revokes). No purge (keys are purged with the company).
- `IntegrationKeyData`: `id`, `name`, `last_four`, `permissions[]`, `created_by`, `created_at`, `revoked_at` (nullable).

## 1. List

```
Chaves de integração                                       [+ Criar chave]
Programas que acessam {Empresa} sem uma pessoa, como a automação da balança.
+-----------------------------------------------------------------------+
| Nome                      Final   Permissões       Criada em       [..] |
| Automação da balança      a1b2    5 permissões     02/09/2026 por Ana   |
| Exportação contábil       9xQz    1 permissão      14/10/2026 por Ana   |
+-----------------------------------------------------------------------+
```

- **Columns:** Nome (link to the edit page), Final ("termina em" `a1b2`, monospace; header "Final da chave"), Permissões ("{n} permissões"), Criada em (`dd/MM/yyyy`; "por {nome}" resolved from the members list when the user can read members, otherwise omitted, never the raw id), actions. A row with `revoked_at` (if the list returns them) shows `Badge` "Revogada" (muted, `Ban` icon), no actions and the name struck through in text plus the badge.
- **Pagination:** standard bar; URL state `page`, `per_page`. No filters.
- **Row actions:** "Editar" (if `integration_key:update`), "Revogar chave" (if `integration_key:delete`, destructive).
- **Phone:** cards: name, final, permission count.
- **Primary action:** "Criar chave" (owner or `integration_key:create`).

## 2. Create (`/configuracoes/chaves/nova`)

```
Criar chave
Nome da chave
[ Automação da balança                         ]
help: Para você reconhecer a chave depois. Não pode repetir o nome de outra chave ativa.

O que esta chave pode fazer
[PermissionMatrix: cards by module]
  (no "Chaves de integração" card: uma chave não pode gerenciar chaves)

                                  [Cancelar]  [ Criar chave ]
```

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Nome da chave | `Input` | none; trimmed | yes | empty | "Informe o nome da chave." | `name` |
| O que esta chave pode fazer | `PermissionMatrix` (design-system 13.5) without the `integration_key:*` rows | none | at least one box | none | "Marque pelo menos uma permissão." (the backend requires at least one) | `permissions[]` |

- A restricted creator sees disabled boxes for permissions they lack ("Você não tem esta permissão."); the owner has no limit.
- The matrix includes the Balança card only for a Cerealista.
- Dirty-form guard applies.

**Action:** "Criar chave" → `POST /integration-keys { name, permissions }`. 201: the page turns into the one-time view below (same route, state in memory; nothing in the URL).

### One-time view (after 201)

```
+------------------------------------------------------------------+
| (check) Chave criada: Automação da balança                       |
| Esta chave não aparece de novo. Guarde agora.                    |
|                                                                  |
| [ 0190a7c0-....-....-....-............ . kJ3x...7Qw     ] [Copiar]|
|                                                                  |
| Informe esta chave no programa que vai usá-la, como a automação  |
| da balança. Se perder, revogue esta chave e crie outra.          |
+------------------------------------------------------------------+
[ ] Guardei a chave
                                              [ Concluir ]   (disabled until checked)
```

- `Alert` success with `role="status"`; the key in a read-only monospace `Input` (selectable, `aria-label="Chave de integração"`), wrapped (`break-all`) on `base`. "Copiar" copies to the clipboard, toast "Copiado." and the button label changes to "Copiado" for 2 s.
- The page cannot be left until the checkbox "Guardei a chave" is checked: "Concluir" is disabled before; a `beforeunload` prompt and an `AlertDialog` ("Sair sem guardar a chave?" "Sem a chave, você precisará revogar esta e criar outra." "Voltar" / "Sair mesmo") guard navigation attempts before the box is checked. Menu links and the back button trigger the same dialog.
- The key is kept in component state only, never in the query cache, the URL, or storage (design-system 13.3), and is cleared when the view closes. Reload loses it: the guard says so.
- "Concluir": go to the list; toast "Chave criada."; the new row highlighted for 2 s.

### Create error mapping

| Status / code | Placement |
|---|---|
| 422 `name_in_use` | under Nome: "Já existe uma chave com este nome." |
| 422 `invalid`, field `name` / `permissions` | under the field, or top `Alert` |
| 403 `forbidden` ("Sem permissão, ou permissões que o membro não tem") | top `Alert` with the API's message; the form stays filled |
| 409 `conflict` | top `Alert`, "Tentar de novo" |

## 3. Edit (`/configuracoes/chaves/[id]`)

- Header: name, "Final da chave: a1b2" (monospace), "Criada em {data} por {nome}", `Badge` if revoked (then the page is read-only).
- Info `Alert` (neutral): "O segredo da chave não pode ser consultado. Se perdeu, revogue e crie outra."
- Editable: Nome and the matrix, as in create. Save sends only changed fields: `PATCH /integration-keys/{id}`. 200: toast "Chave salva."
- A restricted editor sees permissions they lack as checked and disabled when the key already has them.
- "Revogar chave" in the header (destructive `outline`), if allowed.
- Errors: as create, plus 404 page "Não encontramos este registro".

## Revoke

`ConfirmDialog` level 1: title "Revogar a chave {nome}?"; text "O programa que usa esta chave para de funcionar na hora. Isso não pode ser desfeito."; buttons "Cancelar" (focus) / "Revogar". `DELETE /integration-keys/{id}`. Toast "Chave revogada." The key disappears (or shows as Revogada) after the refetch. A key is also revoked by the system when the company is removed; nothing to show for that.

## Components

`PageHeader`, `DataTable` (cards on `base`), `Badge`, `DropdownMenu`, `Field`, `Input`, `PermissionMatrix`, `Alert` (success), `Checkbox`, `Button` (copy), `ConfirmDialog`, `AlertDialog` (leave guard), `Skeleton`, `Empty`, `sonner`.

## States

| State | Text |
|---|---|
| Loading | table skeleton |
| Empty, never had | `Empty` icon `KeyRound`, "Nenhuma chave ainda", "Crie uma chave para a automação da balança ou outro programa acessar a empresa.", button "Criar chave" (if allowed) |
| Error | `ErrorState` |
| No permission | "Você não tem acesso a esta tela" / "Peça ao dono da empresa para liberar." |
| Saving / revoking | button spinner, "Salvando..." / "Revogando..." |
| One-time view | above |

## Responsive and accessibility

- 360 px: the key wraps on several lines; "Copiar" is full width below it, 44 px; the matrix is the phone version (fieldsets).
- The success `Alert` is announced; focus moves to it after creation and then to the checkbox on Tab.
- Do not use color alone: the "Revogada" state is a badge with an icon and text.
- The key is not placed in `aria-live` repeatedly; only "Chave criada. Esta chave não aparece de novo." is announced.
- The "Final" cell reads "termina em a1b2" (the visible text is `a1b2`; the header gives the context).

## Acceptance criteria covered

No feature spec. Follows `crates/auth/CLAUDE.md` (IntegrationKey, rules for a key's permissions, usecases): name unique among active keys, secret shown once, never returned again, a key never carries `integration_key:*`, a restricted member grants only what they hold.

## Questions

A1/Q10 (own permissions and catalog). Whether a key should be allowed `member:*` permissions is not restricted by the docs; the screen shows them (no rule of ours).
