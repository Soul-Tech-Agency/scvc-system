# Immediate alert for tickets awaiting a link

**Status:** Q-1 to Q-6 answered (user, 2026-10-30); all questions answered; **ready** · **Backlog:** #69 · **Modules:** `weighing` (alerts), `notification` (the WhatsApp message) · **Rule changed:** [weighing, Alerts](../../../backend/crates/weighing/docs/stock.md#alerts) (today: the responsible is told only after a ticket waits 24 h in `AwaitingLinks`, then every 24 h)

Labels: **[confirmed]** the user said it · **[proposal]** my recommendation · **[blocker]** stops marking the slice ready.

## Problem

A ticket imported from the scale whose product or producer code has no link stays in `AwaitingLinks` and out of the stock. The responsible of the scale learns it a day later. The user wants to be told when it arrives.

## Decisions (user, 2026-10-30) [confirmed]

| Topic | Decision |
|---|---|
| When | at the moment the ticket arrives, not after 24 h |
| Import vs day to day | "when the import happens, send only once; in the day to day, a message for each ticket, saying which ticket and who the person is" |
| Reminder | none: no 24 h reminder (the immediate alert is the only one) |
| Text | names the missing code (product/producer) and leads to the screen where the link is made |
| Night | messages are held between 22:00 and 06:00 and sent in the morning |
| Lenha | tickets marked "não vai ao estoque" (and any Skipped) never alert ([firewood-by-the-metro](firewood-by-the-metro.md) AC-5) |

## Acceptance criteria

