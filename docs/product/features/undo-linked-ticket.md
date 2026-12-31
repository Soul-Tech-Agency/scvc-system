# A special permission to undo a ticket tied to a nota, a contract or a bill (backlog #173)

**Status:** slices 1 to 4 built (2026-12-31), the rule of slice 3 off by `LINKED_UNDO_PERMISSION_ACTIVE`; next: slice 5; no question for the owner · **Track:** Full (permissions, money, stock) · **Modules:** `shared_kernel` and `weighing` (owner), frontend (`party`, `auth`, `weighing`) · **Company kinds:** grain merchant only: `weighing` serves no farm, so the permission isn't offered in one · **Input:** user, 2026-12-29 (first page, "regras que ninguém pergunta", item 2; BAL-30, BAL-P2, BAL-35) and 2026-12-30 (answer 6) · **Rules:** [Stock](../../../backend/crates/weighing/docs/stock.md), [Approval of manual tickets](../../../backend/crates/weighing/docs/manual-tickets.md)

All names and figures here are invented.

## Problem

Ticket 48213 is an exit of 500 sacas already sold: contract 45, NF-e 1234, a bill of R$ 60.000,00. Lia, who only corrects weighings, can undo it by writing three letters as a reason and clicking "Eu concordo, desfazer". The reason and the agreement exist; who may do it doesn't.

## Decisions

### By the user

| Topic | Decision | Source |
|---|---|---|
| The rule | "Não pode, se isso acontecer é preciso dar um motivo e ser aprovado por alguém que tenha permissões especiais" | first page, item 2 |
| How | "Não deve ser impedido, mas precisa haver motivo, permissão e um botão de “eu concordo” antes disso acontecer" | BAL-P2 |
| Money already received | a proof that it went back is needed too | BAL-30 (built, still off) |
| Who gives permissions like this | "Somente quem tem permissão superior pode repassar essas permissões" | FIS, contradiction 9 |

**Reading taken: a permission that lets the person do it, not an approval by another person.** Item 2 says "aprovado por alguém"; BAL-P2 is his direct answer about this act and asks for a reason, a permission and a button. On 2026-12-30 he also let whoever approves manual tickets approve one he typed himself: he controls who may do it, not that two people do it. An approval would also need a ticket that waits, a queue and notices, with the stock wrong meanwhile. Who lacks the permission asks someone who has it, and the record keeps the name of who took the decision.

### Defaults of this spec (not user decisions; a "no" changes the text here)

- The permission is new and separate: "Desfazer ticket ligado a nota, contrato ou conta" (`linked_ticket:manage`). It adds to "Alterar tickets" (`ticket:update`), and alone it does nothing.
- Only an owner gives it, as "Aprovar ticket manual". **Only the owners start with it**, and they always have it.

## Which tickets need it

| What is linked | Needs it | Example |
|---|---|---|
| A nota | yes | NF-e 1234 |
| A contract: of the sale, also when it is split between contracts or only partly in one; one of its fixações; or a service contract | yes | contract 45 |
| A bill: of the sale, of the withdrawal's fee, or of the freight | yes | sale of R$ 60.000,00; fee of R$ 150,00; freight of R$ 900,00 |
| A sale still without price, contract and bill | no | every exit creates one by itself; asking here would stop the whole scale |
| A withdrawal without a fee, a freight without a bill | no | |
| Only a harvest closing | no | its own refusals hold, as today |
| Nothing | no | |

An entry is never linked to the purchase nor to the producer's note: these are of the purchase, not of the ticket.

## User stories

- **US-1** As the owner, I want only people I chose to undo a ticket that already has a nota, a contract or a bill, so that a sale doesn't come undone by accident.
- **US-2** As who works at the scale, I want to read why I can't undo it and whom to ask, so that I don't get stuck.

## Acceptance criteria

Lia has "Alterar tickets". Caio has it and the new permission.

