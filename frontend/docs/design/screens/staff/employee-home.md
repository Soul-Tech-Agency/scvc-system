# Início (the employee's home and the punch)

**Route:** `/inicio` · **Layout:** App · **Users:** the employee, on his phone, outdoors · **Permission to open:** none: the account must be linked to a current employee of the active company (`GET /employees/me` answers 200) · **Company kinds:** farm and grain merchant · **Designed phone-first** (6.22, rules 10 to 15; the exception to "desktop first" in `frontend/CLAUDE.md`)

Rules: `backend/crates/staff/CLAUDE.md` (The employee himself), `backend/crates/staff/docs/employees.md` (Employee, current employee, Routes), `backend/crates/staff/docs/time-clock.md` (Legal frame, TimePunch, Pairs and hours, Routes, Errors). Features: `docs/product/features/employees.md` (AC-7), `docs/product/features/time-clock.md` (AC-1, AC-2, AC-13, AC-14, AC-17). Patterns: `design-system.md` 6.5, 6.7, 6.8, 7.4, 9, and 6.22 (phone-first screens, rules 10 to 15).

## Purpose

The first screen an employee sees. It does two things and nothing else: it says who the system thinks he is (name, function, admission, company), and it lets him **punch the clock with one tap**. One primary action: "Registrar ponto".

The punch is only the server's time. The system suggests Entrada or Saída from the order of the punches, and the employee may switch to the other one (`time-clock.md`, The employee's choice). The screen says what the next punch will be, so he is never in doubt, and says what it recorded, with the server's time and not the phone's.

The tasks of the day have their own screen, `Hoje` (`screens/tasks/today.md`), which Início links to and does not repeat: Início is the landing of a linked employee (employees AC-7), and `Hoje` is one tap away. The punch button stays the only primary action of the screen.

## Flow of a punch

```mermaid
flowchart TD
    A["Toca em Registrar ponto"] --> B{"Há ponto há menos de 5 min?"}
    B -->|"sim"| C["Diálogo: Você já registrou o ponto às 07:58. Registrar outro?"]
    C -->|"Voltar"| Z["Nada é enviado"]
    C -->|"Registrar outro"| D
    B -->|"não"| D["POST /time-punches"]
    D -->|"201"| E["Lê o dia de novo: GET folha do mês"]
    E --> F["Ponto registrado às HH:mm."]
    D -->|"celular sem conexão no toque"| G["Aviso: o ponto não foi registrado"]
    D -->|"15 s sem resposta, conexão perdida ou 5xx"| J["Lê o dia de novo, até 10 s"]
    J -->|"o ponto está lá"| F
    J -->|"não está, ou não deu para ler"| K["Aviso: não deu para confirmar o ponto"]
    K -->|"toca de novo"| H
    H -->|"nenhuma lista foi lida até hoje"| K
    D -->|"409 punches_changed"| L["Aviso da API; lê o dia de novo, sem bater o ponto"]
    G -->|"toca de novo"| H["Lê o dia de novo antes de enviar"]
    H --> B
    D -->|"422 not_an_employee"| I["Aviso com a mensagem da API; a página lê o cadastro de novo"]
```

## Layout

Phone, 360 px (the design; wider screens only center it):

```
+--------------------------------+
| [=] Cerealista Boa Safra   (JS)|  shell header, h-14
|--------------------------------|
| Início                         |  h1
|                                |
| José da Silva                  |  text-xl, semibold
| Tipo      Registrado           |
| Função    Operador de secador  |
| Admissão  01/03/2024           |  a diarista reads "Início"
| Companhia Cerealista Boa Safra |
|                                |
| Ponto de hoje                  |  h2
| quinta-feira, 16/10/2026       |
|                                |
| (v) Ponto registrado às 07:58. |  success Alert, only after a tap
|                                |
| Entrada                  07:58 |
| Saída                    11:30 |
| Entrada                  13:00 |
| Trabalhado hoje          3h32  |
| [Em andamento]                 |
|                                |
| O próximo ponto será uma Saída.|
| [ Trocar para Entrada ]        |  outline, h-11
|                                |
| [ Minhas tarefas de hoje   > ] |  outline, h-12, full width
| [ Ver meu ponto do mês     > ] |  outline, h-12, full width
|                                |
|--------------------------------|
| [       Registrar ponto      ] |  sticky bar, button h-14
+--------------------------------+
```

