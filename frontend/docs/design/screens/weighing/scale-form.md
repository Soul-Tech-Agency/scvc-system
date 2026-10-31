# Cadastrar ou editar balança

**Routes:** `/balanca/balancas/nova` (register) and `/balanca/balancas/{id}` (edit; also the read-only view) · **Layout:** App · **Users:** the owner or manager (sets up a scale), the office clerk with the permission · **Permission to open:** `scale:create` (new), `scale:read` (view), `scale:update` (edit), `scale:delete` (remove) · **Company kind:** grain merchant only

Rules: `backend/crates/weighing/docs/scales-and-import.md` (Scale, Import, Usecases: Scale register / get / update / remove, Routes, Errors), `backend/crates/weighing/docs/stock.md` (Alerts), `backend/crates/weighing/docs/integration.md` (Ports: `MembershipDirectory`). Routes: the module's `utoipa` annotations (`backend/crates/weighing/src/infra/http/scale.rs`). Patterns: `design-system.md` 6.3, 6.5, 8, 9. The list is `scales.md`.

## Purpose

Register a scale and say who is responsible for it, and give the technician who sets up the automation the one thing it needs: the scale's identifier. Only two things can ever be changed on a scale, its name and its responsible; everything else on it is what the scale and its tickets bring.

The responsible is the member who receives the WhatsApp warning when a ticket of this scale stays more than 24 hours waiting for its links to reach the stock, and again every 24 hours while it stays. The person must be able to see the company's tickets (`ticket:read`), because the warning is about them.

After the scale is registered the person stays on its page, because the next step is to give the identifier to the automation, and the page shows it.

## Layout

New scale, desktop:

```
+------------------------------------------------------------------+
| Balanças / Nova balança                                          |
|                                                                  |
| Nova balança                                                     |
|                                                                  |
| Nome                                                             |
| [ Balança da matriz___________________________ ]                 |
| Como a balança aparece nas listas e nos tickets.                 |
|                                                                  |
| Responsável                                                      |
| [ Luan Dias (Você)                                    v ]        |
| Recebe o aviso por WhatsApp quando tickets ficam mais de 24      |
| horas esperando vínculo com o estoque. Precisa poder ver os      |
| tickets.                                                         |
|                                                                  |
|                          [ Cancelar ] [ Cadastrar balança ]      |
+------------------------------------------------------------------+
```

