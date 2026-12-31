# Driver and carrier on the scale ticket: what is left to do (backlog #180, number proposed)

**Status:** slices 1 (the server) and 4 (the printed ticket) built (2026-12-30), slices 2 and 3 (the scale program) built (2026-12-31); the program's new version is published only after slice 1 is in use; no question for the owner · **Track:** Full (tickets already in the stock, and a permission in the scale's database); slice 4 Normal · **Modules:** `weighing`, the scale program (`desktop/scale-app`), frontend (`weighing`) · **Company kinds:** grain merchant · **Input:** user, 2026-12-29 (BAL-51) · **Completes:** slice 4 of [scale-app](scale-app.md) (AC-80 to AC-84, decided 2026-12-03) and [ticket-correction](ticket-correction.md) (AC-21 to AC-24) · **Design:** [ADR 0006](../../adr/0006-scale-desktop-app.md), Decision 17

All names and figures here are invented.

## Problem

The paper of ticket 48213 has "Motorista: José" and "Transportadora: Transportadora Exemplo". On the site the same ticket says "Motorista: Não informado pela balança" and has no carrier, so who registers the freight looks for the paper. The site is ready for both and in use. The program at the scale never reads them, and the read-only login it uses isn't allowed to.

## What he said

"O motorista e a transportadora são enviados sim, é uma correção que pode ser feita, por que no ticket de papel eles aparecem, o motorista o balanceiro sempre colocar, mas a transportadora não é obrigado, então ele nem sempre coloca" (BAL-51). So they are in the scale's program, and a ticket without a carrier is normal: nothing asks for it, and nothing warns.

## Where they are typed and who reads them

| | Driver | Carrier |
|---|---|---|
| Typed at the scale | always, by who weighs | only sometimes |
| Typed on the site | in "Novo ticket manual", optional. In "Corrigir ticket" of a scale ticket, chosen among the codes the scale has sent: this program has sent none | the same |
| Ticket's page, "Transporte" | name, code and "Vincular" | the same, only when the ticket has one |
| List of tickets | under the plate | no |
| **Freight** | not used | "Registrar frete" opens with it, when the scale's code is linked to a registered carrier; the person may change it |
| **Note** (nota fiscal) | isn't on it | comes from the sale's freight, never from the ticket, and needs a CPF or CNPJ. The plates come from the ticket |
| **Printed ticket** | yes, "Motorista" | yes, only when the ticket has one (slice 4) |
| Export, assistant | yes | yes |

Neither one moves grain or money, and the code of a driver or a carrier without a link never holds a ticket.

## What an old ticket shows

| Ticket | Today | With this spec |
|---|---|---|
| Weighed after the new program is there | "Não informado pela balança" | José, Transportadora Exemplo |
| Weighed before, since the day the program started to send | the same | the same as above, filled in by itself, with "Completado pela balança em 20/01/2027 09:12." and without the mark "Corrigido" |
| Weighed before that day | the same | the same, for good |
| The scale has no carrier for it | no line | no line |
| Freight already registered, note already issued | what they have | don't change |

## User stories

- **US-1** As the clerk who registers the freight, I want the carrier of the paper on the ticket, so that I don't look for the paper.
- **US-2** As the clerk who corrects the tickets, I want the old ones filled in without touching what I corrected.

## Acceptance criteria

### The scale program

- **AC-1** Given 48213, then it goes with José and Transportadora Exemplo, each with the scale's code and name, and never a CPF or CNPJ. Given no carrier, or a name that can't be read, then the ticket goes all the same, without the carrier or with the code only. (AC-80, AC-81)
- **AC-2** Given the scale's database doesn't allow the two columns yet, then the program sends every ticket as it does today, and the screen says "O motorista e a transportadora ainda não são enviados: falta uma permissão no banco da balança. Fale com o suporte.". Given the permission and the program started again, then the sentence is gone and AC-1 holds.
- **AC-3** Given the first start that can read both, then the program goes once over the tickets since the day it started to send, and sends again only the ones that have a driver or a carrier. The screen counts the ones that went: "Enviando os tickets desde 01/10/2026: 120 enviados", without the total of the first installation, because most of them don't go again. A truck weighed meanwhile passes ahead of the old ones: with 3.000 of them it waits at most 5 minutes, and only that day. If the computer is turned off, it goes on from where it stopped. (AC-82)
- **AC-4** Given an old ticket that was removed on the site, then it isn't filled in and doesn't go to "Com erro": the program stops following it. Given one that an older version sent with "Enviar mesmo assim", then it gets José too, and isn't held in "Retidos (peso final)": its weight on the site doesn't change.

### The site