- "Trocar para Entrada" (or "Trocar para Saída") changes the line to "O próximo ponto será uma Entrada, como você escolheu. Seu gestor vai conferir."; the button then goes back to the suggestion. The choice is of the next punch only.
- Regions, top to bottom: the identity block, "Ponto de hoje" with the day's punches, the line that says what comes next, the two links ("Minhas tarefas de hoje", "Ver meu ponto do mês"), and the sticky bar with the one primary button. The heading is "Ponto de hoje" and not "Hoje" because the tasks screen is called `Hoje`: the two never read alike.
- The identity block is a `dl` (label left, value right); the name above it is plain text, not a heading (the page's `h1` is "Início").
- **The identity block** has "Tipo" (Registrado or Diarista), "Função", the date of the start, and "Companhia". The start is "Admissão" for a registered employee and **"Início"** for a diarista (`employees.md`, Diaristas). Nothing else differs for a diarista: he punches the same way when he has an account, and a day he does not come is not a problem (his days worked are the days with punches).
- **Next punch line** (`text-base`, `foreground`, never muted): "O próximo ponto será uma Entrada." when nothing is open, and "O próximo ponto será uma Saída." when the last Entrada is "Em andamento" (open for less than 24 hours). It is derived from the sheet's own flags (`in_progress`), so the screen repeats none of the pairing rule.
- **An Entrada open for more than 12 hours** (the forgotten Saída of yesterday, or a very long shift) adds a second line, still before the button: "Sua última Entrada, de ontem às 13:00, ainda não tem Saída. Registre o ponto agora; se esqueceu de bater a saída, avise seu gestor: ele corrige." The next punch is that Entrada's Saída whatever he does (the pairs follow the order), so the line tells him what happens and what to do, and never blocks the tap. The screen knows it from the open Entrada's time and the server's now (the open questions below), the only place it compares times; whether the next punch really closes that Entrada is the API's rule (a Saída within 24 hours).
- **A night shift:** an Entrada still open from yesterday is listed first, under the line "Em andamento desde ontem, 22:00.", and the next punch is a Saída. After 24 hours it is "Marcação incompleta" and the next punch starts a new Entrada.
- **Ponto de hoje, with no punch yet:** "Você ainda não registrou o ponto hoje."
- Each punch row is the role word, then the time at the right (`text-lg`, `tabular-nums`), with the mark `Ajustado` (6.9, staff) when a manager changed or added it. A pair over 12 hours shows the mark **Jornada com mais de 12 horas** under its Saída, and the day still counts it in full. A disregarded punch is not listed here (it is in "Meu ponto").
- **The result of a tap is always seen:** when its `Alert` appears, the page scrolls it to the middle of the screen, so on a short phone (360 × 560) it is never behind the sticky bar.
- Desktop and tablet (from 768 px): the same column, `max-w-md`, centered; the button is not sticky but sits at the end of the column.

## Components

`PageHeader` (title only), `LabeledValue` (`dl`), `Alert`, `Badge` (6.9, staff), `Button` (`default` `lg` with `h-14` for the punch; `outline` `h-12` for the link), `ConfirmDialog` (`simple`), `Skeleton`, `Spinner`, `Empty`. Local to `features/staff`: `PunchBar` (the sticky bar and its button), `TodayPunches`.

## Fields

None. There is no form: the one control is the button.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | reads who he is, and his month's sheet (today's line, and yesterday's when a night shift may be open; on the 1st of a month also the previous month's sheet) | `GET /employees/me` (`staff_employee_get_own`); `GET /employees/me/time-sheets/{yyyy-mm}` (`staff_time_sheet_own`); the company's name from `GET /company` |
| Registrar ponto | checks the 5-minute rule on the screen (below), then sends the punch with `last_punch_id`, exactly as the last reading's `meta.last_punch_id` said (never worked out from the list). The time is the server's. With no answer in 15 seconds the request is canceled. On 201 the screen shows "Ponto registrado às {HH:mm}." with the `punched_at` the server saved and the `role`, and reads the sheet again for the list | `POST /time-punches` (`staff_time_punch_register_own`) → 201 `{ id, punched_at, role }` (decided; see the open points) |
| Registrar outro (in the dialog) | sends the punch after the warning | the same call |
| Ver meu ponto do mês | goes to `/meu-ponto` | none |
| Minhas tarefas de hoje | goes to `/tarefas/hoje` (every member may open it; no permission) | none |
| Atualizar (in the error states) | reads the cadastro and the sheet again | the two reads above |

**The 5-minute rule.** If the last punch the screen knows (not disregarded) is less than 5 minutes before the server's now, the screen opens a `simple` `ConfirmDialog` before sending: title "Você já registrou o ponto às 07:58. Registrar outro?"; no body text; buttons "Voltar" and "Registrar outro" (the confirm on top on a phone). It is a screen rule only: the API accepts both. The comparison uses the server's now, not the phone's (a phone whose clock says 07:30 still records 07:58): it is `meta.server_time` of the sheet and list responses (decided), read with the data of the page and again with every read after a tap. Until a list is read after a punch, the browser session keeps a mark of it per user and company, which survives a reload and a change of page: with a mark, a tap reads the list first; if it can't be read, a confirmed punch still counts for the 5 minutes, and an unconfirmed one with no list on the screen shows "Not confirmed" again and sends nothing. A refusal of the next tap puts back the mark that was there. A list loaded after a confirmed punch counts more than its mark, and an unconfirmed mark is ignored after 12 hours. When the browser refuses the storage, the mark is kept in memory while the page is open.

