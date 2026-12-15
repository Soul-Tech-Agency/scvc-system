# Manual ticket (ticket manual)

**Status:** specified; every rule below marked "(Q-n (manual))" waits for the user's answer, and the data model waits for the Software Architect (see Contradictions) · **Backlog:** #132 · **Modules:** `weighing` (the ticket, its number, its stock request, lists, corrections, export, audit), `inventory` (unchanged: the same `TicketStockRequested`), `finance`, `fiscal`, `drying` (unchanged, but their reads of tickets through `weighing`'s public queries must include manual tickets), `data_export`, `notification` (#101, when built), the MCP assistant, frontend · **Company kinds:** `GrainMerchant` (the kinds of `weighing`, [authorization](../../../backend/docs/authorization.md))

Rules: [weighing index](../../../backend/crates/weighing/CLAUDE.md), [Ticket](../../../backend/crates/weighing/docs/tickets.md#ticket), [Stock](../../../backend/crates/weighing/docs/stock.md#stock), [Correcting a ticket](../../../backend/crates/weighing/docs/corrections.md#correcting-a-ticket), [Import](../../../backend/crates/weighing/docs/scales-and-import.md#import), [Tickets deleted at the scale](../../../backend/crates/weighing/docs/scales-and-import.md#tickets-deleted-at-the-scale-decided-2026-12-03-b1-built-see-docsscale-removalsmd), [scale removals](../../../backend/crates/weighing/docs/scale-removals.md), [Linking](../../../backend/crates/weighing/docs/linking.md), [weighing integration](../../../backend/crates/weighing/docs/integration.md), [inventory tickets](../../../backend/crates/inventory/docs/tickets-and-purchases.md), [inventory index](../../../backend/crates/inventory/CLAUDE.md) (negative balances), [finance, purchases, sales, withdrawals](../../../backend/crates/finance/docs/purchases-sales-withdrawals.md) (receipts and their fee), [mcp-assistant](mcp-assistant.md) (full access, preview on every write).

## Problem

The user (2026-12-15): he wants to create tickets in the system with no link to the scale, with the same structure as a scale ticket. Today a ticket exists only when the scale app sends it (`POST /tickets`, which requires `scale_id`, `external_id`, and `scale_code`); a load the scale did not register (the scale's computer was down, the truck was weighed at another company's scale, an old paper ticket) cannot enter the system, so the producer's balance, the sale, the withdrawal, and the fees are wrong or are fixed with manual stock movements that are not tickets.

Who has it: the office clerk who types the paper ticket; the owner, who wants the producer's balance and the stock to show every load.

## Name

"Pesagem avulsa" already means a scale ticket that moves no stock (`third_party`, [third-party-weighing](third-party-weighing.md)). The new ticket is the **"Ticket manual"** (pt-BR on the screens: "Ticket manual", mark "Manual"; origin "Lançado manualmente"). The code name (`origin` `manual` vs `scale`, or another shape) is for the Architect. The glossary of `weighing` gets the term once the user answers.

## What is decided (the request)

| Topic | Rule |
|---|---|
| Structure | the same as a scale ticket: direction, product, participants (producer, customer, carrier, driver, grain merchant), gross and tare weights and their times, discounts, plates, harvest choice |
| Scale | no scale: not imported, not linked to any scale's codes |
| Stock | the same check and posting as a scale ticket: `TicketStockRequested` with the final weight, the same `inventory` answers, negative producer balance, own-stock refusal (sobra técnica) |
| Afterwards | the same corrections (reason, "Corrigido"), `revert`, `repost`, remove and purge rules |

Everything else is proposed below and waits for the questions.

## User stories

- As an office clerk, I want to type a ticket the scale did not register (paper ticket, another company's scale, the scale's computer down), so that the producer's balance and the stock include that load.
- As an office clerk, I want the manual ticket to behave like a scale ticket afterwards (correct, revert, repost, sale, withdrawal, NF-e), so that I learn nothing new.
- As an owner, I want every manual ticket marked, numbered apart, with who typed it and why, so that I can audit typed weights, which are easier to get wrong or to forge than the scale's.
- As an owner, I want a manual ticket never to collide with or be overwritten by the scale's tickets, so that the scale's reconciliation and deletion review keep working.

## Acceptance criteria

Each criterion links its rule; "(Q-n (manual))" means the text follows the recommended option and changes with the user's answer.

### Creating

- **AC-1. Create.** Given a user with the create permission (Q-3 (manual)), when they create a manual ticket with direction, product (a product of the company measured in kilograms), producer (a partner of the company, or "Estoque próprio"), gross and tare weights, weighing date and time (Q-1 (manual)), and reason (Q-4 (manual)), then the ticket is created with origin manual, no scale, its manual number (Q-2 (manual)), who created it and when, and goes through `register`'s stock check in the same transaction: `Requested` with `TicketStockRequested` (`quantity_grams` the final weight, `occurred_at` the second weighing time), or `Skipped` for a final weight of 0. Rule: [Stock](../../../backend/crates/weighing/docs/stock.md#stock).
- **AC-2. The links are complete at once.** Given the product and producer are chosen from the company's registries (not scale codes), then a manual ticket never waits in `AwaitingLinks` and never sends the awaiting-link alert. Rule: [Alerts](../../../backend/crates/weighing/docs/stock.md#alerts).
- **AC-3. The ticket's invariants.** Given a gross weight below the tare, a tare of 0, a second weighing before the first, discounts above the net weight, or two participants of one role, then 422 `invalid` on the field and nothing is written. A product not measured in kilograms answers 422 `product_not_in_kilograms` (today's text, "Só um produto medido em quilos pode ser vinculado, porque a balança pesa em quilos.", speaks of linking a scale code; the manual ticket needs its own text, proposed "O ticket só aceita produto medido em quilos."); a partner, product, or harvest not in the company, 404 `not_found`. Rule: [Ticket](../../../backend/crates/weighing/docs/tickets.md#ticket), [Linking](../../../backend/crates/weighing/docs/linking.md#usecases).
- **AC-4. No future date.** Given a weighing time after now, then 422 `invalid` "A data da pesagem não pode ser depois de agora." Past dates are accepted, as the retroactive import is (Q-1 (manual)).
- **AC-5. Number.** Given a company's manual tickets, then each gets the next number of the company's own sequence, shown as "M-{n}" (M-1, M-2...), never reused, never equal to a scale code because of the prefix; the optional "Nº do documento de origem" (paper ticket, other scale's ticket) is stored and searchable (Q-2 (manual)).
- **AC-6. Permission.** Given a member without the create permission, then 403; given an integration key (the scale app's), then 403 even with `ticket:create` (Q-3 (manual)).
- **AC-7. Reason.** Given no reason, then 422 `invalid` on `reason` (Q-4 (manual)). The reason's text is a personal field in the audit. Rule: [Audit](../../../backend/crates/weighing/docs/integration.md#audit).
- **AC-8. Weight limits.** Given a gross weight above 100.000 kg, then 422 `invalid`; from 80.000 kg the screen asks the explicit confirmation of who saves it (the manual-correction limits of #117) (Q-9 (manual)). Rule: [Ticket, gross_weight_kg](../../../backend/crates/weighing/docs/tickets.md#ticket).
- **AC-9. Harvest.** Given an inbound manual ticket, then the user may choose its harvest (`harvest_id`) or leave it for `inventory`; an outbound one follows the outbound rule (FIFO by harvest once #99 is built). Rule: [Stock, `harvest_id`](../../../backend/crates/weighing/docs/stock.md#stock).
- **AC-10. Closed harvest.** Given a manual ticket whose date falls in a harvest of the product with a closing in force, then 422 "A safra {safra} está fechada. Reabra a safra para lançar um ticket nela." (Q-8 (manual)).
- **AC-11. No pesagem avulsa.** The create form offers no "Pesagem avulsa", and a correction of a manual ticket cannot mark it (Q-10 (manual)).
- **AC-12. Discounts (slice 2).** Given an inbound manual ticket, when the user adds discounts, each has a kind from the discount kinds of Q-6 (manual), the kilograms typed with up to 3 decimals (never computed by the system, as the scale's are stored as received), and optionally the measured value and percentage; a kind marked moisture counts for `drying` and the drying and cleaning fee exactly as a scale code marked moisture. Rule: [Discount](../../../backend/crates/weighing/docs/tickets.md#discount), [DiscountAlias](../../../backend/crates/weighing/docs/linking.md#discountalias).

### After creating

- **AC-13. Stock answers.** Given a manual ticket `Requested`, then `TicketStockPosted`, `TicketStockRejected`, the negative-producer-balance fact, and the sobra técnica of an own-stock exit apply exactly as to a scale ticket. Rule: [Stock](../../../backend/crates/weighing/docs/stock.md#stock).
- **AC-14. Corrections.** Given a manual ticket, when a user with `ticket:update` corrects it, then the same rules hold (reason, "Corrigido", fields that move the stock only out of the stock, `ticket_in_stock` otherwise), except that the product and the participants are changed by choosing records of the company's registries, not scale codes. Rule: [Correcting a ticket](../../../backend/crates/weighing/docs/corrections.md#correcting-a-ticket).
- **AC-15. Revert, repost, remove, purge.** Same usecases, permissions, and errors as a scale ticket (`ticket_not_repostable`, `ticket_not_posted`, `ticket_in_stock`). Rule: [Ticket usecases](../../../backend/crates/weighing/docs/tickets.md#usecases).
- **AC-16. Lists and filters.** Given the ticket list, then a manual ticket shows the mark "Manual" in place of the scale's name; the list filters by origin ("Balança" / "Manual"); filtering by a scale never returns a manual ticket; the search finds its number and its "Nº do documento de origem"; every other filter (`direction`, `product_id`, `partner_id`, `stock_status`, `corrected`, `negative_balance`, period) works on it (Q-5 (manual)). Rule: [Ticket usecases, get / list](../../../backend/crates/weighing/docs/tickets.md#usecases).
- **AC-17. Detail.** Given a manual ticket's screen, then it shows "Lançado manualmente por {nome} em {data e hora}", the reason, and the "Nº do documento de origem" when there is one.
- **AC-18. Outside every scale flow.** Given a manual ticket, then the scale import (`POST /tickets`) never finds, updates, or conflicts with it; it never gets a presence report, a deletion or change episode, a redo pairing (Q-13 (manual)), or a place in the scale app's reconciliation, and never counts in a scale's daily cap or daily ticket average. Rule: [scale removals](../../../backend/crates/weighing/docs/scale-removals.md).
- **AC-19. Other modules read it as a ticket.** Given a manual ticket, then `finance` (receipts and their drying and cleaning fee, sales, withdrawals and their fee, freights, service contracts and their ticket suggestions, the harvest closing's sobra), `fiscal` (NF-e of the ticket's sale: number, plates, carrier), and `drying` (inbound totals) treat it as a scale ticket; every public query that today reads the product and producer through scale codes (`find_tickets`, `find_service_tickets`, `search_service_tickets`, `find_inbound_totals`, `find_refused_own_stock_exits`) returns it, with its number in place of `scale_code`. Rule: [weighing integration, Public queries](../../../backend/crates/weighing/docs/integration.md#public-queries).
- **AC-20. Audit.** Given a manual ticket created, then one `ActionPerformed` records it by the user, with the whole ticket; the plates, participants' names, and the reason in `personal_fields`; and the partners chosen in `subject_ids` (known at creation, unlike a scale ticket's). Rule: [Audit](../../../backend/crates/weighing/docs/integration.md#audit).
- **AC-21. Export.** Given the company's data export, then `tickets.csv` carries each ticket's origin, the manual number, the "Nº do documento de origem", who created it, and the reason; a company with manual tickets and no scale still gets its `balanca/` files. Rule: [weighing integration, `export_company`](../../../backend/crates/weighing/docs/integration.md#public-queries).
- **AC-22. Refused by the stock (with #101).** Given a manual ticket `Rejected` (other than the sobra técnica), then the refusal alert of #101 goes to the user who created it, if still a member, else to the owners (Q-12 (manual)). Rule: [Alerts, refused tickets](../../../backend/crates/weighing/docs/stock.md#alerts).
- **AC-23. The assistant.** Given a member connected with full access, then the assistant can create a manual ticket only through the preview and the confirmation token, recorded "via assistente" (Q-11 (manual)). Rule: [mcp-assistant](mcp-assistant.md).
- **AC-24. Existing data.** Given the release, then every existing ticket reads as origin "Balança", with its data, stock, and audit unchanged; the change is additive (`backend/docs/production-data.md`).

### Later slices

- **AC-25. Attachment (slice 3).** Given a manual ticket, then the user may attach the photo or PDF of the paper ticket, readable by who reads the ticket (Q-4 (manual)); the file rules are the file storage's (#33).
- **AC-26. Possible duplicate (slice 4).** Given a new manual ticket with the same tractor plate and direction as another ticket (scale or manual) on the same day, then the screen warns "Já existe o ticket {código} com a placa {placa} neste dia. Confira se não é o mesmo caminhão." and lets the user save; given a scale ticket that arrives matching a manual ticket the same way, then both get the mark "Possível duplicado" and a filter lists them; nothing is reversed automatically (Q-7 (manual)).

## Slices

| Slice | What the user gets | Modules | Waits for |
|---|---|---|---|
| S1 | Create, list, mark, filter, correct, revert, repost, remove a manual ticket without discounts (enough for outbound tickets, which have no discounts, and for inbound ones without discounts); export, audit, every downstream read (AC-1 to AC-11, AC-13 to AC-21, AC-24) | `weighing`, frontend; `data_export` reads through `weighing` | Q-1 to Q-5, Q-8 to Q-10 (manual); the Architect's model |
| S2 | Discounts on inbound manual tickets, with moisture for drying and the fee (AC-12) | `weighing`, frontend | Q-6 (manual) |
| S3 | The paper ticket's attachment (AC-25) | `weighing`, file storage, frontend | Q-4 (manual) |
| S4 | The possible-duplicate warning and mark (AC-26) | `weighing`, frontend | Q-7 (manual) |
| — | The assistant (AC-23) and the refusal alert (AC-22) come with the assistant's next batch and with #101 | `mcp`, `notification` | Q-11, Q-12 (manual) |

If the user prefers inbound tickets only with discounts, S1 and S2 ship together.

## Checks against the modules

| Module | Finding |
|---|---|
| `weighing` | the `Ticket` requires `scale_id`, `external_id` (unique per scale), `scale_code`, and `sent_fingerprint`, and holds its product, participants, and discounts as **scale aliases** (`alias_id`); every alias belongs to one scale and is created only by the import. A manual ticket has none of these: see Contradictions 1. Alerts are addressed to the scale's responsible (none here). `ticket:create` is the scale key's permission and also opens the presence report |
| `inventory` | nothing changes: `TicketStockRequested` and its answers carry no scale |
| `finance` | follows `inventory`'s movements (receipt, sale, withdrawal, fees) by `ticket_id`; reads tickets through `TicketDirectory` (`find_tickets`, `find_service_tickets`, `search_service_tickets`, `find_refused_own_stock_exits`), which today resolve owner and product through aliases |
| `fiscal` | reads `find_tickets` (plates); a manual outbound ticket's sale is issued the same way |
| `drying` | reads `find_inbound_totals`, which leaves out tickets whose product alias isn't linked and reads moisture from discount aliases |
| scale removals (B1 built; B2, B3 on `agent/int-scale`) | everything is keyed by scale (presence route by `scale_id` and `external_id`, daily cap per scale, redo pairing "of the same scale"); a manual ticket must stay out (AC-18). No conflict with B2/B3 as long as manual tickets have no scale |
| `data_export` | `export_company` gives nothing "for a company without scales" (AC-21) |
| MCP assistant | full access means every usecase the member can do, always with a preview (AC-23) |
| `party` | partners are read through `PartnerDirectory`; roles `broker`, `employee`, `supplier` are not ticket roles, as in the import |

## Out of scope

- Tickets of a farm (`Farm`): farms record harvests in `farming`.
- A manual ticket created from an NF-e or the producer's note (nota do produtor); reading weights from a photo by OCR.
- Computing discounts from a classification table (the system never computes discounts; no such table exists).
- A manual ticket of a product that "não vai ao estoque" (Lenha): the scale's `no_stock` mark stays a scale-code mark.
- Turning a manual ticket into a scale ticket, or the reverse.
- Printing the manual ticket (the printable forms, #87, [printable-forms](printable-forms.md), may add it later).

## Contradictions

1. **"The same structure" vs the ticket's model.** A ticket's product, participants, and discounts are scale codes (aliases) of its scale, and `scale_id`, `external_id`, `scale_code`, `sent_fingerprint` are required ([Ticket](../../../backend/crates/weighing/docs/tickets.md#ticket), [Linking](../../../backend/crates/weighing/docs/linking.md)). A manual ticket chooses partners and products from the registries. How to store it (a company "virtual scale" whose codes are created already linked, or direct links on the ticket with the scale fields optional) is a technical choice for the Software Architect, with the Database Architect for the migration; either way every read that goes through aliases must include manual tickets (AC-16, AC-19).
2. **"The same closed-month locks" vs the docs.** No month close exists in any module ([ADR 0025, Decision 8](../../adr/0025-shared-company-accounts.md); ADR 0008 Q-R5); the month close is a future feature (#129, referenced by ADR 0042's `PeriodGuard`). The only closing is the harvest closing, which by the user's decision of 2026-11-04 (Q-C) never blocks tickets of its harvest for reposts. Q-8 (manual) asks what a manual ticket does with a closed harvest and with a future month close.
3. **`ticket:create`** is documented as "in practice, the scale automation's key" and also authorizes the presence report; giving it to members to create manual tickets would also let them call the scale's routes (Q-3 (manual)).
4. **Backlog numbers** #126 to #131 are already used on other branches (ADR 0042, `agent/po-socio`); this feature takes #132. The Maestro checks the number when merging.

## Open questions (for the user, in pt-BR)

- **Q-1 (manual). De onde vem o peso?**
  - (a) Peso bruto e tara digitados, com data e hora das duas pesagens, como no ticket da balança. Mais trabalho para digitar; tudo igual ao ticket da balança.
  - (b) Só o peso líquido. Mais rápido, mas foge da estrutura do ticket: não há bruto para o limite de 80 t e 100 t, nem para a nota e o romaneio.
  - (c) Peso bruto e tara obrigatórios, uma data e hora obrigatória (a da 2ª pesagem, que decide o estoque e a safra) e a da 1ª opcional (vazia, fica igual à 2ª). Nenhuma data no futuro; datas passadas aceitas.
  - **Recomendo (c):** mesma estrutura do ticket da balança, sem exigir uma hora que o papel muitas vezes não tem.
- **Q-2 (manual). Numeração.**
  - (a) Número automático por companhia, com o prefixo "M" (M-1, M-2...), nunca repetido e nunca igual a um código da balança.
  - (b) A pessoa digita o número (o do papel). Pode repetir ou bater com um código da balança.
  - (c) O automático de (a) mais um campo opcional "Nº do documento de origem" (o número do ticket de papel ou da outra balança), que entra na busca.
  - **Recomendo (c).**
- **Q-3 (manual). Quem pode criar.**
  - (a) Quem tem a permissão de criar ticket de hoje (`ticket:create`). Simples, mas essa permissão é a da chave da balança e abre também as rotas da balança.
  - (b) Uma permissão nova, "Criar ticket manual", que o dono dá a quem quiser; só pessoas, nunca a chave da balança.
  - (c) Só o dono.
  - **Recomendo (b):** peso digitado é mais fácil de errar ou forjar, então o dono escolhe quem pode.
- **Q-4 (manual). Motivo e anexo.**
  - (a) Motivo obrigatório em texto livre (como na correção); anexo opcional.
  - (b) Motivo obrigatório de uma lista: "Balança fora do ar", "Pesado em outra balança", "Ticket antigo em papel", "Outro" (com texto); anexo (foto ou PDF do papel) opcional.
  - (c) Motivo e anexo obrigatórios. Mais seguro, mas trava quem não tem o papel na hora.
  - (d) Nada obrigatório.
  - **Recomendo (b),** com o anexo numa etapa seguinte: a lista permite contar os tickets manuais por motivo.
- **Q-5 (manual). Como aparece nas listas.**
  - (a) Na mesma lista dos tickets, com o selo "Manual" no lugar do nome da balança, um filtro "Origem: Balança / Manual" e a origem na exportação.
  - (b) Uma tela separada "Tickets manuais".
  - **Recomendo (a):** quem confere o produtor vê todos os tickets dele juntos.
- **Q-6 (manual). Descontos (umidade, impureza...).**
  - (a) Uma lista de tipos de desconto da companhia para os tickets manuais, que o usuário cadastra (ex.: Umidade, Impureza), cada um podendo ser marcado como umidade; a pessoa digita os quilos e, se quiser, a umidade medida e o percentual.
  - (b) Escolher entre os códigos de desconto que as balanças já mandaram (cada balança tem os seus, então "Umidade" pode aparecer repetido).
  - (c) Ticket manual sem descontos.
  - Em todos, o sistema não calcula o desconto: guarda o que foi digitado, como faz com a balança.
  - **Recomendo (a):** sem a umidade medida, a taxa de secagem e limpeza do recebimento fica "sem taxa definida".
- **Q-7 (manual). Ticket repetido com a balança.** Exemplo: o computador da balança caiu, o ticket foi digitado à mão, e depois a balança volta e manda o mesmo caminhão: o grão entra duas vezes.
  - (a) Ao salvar, aviso se já existe ticket com a mesma placa e sentido no mesmo dia; a pessoa decide.
  - (b) (a) e, quando chega da balança um ticket parecido com um manual, os dois ficam marcados "Possível duplicado" numa lista; ninguém estorna nada sozinho.
  - (c) (b) e um botão "Substituir pelo ticket da balança", que desfaz e remove o manual de uma vez.
  - **Recomendo (b),** numa etapa seguinte; (c) depois, se fizer falta.
- **Q-8 (manual). Safra fechada e mês fechado.** Hoje não existe "mês fechado" no sistema; só o fechamento da safra, que não bloqueia os tickets dela.
  - (a) Ticket manual aceito em safra fechada, como o da balança.
  - (b) Recusado em safra fechada: o dono reabre a safra antes ("A safra {safra} está fechada. Reabra a safra para lançar um ticket nela.").
  - E quando o fechamento de mês existir (#129), o ticket manual segue a mesma trava das outras datas digitadas.
  - **Recomendo (b):** a balança não tem quem confirme, mas o ticket manual é feito por uma pessoa, que pode reabrir a safra.
- **Q-9 (manual). Limite de peso.**
  - (a) O mesmo da correção à mão (#117): no máximo 100 t de peso bruto, e a partir de 80 t pede confirmação.
  - (b) Sem limite.
  - **Recomendo (a).**
- **Q-10 (manual). Pesagem avulsa digitada.**
  - (a) Não: o ticket manual sempre mexe no estoque.
  - (b) Sim, para registrar pesagens de terceiros feitas fora da balança.
  - **Recomendo (a):** a pesagem avulsa não mexe no estoque nem é cobrada, então digitá-la não muda nada.
- **Q-11 (manual). O assistente de IA.**
  - (a) Pode criar ticket manual, sempre com a prévia e a confirmação, marcado "via assistente" (a regra de 2026-10-28: tudo que o membro pode fazer).
  - (b) Nunca: só na tela.
  - **Recomendo (a):** é o caso de digitar tickets antigos de papel a partir de fotos; a prévia mostra os pesos antes de gravar.
- **Q-12 (manual). Quem recebe o aviso de ticket recusado pelo estoque (#101).**
  - (a) Quem criou o ticket, se ainda for membro; senão, os donos.
  - (b) Sempre os donos.
  - **Recomendo (a),** como o responsável da balança.
- **Q-13 (manual). Ticket manual como "refeito" de um ticket excluído na balança** (motivo "Peso errado, refeito em outro ticket"). Hoje o refeito precisa ser da mesma balança.
  - (a) Não por agora.
  - (b) Sim.
  - **Recomendo (a);** volta se aparecer o caso.
