# Partner (sócio) sale contracts: a sale contract in a sócio's own name

**Status:** user answers of 2026-11-07 recorded (5a to 11a); ACs written. Q-A answered by the user on 2026-11-07: **(a)** [confirmed]. Slice 1 is **ready** (AC-20 to AC-25). Production use **waits for the deploy of `build/first-round` @ a22c9210** (negative producer balance, ADR 0013). · **Backlog:** #75 (proposed number; #72 to #74 are taken or reserved elsewhere; the Maestro confirms) · **Modules:** `finance` (the new contract, the link to withdrawals, harvest position), `file storage` (the sócio's note), frontend; reads from `inventory` (balances, unchanged) and `weighing` (tickets, unchanged) · **Company kinds:** grain merchant (sócios exist only in its finance settings) · **Discovery:** [shareholder-contracts-2026-11](../discovery/shareholder-contracts-2026-11.md) · **Decisions:** `docs/delivery/decisions.md`, 2026-11-06 (variant a) and 2026-11-07 (items 5 to 11) · **Rules linked, not copied:** [contracts](../../../backend/crates/finance/docs/contracts.md), [purchases, sales and withdrawals](../../../backend/crates/finance/docs/purchases-sales-withdrawals.md), [contract attachments](../../../backend/crates/finance/docs/contract-attachments.md), [harvest position](../../../backend/crates/finance/docs/harvest-position.md), [receiving capacity](../../../backend/crates/finance/docs/receiving-capacity.md), [ADR 0013](../../adr/0013-negative-producer-balance.md), invoice-import AC-3 and AC-23 (`docs/product/features/invoice-import.md` on `build/po-invoice-import` @ 1a887e73)

Labels: **[confirmed]** the user said it · **[proposal]** my recommendation, stands unless the user or the architect changes it · **[assumption]** unchecked · **[blocker]** stops a slice or production use.

## Problem

A sócio of the company sells **his own grain**, kept in the company's warehouse, to a buyer (a trading). The contract must be in **his** name as seller, not the company's. Today every contract has the company on one side. So the clerk either registers it as a company sale, which puts the money in the company's receivables and the sacas in the company's sold totals and results, or keeps it out of the system and loses track of what has been delivered.

**Example (used throughout).** Magno is a sócio and has 18.430 sc of Soja 2025/26 in the warehouse. He sells 5.000 sc to Trading Y at R$ 121,00, delivery 10/11 to 30/11. The contract is **Magno → Trading Y**. Each truck that leaves for Trading Y is an outbound ticket from Magno's balance. Magno issues the NF-e himself (nota de produtor), and Trading Y pays Magno.

## User decisions [confirmed]

