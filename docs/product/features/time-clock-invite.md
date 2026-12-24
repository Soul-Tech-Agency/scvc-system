# Inviting an employee to the time clock

**Status:** approved by the user on 2026-12-24 (decisions.md): the punch changes, T-1, T-2, T-6, the short menu, the manager's own WhatsApp, and the new table. Slice 1 ready; slice 2 waits for the review's conditions in this design. T-3 to T-5 and T-7 to T-10 are shown to the user before their merge · **Modules:** `staff` (the invitation, the state, the punch guard), `party` (reading an account by phone), `notification` (the address in "member added"); frontend: the employee's page, "Dar acesso", the company picker, "Início", the menu · **Company kinds:** `Farm`, `GrainMerchant`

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
| Who may invite | who may give access today: owner, or `employee:update`, `time_punch:update`, and `member:create` together |
| Giving the access | stays the manager's act |
| Location, photo | out, as decided on 2026-12-24 |
| Installing on the home screen | with item 8 (app look), not here |

This narrows the earlier "there is no invitation" (add-member, employees): a person still signs up first and is still added by hand. The wording changes, not the rule.

## The three states

Shown in "Acesso ao sistema" on the employee's page, computed on each read and never stored:

| State | When | Action offered |
|---|---|---|
| (none) | never invited, no linked account | "Convidar para bater o ponto" |
| **Convidado** | invited, and the invited phone has no confirmed account | "Convidar de novo" |
| **Cadastrado** | the invited phone has a confirmed account with that phone proven, and no account is linked to the employee | "Liberar o ponto" |
| **Pronto para bater ponto** | the linked account is a member and the employee is current | none; "Trocar a conta" stays |

