# Criar ou editar chave de integração

**Routes:** `/chaves-de-integracao/nova` (create) and `/chaves-de-integracao/{id}` (edit; also the read-only view) · **Layout:** App · **Users:** the owner and members with `integration_key:create` or `integration_key:update` · **Permission to open:** the one for the mode; `integration_key:read` sees it read-only

Rules: `backend/crates/auth/docs/integration-keys.md` (IntegrationKey entity and the rules for a key's permissions, IntegrationKey usecases). Patterns: `design-system.md` 6.3, 6.4, 6.10, 8, 9.

## Purpose

Give a program a name and the list of things it may do, and show the key once. The secret cannot be recovered afterwards: a lost key is revoked and replaced.

One primary action: "Criar chave" (or "Salvar").

## Flow (create)

```mermaid
flowchart TD
    A["/chaves-de-integracao/nova"] --> B["nome e permissões"]
    B -->|"POST /integration-keys (201: data e key)"| C["Dialog: Chave criada (a chave aparece uma vez)"]
    C -->|"Copiar chave"| D["a chave vai para a área de transferência"]
    D --> E["marca: Guardei a chave em um lugar seguro"]
    C --> E
    E -->|"Concluir"| F["toast Chave criada. e volta para a lista"]
    B -->|"409 nome repetido"| G["erro no campo Nome"]
    G --> B
```

## Layout

```
+------------------------------------------------------------------+
| Chaves de integração / Nova chave                                |
|                                                                  |
| Nova chave                                                       |
|                                                                  |
| Nome da chave                                                    |
| [____________________________________________]                   |
| Ex.: Automação da balança                                        |
|                                                                  |
| Permissões                                [Marcar tudo] [Limpar] |
| ...PermissionsField (6.10)...                                    |
| Chaves de integração não podem gerenciar outras chaves.          |
|                                                                  |
|                         [ Cancelar ] [ Criar chave ]             |
+------------------------------------------------------------------+
```

`max-w-3xl`. In edit mode the title is the key's name; above the name field two `LabeledValue`s: "Final da chave" (••••a1b2) and "Criada em"; "Revogar chave" is an `outline` destructive button in the `PageHeader`; the button is "Salvar".

**The result dialog** (after a successful create), a `Dialog` that closes only by its button:

```
+----------------------------------------------------+
| Chave criada                                       |
| Copie a chave agora. Por segurança, ela não será   |
| mostrada de novo. Se perder, revogue esta chave e  |
| crie outra.                                        |
|                                                    |
| Automação da balança                               |
| +------------------------------------------------+ |
| | 0192f3a1-....-....-....-....c4d2.q8Zk...       | |  font-mono, break-all, selectable
| +------------------------------------------------+ |
| [ Copiar chave ]                                   |
|                                                    |
| [ ] Guardei a chave em um lugar seguro             |
|                                    [ Concluir ]    |
+----------------------------------------------------+
```

## Components

`PageHeader` with `Breadcrumb`, `FieldGroup`, `Field`, `Input`, `PermissionsField`, `FormActions`, `Alert`, `Dialog` (result), `Button`, `Checkbox`, `LabeledValue`, `ConfirmDialog` (`simple`), `Skeleton`, `Spinner`.

## Fields

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Nome da chave | text; placeholder "Ex.: Automação da balança" | none | yes | empty; autofocus (create) | "Informe um nome para a chave." | `name` |
| Permissões | `PermissionsField` | — | at least one | none checked (create); the current ones (edit) | "Marque pelo menos uma permissão." | `permissions` (list of `resource:action`) |

**Rules shown by the screen** (the API enforces them):

- `integration_key:*` permissions never appear in the matrix: a key cannot manage keys. The helper under the matrix says it.
- A member who is not an owner sees disabled every permission they do not hold, with the helper "Você só pode liberar permissões que você mesmo tem.", except the ones ticked on the key: those they may untick, and once unticked only someone who may give them ticks them again. The owner has no such limit.
- "Criar" in Tickets is also disabled for who holds it but can't approve manual tickets (`manual_ticket:manage`), when creating and when editing. The reason, in the `Tooltip` and under the matrix, is the API's: "Um ticket enviado por uma chave entra no estoque sem aprovação. Por isso, só um dono ou quem aprova ticket manual pode dar a uma chave a permissão "Criar" em Tickets." On a key that already has it the cell stays free for who holds it: it may be unticked, and ticked again before saving.
- Owner-only operations (removing the company, purges) are not permissions and never appear.
- The name must be unique among the company's keys that are not revoked.

## Actions

| Action | What it does | Call |
|---|---|---|
| Criar chave (submit) | on 201 opens the result dialog with the `key` of the response; the page behind shows the form disabled | `POST /integration-keys` `{ name, permissions }` (`auth_integration_key_register`) → 201 `{ data, key }`; `data` is the key without the secret, `key` is `<id>.<secret>` and is shown only this once |
| Copiar chave (in the dialog) | copies the full key to the clipboard; the button becomes "Chave copiada" with a `Check` for 3 seconds; a polite status says "Chave copiada para a área de transferência." If the browser blocks the copy, the text "Não foi possível copiar. Selecione a chave e copie." appears and the key stays selectable | none |
| Guardei a chave em um lugar seguro (checkbox) | enables "Concluir" | none |
| Concluir | closes the dialog, shows the toast "Chave criada." and goes to `/chaves-de-integracao` | none |
| Salvar (edit) | sends only what changed; toast "Alterações salvas."; back to the list. Changing permissions does not change the key itself. An update that changes nothing writes nothing | `PATCH /integration-keys/{id}` `{ name?, permissions?, current_name, current_permissions }` (`auth_integration_key_update`), the last two with the values the form opened with; any other field is a 400 `bad_request` |
| Revogar chave (edit) | the `simple` confirmation of `integration-keys.md`; success: toast "Chave revogada." and back to the list | `DELETE /integration-keys/{id}` (`auth_integration_key_remove`) |
| Open the page (edit) | loads the key | `GET /integration-keys/{id}` (`auth_integration_key_get`): the same item as the list; 404 `not_found` also for a revoked key |
| Cancelar | back to the list; with unsaved changes, asks "Descartar as alterações?" | none |

The result dialog does not close with Esc or a click outside; it closes only through "Concluir", which waits for the checkbox. While it is open, closing or reloading the tab triggers the browser's own warning (`beforeunload`). The browser's back button cannot be blocked, so the dialog's text is the protection against it. The key lives only in the dialog's memory: it is never put in the URL, a toast, a log, the query cache, or `localStorage`.

## States and texts

| State | What the user sees |
|---|---|
| Loading (edit) | skeleton of the identity rows and the matrix |
| Submitting | "Criando chave…" or "Salvando…"; the form disabled |
| 422 `invalid` | the API's message under the field in `field` |
| 409 `integration_key_name_in_use` (create and edit; the 409 has no `field`) | under the name, with the focus on it: the API's message, "Já existe uma chave de integração com este nome nesta companhia." Only keys not revoked count |
| 422 `integration_key_limit` (create: the company already has 50 active keys) | `Alert` destructive at the top, with the focus on it: the API's message, "Esta companhia já tem 50 chaves de integração, o máximo. Revogue uma que não usa mais para criar outra." The name and what was ticked stay |
| 409 `conflict` (edit: the key was changed after the form opened; create: two requests at once) | `Alert` destructive at the top with the API's message; on edit it adds the button "Atualizar", which loads the key again into the form, on create "Tentar de novo" |
| 404 `not_found` on save (edit: the key was revoked) | `Alert` destructive at the top with the API's message and the link "Voltar para chaves" |
| 403 `forbidden` (missing the permission, or a permission of the key the member does not hold) | `Alert` destructive with the API's message; the matrix is refreshed from the server |
| 403 `forbidden` with a text of its own ("Criar" in Tickets given by who no longer approves manual tickets; permissions that show each person's pay, given by who doesn't see it, #158) | the same `Alert`, with the API's message and the focus, right above the matrix. What was ticked stays, except "Criar" in Tickets: when the member, read again, can no longer approve manual tickets and the key didn't have it, it is unticked and the alert adds ""Criar" em Tickets foi desmarcado.", so that saving again isn't refused for the same reason |
| 404 `not_found` on create ("the company does not exist") | the global handling (section 9) |
| Not found (edit; the key does not exist, or was revoked) | the not-found state (6.7), "Voltar para chaves" |
| Read-only (edit without `integration_key:update`) | `LabeledValue`s and the permissions listed as text, `Alert` info "Você pode ver estes dados, mas não pode alterá-los." |
| No permission | `ForbiddenState` |
| Error loading | `Alert` destructive with "Tentar de novo" |
| Success | the toasts above |

## Responsive

360 px: single column; the matrix as stacked blocks; `FormActions` sticky at the bottom. The result dialog is full width at the bottom, with rounded top corners; the key wraps in a `break-all` block with a minimum height of 56 px, and "Copiar chave" and "Concluir" are full width, `h-11`.

## Accessibility

- The result dialog is a `Dialog` with `role="dialog"`, a title, a description, initial focus on "Copiar chave", and focus returned to the page after "Concluir". The key block is a read-only text with `aria-label` "Chave de integração" so it can be read and selected.
- The "copied" confirmation is a polite live region as well as a visual change; the button keeps its name.
- Disabled matrix cells have their reason in the helper text, not only in a tooltip.

## Acceptance criteria covered

None (no feature spec). Derived: the full key (`<id>.<secret>`) is returned only once; the response of the list never has the secret; a key carries at least one permission; no `integration_key:*`; a restricted member can only give permissions they hold.

## Open points

- The matrix reads `GET /permissions` (Q2, answered) and leaves out `integration_key:*`. The catalog lists every module's permissions whatever the company's kind, and the matrix hides the resources of modules the active company's kind does not serve (6.10, Q66 decided): a farm's matrix has no Balanças, Tickets, or codes of the scale, so a key for a farm cannot be given "Criar" in Tickets. The key of the scale automation is for a cerealista.
- A member who may edit the key but does not hold all of its permissions may only reduce it: the API refuses any change while the key keeps one they do not hold, so the screen lets them untick it.
