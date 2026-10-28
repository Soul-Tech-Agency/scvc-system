# Scale app (aplicativo da balança)

**Status:** specified; slices 1 and 2 ready except the items marked open (section Open questions: SA-1 to SA-9 need a fact from the scale computer or a user decision) · **Backlog:** #62 · **Modules:** a new Windows desktop app outside the backend (the "scale app"); the system side is the existing import of `weighing` (no backend change is asked here) · **Company kinds:** `GrainMerchant` (as `weighing`) · **Input:** [intake](../scale-app-intake.md) (what the user told and what the n8n flow does) · **Decisions:** [decisions, 2026-10-28 (user): scale desktop app](../../delivery/decisions.md)

Rules it relies on, not repeated here: [weighing, scales and import](../../../backend/crates/weighing/docs/scales-and-import.md) (the `POST /tickets` contract, idempotency by `event_id`, resend rules), [weighing, tickets](../../../backend/crates/weighing/docs/tickets.md) (fields, discounts), [scale resend by event id](scale-resend-by-event.md), [stock final weight](stock-final-weight.md) (the stock takes net weight minus discounts), [third-party weighing](third-party-weighing.md), [authorization, integration keys](../../../backend/docs/authorization.md).

## Problem

At the Balanças Jundiaí scale the weighing program (`gerenciadorpesagem.exe`, indicator BJ-850 on USB) saves each ticket in a local SQL Server. Today an n8n flow reads that database every 10 seconds and writes a Google spreadsheet; it needs the internet (Starlink drops), sends one ticket per cycle, never resends a ticket edited after it was processed, and does not feed the system. The user decided (2026-10-28): a **new Windows desktop app** reads the scale program's database and sends the tickets to the system only (`POST /tickets`); the spreadsheet is no longer written; tickets of product id 2 are skipped as the n8n does; unsigned installer for now (the Windows warning is accepted); tray icon and start with Windows; offline queue with automatic resend; a status screen (last ticket sent, errors, Resend); resend of tickets edited in the scale program (new `event_id`); designed to add other scale brands later.

## Decisions (user, 2026-10-28)

| Topic | Decision |
|---|---|
| What it is | a Windows desktop app that replaces the n8n flow and sends tickets to the system through `POST /tickets` |
| Destination | the system only; the spreadsheet is no longer fed. Rejected: keeping the spreadsheet in parallel |
| Skipped | tickets of product id 2 of the scale program, as the n8n does. Rejected: sending product 2 |
| Installer | unsigned for now; signing later |
| First version | tray icon and start with Windows; offline queue with automatic resend; status screen (last ticket sent, errors, Resend); resend of tickets edited in the scale program with a new `event_id` |
| Later | other scale brands: the app is built so a new brand adds a reader, not a rewrite (an outcome for the architect; this spec describes only the BJ-850 / `gerenciadorpesagem` reader) |

## Users

| Who | Wants |
|---|---|
| Scale clerk (operador da balança) | to weigh and finish tickets in the scale program as always, with nothing extra to do, and to see at a glance that the tickets are reaching the system, or what to do when they are not |
| Owner / office | the tickets in the system soon after the weighing, correct, never duplicated, and a ticket fixed at the scale fixed in the system too |
| Whoever sets up the computer (the owner or the person who installs) | to configure the app once (address, key, scale, database) and verify it works |

## User stories

- **US-1.** As a scale clerk, I want finished tickets to go to the system on their own, so that I do nothing besides weighing.
- **US-2.** As a scale clerk, I want the app to keep working when the internet drops and to send what is waiting when it returns, so that no ticket is lost or typed twice.
- **US-3.** As a scale clerk, I want to see the app's state (running, last ticket sent, what is waiting, errors) in one place, so that I know whether the system has my tickets.
- **US-4.** As a scale clerk, I want a ticket I corrected in the scale program to reach the system corrected, so that I fix it only once.
- **US-5.** As an owner, I want the app to send exactly what the scale computed (weights, discounts), so that the system's stock matches the sheet I used until now.
- **US-6.** As the person installing, I want a first-run screen that checks the database and the system connection before it starts sending, so that a wrong key or database shows at once.
- **US-7.** As an owner, I want the app to never change the scale program's database, so that the scale keeps working whatever happens to the app.

## Slices

