# Tasks: employees without login as responsibles

**Status:** **ready**, slices 0, 1 and 2; AC-15 (routines) built in the backend, but the day's report. The user answered **(a)** to Q-1 to Q-5 ("todas a", 2026-11-07, [decisions](../../delivery/decisions.md)). The Software Architect's ruling (AC-12) is [ADR 0021](../../adr/0021-tasks-employee-responsibles.md), **accepted** (build/arch-tasks-employees 3ce5fec3, Deltas 1 to 3). The observation bugs are not in this spec: QA [Frontend] (Retícula) reports them, and they go to the frontend as defects. · **Backlog:** #77 · **Changes:** [tasks-and-routines](tasks-and-routines.md) decision 2 and Out of scope "Employees without access as responsibles" ([tasks, Pending 1](../../../backend/crates/tasks/CLAUDE.md#pending-do-not-implement-until-defined)); AC-2, AC-8, AC-12, AC-13, AC-17, AC-25, AC-30 of #35 · **Modules:** `tasks`; `staff` (current employees, through a port); `party` (names); `data_export`; frontend · **Company kinds:** `Farm`, `GrainMerchant`

Labels: **[confirmed]** the user said it · **[proposal]** my recommendation, stands only after the user's answer, or a PO default where marked · **[assumption]** unchecked · **[blocker]** stops a slice.

## The request [confirmed]

> "identifiquei bugs que tem nas tarefas, não pega os funcionários e também tem que ser possível selecionar mais de uma pessoa ao realizar o trabalho" · "as observações também contém bugs" (user, 2026-11-07)

Clarified with the user (relayed by the Maestro, 2026-11-07):
- "Não pega os funcionários": employees registered **without login** do not appear to pick. That is today's rule (#35 decision 2: members only), so this is a **change of rule**, not a defect.
- "Mais de uma pessoa": "vamos supor, limpar a lagoa, eu quero selecionar mais de uma pessoa que irá realizar a tarefa". It is **at creation, several responsibles**, which #35 AC-1 already allows (1 to 10).
- So the real need: **pick several employees, with or without login, as the responsibles of a task.**

## What exists today [fact]