Edit (the title is the scale's name; "Remover balança" is an `outline` destructive button in the `PageHeader` actions, owner or `scale:delete`, which opens the confirmation of `scales.md`):

```
| Balança da matriz                              [ Remover balança ]|
|                                                                  |
| Nome / Responsável: as two fields above                          |
|                          [ Cancelar ] [ Salvar ]                 |
|                                                                  |
| Para a automação da balança                                      |
|   Identificador da balança                                       |
|   0192f3c4-7a1e-7b3c-9d2e-5a6b7c8d9e0f           [ Copiar ]      |
| A automação envia este identificador com cada ticket. Ela        |
| também precisa de uma chave de integração que possa criar        |
| tickets.                                                         |
| Criar chave de integração                                        |
```

`max-w-2xl`. The section "Para a automação da balança" appears only in edit mode. The identifier is shown in `font-mono` (it is copied into another system, see 2.2), selectable, with the button "Copiar" (`outline`, `sm`; it says "Copiado" for 3 seconds and a polite status announces "Identificador copiado."). The link "Criar chave de integração" (to `/chaves-de-integracao/nova`) is shown with `integration_key:create`; in the key's form the person gives the "Criar" permission in "Tickets".

After the key link, in edit mode and only when the downloads address is configured: a line with the `outline` `sm` button "Baixar programa da balança" (dialog of `scale-program-download.md`) and the helper "Instale no computador da balança. O programa pede este identificador e a chave de integração."

Phone (360 px): one column, fields at 44 px, `FormActions` as the sticky bottom bar; the identifier wraps on two lines and "Copiar" is full width below it.

## Components

`PageHeader` with `Breadcrumb`, `FieldGroup`, `Field`, `Input`, `Select`, `LabeledValue`, `Button`, `FormActions`, `ConfirmDialog` (`simple`, from `scales.md`), `Alert`, `Skeleton`, `Spinner`.

## Fields

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Nome | text; placeholder "Ex.: Balança da matriz"; `autocomplete="off"` | none | yes | empty; autofocus (new) | "Informe o nome da balança." · "Use no máximo 200 caracteres." (the name is trimmed first, as the API does) | `name` |
| Responsável | `Select` of the members who can see tickets (below) | none | yes | the viewer, when the viewer is an owner or holds `ticket:read`; otherwise empty | "Escolha o responsável." | `responsible_user_id` |

- The name must be unique among the scales not removed; the API refuses a repeated one.
- **Who is offered:** the members who are owners or hold `ticket:read`, from the members list (`GET /members`, which embeds name and permissions, Q3). Each option shows the name and, below it, the role ("Dono" or "Restringido"); the viewer's own option adds "(Você)". With more than 7 eligible members the field becomes a searchable combobox, as the company switcher does: placeholder "Escolha o responsável", search "Buscar responsável", empty search "Nenhuma pessoa encontrada.", count "1 pessoa" or "{n} pessoas" (announced politely); with 7 or fewer it is a `Select` with the same placeholder. A member who is not eligible is not listed, except the current responsible of a scale in edit when that person is no longer eligible (below).
- **Without `member:read`** the viewer can not read the members list. In a new scale the field is the viewer's own name as a `LabeledValue` when the viewer is eligible, with the text "Só quem pode ver os membros escolhe outro responsável."; if the viewer is not eligible, an `Alert` (info) "Você não pode escolher o responsável. Peça a um dono da companhia." and the submit button stays disabled. In edit, the field is the current responsible as a `LabeledValue` with the same text (Q28).
- **A responsible who is no longer eligible** (the current one is not among the options): the field shows the name followed by "(não vê mais os tickets)" (in a `Select` it is a disabled first option, so it can be read but not chosen again) and the helper turns into the error style text, with the `CircleAlert` icon, "Escolha outro responsável: esta pessoa não recebe mais o aviso." When `responsible_name` is `null` the person is no longer a member at all: the field shows "Ex-membro" instead of a name, with the same helper, and the warnings go to the company's owners until someone else is chosen.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page (edit) | loads the scale | `GET /scales/{id}` (`weighing_scale_get`) → `{ data: { id, name, responsible_user_id, responsible_name, last_ticket_at, created_at, deleted_at } }`; 404 `not_found` also for a removed scale |
| Cadastrar balança (submit; Enter) | on 201: toast "Balança cadastrada.", and the person goes to `/balanca/balancas/{id}`, where the identifier is | `POST /scales` `{ name, responsible_user_id }` (`weighing_scale_register`) → 201 with the scale |
| Salvar (edit) | sends only the fields that changed (a request with nothing changed writes nothing); toast "Alterações salvas."; back to the list | `PATCH /scales/{id}` `{ name?, responsible_user_id? }` (`weighing_scale_update`) → 200 with the scale; any other field is a 400 `bad_request` |
| Copiar | copies the identifier (`id`) | none |
| Remover balança (edit) | the `simple` confirmation of `scales.md`; success toast "Balança removida." and back to the list | `DELETE /scales/{id}` (`weighing_scale_remove`) → 200 with the scale |
| Cancelar | back to `/balanca/balancas`; with unsaved changes asks "Descartar as alterações?" (6.3) | none |

## States and texts

| State | What the user sees |
|---|---|
| Loading (edit) | the real title area, then skeleton blocks for the fields and the identifier |
| Loading the members | the "Responsável" field shows a `Skeleton` (with the hidden text "Carregando…"); the name can be typed meanwhile |
| Error loading the members | the field is replaced by an `outline` button with the shared text "Não foi possível carregar. Tentar de novo." that asks for the members again; the name can still be typed |
| Submitting | "Cadastrando…" or "Salvando…" on the button; the form disabled |
| 422 `invalid_responsible` | `FieldError` under "Responsável": the API's message, "O responsável precisa ser membro da companhia e poder ver os tickets."; the list of members is fetched again |
| 422 `invalid` | the API's message under the field in `field` (`name`, `responsible_user_id`); a name with a control character or above 200 characters is one |
| 409 `scale_name_in_use` (register and update; the 409 has no `field`) | under "Nome", with the focus on it: the API's message, "Já existe uma balança com este nome nesta companhia." |
| 409 `conflict` (two requests at the same time, or the scale was changed at the same time) | `Alert` destructive at the top with the API's message and the button "Atualizar", which reads the scale again (on edit) |
| Not found (edit) | the not-found state (6.7), "Voltar para balanças" |
| Read-only (edit without `scale:update`) | `LabeledValue`s for the name and the responsible, the identifier section as usual, no buttons but "Voltar", and the `Alert` info "Você pode ver estes dados, mas não pode alterá-los." |
| Network failure | toast "Sem conexão com o servidor. Confira a internet e tente de novo."; what was typed stays |
| No permission | `ForbiddenState` |
| Not available (farm) | `NotAvailableState` |
| Error loading | `Alert` destructive with "Tentar de novo" |
| Success | the toasts above |

## Accessibility

- Every field has a visible label; the helper under the responsible is tied with `aria-describedby`. The identifier is real selectable text (not an image), labelled "Identificador da balança", and "Copiar" is named "Copiar o identificador da balança" (after the click, while it reads "Copiado", "Copiado o identificador da balança"; both contain the visible word, 2.5.3). The icon changes from `Copy` to `Check`, so the state is not only a word change. The polite status "Identificador copiado." sits in a hidden `role="status"` paragraph.
- After "Cadastrar balança" focus lands on the heading of the new page, and a polite status says "Balança cadastrada. O identificador está nesta página."

## Acceptance criteria covered

None (no feature spec). Derived from `weighing`: the name is required and unique among the scales not removed; the responsible is required and must be a member who can read the company's tickets (`invalid_responsible`); only the name and the responsible can change; a removed scale accepts no tickets; the automation names the scale by its id.

## Open points

- The identifier is the scale's id: the docs say the automation sends `scale_id` but not where its operator reads it. This page is the proposal; if the technician needs it elsewhere (a printed sheet, a key's page), only the copy button moves.
- The list of eligible responsibles when the editor can not read members is Q28 in `design-system.md`, 14.2: the API has no route for the eligible members, so the screen is designed as Q28's option A.
- Nothing else is assumed: the routes, bodies, and codes are the module's own (the module is in `backend/openapi.json`). The "last ticket received" of Q32 is on the list (`scales.md`), not on this page.