| Slice | What | Depends on | Status |
|---|---|---|---|
| 1 | **Setup and first run** (AC-1 to AC-7), **reading and mapping** (AC-8 to AC-22), **sending, queue and retry** (AC-23 to AC-31), **status screen** (AC-32 to AC-36), tray and start with Windows (AC-37, AC-38), automatic updates (AC-45 to AC-47) | SA-1 to SA-5 (facts from the scale computer) answered (SA-8 answered 2026-10-28); the system needs no change | ready once SA-1 to SA-5 and SA-7 are answered (criteria written) |
| 2 | **Edited tickets resent** with a new `event_id` (AC-39 to AC-44), the Resend action (AC-35) | slice 1; SA-6 | ready once SA-6 is answered |

Slice 1 can be designed and the app's structure started now; what waits for answers is the exact reading query (columns, units, dates).

## Mapping: scale program → `POST /tickets`

Names of the scale program's tables and columns are those the n8n flow uses (intake); anything not in the intake is an open question (marked **SA-n**). The app sends what the scale computed and never recalculates a weight.

| System field | From the scale program | Rule |
|---|---|---|
| `scale_id` | the setup screen | the id of the scale registered in the system (the owner creates the scale in the system and copies its id) |
| `external_id` | `Tickets.Id` | sent as text. Stable for the life of the ticket |
| `scale_code` | `Tickets.Codigo` | the code given to the producer; required (a ticket without it is skipped, AC-15) |
| `direction` | `Tickets.TicketType` | `0` → `inbound` (entrada), `1` → `outbound` (saída); any other value: the ticket is skipped and shown as an error (AC-16) |
| `gross_weight_kg` | `Tickets.PesoBruto` | whole kilograms. **SA-1**: confirm the unit and that the value is whole (the BJ-850 weighs in steps of 20 kg) |
| `tare_weight_kg` | `Tickets.PesoTara` | same |
| (check, not sent) | `Tickets.PesoLiquido` | must be greater than 0 as in the n8n; the system computes net as gross minus tare. If `PesoLiquido` differs from gross minus tare, the ticket is not sent and shows as an error (AC-14) |
| `first_weighing_at`, `second_weighing_at` | **SA-2** | entrada: first weighing is the gross (truck arrives loaded), second is the tare; saída: first is the tare, second is the gross (as the n8n). The n8n does not use the times, so the columns, the type and the time zone are unknown. Sent in ISO 8601 with the UTC offset (e.g. `2026-10-13T14:20:00-03:00`); the second is never before the first |
| `tractor_plate` | `Tickets.PlacaCavalo` | the system keeps only letters and digits; empty is absent. Trailer plates: **SA-3** (no trailer column is known; none are sent until answered) |
| `product` | `ProdutoTicket` row of the ticket: `ProdutosId` (as `external_id`) and its name | the ticket is skipped when `ProdutosId` is `2` (AC-13). The product's **name** column or table is unknown: **SA-3** |
| `participants` producer | `Pessoas` row with `Id = Tickets.ProdutorId` | `partner_type` `producer`, `external_id` = `Pessoas.Id`, `name` = `Pessoas.Nome`; absent when the ticket has no producer |
| `participants` customer | `Pessoas` row with `Id = Tickets.ClienteFornecedorId` | `partner_type` `customer` (the n8n calls this person the buyer/"comprador"), `external_id` = `Pessoas.Id`, `name` = `Pessoas.Nome`. **SA-4**: on an entrada, is this person the supplier? the system does not accept the role `supplier` from a scale, so confirm that `customer` is right for entradas too |
| `discounts` | `DescontoGraoTickets` of the ticket | see "Discounts" below; entrada only |
| `third_party` | **SA-5** | the scale program may have a field for a pesagem avulsa; unknown. Until answered the app does not send it (absent means `false`) |
| `event_id` | made by the app | see AC-24 and AC-40 |

### Discounts: percentage, kilograms, or both

