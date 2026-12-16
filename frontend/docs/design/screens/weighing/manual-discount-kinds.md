# Tipos de desconto do ticket manual

**Route:** `/balanca/tipos-de-desconto` · **Layout:** App · **Users:** the owner and the member with `discount_alias:update` (register, rename, mark moisture, remove); the office clerk and anyone who creates a manual ticket (see the list only) · **Permission to open:** the owner, or a member with any of `manual_ticket:create`, `ticket:read`, `discount_alias:read` (the permissions that read the list, ADR 0049 D6) · **Permission to change:** the owner or `discount_alias:update` (Q-16 (a), decided 2026-12-16); `useCan('discount_alias:update')` is already true for an owner (`permissions-errors.md` 8) · **Company kind:** grain merchant only (a farm gets `NotAvailableState`)

Rules: `docs/product/features/manual-ticket.md` (#132, slice S2: AC-12, Q-16), ADR 0049 D6 (`docs/adr/0049-manual-tickets-storage-model.md`, proposed; the API names below are its). Patterns: `design-system.md` 6.1, 6.2, 6.3, 6.4, 6.5, 6.6, 6.8, 8, 9, 10. Sibling: `discount-aliases.md` (the scale's codes, same "É umidade" switch), `ticket-manual-discounts.md` (where the kinds are chosen).

## Purpose

A manual ticket has no scale, so nobody sends it the names of its discounts. The company keeps its own short list: Umidade, Impureza, Quebra and whatever its paper tickets carry. Each kind is typed here once; the clerk then **picks** it when she types the discounts of an inbound manual ticket.

One kind can be marked **É umidade**. It counts exactly as a scale code marked moisture: the ticket's grain counts as grain that went through the dryer (`screens/drying/cost.md`) and the drying and cleaning fee reads it. Changing the mark counts only for the next tickets; tickets already saved do not change (decided 2026-12-16, D-2; see the contradiction in Open points).

Two jobs, one page: **managing** (who may) and **seeing** (everyone else). Everyone who can open the page sees the same list; the difference is only that the controls to change it are absent for those who may not, and the page says so in words (Q-16 (a), decided).

Not on this page: the scale's discount codes (`discount-aliases.md`; they arrive with the scale's tickets and are never edited by name), which tickets use a kind (the API does not say), and an "inactive" state (decided 2026-12-16: a kind is only renamed, never deactivated).

## Who sees what

| Part | Manages (owner, or `discount_alias:update`) | Sees only |
|---|---|---|
| Notice "Você só pode ver esta lista" | absent | shown, always (not dismissible) |
| Button "Cadastrar tipo" | shown | absent |
| "É umidade" | a `Switch` with the word "Sim" or "Não" | only the word "Sim" or "Não" |
| Row menu (Renomear, Remover) | shown | absent (the column does not exist) |
| Empty state | invites to register | says who can register |
| Notice "Nenhum tipo está marcado como umidade" | text only | text plus who to ask |

The read-only state is **permanent text on the page**, not a disabled control: a disabled button would not say why.

## Layout

Desktop, a manager:

```
+------------------------------------------------------------------------------+
| Tipos de desconto do ticket manual                          [ Cadastrar tipo ]|
| 3 tipos                                                                      |
| Os tipos de desconto que você escolhe ao digitar um ticket manual de         |
| entrada. O que está marcado como umidade conta para a secagem e para a       |
| cobrança de secagem e limpeza, como na balança. Mudar a marca vale só para   |
| os próximos tickets; os já lançados não mudam.                               |
|                                                                              |
| (i) Nenhum tipo está marcado como umidade.                                   |
|     Sem isso, a secagem não conta nenhum ticket manual.                      |
|                                                                              |
| [ (lupa) Buscar pelo nome do tipo (x) ] [ Umidade: Todos v ]  Limpar filtros |
| +--------------------------------------------------------------------------+ |
| | Tipo                                  É umidade                          | |
| |--------------------------------------------------------------------------| |
| | Impureza                              (o ) Não                      [...]| |
| | Quebra técnica                        (o ) Não                      [...]| |
| | Umidade                               ( o) Sim                      [...]| |
| +--------------------------------------------------------------------------+ |
+------------------------------------------------------------------------------+
```

Desktop, someone who only sees (no button, no menu, no switch):

```
+------------------------------------------------------------------------------+
| Tipos de desconto do ticket manual                                           |
| 3 tipos                                                                      |
| Os tipos de desconto que você escolhe ao digitar um ticket manual de ...     |
|                                                                              |
| (i) Você só pode ver esta lista                                              |
|     Para cadastrar, renomear, marcar ou remover um tipo, peça a um dono da   |
|     companhia ou a quem tem a permissão Editar em Descontos da balança.      |
|                                                                              |
| [ (lupa) Buscar pelo nome do tipo (x) ] [ Umidade: Todos v ]  Limpar filtros |
| +--------------------------------------------------------------------------+ |
| | Tipo                                  É umidade                          | |
| | Impureza                              Não                                | |
| | Quebra técnica                        Não                                | |
| | Umidade                               Sim                                | |
| +--------------------------------------------------------------------------+ |
+------------------------------------------------------------------------------+
```

