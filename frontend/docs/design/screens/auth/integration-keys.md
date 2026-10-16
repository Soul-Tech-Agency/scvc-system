# Chaves de integração

**Route:** `/chaves-de-integracao` · **Layout:** App · **Users:** the owner and members with `integration_key:read` (the manager who sets up the scale automation) · **Permission to open:** owner or `integration_key:read`

Rules: `backend/crates/auth/docs/integration-keys.md` (IntegrationKey entity, IntegrationKey usecases, This module's permissions), `backend/crates/auth/docs/codes-and-security.md` (Security rules). Patterns: `design-system.md` 6.1, 6.5, 6.6, 8, 9.

## Purpose

List the keys of programs that call the system with no person behind them, such as the scale automation, and revoke the ones that are lost or no longer used. A key belongs to the company, carries a fixed list of permissions, and works until it is revoked. Creating and editing are in `integration-key-form.md`.

## Layout

```
+------------------------------------------------------------------------------+
| Chaves de integração                                       [ + Nova chave ]  |
| Chaves permitem que um programa, como a automação da balança, acesse o       |
| sistema sem uma pessoa.                                                      |
|                                                                              |
| +--------------------------------------------------------------------------+ |
| | Nome                       Final da chave   Permissões       Criada em   | |
| |--------------------------------------------------------------------------| |
| | Automação da balança       ••••a1b2         8 permissões     10/10/2026  [..] |
| | Leitor do pátio            ••••9fk3         2 permissões     02/10/2026  [..] |
| +--------------------------------------------------------------------------+ |
+------------------------------------------------------------------------------+
```

Phone (360 px): list items with the name as a link, "Final da chave ••••a1b2" and the count below, the date, and the actions button at the top right.

## Components

`PageHeader`, `DataTable` (small list: `per_page=100`), `ConfirmDialog` (`simple`), `DropdownMenu`, `Empty`, `Alert`, `Skeleton`, `Button`, `DateTime`, `RequirePermission`.

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Nome | the key's name; a link to `/chaves-de-integracao/{id}` | left | `name` |
| Final da chave | "••••" followed by the 4 characters, in `font-mono`; it only helps tell keys apart | left | `last_four` |
| Permissões | "1 permissão" / "{n} permissões" | left | `permissions` (count) |
| Criada em | `DateTime` (date only) | right | `created_at` |
| (Ações) | menu | right | — |

The secret never reaches the list. Revoked keys are not listed.

## Row actions

| Item | Visible when | Call |
|---|---|---|
| Editar (or "Ver" without `integration_key:update`) | always | goes to `/chaves-de-integracao/{id}` |
| Revogar | owner or `integration_key:delete` | `ConfirmDialog` then `DELETE /integration-keys/{id}` (`auth_integration_key_remove`) → 200 with the key, `revoked_at` set |

**Revogar confirmation (`simple`):** title "Revogar a chave {nome}?"; text "Os programas que usam esta chave deixam de funcionar na hora. Esta ação não pode ser desfeita; para voltar a usar, crie uma chave nova."; buttons "Cancelar" and "Revogar". Success: toast "Chave revogada." and the row leaves the list. Errors (the dialog stays open, section 9): 404 `not_found` (the key was already revoked, or never was the company's) is not an error for the person: the dialog closes, the list is read again, and the toast says "Essa chave já tinha sido revogada."; 409 `conflict` ("revoked at the same time") is a toast with the API's message and the list is read again; 403 is a toast.

## Actions

| Action | What it does | Call |
|---|---|---|
| Nova chave (`integration_key:create`) | goes to `/chaves-de-integracao/nova` | none |
| Open the list | loads the keys | `GET /integration-keys?per_page=100` (`auth_integration_key_list`): `{ data: [{ id, name, last_four, permissions, created_by, created_at, revoked_at }], meta }`, newest first, never the secret, revoked keys left out |

## States and texts

| State | What the user sees |
|---|---|
| Loading | 4 skeleton rows under the real title |
| Empty | `Empty` with icon `KeyRound`, title "Nenhuma chave de integração", text "Crie uma chave para ligar um programa, como a automação da balança, a esta companhia.", button "Criar chave" (only with `integration_key:create`) |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| Revoking | the dialog's button "Revogando…" |
| Success | toast "Chave revogada." |

## Responsive

360 px as above; the primary button under the title, full width.

## Accessibility

- Table `caption` "Chaves de integração"; the "Final da chave" column header explains itself, and the cell reads "termina em a1b2" to a screen reader (`aria-label`), not "ponto ponto ponto ponto".
- The dialog's destructive button is not the initial focus.

## Acceptance criteria covered

None (no feature spec). Derived: the list never returns the secret; a revoked key is gone from the list and stops working at once.

## Open points

- `created_by` is a user id (`IntegrationKeyData`); showing "Criada por {nome}" would need the name from another module, and the API embeds none, so the column is left out.
- The routes are confirmed in `openapi.json`: `/integration-keys` (not under `/auth`). The module does not track when a key was last used: that is in the request records (actor `integration`), so the list has no "Último uso" column; a manager who wants it opens `/auditoria/requisicoes?quem={id da chave}`.
