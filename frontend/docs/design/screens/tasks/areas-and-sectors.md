# Áreas e setores

**Route:** `/tarefas/areas` · **Layout:** App · **Desktop-first** · **Users:** the owner or manager (sets up how the company is organized for tasks and for the inspection), the office clerk; any member can read it · **Permission to open:** every member (reading areas and sectors needs no permission); the sidebar entry shows to an owner or a holder of any `sector:*`; the buttons need `sector:create`, `sector:update`, `sector:delete`

Rules: `backend/crates/tasks/docs/areas-and-sectors.md` (Area, Sector, Usecases, Errors), tasks-and-routines **AC-13**, decision 1. Patterns: `design-system.md` 6.1, 6.4, 6.5, 6.6, 8, 9.

## Purpose

The company's map. An **área** (Barracão, Animais, Silos e Armazenagem) groups the **setores** that are inspected; each setor has who looks after it, what to look at, and how often it is visited. Tasks and routines name an área and, optionally, a setor; the daily round goes sector by sector. One list per company serves tasks and the inspection (decision 1).

A company starts with no área. The first screen offers the names of the sheets so the owner starts with a tap, not a blank page.

## Layout

```
+------------------------------------------------------------------------------------+
| Áreas e setores                               [ Nova área ]  [ + Novo setor ]      |
| 6 áreas · 14 setores                                                               |
| As áreas organizam as tarefas e a vistoria. Cada setor diz quem cuida dele e de    |
| quantos em quantos dias é visitado.                                                |
|                                                                                    |
| Barracão                                              2 setores            [⋯]    |
| +--------------------------------------------------------------------------------+ |
| | Setor        Responsáveis      Vistoria        O que olhar                [..] | |
| | Galinheiro   João, Pedro       Todo dia        Comedouros, água, ovos     [..] | |
| | Oficina      Pedro             A cada 7 dias   Ferramentas no lugar       [..] | |
| +--------------------------------------------------------------------------------+ |
|                                                                                    |
| Animais                                               Nenhum setor         [⋯]    |
|   Cadastre o primeiro setor desta área.   [ Cadastrar setor ]                      |
| ...                                                                                |
+------------------------------------------------------------------------------------+
```

- Each área is an `h2` section with its name, the count of setores, and a `DropdownMenu` `[⋯]` named "Ações da área {nome}": Renomear, Cadastrar setor, Ver histórico, and, after a `Separator`, Remover (in `text-destructive`). The areas come in the API's order (by name).
- Inside it, a small table of its setores (the API orders setores by the area's name, then the setor's name).
- The header buttons: **Novo setor** is the primary (`default`, `Plus`) when at least one área exists; **Nova área** is `outline`. With no área the primary is **Nova área** and "Novo setor" is not drawn (a setor needs an área).
- Phone (360 px): the buttons go under the title (primary full width); each setor is a list row: the name as a link, "Responsáveis: João, Pedro" and "Todo dia" below in `text-muted-foreground`, the actions button at the top right. "O que olhar" is on the setor's page, not on the row.

## First use (no área)

```
+------------------------------------------------------------------------------+
| (icon) Nenhuma área cadastrada                                               |
| As áreas organizam as tarefas e a vistoria. Marque as que fazem sentido para |
| a sua companhia. Você pode mudar os nomes depois.                            |
|                                                                              |
| [x] Barracão   [x] Animais   [x] Sede   [x] Campo   [x] Frota   [x] Silo     |
| Outra área                                                                   |
| [______________________] [ Adicionar ]                                       |
|                                                                              |
|                                       [ Criar 6 áreas ]                      |
+------------------------------------------------------------------------------+
```

- The suggestions come from the company's kind (the names the sheets use): a **farm** gets Barracão, Animais, Sede, Campo, Frota, Silo; a **cerealista** gets Silos e Armazenagem, Balança e Recepção, Pátio e Limpeza, Escritório, Manutenção, Geral. All start checked; "Outra área" adds a typed name as one more checked option.
- The button is "Criar {n} áreas" ("Criar 1 área"; disabled with none checked). It creates them **one by one** (`POST /areas` for each), the names in the order shown, and the button reads "Criando… {k} de {n}". The creation stops at the first failure that is not a repeated name, and the areas already created stay (nothing is undone): `Alert` (destructive) "Criamos {k} de {n} áreas. {mensagem da API}" with "Tentar de novo" for the rest. A 409 `area_name_in_use` marks only that option ("Já existe uma área com este nome.") and the creation goes on.
- For a member without `sector:create` the card shows only the first sentence and "Peça a um dono para cadastrar as áreas."; no checkboxes.
- Only a company with no área sees this card. It is also what "Cadastrar áreas" in the forms of tasks and routines leads to.

## Components

`PageHeader`, one section per área (`h2` + `DropdownMenu` + `Table`), `Dialog` (the área), `ConfirmDialog` (`simple`), `Checkbox` group for the first use, `Empty`, `Alert`, `Skeleton`, `Button`, `RequirePermission`.

## Columns of an área's table