Phone (360 px): the title, then the button "Cadastrar tipo" full width at 44 px under the description (managers); the notice; the search, and "Umidade" below it. Each kind is a list item: the name on the first line; below it the label "É umidade" at the left and, at the right, the switch with "Sim" or "Não" (the whole line is a 44 px target; for a reader only, the word); the row's menu button "Ações de {tipo}" at the top right of the item, 44 px.

## Components

`PageHeader` (action "Cadastrar tipo"), `Alert` (`info`, two notices), `FilterBar` (`SearchInput`, `Select`, "Limpar filtros", 6.26: two controls, so both stay inline), `DataTable` with `mobileRow` and the pager, `Switch` (with the word beside it), `DropdownMenu` (row menu), `Dialog` (register, rename), `Field`, `Input`, `Checkbox` (in the register dialog; a `Switch` is only for what applies at once, 5.1), `ConfirmDialog` (`simple`, remove), `Empty`, `Skeleton`, `Spinner`, `RequirePermission`, `ForbiddenState`, `NotAvailableState`. Nothing new is created.

## Notices

| Notice | When | Text |
|---|---|---|
| "Você só pode ver esta lista" | the member lacks `discount_alias:update` and is not an owner | `Alert` `info`, icon `Eye`. Title "Você só pode ver esta lista"; text "Para cadastrar, renomear, marcar ou remover um tipo, peça a um dono da companhia ou a quem tem a permissão Editar em Descontos da balança." |
| "Nenhum tipo está marcado como umidade" | the company has at least one kind and none is marked (`GET /manual-discount-kinds?moisture=true&per_page=1`, `meta.total` 0, and an unfiltered `per_page=1` with a total above 0; read whatever the filters say). A failed read draws nothing | `Alert` `info`, `role="status"`. Title "Nenhum tipo está marcado como umidade."; text "Sem isso, a secagem não conta nenhum ticket manual." Without `discount_alias:update` the text goes on: "Peça a um dono da companhia ou a quem pode editar os descontos para marcar." |

When both show, the "só pode ver" notice is first.

## Filters

No default filter. The order is the API's (`normalized_name, id`, A to Z), 20 per page.

| Control | Label / placeholder | Options | URL | API parameter |
|---|---|---|---|---|
| Search | placeholder "Buscar pelo nome do tipo"; hidden label "Buscar tipos"; 300 ms debounce; the `Input` takes up to 60 characters | free text | `busca` | `search` |
| Umidade | "Umidade: Todos" | Todos; Só os marcados como umidade (`true`); Só os não marcados (`false`) | `umidade` | `moisture` |

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Tipo | the name | left | `name` |
| É umidade | managers: a `Switch` and beside it "Sim" (on) or "Não" (off); others: only the word | left | `moisture` |
| (actions) | managers only: the menu button "Ações de {tipo}" with Renomear and Remover | right | none |

The first column is plain text: a kind has no page. The switch's accessible name is "É umidade: {tipo}", read with its state; the word beside it is the second signal besides position and color. The API fields not named here (`id`, dates) are not shown.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open; search; filter; page | changes the URL, then the query | `GET /manual-discount-kinds?page=&per_page=&search=&moisture=` → `{ data: [{ id, name, moisture, … }], meta }` (pagination and the item's fields are confirmed against `schema.ts` when the API is built) |
| Turn the switch (manager) | shows the new state at once, sends it, keeps it on success: toast "Tipo marcado como umidade." (on) or "Tipo desmarcado." (off). That switch is disabled while the request runs. On any error it goes back to what it was and the API's message is a toast (a 403 also refreshes the permissions, 8) | `PATCH /manual-discount-kinds/{id}` with `{ moisture }` |
| Cadastrar tipo (manager) | opens the register `Dialog` (below) | none |
| Renomear (manager) | opens the rename `Dialog` (below) | none |
| Remover (manager) | opens the `ConfirmDialog` (below) | none |
| Limpar filtros | clears `busca` and `umidade` | the list call |

As on `discount-aliases.md`, a row turned on while the list is filtered to "Só os não marcados" stays until the next read.

### Register dialog

