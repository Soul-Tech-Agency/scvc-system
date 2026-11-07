# Employees without login as responsibles: picker and marks (#77)

**Not a route.** The shared picker `ResponsibleCombobox` and the person marks ("sem acesso", "desligado", "Funcionário removido") used by the task screens, and, in slice 2, by the sector, the routine, and their runs. Each screen spec keeps its own layout and points here for the picker and the marks. · **Phone-first** (6.22) where the screen is (the observation's action, Minhas tarefas); desktop-first where the screen is (the list, the summary). · **Company kinds:** `Farm`, `GrainMerchant`.

**Spec:** `docs/product/features/tasks-employees.md` (`build/po-tasks-employees` @ a142a3d9), AC-1 to AC-15. **ADR:** 0021 (`build/arch-tasks-employees` @ e537cf1f), Decisions 4 to 6; **Delta 2** @ 5a1735d8 answered D-1 to D-5 (see "Answered" at the end). **Rules not copied here:** `backend/crates/tasks/docs/tasks.md`, `routines.md`, `areas-and-sectors.md`. **Patterns:** `design-system.md` 6.12 (pickers), 6.9 (badges), 6.20 (steps), 6.22 (phone-first), 8 (permissions).

> **PROVISIONAL.** The user has not answered Q-1 to Q-4 (nor Q-5). This spec follows the PO's recommendation **(a)** of each, as ADR 0021 does. Each part that depends on an answer is marked **[Q-n]**, with what changes under (b). The ADR is a proposed draft: field names follow its Decisions 4 and 5 and are confirmed against `openapi.json` when the backend is built.

## The person, as the screen sees it

A responsible is a **person reference** `{ kind, id }` (ADR 0021 Decision 1): `kind = "member"` (a member who is not an employee; `id` is the user id) or `kind = "employee"` (`id` is the employee's partner id, the same before and after a login is linked, a termination, or a rehire). The screen never builds one from a user id: it uses what `GET /tasks/people` and the task give back.

- **One person, once.** João, an employee with login, comes from the API as one `employee` entry with `access: true`. The screen never shows a second "João" and never merges entries itself (the API does it).
- **The screen compares references by `kind` + `id`**, never by name (two employees may share a name).

## The marks (one rule for every screen)

The marks are **text after the name**, as "(não é mais membro)" already is (task.md, Accessibility: "(não é mais membro)" is text). No color, no icon, no badge: they are read aloud as written and survive print and dark mode. The frontend has one function for them (`personLabel`, local to `features/tasks`), so every screen writes the same words.

| Responsible from the API | Shows | Hidden text for screen readers |
|---|---|---|
| `kind: member`, `status: active` | "João Silva" | — |
| `kind: member`, `status: removed`, name present | "Maria Souza (não é mais membro)" (as today, #35 AC-8) | — |
| `kind: member`, name `null` (user purged) | "—" | "pessoa removida" (as today) |
| `kind: employee`, `status: active`, `access: true` | "Luiz Rocha" | — |
| `kind: employee`, `status: active`, `access: false` | "Pedro Lima (sem acesso)" | — |
| `kind: employee`, `status: terminated` | "Pedro Lima (desligado)" — the termination wins: "sem acesso" is not added | — |
| `kind: employee`, name `null` (partner purged, AC-9) | "Funcionário removido" (whatever the status) | — |
| `kind: employee`, `hidden: true` (no other key) | "Funcionário (oculto)" — defensive only: the API sends this shape to assistant connections without full access [Q-5 (a)], never to the web screens | — |

- **"(sem acesso)"** means "this person does not open the system", not a fault. It is never a warning color and never a link to fix it: linking an account is done in the employee's page (#34) by whoever may, and is not offered from here.
- **"(desligado)"** is the fixed mark of the spec (AC-7), in the masculine as the system's other fixed marks ("removida" belongs to the area); it is not inflected by the person.
- **Lists that truncate** (the first two names and "+{n}") keep the mark with the name it belongs to; the full list in `title` and in the accessible name carries the marks too: "Responsáveis: João Silva, Pedro Lima (sem acesso), Luiz Rocha (sem acesso)".

## `ResponsibleCombobox` (local to `features/tasks`)

Chooses the responsibles of a task (slice 1) and, in slice 2, the caretakers of a sector and the responsibles of a routine [Q-4]. It is `MemberCombobox` of 6.12 in everything (trigger, `Popover` + `Command`, chips, `max`, keyboard, the bottom `Sheet` with "Concluir" on phones, `h-11` targets), with a different source, value, and option. `MemberCombobox` stays for "Quem pediu", the author filters, and every other module.

- **Source:** `GET /tasks/people?search=` → `{ data: [ { kind, id, name, access } ] }` (ADR Decision 4, Delta 2 L3), ordered by name. The search is the API's (`search`, debounced 300 ms); at most 20 options are listed, with "Digite para encontrar outros." under them when there are more, as in 6.12. The list holds the members now and the **current** employees only (admitted on or before today, not terminated, not removed; AC-3), so a person who may not be chosen is never an option.
- **Value:** an array of `{ kind, id }` in the order chosen, sent as `responsibles` (ADR Decision 5). The screen never sends `responsible_ids` once it moves to this picker, and never both.
- **Each option shows** the name and, for `access: false`, the mark **"sem acesso"** after it in `text-muted-foreground` `text-sm` (it wraps under the name on a narrow phone). The option's accessible name is "Pedro Lima, sem acesso". No CPF, phone, function, dates, or the word "funcionário": the API sends none of it, and the picker shows what the person needs to choose (AC-2).
- **Chips** (multiple): the label of the marks table ("Pedro Lima (sem acesso)"), and an `X` named "Remover Pedro Lima dos responsáveis". A chip already on the record whose person is no longer an option (a member who left, a terminated or purged employee) stays with its mark and **can only be removed**, as a former member does today; it is never offered again.
- **Labels:** placeholder "Escolha os responsáveis"; the search label "Buscar pessoa"; the count announced "1 pessoa" · "{n} pessoas"; at the limit "Escolha no máximo 10 responsáveis." (the screen sets `max` and the text).
- **Nothing found:** "Nenhuma pessoa encontrada." and below, in `text-muted-foreground`: "Funcionários desligados ou com admissão futura não aparecem." (the user's first report was "não pega os funcionários": the line explains the one rule that hides an employee, without opening the employees' screen).
- **Loading, error:** as 6.12 (3 skeleton options; "Não foi possível carregar. Tentar de novo.").
- **No permission to read the list** (403): see "Who reads the list" below.

```
Desktop, open, three chosen                     Phone 360 px, bottom Sheet
+---------------------------------------------+ +------------------------------+
| Responsáveis                                | | Responsáveis           [X]   |
| [João Silva x] [Pedro Lima (sem acesso) x]  | | [Buscar pessoa............]  |
| [Luiz Rocha (sem acesso) x]          [v]    | |                              |
| +-----------------------------------------+ | | [x] João Silva               |
| | Buscar pessoa                           | | | [x] Luiz Rocha               |
| | [x] João Silva                          | | |     sem acesso               |
| | [x] Luiz Rocha  sem acesso              | | | [ ] Maria Souza              |
| | [ ] Maria Souza                         | | | [x] Pedro Lima               |
| | [x] Pedro Lima  sem acesso              | | |     sem acesso               |
| +-----------------------------------------+ | |                              |
| Quem tem acesso vê a tarefa em Minhas       | | 3 pessoas escolhidas         |
| tarefas. Quem está sem acesso não recebe    | | [        Concluir         ]  |
| aviso: combine com a pessoa.                | +------------------------------+
+---------------------------------------------+
```

### Who reads the list

**Any member of the company** (ADR 0021 Delta 2, D-1; an integration key gets 403), as `GET /member-names`: the list carries names and `access` only. So the task form, a finding's action (`observation:create`, or a responsible of the linked task or run), and the "Responsável" filter (`task:read`; `routine:read` in slice 2) all read it, and there is no "no permission" state.

**Until QA Security (Lince) approves Delta 2**, the frontend keeps one safety: if `GET /tasks/people` answers 403, the control falls back to `MemberCombobox` over `GET /member-names` (members only, sent as `responsible_ids` / `responsible_id`), with the helper "Só aparecem membros com acesso ao sistema.", and the request is not repeated on that page. Once Delta 2 is accepted, the fallback, its helper, and its test are removed.

## Per screen (slice 1)

The screen specs carry these changes; this section is the summary for the engineer.

| Screen | Change |
|---|---|
| `task-form.md` (new and edit) | "Responsáveis" is a `ResponsibleCombobox` (`multiple`, 1 to 10) sending `responsibles`; the new helper; the "nobody with access" note [Q-1]; AC-3's message; chips of terminated or purged employees as former members |
| `task.md` | "Responsáveis" with the marks |
| `tasks.md` | the "Responsáveis" column with the marks; the "Responsável" filter over the people; "Quem saiu da companhia" includes terminated employees (AC-7) |
| `my-tasks.md` | no change of layout: Luiz's tasks show there the day his account is linked (AC-8), from the API |
| `month-summary.md` | one row per person, with the marks; links with the person [Q-2] |
| `observation-form.md` (the action of a finding) | "Responsáveis" is a `ResponsibleCombobox`, with the fallback of "Who reads the list" |
| `task-status-dialogs.md` | "a responsible of the task" is read from the task's `caller_is_responsible` (Delta 2 L2), never by comparing the member's `user_id` with the responsibles' (an employee's `user_id` is always `null` in the output). Who may move is the API's (AC-5); the 403 row already covers a responsible whose account was unlinked |
| `daily-report.md` | names in the report with the marks (the API sends them) |

### The task form (`task-form.md`)

- **Helper under "Responsáveis"** (replaces "Cada responsável vê esta tarefa em Minhas tarefas."): "Quem tem acesso vê a tarefa em Minhas tarefas. Quem está sem acesso não recebe aviso: combine com a pessoa." [Q-3 (a); under (b) the second sentence becomes "Quem está sem acesso recebe a tarefa por WhatsApp."].
- **Nobody chosen has access** [Q-1 (a)]: when at least one person is chosen and every chosen person has `access: false`, a second line appears under the helper, with the `Info` icon and `role="status"`: "Ninguém escolhido tem acesso ao sistema. A situação desta tarefa só muda pelo dono ou por quem pode alterar tarefas." It informs and never blocks the save (AC-5). It goes away as soon as one chosen person has access. Under Q-1 (b) it adds "ou por quem pediu".
- **The consequence line** of step 2 (replaces "…aparece nas tarefas de quem for responsável."): "A tarefa recebe o próximo número e aparece em Minhas tarefas dos responsáveis com acesso."
- **Errors:** 422 `invalid` on `responsibles` shows under the field "Escolha um membro ou um funcionário atual da companhia." (AC-3; the API's text, which replaces "Escolha um membro da companhia."). This happens when a person stopped being current between opening the list and saving: the picker reads the list again when it reopens.
- **Edit:** a terminated employee ("Pedro Lima (desligado)") or a purged one ("Funcionário removido") among the responsibles stays as a chip that can only be removed; the save is blocked by "Escolha pelo menos um responsável." if nobody current remains. Saving with such a chip kept is accepted: the API checks only the people **added** in the `PATCH` (Delta 2, D-3), so the person removes a terminated employee only if he wants to.
- **Duplicate submit:** unchanged (the button is busy while the request runs, 6.20).

### The list (`tasks.md`)

- **Column "Responsáveis":** the first two labels and "+{n}", marks included.
- **Filter "Responsável":** Todos; Eu; the people of `GET /tasks/people` (with "sem acesso" in the options); "Quem saiu da companhia". The URL `responsavel` holds a `user_id` (a member, as today, so old links keep working) or `f.{partner_id}` (an employee); `ex` stays. The call sends `responsible_id` for a user id, `responsible_kind=employee&responsible_id={partner_id}` for `f.`, and `former_responsible=true` for `ex`. "Eu" sends the member's own `user_id` (the API also matches the employee linked to it).
- **"Quem saiu da companhia"** keeps its words and now also lists the tasks of terminated employees (AC-7); the rows show "(desligado)".

### The summary (`month-summary.md`) [Q-2]

- **Rows "Por responsável":** one per person, each with the label of the marks table. Pedro and Luiz without login have their own rows (AC-6); João shows once.
- **Links of the figures:** a current member's row opens `/tarefas?responsavel={user_id}`; a current employee's row (with or without access) opens `/tarefas?responsavel=f.{partner_id}`. Rows of a terminated, removed, or purged person have plain figures, as today.
- The footnote stays: "Uma tarefa de duas pessoas conta uma vez na linha de cada uma e uma vez no total."
- Under Q-2 (b) the rows of employees without access are not sent by the API; the screen needs no change.

## Slice 2 [Q-4]

Built only after the user answers Q-4. Under (b) none of this is done and the three screens keep `MemberCombobox`.

| Screen | Change |
|---|---|
| `sector-form.md` | "Responsáveis pelo setor" is a `ResponsibleCombobox` (`max` 3, "Escolha no máximo 3 responsáveis pelo setor."), sending the caretakers as references |
| `areas-and-sectors.md` | the caretakers' column with the marks |
| `observation-form.md` | the caretakers come marked as today ("Quem cuida do setor vem marcado."), skipping the terminated and removed ones (AC-14); a caretaker without access comes marked too |
| `routine-form.md` | "Responsáveis" is a `ResponsibleCombobox` (1 to 10); helper: "Quem tem acesso vê as execuções em Hoje. Quem está sem acesso não vê: quem pode alterar rotinas conclui por ele." |
| `routines.md`, `routine-runs.md`, `routine-run.md` | the responsibles with the marks; the "Responsável" filter as in the list of tasks |
| `today.md` | no change: a run of an employee without access is in nobody's Hoje (AC-15) |
| `daily-report.md` | "Não feitas" names the run's responsibles with the marks (AC-15) |

## States

| State | What shows |
|---|---|
| Loading the list | 3 skeleton options (6.12) |
| Error | the option "Não foi possível carregar. Tentar de novo." |
| Nothing found | "Nenhuma pessoa encontrada." + "Funcionários desligados ou com admissão futura não aparecem." |
| No permission to read the people (403) | not expected (any member reads it); until Lince approves Delta 2, the fallback to `MemberCombobox` with "Só aparecem membros com acesso ao sistema." |
| Person no longer current on save | 422 under the field: "Escolha um membro ou um funcionário atual da companhia." |
| Only people without access chosen | the `role="status"` note [Q-1] |

## Accessibility

Everything of 6.12 (combobox and listbox roles, `aria-activedescendant`, Esc, Enter, the polite count). In addition:

- The mark is part of the option's and the chip's accessible name ("Pedro Lima, sem acesso"; "Remover Pedro Lima dos responsáveis"), never color or an icon alone (WCAG 1.4.1).
- The "nobody with access" note is a polite status tied to the field with `aria-describedby`, announced once when it appears, not on every change.
- The option's mark uses `text-muted-foreground`, the pair `tokens-color.md` targets at 4.5:1 in both themes; the frontend verifies it with the axe tests there. Chips and the other screens write the mark in the text's own color.
- At 360 px and 200% zoom the option's mark wraps under the name; the chips wrap to new lines; nothing scrolls sideways (WCAG 1.4.10).

## Criteria covered

AC-1 (multiple, as #35), AC-2 (one list, the mark, names only), AC-3 (only current people; the new message), AC-4 (the marks in the task, the lists, the filter), AC-5 [Q-1] (the note; who moves is the API's), AC-6 [Q-2] (summary rows), AC-7 ("(desligado)", "Quem saiu da companhia"), AC-8 (one person; nothing for the screen to merge), AC-9 ("Funcionário removido"). AC-10 (export) and AC-11 (assistant) have no screen. AC-13 to AC-15 [Q-4] in slice 2. AC-12 is the ADR's.

## Open questions

- **Lince (QA Security):** the approval of Delta 2 (D-1 widens who reads the list); then the 403 fallback is removed.
- **Q-1 to Q-5 (user):** this spec follows (a) of each; the marked parts change as written.

## Answered (ADR 0021 Delta 2 @ 5a1735d8)

- **D-1:** `GET /tasks/people` is readable by any member (integration key 403); names and `access` only. Applied in "Who reads the list".
- **D-2:** each summary row is `{ kind, id, name, status, access }` plus the counts; `user_id`/`member` stay on member rows, `user_id` is `null` on employee rows. The summary links use `kind` + `id` as written.
- **D-3:** a `PATCH` that keeps a terminated employee is accepted (only added people are checked). Applied in "The task form".
- **D-4:** an employee with no current record who is not purged is `terminated`: "(desligado)". `active` = has a current record; `removed` = partner purged (name `null`, "Funcionário removido").
- **D-5:** a finding's `action.responsibles` has the same shape (`[{ kind, id }]`, 1 to 10, the same checks); `action.responsible_ids` is still accepted, both together answer 422 on `action.responsibles`.
- **New, Q-5 (a) [provisional]:** on assistant connections without full access each employee responsible is `{ kind: "employee", hidden: true }` and is shown by the assistant as "funcionário (oculto)"; it never reaches the web screens (row added to the marks table, defensive).

## Hand-off

- **Frontend (Esquadro or whom the Maestro names):** E3 of ADR 0021, with MSW over the ADR's shapes until the backend (E2) lands. `ResponsibleCombobox` and `personLabel` are local to `features/tasks`; `MemberCombobox` is unchanged.
- **QA [Frontend] (Retícula):** the marks table row by row; João once; the 403 fallback (while it exists); a responsible employee with login sees the status buttons through `caller_is_responsible`; 360 px and dark; the screen reader names of options and chips.
- **Product Designer (Moldura):** reviews the implemented picker with the engineer and QA.
