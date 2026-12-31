# Inviting an employee to the time clock

**Status:** approved by the user on 2026-12-24 (decisions.md), with all its texts and the new table. Both slices are in code; the invitation still has to be tried on a real phone · **Modules:** `staff` (the invitation, the state, the punch guard), `party` (reading an account by phone), `notification` (the address in "member added"); frontend: the employee's page, "Dar acesso", the company picker, "Início", the menu · **Company kinds:** `Farm`, `GrainMerchant`

Item 6 of [improvement-round-2026-12-24](improvement-round-2026-12-24.md). Builds on [time-clock](time-clock.md) (#36), [employees](employees.md) (#34), [add-member](add-member.md), and [accounts-without-email](accounts-without-email.md).

## Problem

The whole path works today: sign-up by WhatsApp, access, login, punch, own month, the manager's view. Setting it up is where people get lost. Tested on 2026-12-24 with the real API at 360 px and simulated WhatsApp:

| # | What happens today |
|---|---|
| 3 | "Registrando…" has no time limit when the server doesn't answer |
| 4 | After signing up, the employee is offered "Criar companhia", and the screen doesn't change when the access is given |
| 5 | "Você foi adicionado à companhia" carries no address |
| 6 | The employee's page doesn't show where the person stopped |
| 7 | The confirmation before linking an account shows only the phone; it will also show part of the name |
| 8 | Someone not linked yet, or admitted on a future date, lands on "Minhas tarefas" with no explanation |
| 9 | An employee without permissions also sees Resumo, Dados da companhia, and Assistentes conectados |

Problems 1 and 2 of that test (a punch held offline and sent later; the result hidden behind the fixed bar) are fixed apart, in `agent/offline-writes`.

## Decisions

| Topic | Decision |
|---|---|
| What an invitation is | a note on the employee's record that he was invited, with the phone and the date. It creates no account, no membership, and no permission, and nothing happens by itself when the person signs up |
| Who sends the message | the manager, from his own WhatsApp: the button opens the conversation with the text ready, as "Enviar pelo WhatsApp" does today. The system sends nothing to a number that has no account. **[default]** |
| Who may invite | owner, or a member with `employee:read`, `employee:update`, `time_punch:update`, and `member:create` together; a user only, never an integration key or the assistant |
| How long it lasts | 30 days |
| Giving the access | stays the manager's act |
| Location, photo | out, as decided on 2026-12-24 |
| Installing on the home screen | with item 8 (app look), not here |

This narrows the earlier "there is no invitation" (add-member, employees): a person still signs up first and is still added by hand. The wording changes, not the rule.

## The three states

Shown in "Acesso ao sistema" on the employee's page, computed on each read and never stored:

| State | When | Action offered |
|---|---|---|
| (none) | never invited, or invited more than 30 days ago, and no linked account | "Convidar para bater o ponto" |
| **Convidado** | invited, and the invited phone has no confirmed account | "Convidar de novo" |
| **Cadastrado** | invited, and the invited phone has a confirmed account with that phone proven, and no account is linked to the employee | "Liberar o ponto" |
| **Pronto para bater ponto** | the linked account is a member and the employee is current | none; "Trocar a conta" stays |

- "Convidado" means the manager opened the message. The system can't know if he pressed send, so the text gives the date and the phone and doesn't say "entregue".
- Linked and admitted on a future date: "Pronto a partir de {data}".
- An account linked without an invitation (today's employees) is "Pronto" too. A linked account that left the company keeps today's warning and "Dar acesso de novo".
- The page reads the state again when it gets the focus back, so the manager returning from WhatsApp sees the change.

## Slices

| Slice | Delivers | Waits for |
|---|---|---|
| 1 | the time limit of the punch and its guard (3), the waiting screen after sign-up (4), the address in the message (5), "Início" for who is not linked or not admitted yet (8), the short menu (9) | nothing |
| 2 | the invitation, the three states (6), and the account's name before linking (7) | nothing |

## Acceptance criteria

**Slice 1**

- **AC-1** Given José taps "Registrar ponto" and no answer comes in 15 seconds, then the request is canceled and the screen reads the day's punches again (at most 10 seconds). If his latest punch wasn't in the lists read before the tap and is at most 1 minute away from it, by the server's clock, the screen shows "Ponto registrado às {HH:mm}.".
- **AC-2** Given that reading brings no new punch, or fails, then the screen shows the uncertain text (T-1). "O ponto não foi registrado." is shown only when the punch can't arrive any more: the phone was offline at the tap, or the API refused it (a 4xx other than the 409 of AC-3). A timeout, a connection lost halfway, and a 5xx are uncertain and follow AC-1.
- **AC-3** (no duplicate) Given a punch whose answer was lost, when José taps again, then:
  1. the screen first reads the list again (when no list was ever read and it fails again, nothing is sent and T-1 shows again); a punch less than 5 minutes old asks "Você já registrou o ponto às {HH:mm}. Registrar outro?", as in time-clock AC-13. When the tap before wasn't confirmed and the list brings a new punch (a `last_punch_id` other than the one that was sent), it asks the same with that punch's time, whatever its age;
  2. the server guards the rest. The own sheet's answer carries `meta.last_punch_id`: the person's latest punch that isn't disregarded, whatever its day, read together with `server_time`; `null` means none. The screen only echoes it in the request and never works it out from the list. With the employee's record locked, in the same transaction, the server runs the same query and answers 409 `punches_changed` when the value differs, writing nothing;
  3. after a 409 the screen reads the list again and shows it. It never punches by itself: the person taps again if he still needs to.

  The punch and the readings after it belong to the company on the screen at the tap, and the result shows even when the active company changes before the answer.

  So of two requests sent from the same reading, only one is saved, even when the first arrives after the second. A request without the field isn't checked, so a page opened before the release still punches. No table changes.
- **AC-3a** The guard never refuses a good punch, and is tested with: the first punch of the month; a Saída after midnight; the last punch disregarded by the manager before the reading; a manager's adjustment that changes which punch is the last, between the reading and the tap (409, then the new list, and the next tap works); two requests at the same time (one saved, one 409).
- **AC-4** Given Maria has just signed up and has no company, then the picker tells her to let her manager know (T-2) and still offers "Criar companhia" below. While it is open and visible it checks again every 15 seconds and on focus, and opens the company by itself when the access arrives.
- **AC-5** Given the access is given, then the WhatsApp and the e-mail of `MemberAdded` end with the system's address (T-3). Without `APP_URL` configured, today's text is sent.
- **AC-6** Given a member linked to an employee admitted on 05/01/2027, when he opens the system on 28/12/2026, then he lands on "Início" with T-4 and no punch button. "Meu ponto" shows T-4 too. `GET /employees/me` answers him `not_admitted_yet` with his own admission date.
- **AC-7** Given a member without any permission and without a linked employee, then he lands on "Início" with T-5 and a way to "Minhas tarefas". It checks again on focus and every 15 seconds, so the few seconds between adding the member and linking the account solve themselves.
- **AC-8** Given a member without any permission, then his menu has only Início, Minhas tarefas, and, once his account is linked to a current employee, Meu ponto, and "Abrir o Claude" doesn't show for him. With one permission or more, the menu is today's. This is about a simpler screen: the API's permissions don't change. It narrows item 9 of the round, approved with the button for every member where the assistant is enabled.

**Slice 2**

- **AC-9** Given José without access and with a phone in his register, when the manager taps "Convidar para bater o ponto", confirms the phone, and taps "Abrir o WhatsApp", then the invitation is saved with the phone, who, and when; WhatsApp opens with T-6 to that number; and the page shows "Convidado". No user, member, or permission is created.
- **AC-10** Given an invitation, when it is made again, with the same phone or another, then the new one replaces it.
- **AC-11** Given José confirmed his sign-up with the invited phone, then the page shows "Cadastrado". An unconfirmed sign-up, or a phone not proven, is still "Convidado". An account that existed before the invitation shows "Cadastrado" at once. A mobile number with or without the ninth digit is the same phone, in the invitation and in the sign-up.
- **AC-11a** Given an invitation made more than 30 days ago, then the page offers "Convidar para bater o ponto" again, as if it had never been made. The reading decides it by the date, whether or not the daily routine has run.
- **AC-12** Given "Cadastrado", when the manager taps "Liberar o ponto", then the confirmation shows the phone and part of the account's name (T-8). When he confirms, one operation of the server adds the member without permissions and links the account, and the page shows "Pronto para bater ponto". Someone who is already a member is only linked, and keeps his permissions.
- **AC-12a** Given the account of that phone changed, the invitation was made again, or 10 minutes passed since the name was shown, when the manager confirms, then the answer is 409 and nothing is written: no member and no link.
- **AC-13** Given a phone without a confirmed account, then no name and nothing beyond today's `user_not_found` is shown.
- **AC-14** Given a member without one of the four permissions, an integration key, or the assistant, then every route of the invitation answers 403 and the page shows today's text. An employee of another company answers 404.
- **AC-15** Inviting is audited as `staff.employee.invite`, with the last 4 digits of the phone as a personal field; showing the name is audited with the employee and without the name. The invitation is deleted when the account is linked, when the employee is terminated, removed, or purged, when the partner is purged, and when the company is purged. The export doesn't carry it.
- **AC-16** Given an employee terminated or removed, then he can't be invited.
- **AC-17** Given the phone typed differs from the one in the employee's register, then the window shows T-11, the invitation is allowed, and the register doesn't change. The server compares them too (security, 2026-12-30): the audit says that the phone differs from the register, never the number, and the state carries it (`differs_from_register`), so "Liberar o ponto" repeats the notice. A register without a phone has nothing to compare (`null`), and a mobile number written without the ninth digit is the same number.
- **AC-18** Over a limit of the table below, the answer is 429 `too_many_requests`.

## Rules of slice 2

**The four routes** (operation ids starting with `staff_`, `closed` in `assistant-operations.txt`): invite, read the state, show the name, and release. In all of them the employee is found by his id and the active company, and a phone goes in the body, never in the address nor in the logs.

**The name**

- The first name, with at most 30 characters, and the initials of the surnames, without "da", "de", "do", "das", "dos", and "e": "José S. P.". The server cuts it.
- It is answered only by its own `POST`, sent after the tap on "Liberar o ponto". The state and `GET /employees/{id}` never carry it, nor the `user_id` of someone who isn't a member.
- With the name comes an opaque reference to what was shown (the invitation and the account), made by the server and valid for 10 minutes. The release sends it back, and the server checks it before adding the member.

**The limits**

| What | Per member | Per company |
|---|---|---|
| Inviting | 40 per hour | 80 per hour |
| Showing the name | 20 per hour and 60 per day | 60 per hour and 120 per day |
| Reading the state | 300 per hour | 900 per hour |
| Releasing | shares the hourly limit of adding a member | |

- The limit per member adds up all the companies of the user. The one per company is counted only after the permission check.
- A name whose release is completed is given back to the daily limits, of the member and of the company, and not to the hourly ones. It is given back once per release, and never for a release that is refused or expires. When the access is undone within 24 hours of the name being shown, the name counts again in the daily limits. A day, in every limit, is the last 24 hours, not the calendar day.

**The table:** `employee_id` is the primary key, and `company_id` is required and part of every query. A daily routine deletes the rows older than 30 days.

**The audit:** `staff.employee.invite` keeps only the last 4 digits of the phone (`/phone_ending`, in the personal fields), whether it differs from the register (`differs_from_register`), the partner in `subject_ids`, and `employee:read` as its read permission. Showing the name has the partner and the account in `subject_ids`.

**Tests the code brings**

1. The state and the employee's answer carry no account name, in every state.
2. The account changed, the invitation made again, and the reference expired, between showing the name and confirming: 409, no member, no link.
3. On every route: a key with the four permissions, the assistant, and a member without each one of them, 403; an employee of another company, 404.
4. An invitation older than 30 days, with the routine not run.
5. The purge of the employee, of the partner, and of the company, with an invitation; the digits of the phone anonymized in the audit; the invitation gone after linking, terminating, and removing.
6. Each limit, per member in two companies and per company with two members; a member without permission doesn't use the company's.
7. The give-back: 60 released in the last 24 hours don't block the next one; 60 shown and not released do; one test each for a release repeated, refused, expired, and undone later.
8. Names with one word, with particles, with a long first word, and of an account with a CNPJ.
9. The release of someone who is already a member, by a manager without `member:read`.

## Database

Slice 1: nothing. Slice 2, approved by the user on 2026-12-24: one new table, `staff.time_clock_invitations` (employee, company, phone, invited by, invited at), one row per employee. Additive: no existing column changes. Going back follows the rule of the guide ([production-data](../../../backend/docs/production-data.md)).

## Texts to approve

One list, for the user. `{…}` is filled by the system. There is no T-12: an expired invitation needs no text of its own.

| # | Where | Text |
|---|---|---|
| T-1 | the punch with no answer | "Não deu para confirmar o ponto. Confira a lista antes de tentar de novo." |
| T-2 | after sign-up, without a company | Title: "Sua conta está pronta". Text: "Se você vai bater o ponto, avise seu gestor que já se cadastrou. Quando ele liberar, a companhia abre aqui sozinha. Se a companhia é sua, crie agora." |
| T-3 | "member added", at the end | "Para acessar, entre com o seu telefone em {endereço}." (by e-mail and WhatsApp: "…com o seu e-mail ou telefone em {endereço}."; by e-mail only: "…com o seu e-mail em {endereço}.") |
| T-4 | "Início" before the admission | Title: "Seu ponto começa em {dd/mm/aaaa}". Text: "É a data da sua admissão. Se estiver errada, fale com seu gestor." |
| T-5 | "Início" without a linked record | Title: "Sua conta não está ligada a um cadastro ativo nesta companhia". Text: "Fale com seu gestor." Buttons: "Minhas tarefas de hoje" and "Ver minhas tarefas" |
| T-6 | the invitation's WhatsApp message | "Olá, {nome}! Para bater o ponto da {companhia} no celular, abra {endereço}, toque em «Criar conta» e use este número. O código chega por WhatsApp. Não passe o código a ninguém, nem a mim. Quando terminar, me avise." |
| T-7 | the invitation's window | Title: "Convidar {nome} para bater o ponto". Text: "Abrimos o seu WhatsApp com a mensagem pronta. É você quem envia." Field: "Celular do funcionário". Button: "Abrir o WhatsApp" |
| T-8 | "Liberar o ponto" | Title: "Liberar o ponto para {nome}?". Text: "A conta do celular {celular} está no nome de {nome na conta}. Confira se é a mesma pessoa. Ela vai ver só o que é dela." Buttons: "Voltar", "É esta pessoa, liberar" |
| T-9 | the states on the employee's page | "Convidado em {dd/mm/aaaa}, no celular {celular}. Ainda não criou a conta." · "Cadastrado. Falta você liberar o ponto." · "Pronto para bater ponto, com o celular {celular}." · "Pronto a partir de {dd/mm/aaaa}, com o celular {celular}." |
| T-10 | buttons on the employee's page | "Convidar para bater o ponto" · "Convidar de novo" · "Liberar o ponto" |
| T-11 | the invitation's window, when the phone differs from the register | "Este celular é diferente do que está no cadastro de {nome}. Confira antes de enviar. O cadastro não muda." |
| T-13 | a punch sent from a list that is no longer the current one (AC-3) | "Seus pontos mudaram. Confira a lista antes de registrar de novo." |
| T-14 | "Liberar o ponto", when its 10 minutes end (2026-12-30, not approved yet) | "O tempo para confirmar acabou. Toque em «Liberar o ponto» de novo." |

## Docs to change with the code

`staff` (`CLAUDE.md`, `docs/employees.md`, `docs/time-clock.md`, `docs/integration.md`), `party/docs/companies-and-members.md`, `notification/CLAUDE.md`, the screens `employee.md`, `employee-access-dialog.md`, and `employee-home.md`, `navigation.md`, and `voice-tone.md` ("convidar" is allowed only for this invitation).

## Out of scope

- An access that opens by itself after the sign-up, and a message to the manager when the person signs up.
- Inviting several employees at once, and the state in the list of employees.
- Punching offline.
- Comparing the CPF of the account with the register.

## Test with the user

On a real phone, Android and iPhone, over https and with a real WhatsApp message: invitation, sign-up, "Liberar o ponto", login, punch, own month. Not done yet; it is done with the user.