- **AC-1** Given a ticket that arrives **in the normal flow** (not marked by the app as catch-up, see Import vs normal flow) and stays in `AwaitingLinks`, when it is saved, then the responsible of its scale gets **one WhatsApp message for that ticket** within 1 minute, saying which ticket it is (its number and date), the producer's name as the scale sent it, and which code is missing a link (product and/or producer).
- **AC-2** Given tickets **marked by the scale app as catch-up** that leave tickets in `AwaitingLinks`, then the responsible gets **one single summary message per import and scale**, with the number of tickets and the distinct missing codes; no producer name appears in the summary. Never one message per ticket of an import.
- **AC-3** Given a ticket that does not stay in `AwaitingLinks` on arrival (Posted, Skipped, Rejected, Requested), then no alert is sent. Given a ticket marked "não vai ao estoque" or Skipped, then it never alerts.
- **AC-4** Each message leads to the screen where the link is made (named in words if a direct link can't be built), in pt-BR.
- **AC-5** **No reminder:** a ticket is alerted once; staying stuck for 24 h or more sends nothing new. The existing 24 h repeat is removed. The tickets stay visible in the existing list of tickets awaiting a link.
- **AC-6** Given the responsible is no longer a member, **or is a member without a proven WhatsApp number**, then the message goes to the company's owners (the same rule for both), so the alert is not lost **[technical decision, Maestro 2026-10-30]**. Given no one can be reached, the ticket stays `AwaitingLinks` and in the list; no error reaches the scale app.
- **AC-7** **Producer's name (personal data):** the name goes only to the scale's responsible or, as fallback, to the company's owners; never to another member or company. It is not written in logs or in the summary of AC-2.
- **AC-8** **Night:** given a ticket that arrives between 22:00 and 06:00 (company time zone, **[proposal: America/Sao_Paulo]**), then its message is held and sent at 06:00. Held messages go as **one summary at 06:00 when there are more than 3**; with 3 or fewer, one message each **[confirmed, Q-6 (b)]**. A ticket linked before the morning is dropped from the held messages (AC-9).
- **AC-9** Given a ticket linked after its alert or while it is held, then no message about it is sent or kept.
- **AC-10** Company isolation: a message names only tickets of the scale's own company and goes only to that company's members; a failed WhatsApp send never blocks or rolls back the ticket import, and is retried at most a few times **[proposal; the Architect sets it]**.

## Import vs normal flow [confirmed, Q-5 = R3]

The scale app **marks the tickets it sends while catching up on old ones** (after a stop). Those tickets become **one summary per scale**; the tickets of the normal flow, **one message each**.

- **AC-11** Given the sending of tickets carries the catch-up mark, then the tickets are saved as usual but alert as one summary per scale and sending (AC-2), never one per ticket.
- **AC-12** Given tickets without the mark (the normal flow, or an app version that doesn't send it), then they alert one message each (AC-1). **Consequence to accept:** an old app version that catches up without the mark would send one message per ticket; the release of the app and the API goes together, and the Architect says whether a safety net is wanted (e.g. an age or burst rule); none is specified here because the user chose R3 alone.
- **AC-13** The mark is only set by the scale app of the company's own scale; a user's request can't set it; it changes only the alert, never the ticket or its stock.

## Cap, corrections and summaries [confirmed, user 2026-10-30 night]

- **AC-14** **Hourly cap:** a scale sends at most **20 individual messages per hour** (a sliding hour); the tickets beyond the 20th in that hour are not sent one by one but gathered in **one summary of the excess** (text 5), sent when the hour allows, naming the count, never the producers' names.
- **AC-15** **Corrections by a user do not alert:** a ticket that a member corrects (changes its product, producer or weights, see [ticket-correction](ticket-correction.md)) and leaves in or returns to `AwaitingLinks` raises no new alert; only the arrival of a ticket does.
- **AC-16** **Summaries carry only counts of producer codes:** the import summary (AC-2), the night summary (AC-8) and the cap summary (AC-14) show the number of distinct producer codes missing a link, never their names or the producers' names; product codes are shown with the product name. Only the individual message (AC-1) carries the producer's name (AC-7).

## Message texts (pt-BR) [proposal for the user to read; wording only]

Placeholders in braces. Every message ends with the link to the screen of links (named "Vínculos da balança" in words if the link can't be built).

1. **Individual (AC-1):**
   "Balança {balança}: o ticket nº {número} de {data}, produtor {nome do produtor}, está aguardando vínculo. Falta vincular: {produto «{nome do produto}» (código {código}) | produtor (código {código}) | produto e produtor}. Vincule em: {link}"
2. **Import summary (AC-2, catch-up from the app):**
   "Balança {balança}: {n} tickets enviados entre {data inicial} e {data final} aguardam vínculo. Faltam {p} códigos de produto: {nome do produto (código)}, … e {q} códigos de produtor. Vincule em: {link}"
   (singular: "1 ticket", "1 código de produtor"; the list of products is cut at 5 with "e mais {k}".)
3. **Night summary (AC-8, more than 3 held):**
   "Balança {balança}: {n} tickets chegaram entre 22h e 6h e aguardam vínculo. Faltam {p} códigos de produto: {nome do produto (código)}, … e {q} códigos de produtor. Vincule em: {link}"
   (3 or fewer held: the individual text of 1, one each.)
4. **Cap summary (AC-14):**
   "Balança {balança}: mais {n} tickets aguardam vínculo desde {hora}; passamos de 20 avisos nesta hora e juntamos o restante aqui. Faltam {p} códigos de produto: {nome do produto (código)}, … e {q} códigos de produtor. Vincule em: {link}"
5. **Accepted additions (Malha, PO confirmed):** the individual message shows the date and the time ("de {data} às {HH:mm}"); a message held by the night rule adds "Ele chegou durante a noite." (individual) ; when the ticket has no producer code, the missing part reads "produtor (o ticket veio sem produtor)" and no producer name is shown; a summary omits the part with 0 codes (no "0 códigos de produtor").
6. Texts are the user's to adjust; the Product Designer/notification owner may rephrase without changing the rules (the data each text shows is the rule).

## Slice

One slice, **ready** (also needs the scale app's change to send the mark, #62). The Software Architect decides the mechanism (event, job, window) and what becomes of `alerted_at` and of the hourly job that sent the 24 h repeat. The `weighing` Alerts document changes only when implemented.