```
+--------------------------------------------------------------+
| Cadastrar tipo de desconto                              [x]  |
| O nome aparece na lista de descontos do ticket manual.       |
|                                                              |
| Nome do tipo                                                 |
| [ Umidade_________________________ ]  8/60                   |
| Por exemplo: Umidade, Impureza, Quebra.                      |
|                                                              |
| [ ] É umidade                                                |
|     Conta para a secagem e para a cobrança de secagem e      |
|     limpeza.                                                 |
|                                                              |
|                          [ Cancelar ]  [ Cadastrar ]         |
+--------------------------------------------------------------+
```

| Field | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Nome do tipo | single-line `Input`, `autocomplete="off"`, trimmed; a pasted line break becomes a space and other control characters are dropped as typed; counter "0/60" shown from 48 | yes | empty | "Informe o nome do tipo." · "Use pelo menos 3 caracteres." · "Use no máximo 60 caracteres." · the API's 409 `manual_discount_kind_name_in_use` under the field: "Já existe um tipo de desconto com este nome." (the comparison ignores accents, capitals, and punctuation, so "umidade" and "Umidade." are the same name) | `name` |
| É umidade | `Checkbox` with helper | no | off | none | `moisture` |

"Cadastrar" (`default`; pending: `Spinner` and "Cadastrando…", both buttons disabled) sends `POST /manual-discount-kinds` and, on 201, closes, puts the new row in the list and shows the toast "Tipo de desconto cadastrado." Enter in the name submits. Focus starts on the name; on close it returns to "Cadastrar tipo". Dirty and closed by Esc or "Cancelar": closes without asking (one short field).

### Rename dialog

Title "Renomear tipo de desconto"; description "O nome novo aparece em todos os tickets, inclusive nos já lançados."; the same "Nome do tipo" field filled with the current name, the same rules and messages; buttons "Cancelar" and "Salvar" (pending "Salvando…"). `PATCH /manual-discount-kinds/{id}` with `{ name }`; on 200 the toast "Tipo de desconto renomeado." "Salvar" is disabled while the name is unchanged. The "É umidade" mark is not in this dialog: it has its switch.

### Remove confirmation (`simple`, 6.5)

Title "Remover o tipo {nome}?"; body "Ele sai da lista de tipos. Só dá para remover um tipo que nenhum ticket usou. Esta ação não pode ser desfeita."; buttons "Cancelar" and "Remover" (`destructive`; pending "Removendo…"). `DELETE /manual-discount-kinds/{id}`; on success the toast "Tipo de desconto removido." The API refuses a kind used by a ticket: 422 `manual_discount_kind_in_use`, shown as an `Alert` inside the dialog with the API's message, "Este tipo de desconto está em tickets e não pode ser removido."; the dialog stays open, and "Remover" is disabled for that kind until the page is read again. A 404 (someone removed it first) closes the dialog and refreshes the list.

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header, the notice slot, the filter bar, 6 skeleton rows (4 list items on a phone) |
| Loading, again | rows at `opacity-60`, `aria-busy` |
| Empty, no kind, manager | `Empty`, icon `Percent`, title "Nenhum tipo de desconto ainda", text "Cadastre os tipos que o ticket de papel traz (umidade, impureza, quebra…). Eles aparecem na hora de digitar um ticket manual.", button "Cadastrar tipo" |
| Empty, no kind, sees only | the same `Empty`, text "Peça a um dono da companhia ou a quem pode editar os descontos para cadastrar o primeiro tipo. Sem tipos, o ticket manual é registrado sem descontos.", no button |
| Empty, filtered | `Empty`, icon `SearchX`, "Nada encontrado", "Nenhum desconto corresponde à busca ou aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.", "Limpar filtros" (the words of `discount-aliases.md`) |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| Switch refused / network failure | the switch returns; toast with the API's message, or "Sem conexão com o servidor. Confira a internet e tente de novo." |
| Dialog refused | 409 under the field; 422 `invalid` under its field; any other code a toast and the dialog stays |
| 403 on a change | toast with the API's message; the permissions are read again (8); if the permission is gone, the page becomes the "só pode ver" version |
| No permission to open | `ForbiddenState` "Você não tem permissão para ver os tipos de desconto." |
| Not available (farm) | `NotAvailableState` |

## Responsive

360 px as above: one column; dialogs open as bottom sheets with the name at 44 px and `text-base`; the footer stacks with "Cadastrar" on top. From 768 px the table shows its columns and the dialogs are centered.

## Accessibility

- `caption` "Tipos de desconto do ticket manual"; the result count is announced politely after a filter changes ("3 tipos").
- The switch is a real `role="switch"` named "É umidade: {tipo}"; Space toggles; focus stays on it after the change. For a reader, "Sim" or "Não" is plain text in the cell.
- The "só pode ver" notice is text with an icon, read in order before the table; the missing controls are not hidden by CSS but not rendered, so a screen reader is never told about a button it cannot use.
- The name error is tied to the field with `aria-describedby`; the first invalid control takes focus; the 422 `Alert` of the remove dialog is `role="alert"`.
- Menu button 44 px on phones, at least 32 px on desktop.