How the system treats a discount ([tickets](../../../backend/crates/weighing/docs/tickets.md#discount), [stock final weight](stock-final-weight.md)): a discount's **`weight_kg` is required** and is what counts: final weight = net weight − the sum of the discounts' `weight_kg` (exact to the gram, never rounded, more than 3 decimal places is refused with 422); the system **never recalculates** a discount. `measured_value` (the analysis result, e.g. 18,0) and `discount_percentage` (0 to 100, up to 3 places) are optional, informational (shown on the ticket). There is **at most one discount per discount alias** on a ticket, and an **exit has no discounts**. The total of the discounts cannot exceed the net weight.

What the n8n does: for moisture (`DescontoGraoId = 1`) and impurity (`= 2`) it takes the **largest `Porcentagem`** among the ticket's rows of that discount, and computes kg = Porcentagem ÷ 100 × `PesoLiquido`.

**Recommendation (SA-7):** the app sends **both**: `discount_percentage` = the largest percentage of the discount id (as the n8n), and `weight_kg` = percentage × net ÷ 100 as the system needs it. Reasons: `weight_kg` is the field that moves the stock, so it must be sent; the percentage is cheap and lets the ticket show the rate. If the scale program stores the discount's kilograms itself in a column (SA-7a), the app sends **that** value as the `weight_kg`, because "no difference from the sheet" (stock-final-weight) means the scale's own number wins over a recomputation. Without such a column, the kilograms are computed from the percentage and the net weight **exactly**; a percentage with up to 3 decimal places times a whole-kilogram net weight can have up to 5 decimal places, and the system refuses more than 3, so SA-7b asks the user how to round to the gram (recommendation: round half up to the gram, at most 0,5 g of difference per discount). `measured_value` is sent only if the scale program stores it (SA-7c); the app never invents one. The discount's `external_id` is the `DescontoGraoId` and its name is "Umidade" (id 1) or "Impureza" (id 2), fixed by the app.

If a ticket has several rows of the same discount id, the app sends one discount with the largest percentage (the n8n's rule). **SA-7d**: confirm that "largest" is right (and not the last, or the sum) with the query below.

## Skip rules (as the n8n)

A ticket that does not meet a rule is **not sent and is re-read on the next cycle** (it may still be unfinished), except where noted. The status screen shows the count of tickets waiting for the scale program, not as an error.

| Rule | Behavior |
|---|---|
| `PesoTara`, `PesoBruto` and `PesoLiquido` all greater than 0 | otherwise the ticket is unfinished: waits (silent) |
| `Codigo` filled | otherwise waits (silent) |
| product id `2` | skipped for good (decided by the user); not an error and not queued; counted on the status screen ("ignorados") |
| ticket with no product row | the n8n's rule is "continue only if the product id is not 2" and does not say what happens with no row: **SA-3** asks; until answered the app sends the ticket without a product (the system accepts it; it does not move the stock) |

## Acceptance criteria

### Setup and first run (slice 1)

- **AC-1.** Given the app installed and never configured, when it opens, then it shows the setup screen before anything is read or sent, and nothing is sent until setup is saved and tested.
- **AC-2.** Given the setup screen, then it asks, in pt-BR: **Endereço do sistema** (the API URL), **Chave de integração**, **Balança** (the scale id from the system), and the connection to the **banco de dados do programa da balança** (SQL Server: server/instance, database, user and password, or Windows authentication). Texts: "Endereço do sistema", "Chave de integração", "Identificador da balança", "Servidor do banco de dados", "Banco de dados", "Usuário", "Senha".
- **AC-3.** Given the setup screen, when the person presses "Testar conexões", then the app tests the database and the system **separately** and shows each result: database "Conectou ao banco da balança." / "Não foi possível conectar ao banco da balança: {motivo}."; system "Conectou ao sistema." / a specific reason: wrong address, "A chave de integração não foi aceita.", "A chave não tem permissão para enviar tickets." (no `ticket:create`), "Esta balança não existe na empresa da chave." (the system answers not found for the scale). The test sends no ticket and writes nothing in the system or the database.
- **AC-4.** Given the test passes for both, when the person saves, then the app starts; saving is allowed with a failing test only after a confirmation "Salvar mesmo assim? O envio não vai funcionar até as conexões responderem." (so a computer without internet at install time can be set up).
- **AC-5.** Given the integration key saved, then it is never shown again (the field shows only that a key is saved and can be replaced) and it is not readable by another Windows user of the computer; the same for the database password. Rule: [integration keys](../../../backend/crates/auth/docs/integration-keys.md).
- **AC-6.** Given the first run saved, then the app asks **once** from which date to send tickets (user decision 2026-10-28, SA-8): "A partir de que data enviar os tickets?" with a required date field and no option to send only new tickets, no preselected date. Every finished ticket of the scale program whose **second weighing is on or after that date** (the date counts as a whole day, in the time zone of the setup, `America/Sao_Paulo` by default and not the computer's zone, ADR 0006, Decisions 8 and 11) is sent, **oldest first**, then the new ones as they are finished: a retroactive import that moves the system's stock ([import](../../../backend/crates/weighing/docs/scales-and-import.md#import)); the screen says so: "Os tickets desde essa data entram no estoque do sistema." and asks to confirm the date before the first send. The n8n flow is stopped the day the app is set up; the two never run together (the screen reminds: "Desligue o fluxo do n8n hoje."). Without a date nothing is sent. Tickets before the date are never read. The date is kept; changing it later (AC-7) to an earlier date sends the older tickets (those already sent repeat harmlessly), and a later date stops nothing already queued. The status screen shows the progress while the old tickets go: "Enviando tickets desde {data}: {n} de {total}".
- **AC-7.** Given the setup saved, then the app reopens it any time from the window opened by "Abrir" ("Configuração"), shows the saved values (not the secrets), and applies a change without reinstalling; changing the scale id or the database asks "Mudar a balança ou o banco muda quais tickets são enviados. Continuar?".

### Reading and mapping (slice 1)

- **AC-8.** Given the database reachable, when the app reads, then it reads **only**: it never inserts, updates or deletes in the scale program's database and never locks a table for the scale program's writes (US-7). It connects with a read-only user when one is given; the setup screen suggests creating one.
- **AC-9.** Given the app running, then it checks the database for new or changed tickets every **10 seconds** (as the n8n), reading the pending tickets in each cycle in pages of at most 200 and not one per cycle, oldest first (an old ticket never waits behind a newer one; a retroactive import goes oldest first).
- **AC-10.** Given a finished ticket (AC-11 to AC-15), then the app builds the `POST /tickets` body with the mapping above and queues it (AC-23).
- **AC-11.** Given `TicketType` `0`, then `direction` is `inbound`, `first_weighing_at` is the gross weighing and `second_weighing_at` the tare weighing; given `1`, `direction` is `outbound`, the first is the tare and the second the gross. (As the n8n; the times: SA-2.)
- **AC-12.** Given a ticket with `PesoTara`, `PesoBruto` or `PesoLiquido` not above 0, then it is not sent and the app tries it again on later cycles (it may be unfinished). The same for an empty `Codigo`.
- **AC-13.** Given a ticket whose product row has `ProdutosId = '2'`, then it is never sent, never queued, never shown as an error; the status screen counts it under "ignorados" (US-1, user decision). If the product of an already-sent ticket is later changed to `2` in the scale program, the app does not send it again and does not remove it from the system (the system's ticket stays; the user handles it on the screen).
- **AC-13a.** *(Provisional, PO recommendation 2026-10-29, for the Maestro/user to confirm; SKIP-04.)* Given a ticket with **several `ProdutoTicket` rows** (the system takes one product per ticket), then the app looks at the distinct product ids of its rows:
  - **all rows are product `2`**: skipped as AC-13;
  - **some rows are `2` and exactly one other product id remains**: the ticket is sent with that product (the `2` rows are ignored, which is what the n8n did: it let the non-2 rows through and dropped the `2` ones), and the status screen counts the ticket among the "ignorados" notes as "Ticket {código}: linha do produto 2 ignorada.";
  - **more than one distinct non-2 product id**: the ticket is **not sent** and shows as an error "Ticket {código}: tem mais de um produto ({ids}). O sistema aceita um só por ticket." (choosing one at random would move the wrong grain in the stock); it is tried again if the ticket changes, and the person fixes it in the scale program or, for the owner, on the system's screen;
  - the same product id repeated in several rows counts as one product.
  Reason for the recommendation: "skip if any row is 2" would hide real grain from the system whenever a `2` row is added to a ticket, and the user's decision was only "do not send product 2", not "do not send the other product". Fact needed (SA-3): do tickets with several product rows exist, and which ids? Query: `SELECT TicketsId, COUNT(*) c, COUNT(DISTINCT ProdutosId) d FROM ProdutoTicket GROUP BY TicketsId HAVING COUNT(*) > 1;`
- **AC-14.** Given `PesoLiquido` different from `PesoBruto − PesoTara`, then the ticket is **not sent** and shows in the errors list as "Ticket {código}: o peso líquido não bate com bruto menos tara." (the system computes net from gross and tare; sending would store a different net than the scale printed). It is tried again if the ticket changes.
- **AC-15.** Given a ticket without `Codigo`, then AC-12 applies; given `Codigo` or `Id` repeated by another ticket, the app sends both (the system's key is the scale id + `Id`, and codes may repeat between scales).
- **AC-16.** Given a `TicketType` other than `0` or `1`, then the ticket is not sent and shows as "Ticket {código}: tipo de ticket desconhecido ({valor})."
- **AC-17.** Given an entrada with discounts, then the app sends at most one discount per discount id (1 umidade, 2 impureza) with the largest percentage, as in "Discounts" (SA-7); other discount ids found in the table are not sent and are counted in the errors list once per ticket as "Ticket {código}: desconto {id} não é enviado." (**SA-7e**: confirm whether other discount ids exist).
- **AC-18.** Given the discounts' kilograms, then the value sent is exact to the gram per SA-7a/SA-7b and the system's final weight equals the sheet's "líquido total" (stock-final-weight AC-1, AC-2). A discount total above the net weight is not sent and shows as "Ticket {código}: os descontos passam do peso líquido." (the system would answer 422).
- **AC-19.** Given a saída, then no discounts are sent.
- **AC-20.** Given a person (`Pessoas`) that does not exist for an id, or an empty `Nome`, then the participant is sent with its code and no name, or left out when the id is empty (the system accepts both, [import](../../../backend/crates/weighing/docs/scales-and-import.md#import)); the ticket is not held back.
- **AC-21.** Given the plate, then it is sent as typed in the scale program (the system normalizes it); an empty plate is not sent.
- **AC-22.** Given the units (SA-1) or the time zone (SA-2) not yet confirmed, then slice 1 is not released.

### Sending, queue and retry (slice 1)

- **AC-23.** Given a ticket to send, then it goes into a **local queue that survives closing the app and restarting the computer**, and is sent in order, oldest first. A ticket leaves the queue only when the system accepted it (201 or 200) or a decision of AC-27 applies.
- **AC-24.** Given a send, then the body carries an `event_id` that the app makes and **keeps unchanged for every retry of the same send** (a timeout, a dropped connection, a computer that restarts mid-send), and makes a **new** `event_id` only for a new version of the ticket (AC-40). The id is text up to 200 characters (ADR 0006, Decision 4: `{brand}:{external_id}:{n}:{fp16}`, e.g. `bj:9001:2:5f1c0a9e3b7d2e41`, where `n` is the ticket's local version number, 1 for the first send and +1 for each different version or "Reenviar", and `fp16` the first 16 hex characters of the fingerprint of the data sent; made once when the ticket is queued and stored with it). Rule: [scale resend by event id](scale-resend-by-event.md).
- **AC-25.** Given no internet, the system unreachable, a timeout, or a 5xx, then the ticket stays queued and is retried automatically with a growing wait between attempts (ADR 0006, Decision 6: exponential backoff with jitter from 5 s to 10 min), forever, with no attempt limit, until it succeeds; the status screen shows the number waiting and "Sem conexão com o sistema. Os tickets ficam guardados e serão enviados quando a conexão voltar." The retry of a send that may have reached the system is safe (AC-24: the same `event_id` returns the ticket as it is, no duplicate).
- **AC-26.** Given 201 (created), 200 (a repeat or updated), then the ticket is marked sent, with the time and the `event_id`, and leaves the queue.
- **AC-27.** Given an answer that retrying does not fix, then the ticket leaves the automatic retry, stays in the errors list with the system's own message, and is not lost:
  - 401 (key not accepted) or 403 (no `ticket:create`): **all** sending pauses with "A chave de integração não foi aceita. Confira em Configuração." and resumes by itself after the setup is saved; nothing is discarded;
  - 404 `not_found` (scale not found or removed): all sending pauses with "A balança não existe ou foi removida no sistema. Confira o identificador em Configuração.";
  - 422 `invalid` (a field the system refuses): that ticket shows "Ticket {código}: o sistema recusou ({mensagem})." and the others keep going; it is tried again only when the ticket changes in the scale program or the person presses "Reenviar";
  - 409 `ticket_in_stock`: "Ticket {código}: já está lançado no estoque. Peça para desfazer o lançamento no sistema e use Reenviar." (the rule of [import](../../../backend/crates/weighing/docs/scales-and-import.md#import));
  - 409 `ticket_conflict`: "Ticket {código}: foi removido do sistema e não pode ser recebido de novo.";
  - 429 (too many requests): retried later with the same rule as a network failure (it also waits as long as the system asks, when it says so);
  - 409 `event_id_reused`: **final**, not retried (ADR 0006, Decision 6). It should not happen, because the `event_id` carries the data's fingerprint; if it does, the ticket is marked failed, shows on the status screen with the system's message ("Este evento da balança já foi recebido com outros dados.") and is logged as a defect; "Reenviar" makes a new version with a new `event_id`.
- **AC-28.** Given one ticket in error, then the others behind it are still sent (a refused ticket does not block the queue), except when the whole sending is paused (AC-27, 401/403/404).
- **AC-29.** Given the computer clock wrong or offline for days, then the weighing times sent are the scale program's (not the app's clock); the app's clock is used only for "enviado às".
- **AC-30.** Given thousands of waiting tickets after a long outage or a retroactive import, then the app sends them without opening the scale program's database more often than every cycle and without making the system answer 429 repeatedly; when it gets 429 it waits (AC-27). The system's limit is the system's concern, not a rule here.
- **AC-31.** Given the app closed or the computer off, then no ticket is lost: on start it reads again from the last ticket it knows to be sent or queued and queues the missing ones (a restart never skips a ticket and never sends one twice: the `event_id` and the system's idempotency cover it).

### Status screen (slice 1; the Product Designer lays it out)

- **AC-32.** Given the app open, then the status screen shows, in pt-BR: the state ("Funcionando", "Sem conexão com o sistema", "Sem conexão com o banco da balança", "Envio parado: {motivo}"); "Último ticket enviado: {código} · {data e hora}"; "Aguardando envio: {n}"; "Com erro: {n}"; "Ignorados (produto 2): {n}"; "Aguardando a balança (incompletos): {n}"; the time of the last check of the scale program ("Última leitura: {hora}").
- **AC-33.** Given tickets with errors, then a list shows for each: the ticket code, the weighing date, and the error text (AC-14, AC-16, AC-18, AC-27), newest first; the person can copy the text.
- **AC-34.** Given an error that depends on something outside the app (database or system unreachable), then the status says what to do in plain words ("Confira se o programa da balança está aberto." / "Confira a internet.").
- **AC-35.** Given a ticket in the list (sent or in error), when the person presses "Reenviar", then the app sends it again now with a **new `event_id`** (slice 2: it resends the ticket as it is in the scale program) and shows the result; a ticket in the queue is not duplicated.
- **AC-36.** Given nothing to send, no errors, then the screen says "Tudo em dia." and the time of the last check.

- **AC-36a.** Given tickets skipped for product id 2, then the status screen names the product and counts them: "Ignorados (produto 2 — {nome do produto}): {n}", with the explanation "Estes tickets não são enviados ao sistema." (Q-7, provisional Maestro decision 2026-10-28; the name is the product's name in the scale program, or "produto 2" when it has none, SA-3).
- **AC-36b.** Given a ticket deleted or cancelled in the scale program (it disappears from the table or carries a cancelled mark, SA-9), then it is not sent; if it was already sent, **nothing is removed or changed in the system**. The status screen lists it under "Excluídos ou cancelados na balança" with the code and date and the text "Este ticket foi excluído ou cancelado na balança e continua no sistema. Para remover, um usuário precisa excluí-lo na tela de tickets do sistema." (Q-8, provisional Maestro decision 2026-10-28). A ticket never sent and then cancelled is simply not listed as an error. **SA-10:** how the scale program marks a cancelled ticket (a status column, or the row is deleted) is a fact from the scale computer; query: the column list of SA-1 and `SELECT DISTINCT <status column> FROM Tickets;`.

### Tray and start with Windows (slice 1)

- **AC-37.** Given Windows starting, then the app starts with it, in the tray with no window, and begins reading; closing the window never stops the app (it stays in the tray); "Sair" from the tray menu stops it after asking "O envio dos tickets para até você abrir de novo." (ADR 0006, Decision 2: a queue left at logoff or shutdown is sent at the next logon, never lost)
- **AC-38.** Given the tray icon, then it shows the state at a glance (working; waiting or error; paused) and its menu has "Abrir", "Pausar envio", "Sair" (ADR 0006, Decision 7); the setup ("Configuração") and the status are screens of the window opened by "Abrir". Given the app already running, a second start opens the existing window instead of a second sender (two senders would duplicate nothing thanks to the system's idempotency, but would double the load and confuse the status).

### Automatic updates (slice 1; user decision 2026-10-28)

- **AC-45.** Given the app running, then it checks for a new version **once a day** and when the person presses "Verificar atualização", downloads it from the project's own host, and installs it without the person doing anything beyond one visible notice; the update is installed when the sending queue is idle (nothing is lost: the queue survives, AC-23).
- **AC-46.** Given a downloaded package that is not authentic (not signed by the project's key, or damaged), then it is never installed and the status screen shows "Atualização recusada: o pacote não é confiável." (the installer being unsigned for Windows, the update's own signature is what protects the computer).
- **AC-47.** Given the status screen, then it shows the app's version, "Atualizado" or "Atualização disponível/instalando", and a failed check (offline) is silent and tried again the next day; an update never changes the saved setup.

### Edited tickets (slice 2)

- **AC-39.** Given a ticket already sent, then the app keeps what it needs to tell whether the ticket as sent changed: for every sent ticket, the version it sent (kept by the app, not in the scale program's database).
- **AC-40.** Given a sent ticket that the scale program changed (**what counts as edited**: any field the app sends differs from the version it last sent successfully: the weights, the weighing times, the code, the direction, a plate, the product, a participant's code or name, a discount's percentage or kilograms), then the app sends it again as a **new version with a new `event_id`**. The system then updates the ticket as "Corrigido pela balança" or answers `ticket_in_stock` ([import](../../../backend/crates/weighing/docs/scales-and-import.md#import)); a version equal to the one last sent is never resent.
- **AC-41.** Given a change in a field the app does not send (e.g., the operator's name), then nothing is resent.
- **AC-42.** Given an edited ticket that is still waiting in the queue (its first version not yet accepted), then the queue keeps **one** entry per ticket with the newest version (it would be pointless to send the old one); the `event_id` is new only if the old version may already have reached the system.
- **AC-43.** Given the app compares sent tickets with the scale program, then it covers the tickets of the **last N days** (a setting) **every 5 minutes** (ADR 0006, Decision 4; new and open tickets are read every 10 s, AC-9) (SA-6: N is 30, provisional Maestro decision 2026-10-28) and older ones only by the person's "Reenviar" action, so the check stays cheap.
- **AC-44.** Given an edit that the system refuses (422, `ticket_in_stock`), then AC-27 applies and the version is not retried until it changes again or the person presses "Reenviar"; the error text names what to do.

## Out of scope

- Writing the Google spreadsheet; sending product 2; running the n8n flow in parallel (user decisions).
- Other scale brands' readers (the app is built so they can be added; only the BJ-850 / `gerenciadorpesagem` reader is specified).
- Signing the installer with a certificate (later; the automatic updates' own package signature is in scope, AC-46).
- Controlling the scale or reading the indicator directly (USB): the app reads only the program's database.
- Any change to the system's `POST /tickets` or the screens; if the answers below need one, it comes back as a question.
- Sending the scale program's other tables (drivers, vehicles, contracts) beyond those named.

## Open questions

**Facts from the scale computer** (the user or the person at the computer can run the queries in SQL Server Management Studio, or in `sqlcmd`, and send the result; no password or personal data is needed: replace names with "X" if the user prefers):

- **SA-1. Units and whole numbers.** Are `PesoBruto`, `PesoTara`, `PesoLiquido` in kilograms (whole), or in tons with decimals? Query: `SELECT TOP 10 Id, Codigo, PesoBruto, PesoTara, PesoLiquido FROM Tickets WHERE PesoLiquido > 0 ORDER BY Id DESC;` and the column types: `SELECT COLUMN_NAME, DATA_TYPE, NUMERIC_PRECISION, NUMERIC_SCALE FROM INFORMATION_SCHEMA.COLUMNS WHERE TABLE_NAME = 'Tickets';`
- **SA-2. The weighing dates and times, and the time zone.** Which columns hold the first and the second weighing (names, one datetime column each or date + time apart)? Are they local Brasília time without offset, or UTC? Query: `SELECT TOP 10 * FROM Tickets ORDER BY Id DESC;` (look for the date columns), plus a note of the real time of the last weighing seen on the clock, so the offset can be checked. **Recommendation:** read them as local time of the computer (Brasília, UTC-3; Brazil has no daylight saving now) and send with the offset `-03:00`; configurable in setup if the user ever installs it in another time zone.
- **SA-3. Product name, trailer plates, and a ticket without product.** Where is the product's name (a `Produtos` table?) and is there a column for trailer plates (`PlacaCarreta`, `PlacaReboque`...)? What happens with a ticket that has no `ProdutoTicket` row? Queries: `SELECT TABLE_NAME FROM INFORMATION_SCHEMA.TABLES;`, `SELECT TOP 5 * FROM ProdutoTicket;`, `SELECT TOP 5 * FROM Produtos;` (if it exists), `SELECT COUNT(*) FROM Tickets t WHERE NOT EXISTS (SELECT 1 FROM ProdutoTicket p WHERE p.TicketsId = t.Id);`
- **SA-4. The people.** On an entrada, is `ClienteFornecedorId` the supplier or the buyer? **Recommendation:** send it as `customer` in both directions (the system does not accept `supplier` from a scale); if it is the company's own name in entradas, it may be better not sent. Query: `SELECT TOP 10 t.Id, t.TicketType, t.ProdutorId, t.ClienteFornecedorId, p.Nome FROM Tickets t LEFT JOIN Pessoas p ON p.Id = t.ClienteFornecedorId ORDER BY t.Id DESC;`
- **SA-5. Pesagem avulsa.** Does the scale program mark a weighing as avulsa (third party)? **Recommendation:** not sent at first; the system lets the user mark it by hand ([third-party weighing](third-party-weighing.md)). Query: the column list of SA-1 and a look for a field like "Avulso" or "Tipo".
- **SA-7. Discounts.** (a) Does `DescontoGraoTickets` store the discount's kilograms (a column) besides `Porcentagem`? (b) If not, how to round the kilograms to the gram (**recommendation:** half up to the gram, at most 0,5 g of difference); (c) does it store the measured value (e.g. 18,0 of moisture)? (d) can a ticket have several rows of one discount id, and is the n8n's "largest" the right pick? (e) are there discount ids other than 1 and 2? Queries: `SELECT TOP 10 * FROM DescontoGraoTickets ORDER BY 1 DESC;`, `SELECT TicketId, DescontoGraoId, COUNT(*) c FROM DescontoGraoTickets GROUP BY TicketId, DescontoGraoId HAVING COUNT(*) > 1;`, `SELECT DISTINCT DescontoGraoId FROM DescontoGraoTickets;` and compare one ticket's final weight with the sheet's "líquido total".
- **SA-9. The scale's own identifier of an edit.** Does the scale program keep a "last changed" column in `Tickets` (e.g. `DataAlteracao`, a version number)? If yes the app can detect edits cheaply; if not it compares the content (AC-39 to AC-43) and works without it. Query: the column list of SA-1.

**Decisions for the user** (each with a recommendation):

- **SA-6. Edited tickets: how far back is checked and what the system does.** The app compares sent tickets of the last N days every cycle; older ones only by "Reenviar". **Recommendation:** N = 30 days (provisional Maestro decision 2026-10-28, replacing my 7) (a ticket is normally fixed the same week; a larger window costs more reading, and the system already protects tickets in the stock with `ticket_in_stock`). Alternative: the whole history (heavier). The user may also choose that an edit of a ticket already in the stock is never resent. **Recommendation:** resend always; the system refuses it with `ticket_in_stock` and the screen tells the clerk, so nothing silently differs.
- **SA-8 (answered 2026-10-28, user).** First run sends every ticket since a date chosen at setup, oldest first; the n8n is stopped the day the app is set up (AC-6).

## Notes for the team

- The architect decides how the app is built (language, how it reads the database, where the queue and the key live, how brands plug in). This spec asks for outcomes: survives restarts (AC-23, AC-31), the key and password not readable by other users (AC-5), read-only on the scale program (AC-8), one instance (AC-38), and a reader that can be replaced by another brand's.
- Test with the real scale database copy when the user provides one; the app cannot be validated against the real columns until SA-1 to SA-5 and SA-7 are answered.
- A backend change is **not** asked. The mapping uses `POST /tickets` as it is; the only point that touches the system is SA-7b (a discount's kilograms with more than 3 decimals is refused by the system): the app rounds on its side.