- **AC-5** Given 48213 in the stock, with its weight corrected by a person from 30.000 kg to 29.500 kg, when the scale sends it again with José as the only news, then José is there and the weight is still 29.500 kg. No reversal, nothing in "Para revisar", no "Corrigido", and the program gets a yes. The same for a plate, a producer or a date corrected by a person, and when the scale renames, replaces or empties the driver.
- **AC-6** The same in any state of the stock, in a closed month or harvest, and with a note, contract, freight or payment linked. A driver a person chose or took off stays as the person left it, whatever comes with it: the fill-in only completes what is empty.
- **AC-7** Given one sending with José and also another weight typed at the scale, then today's rule holds: José enters at once, and the weight waits in "Para revisar". Only the weight: a plate a person corrected, sent again as before, stays corrected and doesn't wait. (AC-23)
- **AC-8** Given code 7 linked once to Transportadora Exemplo, then "Registrar frete" on 48213 opens with it. Without the link it opens empty, as today. The old tickets bring many codes without a link at once, so in the list of codes the producers come first: only theirs hold tickets.
- **AC-9** Given "Imprimir", then "Transportadora" comes right after "Motorista", only when the ticket has one: the registered name when the code is linked, else the scale's name, else the code. "Motorista" without a driver stays "—".
- **AC-10** The names are personal data: never in logs, and with the ticket's rules of retention, audit and export. (AC-84)

## Who does what, and the scale on the old version

| Side | Part |
|---|---|
| Site | receives, stores, shows, lists and exports both: in use already. Built since: AC-5 (slice 1) and the printed ticket (slice 4) |
| Scale program | reads both, sends them, and goes over the old ones (slices 2 and 3) |
| Scale's computer | one visit, which can be remote: run the script of the read-only login again, with two more columns of the table of tickets, and start the program again |

- **While the scale runs the old version**, tickets arrive without both, as today. Nothing breaks and nothing is held.
- **The site goes first.** Without slice 1, the old tickets a person corrected would go wrong: a corrected weight would open a false change in "Para revisar", tried again every hour, and in the stock a corrected plate would go back to the scale's. The program updates itself, so its new version is published only after slice 1 is in use.
- **Before the visit**, the new program works as the old one (AC-2): the update may arrive on any day. Without AC-2 the scale would stop sending: the database refuses the whole read when one column isn't allowed.
- Going back to the old program: it sends each recent ticket again without both, and today's rule would take them off the site, as a change at the scale. So go back only with the owner's yes.

## Notes for the Architect

- **Slice 1:** in `resend` (`weighing/.../ticket/register.rs:814`), when the import without its driver and carrier is the version last sent (`was_last_sent_as`, `ticket.rs:1168`), apply only those two, only where the ticket has none, and store the new fingerprint. The correction is already the right one (`source_of_resend`, `ticket_change.rs:88`). The list of codes is ordered in `participant_alias_repository.rs:150`.
- **Slice 2:** `held_passes` (`store.rs:588`) also accepts the content without the two: the old version sent it so, and with José it would look new and be held (AC-4). The two columns stay out of `read_columns()` (`schema.rs:74`), which feeds every query and the check of the connection. They get their own list and one probe at the start; the errors 230 (not allowed) and 207 (no such column) both mean "go on without". `tests/grants.rs` compares the script with the two lists. `load_related` (`lib.rs:139`) makes a ticket unreadable when a producer's name can't be read: not for these two. `core` and `body.rs` already know both roles.
- **Slice 3:** the ordinary scan covers only 30 days (`engine.rs:35`), but the whole pass exists: with the read position back to `NotStarted`, once, the program reads everything since the start date, page by page, goes on after a restart and sends only what changed (`queue.md:12`). Two things are missing: a ticket never sent goes first in the queue (`store.rs:823` orders only by the weighing), and a 409 `ticket_conflict` on a resend nobody asked for closes the ticket, as the report of removals does (`queue.md:117`), instead of failing (`answer.rs:81`).
- **Slice 4:** `ticket-print.tsx:16,69` and `design/screens/weighing/ticket.md:515`.
- The Windows jobs don't run by themselves (CI is manual since 2026-12-03): start them before the tag, and tell the owner the result.

## Slices (each at most a day; none has a migration)

| # | What goes live | Module | Depends on |
|---|---|---|---|
| 1 | The fill-in leaves what a person corrected, and the producers first in the list of codes (AC-5 to AC-8) | `weighing` | nothing |
| 2 | The program reads and sends both, or says what is missing (AC-1, AC-2) | `desktop/scale-app` | 1 in use |
| 3 | The old tickets (AC-3, AC-4) | `desktop/scale-app` | 2, in the same version |
| 4 | The carrier on the printed ticket (AC-9) | frontend `weighing` | nothing |

AC-6 and AC-10 are mostly today's behaviour: the tests of slices 1 and 2 cover them. Slices 1 and 4 fit any publication. Slices 2 and 3 go in one version of the program, with [scale-weight-always-equal](scale-weight-always-equal.md) (#179). The same visit can allow the column that may hold the measured moisture (`Indice`, SA-15).

**Out of scope:** the driver on a freight or on a note, and paying a driver (SA-35); the driver's CPF; a list of the scale's drivers; filling in tickets of before the program.