- **AC-1** Given Lia opens "Desfazer lançamento" on ticket 48213, then she sees what is linked, as today, and "Este ticket está ligado a nota, contrato ou conta. Só o dono, ou quem tem a permissão “Desfazer ticket ligado a nota, contrato ou conta”, pode desfazer." There is no reason field and no confirmation, only "Fechar". A direct call answers 403 with the same text, and the stock, the sale and the bill don't change.
- **AC-2** Given Caio or an owner, then he undoes it as today: the reason, "Eu concordo, desfazer", and nobody else has to approve.
- **AC-3** Given ticket 48214, 500 sacas out with the sale still without price, then Lia undoes it as today. When the sale gets its price, and with it a bill, she no longer can.
- **AC-4** Given the price arrives while Lia has the dialog open, then the server reads the links again when she confirms and refuses with AC-1. If the links can't be read, nothing is undone: "Não foi possível ver o que está ligado a este ticket. Tente de novo."
- **AC-5** The same rule holds wherever a posted ticket is undone: "Desfazer lançamento"; "Não lançar", which undoes first; and the review of a ticket deleted or changed at the scale. In the reviews, Lia still has "Manter como está". The page that undoes an entry already used (EST-12) will ask for it too, on top of its own rule.
- **AC-6** The permission lifts no other refusal: an NF-e issued through the system and still in force (`sale_invoiced`: it is canceled first; user, 2026-12-29, FIS-P6), money received (`title_has_settlements`), a closed month (`period_closed`), a closed harvest. Given 11/2026 closed, then Caio gets the text of the closed month and the ticket stays posted.
- **AC-7** Given a member who manages the team and isn't an owner, then he can't give it, even if he has it: "Só um dono pode dar esta permissão." He can take it away, as today with the others of its kind.
- **AC-8** Given the release that brings it, then no member's permissions change. Until the rule is turned on, the member's form says "Por enquanto, o sistema ainda não bloqueia quem não tem esta permissão."
- **AC-9** The audit of the undo (`weighing.ticket.revert`), which already has who, when and the reason as a personal field, also gets what was linked: the kind and the number, no amounts and no names.
- **AC-10** The permission is of one company: Caio, a member of two, has it only where it was given. A ticket of another company is 404.
- **AC-11** An integration key can't receive it: "Chaves de integração não desfazem ticket ligado a nota, contrato ou conta." With `ticket:update`, it still undoes a ticket that needs no permission.
- **AC-12** The assistant doesn't undo a ticket that needs it, not even for an owner: "Este ticket está ligado a nota, contrato ou conta. Desfaça pela tela do ticket, onde aparece tudo o que está ligado." The agreement is of a person who sees the links, as in the approval of manual tickets. The others stay as today.

## What exists, and what an older version does

No migration and nothing rewritten: a ticket undone before stays undone, and a review that waits follows the rule from the day it is on. The stored permission needs no release that reads it first: the version in use reads a member by the format of each code and knows the action `manage`, as the review of `manual_ticket:manage` found. After going back, Lia can undo again, as today, and saving the permissions of a member who has the new one may be refused ("Permissão desconhecida") unless the way-back version keeps it, as it does with `manual_ticket:manage`.

## Turning it on without stopping anyone

1. **Big release 1:** the permission can be given; nothing is blocked yet (AC-8).
2. The owner gets the list of who undid tickets in the last 90 days (from the audit) and gives it to whom he wants.
3. **Big release 2:** the rule is on. If he gave it to nobody, the owners still can, and the others read AC-1.

## Notes for the Architect

- One function decides from a `TicketLink`: `nfe`, `service_contract`, `title`, a `detail` with `contract_id`, `fixation_ids` or `title_id`, or a sale `allocated` to a contract (split or in part, when `contract_id` is `null`; the page's answer doesn't show it). It runs in `RevertTicketUseCase`, `RevertScaleRemovalUseCase` and `DecideScaleChangeUseCase` (`Apply`), before anything is saved, when the ticket has a movement to undo. The jobs (`System`) don't pass through it.
- The refusal is `UseCaseError::ForbiddenBecause`, which already answers 403 with its own text.
- The screens don't repeat the rule: `GET /tickets/{id}/links` has `undo_refused` beside `data`, the text or `null`. The two reviews show the links kept with the review, so they read this route when the decision opens.
- One constant in the server, off (`LINKED_UNDO_PERMISSION_ACTIVE`); no twin in the frontend.
- The page that undoes an entry already used records an acceptance before the undo (`POST /movements/{id}/reversal-acceptance`, `inventory`), so that route refuses the same people, through a port.
- Lists the code must reach: `OWNER_GRANTED_PERMISSIONS` and `KEY_FORBIDDEN_PERMISSION_PREFIXES` (`shared_kernel`), `PERMISSIONS` (`weighing`), `frontend/src/lib/permissions.ts`, `EXCLUDED_RESOURCES` of the key's form.
- Docs in the same change: `authorization.md`, `weighing/CLAUDE.md`, `stock.md`, `scale-removals.md`, `integration-keys.md`, `assistant.md`, and the screens of the ticket and of the member's form.

## Slices

| # | What goes live (at most a day each) | Module | Depends on |
|---|---|---|---|
| 1 | The permission in the catalog (AC-7, AC-8, AC-10, AC-11) | integration: `shared_kernel`, `weighing` | nothing |
| 2 | The member's form, and the key's form without it (AC-7, AC-8, AC-11) | frontend (`party`, `auth`) | 1 |
| 3 | The rule in the three usecases, `undo_refused`, audit and assistant, off (AC-1 to AC-6, AC-9, AC-12) | `weighing` | 1 |
| 4 | The ticket's dialog, "Não lançar" and the two reviews (AC-1, AC-4, AC-5) | frontend (`weighing`) | 3 |
| 5 | Turning on, and the form's text without "Por enquanto…" | `weighing`, frontend | Big release 1 in use, and step 2 above |

**Out of scope:** an approval by a second person; the proof that the money went back (built, its own switch); canceling the nota or the bill, which the undo doesn't do by itself; the harvest closing.