## Acceptance criteria covered

`docs/product/features/manual-ticket.md`: **AC-12** (the company's list of discount kinds for manual tickets, registered by users; a kind marked moisture counts for `drying` and the fee as a scale code does). **Q-16 (a)**: only the owner or `discount_alias:update` manages; the others choose from the list, and the page shows it.

## Proposed texts

D-1 to D-32 were **approved by the user on 2026-12-16**; D-2, D-19, and D-32 carry the user's changes, shown below. Numbers are those of the design report of 2026-12-16 (`D-n`); texts reused from `discount-aliases.md` and the other specs are not numbered.

| D | Where | Text |
|---|---|---|
| D-1 | title, table caption | Tipos de desconto do ticket manual |
| D-2 | description | Os tipos de desconto que você escolhe ao digitar um ticket manual de entrada. O que está marcado como umidade conta para a secagem e para a cobrança de secagem e limpeza, como na balança. Mudar a marca vale só para os próximos tickets; os já lançados não mudam. |
| D-3 | count under the title | {n} tipos / 1 tipo |
| D-4 | read-only notice, title | Você só pode ver esta lista |
| D-5 | read-only notice, text | Para cadastrar, renomear, marcar ou remover um tipo, peça a um dono da companhia ou a quem tem a permissão Editar em Descontos da balança. |
| D-6 | moisture notice, title | Nenhum tipo está marcado como umidade. |
| D-7 | moisture notice, text | Sem isso, a secagem não conta nenhum ticket manual. |
| D-8 | search | Buscar pelo nome do tipo (placeholder) · Buscar tipos (hidden label) |
| D-9 | button | Cadastrar tipo |
| D-10 | register dialog, title | Cadastrar tipo de desconto |
| D-11 | register dialog, description | O nome aparece na lista de descontos do ticket manual. |
| D-12 | field label | Nome do tipo |
| D-13 | field helper | Por exemplo: Umidade, Impureza, Quebra. |
| D-14 | checkbox helper | Conta para a secagem e para a cobrança de secagem e limpeza. |
| D-15 | buttons | Cadastrar · Cadastrando… |
| D-16 | field error | Informe o nome do tipo. |
| D-17 | toast | Tipo de desconto cadastrado. |
| D-18 | rename dialog, title | Renomear tipo de desconto |
| D-19 | rename dialog, description | O nome novo aparece em todos os tickets, inclusive nos já lançados. |
| D-20 | toast | Tipo de desconto renomeado. |
| D-21 | toasts of the switch | Tipo marcado como umidade. · Tipo desmarcado. |
| D-22 | remove, title | Remover o tipo {nome}? |
| D-23 | remove, body | Ele sai da lista de tipos. Só dá para remover um tipo que nenhum ticket usou. Esta ação não pode ser desfeita. |
| D-24 | toast | Tipo de desconto removido. |
| D-25 | empty, title | Nenhum tipo de desconto ainda |
| D-26 | empty, manager | Cadastre os tipos que o ticket de papel traz (umidade, impureza, quebra…). Eles aparecem na hora de digitar um ticket manual. |
| D-27 | empty, sees only | Peça a um dono da companhia ou a quem pode editar os descontos para cadastrar o primeiro tipo. Sem tipos, o ticket manual é registrado sem descontos. |
| D-28 | no permission | Você não tem permissão para ver os tipos de desconto. |
| D-29 | accessible names | É umidade: {tipo} · Ações de {tipo} |
| D-30 | sidebar entry | Tipos de desconto |
| D-31 | API 409, shown as it comes | Já existe um tipo de desconto com este nome. |
| D-32 | API 422, shown as it comes | Este tipo de desconto está em tickets e não pode ser removido. |

## Open points

- Decided 2026-12-16: a kind is only renamed, with no "deactivate" (Q-S2-1 closed); the page does not list who holds the permission to edit (Q-S2-5 closed).
- **Contradiction with ADR 0049 D6 (for the Architect, not decided by design):** D6 says a change of the moisture mark counts for every ticket with that kind, past ones included, and that tickets keep the name they were saved with. The user's texts D-2 and D-19 say the opposite: the mark counts only for the next tickets, and a new name shows on every ticket. D-19 is simple (read the kind's current name). D-2 needs the moisture mark kept per discount (or a date), which the ADR does not have.
- **Q-S2-2.** Whether the API gives the page a count of tickets per kind (to say "Em uso" and to disable "Remover" before the refusal).
- The API's pagination and item fields are confirmed against `schema.ts` when the contract is built.