| # | Decision (2026-11-07) | What it means here |
|---|---|---|
| variant a (2026-11-06) | The sócio, not the company, is the seller side of a sale contract for his own grain | A new contract whose seller is a sócio |
| 5a | The sócio issues the sale invoice **outside the system**, and it is stored on the contract | No NF-e by the system in his name; the file is attached to the contract (AC-14 to AC-17) |
| 6a | The drying and cleaning fee is charged on the loads, as today | Each load is a `Withdrawal` with its fee receivable from the sócio (AC-8). **To be replaced** by the policy decided 2026-12-01 18:20 (sócio withdrawals fee-free, backlog #123, its own spec, not built) |
| 7a | The buyer pays the sócio directly; nothing enters company finance | No receivable, payable, commission or cash for the sale (AC-9) |
| 8a | A separate "Contratos de sócios" list in the harvest position, not added to company sales | AC-26 to AC-29 |
| 9a | Sale contracts only | Purchase in a sócio's name is out (AC-34) |
| 10a | A dedicated permission | `partner_contract:*` (AC-30 to AC-33) |
| 11a | The 2026-11-05 corn-sourcing request (company contract, grain from a sócio or own stock) is a **separate case and stays valid** | Not covered here; it keeps its own discovery (`build/po-sale-grain-source`) |

The user also said: **"the grain still leaves the warehouse in the partner's name"**, and **"the stock module blocked the partner's purchases yesterday"**. Both are covered in "Loads and the sócio's balance" below.

## What exists today [fact]

- **Contract:** `partner_id` is always the counterparty, and the company is always the other side ([contracts](../../../backend/crates/finance/docs/contracts.md)). Contract totals (#70), coverage (#63), the harvest position and receiving capacity add up company contracts.
- **A sócio's load:** an outbound ticket whose `Producer` is the sócio is an `Exit` from his balance and becomes a `Withdrawal`. Its fee is `drying_cleaning_fee_per_sack`, charged as a receivable from him. A withdrawal is never a sale ([purchases, sales and withdrawals](../../../backend/crates/finance/docs/purchases-sales-withdrawals.md)).
- **Negative balance (ADR 0013, decisions 2026-11-04 00:35 and 01:05):** a ticket exit and a manual exit may leave a **partner's** grain balance (a producer's or a sócio's) below zero; a purchase or fixation is refused above it ([purchase-above-balance](purchase-above-balance.md); user, 2026-12-30). The ticket posts with a warning, the hand flows ask for confirmation (`confirm_negative_balance`), and the producer stock screen and the home screen show the warning until a transfer covers it. Loss, negative adjustment, Correção and reverting an inbound ticket keep refusing.
- **Where that rule is:** integrated in `build/first-round` @ a22c9210 (int-1105b, pushed 2026-11-06 05:35). It is **not in production yet**: the board row for int-1105b waits on "user: back up the DB, deploy api/mcp/web", and decision 2026-11-07 item 14 leaves that backup and publish to the user. **Production still refuses** with `insufficient_stock` any exit or purchase that would take a sócio below zero.
- **Contract attachments** accept PDF, JPEG, PNG and WebP, up to 10 per contract ([contract attachments](../../../backend/crates/finance/docs/contract-attachments.md)).
- **Invoice import:** AC-3 and AC-23 refuse a note whose issuer and recipient are both other than the company. Magno → Trading Y is such a note.

## Loads and the sócio's balance (the must-decide before build)

**Rule [confirmed] (user, 2026-11-07, Q-A = (a); it reuses the user's 2026-11-04 decisions):** a load under a partner contract is a **sócio withdrawal**, exactly as today. The stock does not know contracts. The ticket exits Magno's balance under ADR 0013 D1, so it may take the balance **below zero, with the warning, never a refusal**. The link to the contract is made in `finance`, on the withdrawal (AC-10), after the stock has posted. Nothing in `inventory` or `weighing` changes.

Why this is the right default:
- The truck has already left when the ticket arrives, so a refusal does not stop the grain. It only hides the load from the stock, which is what the user called "blocked".
- A negative sócio balance means the company's grain went out in his name. The resolution already exists: a transfer from the company's stock (a sale to him at the lousa plus the markup) or from another producer (ADR 0013, decision 3).
- Any other rule needs a contract-aware exception inside `inventory`, which ADR 0013 Q-B deliberately kept small.

**"Blocked yesterday" (2026-11-06), my reading [assumption, to confirm]:** production still runs the rule from before ADR 0013, so a purchase from Magno, or one of his loads, larger than his balance was refused with `insufficient_stock`. After the deploy:
- **Tickets** refused that way are **re-sent automatically** (ADR 0013 D6, also in a closed harvest per Q-C).
- **Purchases** refused that way **stay canceled and are not re-sent** (ADR 0013 D3, check 6). They must be **registered again** by hand, and the form will then ask to confirm the negative balance.

To confirm it, someone with production access runs ADR 0013 D3 checks 5 and 6 (refused tickets and canceled purchases with `insufficient_stock`) for the sócio. I have no production access.

### Q-A — answered by the user on 2026-11-07: (a) [confirmed]

A load larger than the sócio's balance posts and leaves the balance negative, with the "Saldo negativo" warning (ADR 0013). Option (b) is rejected. The question as it was asked, for the record:

> **Q-A. Se a carga de um contrato de sócio for maior que o saldo dele, o que o sistema faz?** Exemplo: Magno tem 300 sc e sai um caminhão de 600 sc para a Trading Y.
> - **(a) A carga entra e o saldo de Magno fica −300 sc**, com o aviso de "Saldo negativo" (o mesmo de qualquer produtor, decidido em 04/11). Para resolver, faz-se uma transferência: a empresa vende os 300 sc a Magno, ou outro produtor transfere. **Recomendo esta**: o caminhão já saiu, recusar não segura o grão, só esconde a carga, que é o "bloqueio" de ontem.
> - **(b) A carga é recusada**, como era antes de 04/11, até alguém transferir saldo para Magno e reenviar o ticket.
>
> Em qualquer opção, o bloqueio de ontem some só **depois de publicar a versão nova** (backup + publicação que estão com você). As compras recusadas ontem precisam ser **lançadas de novo**, porque o sistema não as refaz sozinho.

## Model (outcome; the Software Architect decides the shape)

A **partner contract** (`Contrato de sócio`) has: its number; the **seller** (one of the sócios in the finance settings when it is registered); the **buyer** (any partner of the company); a `Grain` product; a harvest of the product's crop; the quantity; the **price per saca** (fixed); the delivery period; notes; open or closed. It never has a company side, receivables, payables, broker commission, fixations, barter, several buyers, a quality standard or contract links.

The architect decides whether this is a new `ContractKind` with these exclusions or its own aggregate. **My recommendation:** its own aggregate, so that every existing read of `finance.contracts` (totals #70, coverage #63, harvest position, receiving capacity, closing, MCP) leaves it out without a filter that someone may forget.

## Acceptance criteria

### The contract

**Wording (PO, 2026-11-07, design ab6b5e42 Q3):** user-visible text, API messages included, uses the screens' verbs: **ligar / desligar / ligada** a load (never "vincular"), and **encerrar / encerrado** a contract (never "fechar" / "fechado" for the contract's state). Screens show the API's message as is, so the API messages in this spec and in ADR 0019 follow this wording.

- **AC-1.** Given a member with `partner_contract:create`, when they register a partner contract with a seller who is in the finance settings' sócios, a buyer, a `Grain` product, a harvest of its crop, a quantity above 0, a price per saca of 0 or more and a delivery period whose end is not before its start, then it is saved open, with a number.
- **AC-2.** Given a seller who is **not** a sócio in the settings when the contract is registered, then it is refused with "Só um sócio cadastrado nas configurações pode ser o vendedor." The buyer may be any partner of the company **except the seller** ("O comprador não pode ser o próprio vendedor.").
- **AC-3.** **Number [proposal]:** partner contracts have **their own sequence**, in the same format as company contracts (`001/2026`), suggested and changeable by hand. Company sale contract numbers are not used up by them. The screens always show the label "Contrato de sócio" next to the number, so `004/2026` of a sócio is never mistaken for the company's `004/2026`.
- **AC-4.** The contract can be updated (buyer, quantity, price, period, notes) while open. The seller cannot change. A closed contract takes no new load links, but keeps its attachments and can be reopened by whoever may update it. **Unlinking on a closed contract (PO, 2026-11-07, design Q3):** not allowed. A closed contract's loads are frozen, and fixing one means reopening the contract first, then unlinking, then closing it again. So the delivered figure of a closed contract only changes after a deliberate reopen. The exception is the automatic one in AC-13: reverting a load's movement in the stock still takes it out of the delivered total.
- **AC-5.** **A sócio removed from the settings [proposal]:** his existing partner contracts stay, with their loads and attachments, and can still be closed. No new partner contract can be registered for him. A **purged** partner shows with no name, as the sócios list already does.
- **AC-6.** **Balance shown, not enforced (advisory) [proposal]:** when registering or raising the quantity, the form shows the seller's current balance of the product in the harvest, minus what is still to deliver on his other open partner contracts. If the contract's quantity is greater, it shows "O saldo de Magno hoje é menor que o contrato. As cargas ainda saem; o que faltar fica como saldo negativo." Nothing is refused.
- **AC-7.** A partner contract with no linked load can be removed, by whoever may update it. Once a load is linked, it can only be closed: "Este contrato tem cargas ligadas. Encerre o contrato em vez de remover."

### Loads, the fee and money

- **AC-8.** **(6a)** A load for a partner contract is the sócio's outbound ticket, or a manual exit from his balance. It posts as today, as a `Withdrawal` with the drying and cleaning fee per saca as a **receivable from the sócio**. The fee stays changeable or cancelable as today (`PATCH /withdrawals/{id}`, cancel).
- **AC-9.** **(7a)** Registering, updating, closing a partner contract or linking a load **never** creates a receivable, payable, commission, settlement or cash movement for the sale. The only title a load has is the fee in AC-8, which is the company's charge to the sócio, not part of his sale.
- **AC-10.** **Link.** A withdrawal is linked to a partner contract (one contract per withdrawal) when its producer is the contract's seller, its product is the contract's product and the contract is open. Otherwise: "Esta carga não é do vendedor deste contrato." / "Produto diferente do contrato." / "O contrato está encerrado." The link is set and cleared on the withdrawal by whoever has `partner_contract:update`, or `withdrawal:update` (AC-32).
- **AC-11.** **Harvest:** the withdrawal keeps the harvest the stock picked (ADR 0013 D2). If it differs from the contract's harvest, the link is allowed, and the load shows "Carga lançada na safra {safra}." Delivered quantities count under the contract's harvest.
- **AC-12.** **Balance [confirmed] (user, 2026-11-07, Q-A = (a)):** a load larger than the sócio's balance posts and leaves the balance negative with the ADR 0013 warnings ("Saldo negativo"). It is never refused for that reason. Linking it to a partner contract changes nothing in the stock.
- **AC-13.** **Delivered.** The contract shows contracted, delivered (the sum of the final weight of its linked withdrawals that are not `Reverted`; a withdrawal whose fee was canceled still counts, because the grain left), to deliver, and its loads (date, ticket, sacas, harvest). Delivering more than the contracted quantity is allowed with "Entregue acima do contrato: {n} sc." (sale contracts "must be precise" and may pass only with the buyer's knowledge, user 2026-11-03). Reverting a load's movement removes it from the delivered total, and a repost does not re-link it by itself. A reverted load cannot be linked: "Esta carga foi estornada e não pode ser ligada."

### The sócio's invoice (5a) and invoice import

- **AC-14.** **(5a)** The system issues **no** NF-e for a partner contract, neither in the company's name nor in the sócio's. The NF-e issue action does not appear on its loads.
- **AC-15.** The sócio's note is **attached to the partner contract** as a file (the DANFE as PDF or a photo, slice 1). It uses the contract attachments' storage, limits and rules (10 files, the same types) with `partner_contract:update` instead of `contract:update`. Each file may name the load (ticket) it covers [proposal]; a load not linked to this contract is refused with "Esta carga não está ligada a este contrato." **A closed contract still receives and loses notes (PO, 2026-11-07, design Q4):** files can be attached and removed while it is closed, as company contracts do with signed copies, because the sócio's note often arrives after the last load.
- **AC-16.** **Reconciled with invoice import (AC-3, AC-23 unchanged):** the sócio's note is **not imported** as a note of the company. It never enters the received or issued notes lists, fiscal, the stock or finance. Dropping Magno's XML into the import still answers "Esta nota não é desta empresa." So AC-3, AC-23 and ADR 0018 do **not** change. The partner contract's attachment area says "A nota do sócio fica guardada aqui, no contrato. Ela não entra nas notas da empresa."
- **AC-17.** **The XML file [proposal, for the architect]:** attaching the note's **XML** as a stored file (kept as-is, never parsed, so the XML reader of the 2026-11-07 hotfix is not involved) is slice 3. It needs `application/xml` in the attachments' `CHECK` and a byte check without a parser.
- **AC-18.** **Not ours to decide:** whether the company must issue its own note when the sócio's grain leaves its warehouse (for example a remessa or retorno de depósito) is the **accountant's** question. Until the accountant answers, the company's existing note flows are unchanged, and this feature does not add or remove any.
- **AC-19.** The partner contract is not a source of "Saldo na cerealista" (#61) or of any farm-side figure.

### Harvest position, receiving capacity, totals (8a)

- **AC-20.** Partner contracts **never** count in the company's sold quantity, average sale price, gross result, to deliver, uncovered, contract totals (#70), coverage (#63), receiving capacity's `contracts_to_deliver` or the harvest closing.
- **AC-21.** The sócio's loads lower his balance in the harvest position's "Saldos por dono" and in "da casa", as any sócio withdrawal does today. A negative balance shows as ADR 0013 says ("Devendo").
- **AC-22.** Receiving capacity does not change because of a partner contract. The sócio's grain is already outside "terceiros".
- **AC-23.** A sale from the company's own stock to the sócio, to cover a negative balance, stays a **company sale** (ADR 0013 decision 3) and counts as one.
- **AC-24.** The fee receivables of AC-8 count wherever withdrawal fees count today, and nowhere else.
- **AC-25.** The withdrawal page, the withdrawals list and the ticket page show the partner contract's number next to a linked load, to whoever may read that contract (AC-31) **and to a member with `withdrawal:update`** (the AC-32 limited linking view: number only, never the price, the notes or the attachments), so the clerk who set a link can see and clear it. Others see the withdrawal as today, without the number. *(PO, 2026-11-07, ADR 0019 9ca8111a Decision 3.)* *(PO, 2026-11-07, design Q5: "the sócio's statement" in the first version named no real screen. These three places are the whole rule. The stock balances and movements screens do not change.)*
- **AC-26.** **(8a)** The harvest position gets a section **"Contratos de sócios"**, after the company's figures and visually separate. Per partner contract of the harvest, it shows number, sócio, buyer, product, contracted, delivered, to deliver and price per saca. Per product, it shows the totals of contracted, delivered and to deliver. It has no result line and no R$ total added to the company's.
- **AC-27.** The section shows only to the owner or a member with `partner_contract:read`, besides the harvest position's own permission. For anyone else it is absent: no title, no count.
- **AC-28.** The section's figures do not change any company figure on the same page, and the page states it: "Estes contratos são dos sócios e não entram nas vendas nem no resultado da empresa."
- **AC-29.** The harvest position has **no export today**, and this feature adds none. Printing the page from the browser shows only what the member sees on screen, so AC-27 already covers it. When an export of the harvest position is built later, it follows AC-27 *(PO, 2026-11-07, design Q6)*.

### Permissions (10a)

- **AC-30.** New permissions, granted to nobody by default: `partner_contract:read`, `partner_contract:create`, `partner_contract:update`. The owner has them always. They show in the permissions screen as "Contratos de sócios: ver / criar / alterar".
- **AC-31.** `contract:read` does **not** show partner contracts, and `partner_contract:read` does not show company contracts.
- **AC-32.** **Linking by the scale or finance clerk:** a member with `withdrawal:update` but no `partner_contract:read` may link a load. When linking, they see only the number, sócio, buyer, product and to deliver of open contracts whose seller is the load's producer, **never the price, the notes or the attachments**.
- **AC-33.** Every write is audited (`finance.partner_contract.create`, `.update`, `.close`, `.reopen`, `.remove`, `finance.withdrawal.partner_contract_link`, and the attachment `.create`/`.remove`), with the seller as subject. The **company export** and **purge** include partner contracts and their attachments, as they do contracts.
- **AC-36.** **Choosing the seller with `partner_contract:create` only (PO, 2026-11-07, QA Security ADR 0019 L3):** a member who may create partner contracts sees, when registering one, the **names of the company's current sócios** (those in the finance settings now), and nothing else about them: no CPF/CNPJ, no share, no other settings, no removed or purged sócio. This is the minimum the form needs; without it `:create` alone cannot register anything. It widens the settings' rule that hides sócio names (L-2) only for this list and only for `partner_contract:create` (and the owner). Since the list already shows who is a sócio, the AC-2 refusal discloses nothing more.
- **AC-37.** **A sócio's erasure request [proposal] (PO, 2026-11-07, QA Security ADR 0019 info):** the sócio's notes attached to partner contracts follow the rule of signed copies on company contracts ([contract attachments](../../../backend/crates/finance/docs/contract-attachments.md), Personal data): they are not anonymized and are not removed by a single person's erasure request. They leave by a member removing the file (AC-15) or by the company purge (AC-33). A fiscal document is kept as company records, as a signed contract is. If the user wants erasure to remove them, it becomes a new requirement.

### Out of scope

- **AC-34.** **(9a)** Purchase contracts in a sócio's name. Contracts split among several sócios (variant b). An NF-e issued by the system in the sócio's name (1b). Payment through the company (3b). Price a fixar and fixations, broker commission, barter, several buyers, quality standard and contract links on a partner contract [proposal: slice 1 keeps it to a fixed price]. The assistant (MCP) reading or writing partner contracts [proposal: none in slice 1, because it is the sócio's personal business; a later decision].
- **AC-35.** **(11a)** The 2026-11-05 request (a **company** sale contract whose corn comes from a sócio's balance or the company's own stock) is a different feature and is not changed or replaced by this one.

## Slices

| Slice | Content | Owner(s) | Blocked by |
|---|---|---|---|
| 0 | **Deploy `build/first-round` @ a22c9210 to production** (ADR 0013 live). After it: confirm the re-sent tickets (D6), re-register the purchases canceled on 2026-11-06 | user (backup + publish, decision 2026-11-07 item 14), DevOps | user |
| 1 | Backend: partner contract (AC-1 to AC-7), permissions (AC-30 to AC-33, AC-36, AC-37), link on the withdrawal (AC-10 to AC-13), exclusions (AC-20 to AC-24) | Software Architect (ADR) → Database Architect → backend | ADR |
| 2 | Frontend: list and form, link from the withdrawal or ticket, harvest position section (AC-25 to AC-29), attachments (AC-15, AC-16) | Product Designer → frontend | slice 1 API; design |
| 3 | XML of the sócio's note stored without parsing (AC-17) | backend | architect's ruling |

Production use of slice 1 and 2 waits for slice 0. Building them does not.

## Hand-offs (for the Maestro)

- **Software Architect:** new aggregate or new `ContractKind` (my recommendation: aggregate); the numbering sequence (AC-3); where the withdrawal → partner contract link lives (a nullable `partner_contract_id` on `finance.withdrawals`, or a link table); the harvest position read for AC-26; the attachments reuse with another permission (AC-15); the limited read for AC-32; export and purge (AC-33); AC-17's ruling.
- **Database Architect:** the new table(s) and the link column, additive migration.
- **Product Designer:** the partner contract screens (clearly marked "Contrato de sócio", never mixed with company contracts), the link action on the withdrawal and the ticket, the advisory balance text (AC-6), the harvest position section (AC-26 to AC-28), the attachment text (AC-16).

## Open questions

- **Accountant (user, not blocking):** which note, if any, the company issues when a sócio's grain leaves its warehouse for his buyer (AC-18).
- **Confirm "blocked yesterday" (Maestro or DevOps with production access, not blocking):** run ADR 0013 D3 checks 5 and 6 for the sócio on 2026-11-06, so the user knows which tickets will be re-sent and which purchases to register again.