- "Convidado" means the manager opened the message. The system can't know if he pressed send, so the text gives the date and the phone and doesn't say "entregue".
- Linked and admitted on a future date: "Pronto a partir de {data}".
- An account linked without an invitation (today's employees) is "Pronto" too. A linked account that left the company keeps today's warning and "Dar acesso de novo".
- The page reads the state again when it gets the focus back, so the manager returning from WhatsApp sees the change.

## Slices

| Slice | Delivers | Waits for |
|---|---|---|
| 1 | the time limit of the punch and its guard (3), the waiting screen after sign-up (4), the address in the message (5), "Início" for who is not linked or not admitted yet (8), the short menu (9) | the user's texts |
| 2 | the invitation, the three states (6), and the account's name before linking (7) | the user's texts, the security review, and the user's approval of the new table |

## Acceptance criteria

**Slice 1**

- **AC-1** Given José taps "Registrar ponto" and no answer comes in 15 seconds, then the request is canceled and the screen reads the day's punches again (at most 10 seconds). If a punch that wasn't in the list before is there, the screen shows "Ponto registrado às {HH:mm}.".
- **AC-2** Given that reading brings no new punch, or fails, then the screen shows the uncertain text (T-1). "O ponto não foi registrado." is shown only when the punch can't arrive any more: the phone was offline at the tap, or the API refused it (a 4xx other than the 409 of AC-3). A timeout, a connection lost halfway, and a 5xx are uncertain and follow AC-1.
- **AC-3** (no duplicate) Given a punch whose answer was lost, when José taps again, then:
  1. the screen first reads the list again; a punch less than 5 minutes old asks "Você já registrou o ponto às {HH:mm}. Registrar outro?", as in time-clock AC-13;
  2. the server guards the rest. The own sheet's answer carries `meta.last_punch_id`: the person's latest punch that isn't disregarded, whatever its day, read together with `server_time`; `null` means none. The screen only echoes it in the request and never works it out from the list. With the employee's record locked, in the same transaction, the server runs the same query and answers 409 `punches_changed` when the value differs, writing nothing;
  3. after a 409 the screen reads the list again and shows it. It never punches by itself: the person taps again if he still needs to.

  So of two requests sent from the same reading, only one is saved, even when the first arrives after the second. A request without the field isn't checked, so a page opened before the release still punches. No table changes.
- **AC-3a** The guard never refuses a good punch, and is tested with: the first punch of the month; a Saída after midnight; the last punch disregarded by the manager before the reading; a manager's adjustment between the reading and the tap (409, then the new list, and the next tap works); two requests at the same time (one saved, one 409).
- **AC-4** Given Maria has just signed up and has no company, then the picker tells her to let her manager know (T-2) and still offers "Criar companhia" below. While it is open and visible it checks again every 15 seconds and on focus, and opens the company by itself when the access arrives.
- **AC-5** Given the access is given, then the WhatsApp and the e-mail of `MemberAdded` end with the system's address (T-3). Without `APP_URL` configured, today's text is sent.
- **AC-6** Given a member linked to an employee admitted on 05/01/2027, when he opens the system on 28/12/2026, then he lands on "Início" with T-4 and no punch button. `GET /employees/me` answers him `not_admitted_yet` with his own admission date.
- **AC-7** Given a member without any permission and without a linked employee, then he lands on "Início" with T-5 and a way to "Minhas tarefas". It checks again on focus and every 15 seconds, so the few seconds between adding the member and linking the account solve themselves.
- **AC-8** Given an employee without any permission, then his menu has only Início, Meu ponto, and Minhas tarefas, and "Abrir o Claude" doesn't show for him. With one permission or more, the menu is today's. This is about a simpler screen: the API's permissions don't change. It narrows item 9 of the round, approved with the button for every member where the assistant is enabled.

**Slice 2**

- **AC-9** Given José without access and with a phone in his register, when the manager taps "Convidar para bater o ponto", confirms the phone, and taps "Abrir o WhatsApp", then the invitation is saved with the phone, who, and when; WhatsApp opens with T-6 to that number; and the page shows "Convidado". No user, member, or permission is created.
- **AC-10** Given an invitation, when it is made again, with the same phone or another, then the new one replaces it.
- **AC-11** Given José confirmed his sign-up with the invited phone, then the page shows "Cadastrado". An unconfirmed sign-up, or a phone not proven, is still "Convidado". An account that existed before the invitation shows "Cadastrado" at once.
- **AC-12** Given "Cadastrado", when the manager taps "Liberar o ponto", then the confirmation shows the phone and part of the account's name (T-8), and the account is linked when he confirms. It adds the member without permissions and links the account, as "Dar acesso" does today, and the page shows "Pronto para bater ponto".
- **AC-13** Given a phone without a confirmed account, then no name and nothing beyond today's `user_not_found` is shown.
- **AC-14** Given someone without the three permissions, then the state's route answers 403 and the page shows today's text. An integration key and the assistant never reach it.
- **AC-15** Inviting is audited (`staff.employee.invite`), with the phone as a personal field. Purging the partner deletes the invitation; a company purge deletes them all; the export's `funcionarios.csv` gains the date of the invitation.

## For the security review (before slice 2's code)

1. How much of the account's name is shown. Proposed: the first name and the initials of the others ("José d. S.").
2. The limits per hour of the new routes.
3. Whether the invited phone may differ from the one in the employee's register. Proposed: yes, as today.

## Database

Slice 1: nothing. Slice 2, waiting for the user's approval: one new table, `staff.time_clock_invitations` (employee, company, phone, invited by, invited at), one row per employee. Additive: no existing column changes. Going back follows the rule of the guide ([production-data](../../../backend/docs/production-data.md)).

## Texts to approve

One list, for the user. `{…}` is filled by the system.

| # | Where | Text |
|---|---|---|
| T-1 | the punch with no answer | "Não deu para confirmar o ponto. Confira a lista antes de tentar de novo." |
| T-2 | after sign-up, without a company | Title: "Sua conta está pronta". Text: "Se você vai bater o ponto, avise seu gestor que já se cadastrou. Quando ele liberar, a companhia abre aqui sozinha. Se a companhia é sua, crie agora." |
| T-3 | "member added", at the end | "Para acessar, entre com o seu telefone em {endereço}." (by e-mail and WhatsApp: "…com o seu e-mail ou telefone em {endereço}."; by e-mail only: "…com o seu e-mail em {endereço}.") |
| T-4 | "Início" before the admission | Title: "Seu ponto começa em {dd/mm/aaaa}". Text: "É a data da sua admissão. Se estiver errada, fale com seu gestor." |
| T-5 | "Início" without a linked record | Title: "Falta ligar sua conta ao ponto". Text: "Você já está na companhia {companhia}. Peça ao seu gestor para ligar sua conta ao seu cadastro de funcionário." Button: "Ver minhas tarefas" |
| T-6 | the invitation's WhatsApp message | "Olá, {nome}! Para bater o ponto da {companhia} no celular, abra {endereço}, toque em «Criar conta» e use este número. O código chega por WhatsApp. Quando terminar, me avise." |
| T-7 | the invitation's window | Title: "Convidar {nome} para bater o ponto". Text: "Abrimos o seu WhatsApp com a mensagem pronta. É você quem envia." Field: "Celular do funcionário". Button: "Abrir o WhatsApp" |
| T-8 | "Liberar o ponto" | Title: "Liberar o ponto para {nome}?". Text: "A conta do celular {celular} está no nome de {nome na conta}. Confira se é a mesma pessoa. Ela vai ver só o que é dela." Buttons: "Voltar", "É esta pessoa, liberar" |
| T-9 | the states on the employee's page | "Convidado em {dd/mm/aaaa}, no celular {celular}. Ainda não criou a conta." · "Cadastrado. Falta você liberar o ponto." · "Pronto para bater ponto, com o celular {celular}." · "Pronto a partir de {dd/mm/aaaa}, com o celular {celular}." |
| T-10 | buttons on the employee's page | "Convidar para bater o ponto" · "Convidar de novo" · "Liberar o ponto" |

## Docs to change with the code

`staff` (`CLAUDE.md`, `docs/employees.md`, `docs/time-clock.md`, `docs/integration.md`), `party/docs/companies-and-members.md`, `notification/CLAUDE.md`, the screens `employee.md`, `employee-access-dialog.md`, and `employee-home.md`, `navigation.md`, and `voice-tone.md` ("convidar" is allowed only for this invitation).

## Out of scope

- An access that opens by itself after the sign-up, and a message to the manager when the person signs up.
- Inviting several employees at once, and the state in the list of employees.
- Punching offline.

## Test with the user

On a real phone, Android and iPhone, over https and with a real WhatsApp message: invitation, sign-up, "Liberar o ponto", login, punch, own month. Not done yet; it is done with the user.
