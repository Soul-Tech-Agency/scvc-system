# Patterns: phone-first screens (section 6.22)

### 6.22 Phone-first screens

The product is desktop first (`frontend/CLAUDE.md`). A few screens are used outdoors, with one hand, by the people who do the work in the field: the farm hand, the weigher, the dryer's operator, the farm manager. A spec marks them **phone-first**. They follow every other rule of this system, plus these, which trade density for fewer decisions per screen (the team came from a tool they found confusing, Q108).

**Which screens are phone-first** (Q141): the employees' own screens and the field screens of the tasks, as the user decided, and the drying log, which its specs design for the dryer's operator at the dryer (the user approved its dense reading form for that use, 6.3). Every other screen is desktop first, and works at 360 px as always.

| Module | Phone-first screens |
|---|---|
| `staff` | `screens/staff/employee-home.md` (Início), `my-time.md` (Meu ponto) |
| `tasks` | `screens/tasks/today.md` (Hoje), `my-tasks.md` (Minhas tarefas), `task.md` (a task), `observation-form.md` (a new observation), `inspection-round.md` (the day's round), `routine-run.md` (a routine's run), and the components of `attachments.md` |
| `drying` | `screens/drying/shifts.md` (the strip and the list), `shift-form.md`, `shift.md`, and `reading-form.md`, in their phone layout (see "Screens that are also tables", below) |

1. **360 px is the design; the desktop is the same column.** The content is one column, `max-w-2xl`, centered; a list of work items does not turn into a table on a computer.
2. **Few choices per screen.** One primary action at most; a sticky bar has two buttons at most (the secondary on the left, `outline`; the primary on the right); an item offers one next step, not a menu of five. What is rare goes in a `DropdownMenu` ("Mais ações").
3. **The work item** (`WorkItemCard`, local to `features/tasks`): a bordered row of at least 72 px, never a card in a card. Top to bottom: the title as a link (up to 3 lines), one `text-sm text-muted-foreground` line of context ("nº 1 · Silos e Armazenagem"), up to three badges, the date or deadline line, and, when the item has a next step, **one** full-width `outline` button at 44 px named by the verb ("Iniciar", "Concluir"). Items are grouped under `h2` headings with their counts; the order is the API's, and the groups read from it.
4. **Confirmation, not undo.** A change of status is one tap plus one confirmation (`Dialog` or `ConfirmDialog`, full width at 44 px buttons on a phone, 6.4): a mistake in the field costs a tap, and a confirmation costs one. Toasts confirm the result and the item updates in place.
5. **After an action.** The item updates or leaves the list; a polite status says the result and what is left ("Tarefa 7 concluída. Restam 4 tarefas abertas."); focus goes to the next item's title, else to the group heading, else to the page heading.
6. **The sticky bar** is the one of 6.3 (`sticky bottom-0`, `border-t`, `p-4` plus the safe-area inset, buttons `flex-1 h-11`), with `scroll-margin-bottom` on the content so focus is never hidden under it (2.4.11).
7. **Online only.** There is signal where the work is done. The shell's connection banner (3.4) says when it is gone; a screen reads again on window focus (the person comes back from another app) and after each change; saving needs the connection and says so in the toast of section 9. Nothing is stored for later.
8. **Outdoors.** Body text is 16 px; targets are 44 px and have space between them; a state is a word and an icon, never color alone; there are no tooltips and no hover-only information; the primary action sits in the lower half of the screen.
9. **States.** Loading is 3 skeleton items; empty says what the screen is for and, only when the person can do it, the first step; an error is the `Alert` with "Tentar de novo".
10. **The home is a hub.** The employee's landing (`screens/staff/employee-home.md`) has his identity, the one thing he does most, and links to the other phone screens ("Minhas tarefas de hoje", "Ver meu ponto do mês"). A screen below it has a link back as the phone's breadcrumb. There is **no bottom tab bar** and no new element in the shell: the sidebar sheet of 3.1 is the menu, and the hub is how the person moves. Revisit a bottom bar only when a hub holds more than four destinations.
11. **A write by one tap.** The primary action that records something at once (the time clock's "Registrar ponto") is the one button of a sticky bar, `h-14` (56 px), `text-lg`, full width. The result is shown **in the page**, in an `Alert` that stays (`role="status"` for the confirmation, `role="alert"` for a failure), and never only in a toast: a person who looked away must find it. Focus stays on the button. A repeat that may be a mistake is asked once with a `simple` `ConfirmDialog` whose confirm names the action ("Registrar outro"). After a failure with no answer, the next tap reads the state again before it writes.
12. **Time comes from the server.** A record's time is never the phone's. A screen that compares times (a repeat within 5 minutes, "em andamento desde") uses `meta.server_time` of the response it just read.
13. **A month on a phone** (`screens/staff/my-time.md`): a navigator of two 48 px `outline` icon buttons around the month's name (an `h2`), whose limits are disabled but keep their names; the list is newest first and one item per day, an empty day is one muted line, and a polite status announces the month and its totals when it changes.
14. **Detail in a bottom `Sheet`.** A row that has more to say is a `button` named by what it says ("16 de outubro, quinta-feira, 8h04 trabalhadas, ajustado"); it opens a bottom `Sheet` (`max-h-[85dvh]`, scrolls inside) whose only button is "Fechar" at 48 px. The detail is written in sentences, never a table.
15. **Numbers and times** the person must read are `text-lg`, `tabular-nums`, and `foreground` (never `text-muted-foreground`); a time is read as "Entrada às 07:58".

#### Screens that are also tables

Two screens of the drying log are read on a phone by the operator at the dryer and on a desktop by the office: the **list of shifts** and the **sheet of a shift**. They are phone-first in their phone layout and, from 768 px, turn into the tables the paper sheet is. This is the one exception to rule 1. The **reading form** (`screens/drying/reading-form.md`) is the dense numeric form approved in 6.3: rule 2 holds with its two buttons in the bar, and so does rule 7 (online only). Pending the user's answer, the reading may also be saved off the half-hour grid ("Outro horário", Q135); nothing of it is built until it is answered.

The screens: the table above, and the components of `screens/tasks/attachments.md` (the choice, the list, the gallery, and the viewer of photos and videos).