**No answer** (15 seconds, the connection lost halfway, or a 5xx): the screen reads the day again, for at most 10 seconds. When the reading's `meta.last_punch_id` is a punch that was in none of the lists the screen had before the tap, is in the sheet, is not `adjusted`, and is at most 1 minute away from the tap (by the server's clock), the result is "Ponto registrado às {HH:mm}." with its time and role. Otherwise the result is uncertain (the states below).

**After a punch that wasn't confirmed**, the next tap always reads the day again first. The mark keeps the `last_punch_id` that was sent: when the reading brings another one, the same dialog asks "Você já registrou o ponto às {HH:mm}. Registrar outro?" with that punch's time, whatever its age (when the first tap went without `last_punch_id`, or the one it sent is no longer in the sheets' pairs, only for a punch of that tap or later). The mark goes back when the next tap is refused and while a question is open, so a reload doesn't lose it; "Voltar" clears it only when the question was about the new punch. When the reading's `server_time` is already in another month, the screen reads that month too before deciding; if it can't, nothing is sent and the uncertain result shows again. The 5-minute rule above catches the other repetitions, and the API's `punches_changed` catches the rest. When no list was ever read and the reading fails again, nothing is sent and the uncertain result shows again; only the first tap may go without `last_punch_id`.

**The key of the punch.** Every punch carries an `Idempotency-Key` (`useRegisterKeys` in `src/lib/api/register-key.ts`, as in [title-form](../finance/title-form.md)), kept in the browser session per company and member before it is sent. A tap less than 5 minutes after the first one that wasn't confirmed sends the same key, also after a reload (the retries don't move the 5 minutes, and a phone clock set back ends them): when the first one had arrived, the API answers 200 with it, and the screen shows "Ponto registrado às {HH:mm}." with its own time. Any other tap has a new key, also "Registrar outro" about a punch that arrived or was confirmed: a later tap is another punch, and an old key would answer with the old one. When the API says the punch of the key was disregarded or is of another employee (`idempotency_record_removed`, `idempotency_key_reused`), the screen shows "Not confirmed", reads the day again, and the next tap has a new key. "Sair" and another person's sign-in clear the keys.

**The company of the punch** is the one on the screen at the tap: the punch and every reading after it carry its `X-Company-Id`, and only its list is compared. When the active company changes before the answer, the result still shows, with the name of the punch's company after it ("Entrada · Cerealista Boa Safra").

**The list is old** (its last reading failed): the line "Toque em Atualizar para ver o dia completo." and the button "Atualizar" show above it, whatever the result of the tap.

