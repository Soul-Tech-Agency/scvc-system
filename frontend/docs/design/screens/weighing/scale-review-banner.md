# Avisos da balança e dos tickets (avisos no sino e contador do menu)

**Route:** none. Five notices in the bell of the header (3.3) and a counter on the sidebar entry "Para revisar" · **Layout:** App · **Users:** the people who can correct tickets: the clerk and the owner (decide); a user with only `ticket:read` (the scale operator) does **not** see the two notices of the reviews (decided 2026-12-03) but sees the three of the tickets, as on the Tickets page before, and the farm-side roles never (a farm has no scale) · **Permission to see the notices:** owner or `ticket:update` for the reviews, `ticket:read` for the tickets; the sidebar counter and the review page stay readable with `ticket:read` · **Company kind:** grain merchant only

Rules: `docs/product/features/scale-app.md` (AC-67, AC-68, AC-85), `docs/adr/0008-ticket-removed-at-scale.md` (§8 and §R6: `GET /scale-reviews/summary`). Patterns: `design-system.md` 3.2 (sidebar), 3.3 (the bell), 6.8, 8. Destination: `scale-review.md`.

> **Bell, not bands (user, 2026-12-26).** These were two full-width banners at the top of every screen. They are now notices in the bell of the header, with the same permissions and destinations.

> **Cards by category, and the tickets too (user, 2026-12-27).** The texts became a short title and a line, in cards by category (3.3), and the strip "Tickets que precisam de você" lost its two lines on the Tickets page: they are the category Tickets of the bell. The strip stays there only for the possible duplicates (`tickets.md`).

## Purpose

While something waits for a person, everyone who can act on it or follow it sees it in the bell of every screen, in the words of the business, with one way in. It disappears by itself when nothing waits. It is information with one action, never a modal and never dismissible: a pending deletion is a stock that may be wrong.

## The summary

`GET /scale-reviews/summary` (`ticket:read`) answers `{ removals, changes, reasons_pending, months_closed, awaiting_links, rejected, possible_duplicates, awaiting_approval, single_discounts, ticket_ids, can_decide }`:

| Field | Counts |
|---|---|
| `removals` | tickets deleted at the scale that wait in "Exclusões" |
| `changes` | tickets changed at the scale that wait in "Alterações" |
| `reasons_pending` | tickets deleted at the scale, in any state, without a reason ("Motivo pendente") |
| `months_closed` | tickets that wait for their closed month to be reopened (`scale-review.md`, "Mês fechado") |
| `awaiting_links` | tickets of the whole company, in any period, waiting for a link |
| `rejected` | tickets of the whole company, in any period, refused by the stock, without the possible duplicates: those wait for a check, not for a correction, and are a line of the Tickets page and a notice of their own (3.3); and without the ones in `months_closed`: those need no correction |
| `possible_duplicates` | tickets of the whole company, in any period, that wait for a person because of another of the same load (`ticket-do-not-post.md`) |
| `awaiting_approval` | manual tickets that wait for an approval (`ticket-manual.md`) |
| `single_discounts` | tickets with one discount or none that nobody checked (`ticket.md`, Descontos) |
| `ticket_ids` | not a count: for each count, the ids of its tickets, at most the 200 newest. The bell tells a new ticket from one that stayed by them, when the list has as many as the count (3.3, "Som dos avisos") |
| `can_decide` | not a count: whether the person can decide the reviews (owner or `ticket:update`) |

The shell asks for it when the App layout loads (grain merchant companies only, with `ticket:read`; the bell and the sidebar counter share the one request), when the window gets focus, every 30 seconds (promised to the user, 2026-12-29; in a hidden tab every 60, and only with "Som dos avisos" on, so that it can sound: user, 2026-12-27; once the session has ended it stops), and after anything saved that changes a ticket, a review, or the link of a code. A failed read is said inside the bell, with "Tentar de novo" (3.3), so an open bell never says "Nenhum aviso." without knowing it; a 403 or a 404 draws nothing.

## The notices

Each is a card of the list in the bell (3.3) and counts as one in the number of the bell, however many tickets it has; the pill has the tickets. None can be dismissed or marked as read.

| Notice | Shown when | Title | Detail | Pill | The card goes to |
|---|---|---|---|---|---|
| Reviews (Balança) | `can_decide`, and `removals` or `changes` above 0 | both: "Exclusões e alterações para revisar"; only removals: "Exclusão para revisar", "Exclusões para revisar"; only changes: "Alteração para revisar", "Alterações para revisar" | the nonzero counts: "3 exclusões e 1 alteração", "1 exclusão", "2 alterações" | the sum | `/balanca/revisao?aba=exclusoes` when `removals` > 0, else `?aba=alteracoes` |
| Reasons (Balança) | `can_decide`, and `reasons_pending` above 0 | "Excluído sem motivo", "Excluídos sem motivo" | "1 ticket espera o motivo", "{n} tickets esperam o motivo" | the count | `/balanca/revisao?aba=exclusoes&mostrar=sem-motivo` |
| Links (Tickets) | `awaiting_links` above 0 | "Aguardando vínculo" | "Ainda não entrou no estoque", "Ainda não entraram no estoque" | the count | `/balanca/tickets?situacao=awaiting_links&periodo=todos` |
| Rejected (Tickets) | `rejected` above 0 | "Recusado pelo estoque", "Recusados pelo estoque" | "Precisa de correção", "Precisam de correção" | the count | `/balanca/tickets/recusados` (`refused-loads.md`) |
| Closed month (Tickets) | `months_closed` above 0 | "Esperando o mês reabrir" | "Veja o que ele espera", "Veja o que cada um espera" (some also wait for the review of an older ticket) | the count | `/balanca/revisao?aba=mes-fechado` |
| Duplicates (Tickets) | `possible_duplicates` above 0 | "Conferir duplicado" | "Espera uma pessoa para entrar no estoque", "Esperam uma pessoa para entrar no estoque" | the count | `/balanca/tickets?situacao=conferir_duplicado&periodo=todos` |