- A task has 1 to 10 responsibles, all **members** (`responsible_ids` are user ids). The task form and a finding's action use a multi-select picker (`multiple`, up to 10) fed by `GET /member-names`. If the screen does not let one pick several, it is a **defect** for the frontend; Retícula is checking it.
- An employee (#34, `staff`) is a partner of type `Funcionário` with an optional linked account (`user_id`). The cerealista has 3 employees, the farm 3, plus diaristas. Not all have a login. An employee without login appears nowhere in `tasks`.
- Sector caretakers (up to 3) and routine responsibles (1 to 10) are also members only.
- A responsible who is a member sees the task in Minhas tarefas and moves its status without permissions (AC-7). Everyone else needs `task:update` (`routine:update` for runs).
- Messages to a responsible are "not now" (#35 Pending 2).

## Decisions and proposals

| Topic | Proposal | Label |
|---|---|---|
| Who can be picked | members **and current employees without login**, in one list, for tasks, sector caretakers and routines | [confirmed] Q-4 (a) |
| Who moves the status of an employee's task | as today: the owner, `task:update` (`routine:update` for a run), or another responsible of the same task who has a login | [confirmed] Q-1 (a) |
| The month's summary | per responsible as today, employees without login included, each with his own line, by name | [confirmed] Q-2 (a) |
| Telling the employee | not now (#35 Pending 2 stands: revisit after a month of use) | [confirmed] Q-3 (a) |
| Assistant connections with read-only access ("somente consultar") | the employee privacy rule stands: the task shows, the employee shows as "funcionário (oculto)" with no id or name, in the summary too; full access sees the name | [confirmed] Q-5 (a) |
| How a responsible is identified | [ADR 0021](../../adr/0021-tasks-employee-responsibles.md) Decision 1 | [confirmed] ADR accepted |
| What the picker shows of an employee | the name only, marked "sem acesso", to whoever may pick responsibles; no CPF, phone or function | [confirmed] decided by the user 2026-11-27, Phase 0 review, P-105 (was a PO default), like `GET /member-names` (T1) |
| An employee who later gets a login | the same person: his tasks and runs follow him into Minhas tarefas and Hoje, without duplicates | [confirmed] decided by the user 2026-11-27, Phase 0 review, P-105 |
| "Quem pediu" | stays a member (whoever registers, by default) | [confirmed] decided by the user 2026-11-27, Phase 0 review, P-105 |

## Slices

| Slice | Delivers | ACs | Owner(s) | Blocked by |
|---|---|---|---|---|
| 0 (ready) | Defect check: several responsibles in the task form and the finding's action (#35 AC-1) | AC-1 | QA [Frontend] → frontend | none; runs now |
| 1 (ready) | Employees without login as task responsibles: picker, rules, summary, terminated employees, later login, export, assistant | AC-2 to AC-12 | Software Architect (AC-12) → backend → frontend (Product Designer for the picker's "sem acesso" mark) | none (Q-1, Q-2, Q-3, Q-5 answered; ADR 0021 accepted) |
| 2 (ready) | The same for sector caretakers, a finding's default responsibles, and routine responsibles | AC-13 to AC-15 | backend, frontend | slice 1 (Q-4 answered) |

## Acceptance criteria

Today is 07/11/2026 in the examples. The cerealista has the members Ana (`task:create`, `task:update`) and João (an employee with login), and the employees Pedro and Luiz, without login. Wording on screen is pt-BR.

### Slice 0

- **AC-1.** Given Ana registering a task, then she can choose **several** responsibles (up to 10) in one picker, and the task saves with all of them (#35 AC-1). This is #35's existing rule; a screen that keeps only one is a defect.

### Slice 1: employees without login as task responsibles

- **AC-2. The picker.** Given Ana registering "Limpar a lagoa", when she opens "Responsáveis", then she sees in one list the members (by name) and the **current** employees without login (by name, with the mark "sem acesso"), searchable by name; she picks João, Pedro and Luiz, and the task saves with the three. An employee with a login shows once, as the member. No CPF, phone, function or other employee data reaches the screen, and Ana needs no `member:read` or `employee:read` [confirmed, user 2026-11-27, Phase 0 review, P-105].
- **AC-3. Who is current.** Only employees who are current in `staff` (admitted on or before today, not terminated before today, not removed) can be picked. A terminated or removed employee is refused: "Escolha um membro ou um funcionário atual da companhia." (replaces #35 AC-2's "Escolha um membro da companhia.").
- **AC-4. The task shows them.** The task, the lists and the filter "Responsável" show members and employees alike, by name; an employee without login has the mark "sem acesso".
- **AC-5. Moving the status [confirmed, Q-1 (a)].** For a task whose responsibles are João, Pedro and Luiz: João moves it as today (AC-7); Pedro and Luiz cannot, since they have no login; Ana (`task:update`) or the owner moves it for them. A task whose only responsibles have no login is moved only by the owner or `task:update`. Nothing else changes in #35 AC-7.
- **AC-6. The month's summary [confirmed, Q-2 (a)].** Pedro and Luiz each get their own line, by name, counted as any responsible (#35 AC-6: a task of three counts once in each line and once in the total).
- **AC-7. Terminated later.** Given Pedro terminated on 30/11/2026, then from 01/12 his tasks show "Pedro (desligado)", the filter `former_responsible=true` lists them (with removed members, as #35 AC-8), his summary line stays while he has tasks in the figures, and a new task cannot name him (AC-3). His existing tasks keep him.
- **AC-8. Gets a login later.** Given Luiz, responsible of task 12, when a manager links an account to Luiz (#34), then task 12 shows in Luiz's Minhas tarefas and he moves it as a responsible (#35 AC-7), with no second "Luiz" in the task or in the summary. Removing the link later makes him "sem acesso" again, with the same tasks.
- **AC-9. A purged employee.** After his partner is purged, his tasks keep a responsible with no name ("Funcionário removido"), as a purged member shows today.
- **AC-10. Export.** `tarefas/responsaveis.csv` names each responsible by kind (member or employee) and id, joined with `companhia/membros.csv` or `funcionarios/`. After `CompanyPurged`, nothing of it is left (#35 AC-12).
- **AC-11. Assistant [confirmed, Q-5 (a)].** The assistant reads and, where it already may, registers tasks with employees as responsibles under the same rules (AC-2, AC-3), with names only, as the screen. On a connection whose access is not full ("somente consultar"):
  - Given task 12 with the responsibles João (member) and Pedro (employee without login), then the assistant sees task 12 with João by name and Pedro as "funcionário (oculto)", with no id or name; it still sees that the task has two responsibles.
  - Given a task whose only responsible is Pedro, then the task still shows, with one "funcionário (oculto)" responsible (never "sem responsável").
  - In the month's summary, Pedro's line shows as "funcionário (oculto)" with its counts, and the lines still add up to the total.
  - The list of people to pick shows members only (this access does not register tasks).
  - A full-access connection sees employees by name, as the member does. *Superseded (2026-12-10, #111 AC-8c, user decision P-016):* it sees "funcionário (oculto)", as above ([AC-8c](mcp-assistant.md)).
  - The detail and the tests are [ADR 0021](../../adr/0021-tasks-employee-responsibles.md) Decision 8 and Delta 2, M1.
- **AC-12. The same person [decided: [ADR 0021](../../adr/0021-tasks-employee-responsibles.md) Decision 1, Delta 2 M2].** The Architect decides how a responsible is identified (the employee, the partner, or the account) so that AC-7 to AC-9 hold, and how existing tasks (user ids) migrate, if at all. The outcome required: one person shows once, before and after a login is linked or removed, and a rehired employee (#34) is the same person.

### Slice 2: caretakers and routines [confirmed, Q-4 (a)]

- **AC-13. Caretakers.** A sector's caretakers (up to 3, #35 AC-13) may be employees without login, picked as in AC-2.
- **AC-14. A finding's default responsibles.** When a finding opens a task without `action.responsible_ids`, its responsibles are the sector's caretakers who are still members **or current employees**, skipping those who left (#35 AC-17).
- **AC-15. Routines.** A routine's responsibles may be employees without login. Their runs show in nobody's Hoje until they get a login (AC-8 applies). The owner or `routine:update` concludes them (#35 routines). A run not concluded is "Não feita" in the day's report, with the employee's name (#35 AC-27).

## Out of scope

- A message to the employee by WhatsApp when a task is given (#35 Pending 2; Q-3).
- Recording at conclusion who actually did the work ("quem fez"), different from the responsibles: the user's example is about choosing at creation.
- An employee without login as author of an observation or as "Quem pediu".
- The observation defects (reported by QA, fixed by the frontend).

## Questions answered by the user

All answered **(a)** on 2026-11-07 ("todas a"); the (b) options were rejected. The texts below are as asked, kept as the record.

> **Q-1. Um funcionário sem login não abre o sistema. Quem muda a situação (Em andamento, Concluída) de uma tarefa dele?**
> - **(a) Como hoje: o dono, quem tem permissão de alterar tarefas, ou outro responsável da mesma tarefa que tenha login.** Ex.: em "Limpar a lagoa" com João, Pedro e Luiz, João marca como concluída. **Recomendo esta**: não cria regra nova.
> - (b) Além disso, quem pediu a tarefa também pode mudar a situação, mesmo sem permissão de alterar tarefas.

> **Q-2. No resumo do mês por responsável, os funcionários sem login aparecem?**
> - **(a) Sim, cada um com sua linha**, como qualquer responsável. **Recomendo esta.**
> - (b) Não; aparecem só os membros com login.

> **Q-3. O funcionário sem login deve receber a tarefa por WhatsApp?**
> - **(a) Agora não.** Você já decidiu esperar um mês de uso para as mensagens das tarefas. Por enquanto, quem passa a tarefa avisa. **Recomendo esta.**
> - (b) Sim: quando ele for escolhido como responsável, recebe uma mensagem com a tarefa e o prazo.

> **Q-4. Além das tarefas, os funcionários sem login também podem ser escolhidos como responsáveis por um setor da vistoria e por uma rotina (ex.: "Tratar as galinhas")?**
> - **(a) Sim, nos três lugares.** Uma ocorrência grave num setor já sugere os responsáveis do setor, então eles entram na tarefa. **Recomendo esta.**
> - (b) Só nas tarefas, por enquanto.

> **Q-5. O Claude conectado com acesso "somente consultar" não pode ver dados de funcionários. Com funcionários como responsáveis, o que ele vê numa tarefa assim?**
> - **(a) Manter a regra:** a tarefa aparece, mas o funcionário aparece como "funcionário (oculto)", sem nome. No resumo do mês, a linha dele também fica sem nome. Com acesso total, aparece o nome. **Recomendo esta**: não abre exceção na proteção dos dados de funcionários.
> - (b) Abrir uma exceção só para o **nome** do funcionário nas tarefas (sem CPF, telefone ou função).
>
> Raised by the Software Architect ([ADR 0021](../../adr/0021-tasks-employee-responsibles.md) Decision 8); the text was corrected in ADR 0021 Delta 2, M1 (the filter redacts, it does not hide the task) before the user answered.

## Hand-offs (for the Maestro)

- **QA [Frontend] (Retícula):** AC-1 (several responsibles in the task form and in a finding's action) and the observation defects; findings to the frontend.
- **Software Architect:** AC-12 (identity of a responsible, migration), the port to `staff` for current employees and names, the picker's read (members + employees, names only), the export columns (AC-10), the assistant (AC-11).
- **Database Architect:** after the Architect, the change to `task_responsibles`, `routine_responsibles`, `routine_run_responsibles` and the caretakers table.
- **Product Designer:** the "sem acesso" and "desligado" marks in the picker, the task and the summary.
- **Done 2026-11-07:** #35's decision 2 and Out of scope updated in `tasks-and-routines.md`; the text for Pending 1 in `backend/crates/tasks/CLAUDE.md` went to the Maestro for the `tasks` owner.