**Waiting for the access** (the two states before the admission and not linked): the page asks again without leaving the screen, so nothing blinks and the focus stays. The screen never punches by itself.

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real title; skeleton of the identity block and of "Ponto de hoje"; the button reads "Carregando…" and is disabled until the cadastro is read |
| Ready, nothing today | the layout with "Você ainda não registrou o ponto hoje." and "O próximo ponto será uma Entrada." |
| Punching | the button "Registrando…" with `Spinner`, disabled; nothing else moves |
| Registered | `Alert` success, `role="status"`, above the list: "Ponto registrado às 07:58." (the `punched_at` of the 201's answer, the server's time) and, under it in the same alert, the `role` of the answer, "Entrada" or "Saída". It stays until the person leaves the page or punches again. No toast: this is the confirmation the person must not miss |
| Registered, but the list could not be read again | the same `Alert`, built from the answer of the punch; the list under it keeps the old rows and a line "Toque em Atualizar para ver o dia completo." with the button "Atualizar" |
| The 5-minute warning | the dialog above |
| Not confirmed | `Alert` destructive, `role="alert"`: title "Não deu para confirmar o ponto.", text "Confira a lista antes de tentar de novo." |
| 409 `punches_changed` | `Alert` destructive with the API's message, "Seus pontos mudaram. Confira a lista antes de registrar de novo."; the list is read again |
| The phone offline at the tap | `Alert` destructive, `role="alert"`, above the list: title "O ponto não foi registrado.", text "Sem conexão com o servidor. Confira a internet e toque em Registrar ponto de novo. Se continuar, avise seu gestor." It stays until the next tap. The shell's own banner "Sem conexão com a internet…" (3.4) shows too |
| 422 `not_an_employee` | `Alert` destructive with the API's message, "Você não está cadastrado como funcionário ativo desta companhia."; the page reads the cadastro again and turns into the state below |
| Other errors on the punch | `Alert` destructive: "O ponto não foi registrado." and the API's message (a 4xx) |
| Before the admission (`GET /employees/me` answers `not_admitted_yet`) | `Empty` with icon `CalendarClock`, title "Seu ponto começa em {dd/mm/aaaa}" (the API's message without the period), text "É a data da sua admissão. Se estiver errada, fale com seu gestor."; no punch button |
| Not linked, for a member without any permission (404) | `Empty` with icon `Link2Off`, title "Sua conta não está ligada a um cadastro ativo nesta companhia", text "Fale com seu gestor." (the same for who was just added and for who was terminated), buttons "Minhas tarefas de hoje" (`/tarefas/hoje`, which his short menu does not have) and "Ver minhas tarefas" (`/tarefas/minhas`). It checks again every 15 seconds while visible and on focus, and opens the page by itself |
| Not an employee, for a member with a permission (404) | `Empty` with icon `UserX`, title "Você não está cadastrado como funcionário", text "Esta página é de quem trabalha na companhia e tem o celular ligado ao cadastro de funcionário. Fale com um dono da companhia.", button "Ver dados da companhia" (`/companhia`) |
| Error loading | `Alert` destructive with the API's message and "Tentar de novo" |
| 401 | the global handling (section 9): `/entrar?retorno=/inicio&motivo=sessao` |
| No permission | not applicable: nothing here depends on a permission |
| The sheet fails but the cadastro loads | the identity block shows; "Ponto de hoje" shows `Alert` destructive "Não foi possível carregar o ponto de hoje." with "Tentar de novo"; the button stays enabled and punches without the 5-minute check |

## Responsive

This is the phone layout; there is nothing to "adapt down". At 360 px: 16 px page padding, one column, the sticky bar at the bottom (`sticky bottom-0`, `border-t`, `bg-background`, `p-4` plus the safe-area inset), the punch button `h-14` (56 px), full width, `text-lg`, `font-semibold`. Everything the person must read is `text-base` or larger and `foreground`; `text-muted-foreground` is only for the date line. The on-screen keyboard never opens here (no field). With 200% zoom or 320 px nothing scrolls sideways.

## Accessibility

- `h1` "Início" (`<title>` "Início · {APP_NAME}"); "Ponto de hoje" is an `h2`. The role of each row is a word, not an icon.
- The punch button's name is "Registrar ponto"; its `aria-describedby` is the "próximo ponto" line, so a screen reader hears "Registrar ponto. O próximo ponto será uma Saída."
- Results are announced: the success `Alert` is `role="status"`, the failure `Alert` is `role="alert"`. Focus stays on the button after a tap, so a second tap needs no search.
- The dialog is an `alertdialog` and returns focus to the button.
- Times are read as "Entrada às 07:58" (the row's accessible name), never as a bare number.
- Reduced motion: nothing animates; the state changes in place.

## Acceptance criteria covered

| AC | Where |
|---|---|
| employees AC-7 (lands on Início with name, function, admission, company, 360 px, no permission) | the identity block; no permission check |
| time-clock AC-1 (the punch at the server's time, "Ponto registrado às 07:58.") | "Registrar ponto"; the success `Alert` shows the saved time |
| time-clock AC-2 (not an employee: `not_an_employee`) | the 422 row and the "Not an employee" state |
| time-clock AC-13 (the warning under 5 minutes) | the dialog, with the exact sentence |
| time-clock AC-4, AC-4a (an Entrada open more than 24 hours is incomplete; a pair over 12 hours is marked "Jornada com mais de 12 horas") | the next-punch lines and the marks of "Ponto de hoje" |
| time-clock AC-17a (a diarista with an account punches; the days he does not come are not a problem) | the same screen; "Início" instead of "Admissão" |
| employees AC-2a (the kind) | the row "Tipo" |
| time-clock AC-14 (no connection: not recorded, try again or tell the manager) | "The phone offline at the tap" |
| time-clock-invite AC-1 to AC-3, AC-6, AC-7 | "No answer"; "Before the admission"; "Not linked" |
| time-clock AC-17 (360 px, one-handed) | the sticky bar, the thumb-reach button |

## Open points

- **Decided, for the product-owner to put in the module's docs:** the list and sheet responses carry `meta.server_time` (the 5-minute rule, "Em andamento desde…", the open Entrada's age), and `POST /time-punches` answers 201 with `{ id, punched_at, role }`. The screen is written for both.
- The response of `GET /employees/me` has no company name; the screen takes it from `GET /company`.
- Slice 2 (photo and face check) is not designed: it would add the camera step to the tap, and the `Permissions-Policy` change (`time-clock.md`, Notes).