One more ticket or review in any of them shows the toast and sounds, also when others already wait (3.3, "Som dos avisos"); "Excluído sem motivo" only sounds.

"Aguardando vínculo" has a second link, "Vincular códigos": to `/balanca/codigos/participantes` with `participant_alias:read`, else to `/balanca/codigos/produtos` with `product_alias:read`, else absent.

The notices stay in the bell on `/balanca/revisao` and `/balanca/tickets` too, while their cause exists: the bell must not say "Nenhum aviso." while something waits. A member with `ticket:read` but not `ticket:update` sees only the Tickets notices; the review page opens read-only from the sidebar entry. A count that an API of the version before does not answer is read as zero: during a Deploy both versions serve for some minutes. The tickets waiting for a link and the refused ones are the ones that make the system send the WhatsApp warning to the scale's responsible after 24 hours (`weighing` Alerts); the bell never says that a message was delivered.

```
+------------------------------------------------+
| Avisos                                         |
| (Todos 5) (Balança 2) (Tickets 3)              |
| [balança] Exclusões e alterações      ( 4 )  > |
|           para revisar                         |
|           3 exclusões e 1 alteração            |
| [balança] Excluídos sem motivo        ( 2 )  > |
|           2 tickets esperam o motivo           |
| [ticket]  Aguardando vínculo          ( 12 ) > |
|           Ainda não entraram no estoque        |
|           Vincular códigos                     |
| [ticket]  Recusados pelo estoque      ( 3 )  > |
|           Precisam de correção                 |
| [ticket]  Esperando o mês reabrir     ( 3 )  > |
|           Veja o que cada um espera            |
+------------------------------------------------+
```

On a phone the same list is a sheet from the bottom, with "Fechar".

## The sidebar counter

The entry "Para revisar" of the group Balança (`navigation.md`: `/balanca/revisao`, icon `ListChecks`, visible with `ticket:read`) carries an `outline` `Badge` at the right with `removals + changes + months_closed` while it is above 0 (99 at most, "99+" above). The hidden text after the entry's name is "{n} para revisar". The count of reasons is not in the entry (it is not a review). On the collapsed rail the badge becomes a small dot with the entry's hidden text.

## Components

`NoticeBell` and `NoticeList` (the shell's, 3.3), `Badge` (outline, the counter), `SidebarMenuBadge`, `useCan('ticket:read')`, a query for the summary (`useScaleReviewSummary`, shared in `features/weighing`).

## Actions

| Action | What it does | Call |
|---|---|---|
| The reviews card | goes to the review screen on the tab of the first nonzero count | none |
| The reasons card | goes to the "Sem motivo" view | none |
| The two Tickets cards | go to the list with that situation, every period, and no other filter | none |
| Vincular códigos | goes to the codes of the scale | none |
| (background) | reads the summary | `GET /scale-reviews/summary` (`weighing_scale_review_summary`) |

## States and texts

| State | What the user sees |
|---|---|
| Loading | the bell with no number; "Carregando…" inside |
| All zero | nothing; "Nenhum aviso." when the bell has no other notice |
| Some count above 0 | the notices above, in order, and the number of the bell |
| Error or offline | "Não foi possível carregar. Tentar de novo." inside the bell; the connection banner (3.4) says the connection is lost |
| No `ticket:update` (read-only) | only the Tickets notices |
| Farm company | nothing; the query is not made |
| Counts change while the page is open | the text updates in place, with no announcement and no animation |

## Responsive

A popover from 768 px, a sheet from the bottom below it (3.3). "Vincular códigos" is always under the detail.

## Accessibility

- Neither the bell nor its list is a live region (no `role="status"`, no `aria-live`), so a change of the count after a refetch is never announced. The number is in the accessible name of the bell ("Avisos: {n}"). The review page announces what the person did.
- The icon, the pill, and the arrow are decoration. The card is one link named by category, title, count, and detail ("Balança: Excluídos sem motivo, 2. 2 tickets esperam o motivo"); "Vincular códigos" is the next stop of Tab.
- The text over the soft colors has the contrast of the tokens (`tokens-color.md`) in both themes; nothing is only color.
- The counter badge has the hidden text; the dot of the collapsed rail has it too.

## Acceptance criteria covered

| AC | Where |
|---|---|
| AC-67 (the warning for those who can correct tickets, by the user's decision of 2026-12-03, narrowing "everyone with `ticket:read`"; the counts of each kind; the way into the review; a counter on the menu; it goes away when empty) | the first notice, the counter |
| AC-85 (the tickets without a reason) | the second notice |
| AC-68 (visible with `ticket:read`) | Permission |

## Open points

- AC-67 proposed a banner "on the ticket list and the home screen" plus a counter on the menu; the user decided (2026-12-03) on every screen, only for users who can correct tickets (owner or `ticket:update`), and later (2026-12-26) in the bell of the header instead of bands.
- Reviews and reasons are two notices because they lead to different views.
- The summary answers only numbers: when one ticket leaves a list and another enters between two readings, the new one makes no sound. To tell them apart it has to answer which tickets it counted.