| Column | Content | Alignment | API field |
|---|---|---|---|
| Setor | the name, as a link to `/tarefas/setores/{id}` (plain text for who cannot even read; everyone can) | left | `name` |
| Responsáveis | the caretakers' labels with the marks of `employee-responsibles.md` ("(não é mais membro)", "(sem acesso)", "(desligado)", "Funcionário removido"; a purged member is "—" read as "pessoa removida"); "Sem responsável" in `text-muted-foreground` when none | left | `caretakers` |
| Vistoria | "Todo dia" (1) or "A cada {n} dias" | left | `frequency_days` |
| O que olhar | the text cut at 2 lines (the full text in the setor's page) | left | `what_to_look_at` |
| (Ações) | `MoreHorizontal` menu named "Ações do setor {nome}" | right | — |

## Row actions (setor)

| Item | Visible when | What it does |
|---|---|---|
| Editar (or "Ver" without `sector:update`) | always | goes to `/tarefas/setores/{id}` |
| Ver observações | owner or `observation:read` | `/tarefas/observacoes?setor={id}` |
| Ver histórico | owner or `change_record:read` | `/auditoria/alteracoes?entidade=sector&registro={id}` |
| Remover | owner or `sector:delete`; after a `Separator`, `text-destructive` | the confirmation below |

**Remover o setor (`simple`):** title "Remover o setor {nome}?"; text "Ele sai da vistoria e não recebe mais observações, tarefas nem rotinas. O que já foi registrado continua com o nome dele. Esta ação não pode ser desfeita."; buttons "Cancelar" and "Remover" (pending "Removendo…"). Success: toast "Setor removido." and the list reloads. Call `DELETE /sectors/{id}` (`tasks_sector_remove`).

## The área's dialog (new and rename)

```
+--------------------------------------------------------------+
| Nova área                                               [x]  |
| Um grupo de setores, como Barracão ou Silos e Armazenagem.   |
|                                                              |
| Nome                                                         |
| [____________________________________________]              |
|                                                              |
|                         [ Cancelar ] [ Cadastrar área ]      |
+--------------------------------------------------------------+
```

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Nome | `Input`, up to 200 characters, autofocus | yes | empty; the current name when renaming | "Informe o nome da área." · "Use até 200 caracteres." · from the API, 409 `area_name_in_use`: "Já existe uma área com este nome." (under the field, focused) | `name` |

Renaming: title "Renomear a área {nome}", button "Salvar" (`PATCH /areas/{id}` with `name`, `tasks_area_update`), toast "Alterações salvas.". Creating: `POST /areas` (`tasks_area_register`), toast "Área cadastrada.". `sm:max-w-md`; Esc and the close button close it without a question.

**Remover a área (`simple`):** title "Remover a área {nome}?"; text "Ela sai das listas. As tarefas e as rotinas que a usam continuam com o nome dela. Esta ação não pode ser desfeita."; buttons "Cancelar" and "Remover". Call `DELETE /areas/{id}` (`tasks_area_remove`); toast "Área removida.". If the API refuses with 422 `area_in_use`, its message ("Esta área tem setores ativos. Desative os setores antes.") appears in an `Alert` inside the dialog, which stays open, with the line "Remova os setores da área ou mude-os para outra área e tente de novo." and the button "Fechar".

## Actions

| Action | What it does | Call |
|---|---|---|
| Open | reads the areas and the setores, and groups the setores by área on the screen | `GET /areas?per_page=100` (`tasks_area_list`) and `GET /sectors?per_page=100` (`tasks_sector_list`) |
| Nova área / Renomear / Remover área | the dialogs above | `POST/PATCH/DELETE /areas` |
| Novo setor | goes to `/tarefas/setores/novo` (and `?area={id}` from an área's menu or its "Cadastrar setor") | none |
| Remover setor | the confirmation above | `DELETE /sectors/{id}` |
| Criar áreas (first use) | creates the checked suggestions one by one | `POST /areas` for each |

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header; 2 skeleton sections with 3 rows |
| Loading, again | sections at `opacity-60`, `aria-busy` |
| No área | the first-use card above |
| An área with no setor | "Nenhum setor nesta área." and, for who may, the `link` button "Cadastrar setor" |
| Read-only (a member with no `sector:*`) | the same sections without buttons or menus except "Ver"; an `Alert` (info) "Você pode ver as áreas e os setores, mas não pode alterá-los." |
| Error | `Alert` (destructive) with the API's message and "Tentar de novo" |
| Success | toasts "Área cadastrada." · "Alterações salvas." · "Área removida." · "Setor removido." |
| Count | under the title: "6 áreas · 14 setores" ("1 área · 1 setor") |

## Responsive

360 px as above; the dialog is full width with the footer stacked (6.4). From 768 px the setor tables fit without scrolling (4 columns and the menu).

## Accessibility

- Each área's table has a hidden `caption` ("Setores de {área}"); the first column is the link; the last header is the hidden text "Ações".
- "Todo dia" and "A cada 7 dias" are words; "Sem responsável" is text. The `h2` of an área is the name and the count is in the same heading's description.
- The suggestions are a `fieldset` with a legend "Áreas para criar"; each is a checkbox with its name; the progress of the creation is a polite status ("Criando… 3 de 6") and the result "6 áreas criadas.".
- After a removal focus goes to the page heading.

## Acceptance criteria covered

**AC-13**: the repeated sector name (409 `sector_name_in_use`, in `sector-form.md`), 4 caretakers, a frequency of 0, and an área with setores that cannot be removed (`area_in_use`, here).

## Open points

- "Nova tarefa neste setor" is not offered in the setor's menu: the task form has no link parameters in this version. If the manager wants it, add `area` and `setor` presets to `task-form.md`. Recommendation: leave it out.
- The sheet's names are only suggestions; there are no suggestions for setores (the module's docs name none).
