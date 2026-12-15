# Contracts that reconcile with the sheet: money already received, the assistant's split, one partner with several CNPJs (delta spec)

**Status:** **ready** from the product side: the user answered Q-1 to Q-19 on 2026-12-14 (evening) ([decisions](../../delivery/decisions.md), "answers to the consolidated question list", group A, G-14, E-12; table [Decisions](#decisions-user-2026-12-14-evening)); U-1 to U-13 answered 2026-12-15 (table "Decisions (user, 2026-12-15)"; U-6 conditional on the Architect's check); waits for the Software Architect (one ADR for the three parts and ADR 0040's revision, slice D-0) · **Backlog (numbers proposed, the Maestro confirms):** #137 money source of a part (Part 1), #138 split by the assistant (Part 2; the split itself is #121 and #130), #139 partner documents without "principal" (Part 3; replaces #124's model where they differ) · **Track:** Full (money, titles, settlements, fiscal, merge of partners, migrations) · **Company in scope first:** SCVC Cerealista (`GrainMerchant`); the rules hold for both company kinds except the purchase split (`GrainMerchant` only, [purchase-split](purchase-split.md) AC-14) · **Input:** the user's request of 2026-12-14, recorded verbatim in [discovery/request-2026-12-14-allocation](../discovery/request-2026-12-14-allocation.md) · **Modules:** `finance`, `fiscal`, `party`, `weighing`, `inventory` (merge only), `mcp`, `app`, `data_export`, frontend.

**What this file is.** A delta over what is already decided, specified and built. It does not repeat the rules of [sale-allocations](sale-allocations.md) (#121), [purchase-split](purchase-split.md) (#130), ADR 0037 and its R2 amendment, ADR 0041, ADR 0042 or #124's spec: it links them and says, per acceptance criterion, whether it is **[built]** (on a branch, not on `main`), **[specified]** (in a doc, not built), or **[new]**, and which earlier rule it **replaces**. The decided rules are in the module docs: [finance, The money of a part](../../../backend/crates/finance/docs/purchases-sales-withdrawals.md#the-money-of-a-part-137), [finance, Several buyers](../../../backend/crates/finance/docs/contracts.md#several-buyers), [finance, Withholding on a purchase](../../../backend/crates/finance/docs/withholdings.md#withholding-on-a-purchase), [party, Several fiscal documents per partner](../../../backend/crates/party/docs/partners.md#several-fiscal-documents-per-partner-139), [fiscal, Issuing a note for a sale](../../../backend/crates/fiscal/docs/issuing.md#issuing-a-note-for-a-sale).

**Sources read:** `sale-allocations.md` on `agent/po-1212` (AC-1 to AC-41); ADR 0037 R2 amendment (rev 5); ADR 0041 rev 6; B4 module docs (`agent/b4-finance`); `partner-establishments.md` (`agent/po124`); ADR 0040 (`agent/arch124`); `docs/delivery/decisions.md` (`agent/delivery-1210`, up to 2026-12-14 evening); finance, party and fiscal module docs on `main`; the Software Architect's gap analysis `docs/architecture/gap-2026-12-14-allocation.md` (`agent/arch-alloc` 85a13d53), the source of every "built / missing" fact on code below.

Labels: **[built: branch]** · **[specified: doc]** · **[new]** · **D-n** the user's decision of 2026-12-14 evening (table Decisions) · **[confirmed]** the user said it (date).

## Problem

The 13 corn sale contracts of Milho safrinha 2026 exist and match the sheet, but show `delivered = 0`: no load is allocated to them. The money of those loads is already in the books, as imported receivables already settled, or as manual lançamentos with no receivable. Allocating a load today creates a **new** receivable, so the money is counted twice; settling the duplicate would invent a bank movement; and a priced sale can't be unallocated (`sale_not_pending`). On top, one ticket is often split between contracts (tickets 832, 876, 1006, 1014), the assistant can't do it, and one customer with three CNPJs (Frangos Pioneiro) is three partners.

Who has it: the commercial and finance clerks of the Cerealista, the owner (contract position, the sheet's 1:1), and the member who uses the assistant.

**Goal [confirmed 2026-12-14]:** every contract of the Cerealista reconciles 1:1 with the sheet ("Controle de Estoque / Contratos / Fixações"), with no workaround: no virtual account, no fake settlement, no opening-balance tweak, no receivable created just to cancel another.

## User stories

- **US-1** As a finance clerk, when I allocate a past load to its contract, I want to say that its money is an existing receivable or existing lançamentos, so that nothing is counted twice and no bank balance changes.
- **US-2** As a finance clerk, I want one lançamento that paid several loads to be divided among their receivables, and its leftover shown as "valor não alocado", so that an aggregated payment is reconciled exactly.
- **US-3** As a commercial clerk, I want to undo or redo a load's allocation, also on a sale already priced, while nothing was received on the receivable it created.
- **US-4** As the owner, I want each contract's delivered, priced and received figures to come from its parts only, so that the contract screen matches the sheet.
- **US-5** As a member using the assistant, I want it to read a ticket's parts and to split a ticket between contracts (sales and purchases) with a preview I confirm.
- **US-6** As a clerk, I want one partner with all its CNPJs (and a producer with all its IEs), none of them "principal", and to choose which CNPJ on each NF-e.
- **US-7** As the owner, I want the partners that today duplicate one customer merged into one, with a preview, only when I approve, and undoable.
- **US-8** As the owner, I want a read-only report of what would be allocated and which money would be reused, per contract, before anything is applied.

## Part 1. The money of a part: generate, use an existing receivable, or use existing lançamentos (#137)

A **part** is an active allocation of a sale (#121) or one purchase of a split ticket (#130), as ADR 0041 A3 defines it. Today `main` makes one receivable per sale; B3/B4 (branches) make one per `Fixed` part.

### The choice per part

- **AC-1 [new]** Given a part being saved (the split editor, `PUT /sales/{id}/allocations`, the `PATCH` shortcut, the purchase split), then each part carries a **money source**: "Gerar conta a receber" (default; today's behaviour), "Usar conta a receber existente", or "Usar lançamentos existentes" (for a purchase: "conta a pagar"). The default keeps every existing client working unchanged.
- **AC-2 [new; D-4, D-5]** Given "Usar conta a receber existente", then the user picks one or more receivables **of the sale's buyer in the same company** (any origin: manual, imported, from a fiscal note), not removed, not reversed, and for each the amount that belongs to this part; no receivable is generated; an insert-only link (part, receivable, amount) is written, ended (never deleted) on unlink, one link model with R2 option (S) generalized to any title of the partner; **no column of the existing receivable changes**. Σ of a receivable's links over all parts ≤ its amount; parts of **several sales** may share one receivable. Such a part earns its broker's commission as any part.
- **AC-3 [new; D-2]** Given "Usar lançamentos existentes", then the user picks one or more **manual** lançamentos (`origin = manual`; an `In` of an income category for a sale, an `Out` of an expense category for a purchase), not removed, of the same company, and for each the amount that belongs to this part. The system generates the part's receivable and settles it **from those lançamentos with no new bank movement**: a settlement that refers to the lançamento (no transaction of its own) and an insert-only link (lançamento, settlement, amount). The lançamento is **never altered** (origin, category, date, amount, account). Rejected: re-pointing it (gap analysis (c)). A lançamento in an **account closed for its month** is refused (U-1, 2026-12-15; the lock is per account, and reopening the month alone doesn't unlock the account): "Este lançamento está numa conta fechada nesse mês. Para usá-lo, o dono precisa reabrir a conta." (text approved by the user, 2026-12-15 night).
- **AC-4 [new]** Given one lançamento used by several parts (an aggregated payment), then Σ of its uses ≤ its amount (a database guard, not only a check in the use case); the rest is shown on the lançamento as **"Valor não alocado: R$ {valor}"** and stays usable by other parts; a use above what is left is refused: "Este lançamento tem só R$ {valor} não alocado." Given one receivable settled by several lançamentos (partial payments), each use is one settlement of that receivable.
- **AC-5 [new; D-3]** Given a part whose money (linked receivables, or the settlements from lançamentos) differs from the part's value (quantity × contract price), then the difference is **shown, never absorbed**: on the part ("Diferença de conciliação: R$ {valor} a menos" / "a mais"), on the contract and on a list "Diferenças de conciliação" (filter by contract and buyer). The user resolves it by hand: a surplus stays "não alocado" for another part; "Gerar conta a receber da diferença" is offered **only on a part whose source is "Gerar conta a receber"** (new operations); a part using existing money (the old contracts, whose money is already in the bank) **never** generates a receivable for its difference, whatever the contract's date (A-3; U-2, 2026-12-15).
- **AC-6 [new; U-9, 2026-12-15]** Given a part on a `ToBeFixed` contract, then its only money source is "Gerar conta a receber" for now (the fixation receivables, sale-allocations AC-17, AC-31a); the existing-money sources are not offered.
- **AC-7 [new; D-7]** Given a purchase part, then the same three sources apply to its payable, after the sale side (slice 1-G). Funrural is withheld **only when the purchase has the producer's note** (NF do produtor); a purchase "S/ Nota" has none, also for grain bought from a sócio (A-7, E-12; backlog #106). With the note, the withholding is computed as for any purchase (ADR 0028) and the existing payable or lançamento covers the **net**; the difference shows as AC-5. The Funrural rule for all purchases is designed next, on its own (U-4, backlog #106).

### Counting once (the request's invariants)

- **AC-8 [new]** Given any allocation, reallocation, link or unlink, then **no account balance changes**: a test takes every account's balance and statement before and after and finds them identical. [confirmed 2026-12-14]
- **AC-9 [new; D-2]** Given a lançamento used by parts, then its amount is never counted twice: in the report by category (`done`), the received figures, the cash flow and the DRE, a used lançamento counts **once**, under the receivable's category for the used amount and under its own category only for its "valor não alocado"; a linked receivable counts once, never as both "recebido" of the part and as its own manual receivable.
- **AC-10 [new; delivered **[built: `agent/b2-finance`]**]** Given a contract, then **delivered**, **priced**, **unpriced** and the new **"Recebido"** (sale contract) / **"Pago"** (purchase contract) are derived, nothing stored: Recebido = Σ settled on the receivables that belong to its parts (generated, R2-linked legacy, AC-2 linked, AC-3 settled), excluding reversals ("Estornado"). A receivable linked to several parts and only partly received gives what was received to the **oldest part first** (U-3, 2026-12-15; "oldest" = the part's sale date, then its start, [proposal for the Architect]). `finance.sales.contract_id` stays a mirror until ADR 0037 R3 (still needs the user's approval).
- **AC-11 [new; extends **[built: B4]** `finance.sale.allocations.set`]** Given every change of a part's money (choice, link, unlink, use of a lançamento), then the audit records who, when, and before/after. [confirmed 2026-12-14]

### Undo and redo a priced part

- **AC-12 [specified: ADR 0037 D7.f, Delta 7 §7.4, ADR 0041 A4 (slice B5a); not built; D-19]** Given a **priced** sale with no settlement, offset or authorized note on what it feeds, then its parts may change or be removed (sale-allocations AC-29). On B4 the PUT and the PATCH still refuse a non-`Pending` sale (a temporary guard until B5a), so B5a is in the first delivery. The dry run counts `Pending` vs `Priced` sales (AC-48).
- **AC-13 [specified: ADR 0037 R2 §9.1/§9.3, B4-item9; D-1; replaces the request's "soft-delete" and B4's built removal]** Given a part that ends and whose generated receivable has no settlement, then the receivable becomes **"Estornado"** (a reversal with no bank movement, never removed) and its commission gets a reversal entry (sale-allocations AC-33a).
- **AC-14 [built: B4; specified: sale-allocations AC-31; D-6]** Given a part whose generated receivable has a settlement, then the change is refused: "Esta venda já tem recebimento. Estorne as baixas para mudar a divisão." Moving a settlement to another receivable ("Transferir baixa") is a later item, with the append-only settlement reversals (#136). A ticket reversed after its money came in goes to the list "Vendas estornadas com recebimento" (#135; U-8, 2026-12-15).
- **AC-15 [new]** Given a part that ends with an existing-money source, then its links are **ended** (an end row, kept as history), the linked receivable and the lançamentos are untouched, and their amount comes back as not allocated (AC-4). For AC-3, the generated receivable is "Estornado" (AC-13) and its settlements from lançamentos are undone by ending their links, with no bank movement.
- **AC-16 [new; D-1]** Given the residue of the test of 2026-12-14 (sale of ticket 658 on contract 003/2026, receivable `01a274e9…`, R$ 36.639,50, open, no settlement), then after this part is built **and** after the user's "pode aplicar", the sale is reallocated using the money already received, and the duplicate receivable is **removed once by an audited script** (who, when, the row before, the reason "duplicada no teste de 14/12/2026"). **No delete button** is built. [confirmed 2026-12-14 evening, A-1]
- **AC-17 [new; D-8, U-6]** Given a priced **purchase** part, then it may change contract while its payable has no settlement and none of its Funrural was paid to the government (its month's payable has no settlement); otherwise refused, and the undo stays the purchase's reversal. The month's Funrural guide is corrected in place, with before/after in the audit, only while it is unpaid (U-6, 2026-12-15), **on the condition that the guide is a derived value, not a stored ledger entry**: the Architect confirms before this is built; if it is stored, it goes back to the user. Changing a part's contract or money never reverses its stock. Replaces ADR 0041 PS0/PS3's "a priced purchase never changes contract" for split parts.

### Screens and assistant

- **AC-18 [new]** Given the split editor (sale-allocations AC-27 [built: `agent/fe-split`, against MSW]) and the contract's "Dividir ticket", then each part has "Origem do dinheiro" with the three choices; the two "existente" choices open a picker of the buyer's receivables (number, description, amount, not allocated) or of manual lançamentos (date, account, description, amount, not allocated), filtered by the buyer and searchable by NF or ticket in the description; the part shows "Diferença de conciliação" live, and "Gerar conta a receber da diferença" only per AC-5. Layout: `ux-ui-designer`. fe-split is held until this dialog is designed.
- **AC-19 [new]** Given the assistant, then the preview of a split lists per part the money source and, for "existente", each receivable or lançamento used with its amount, the "Valor não alocado" left and the "Diferença de conciliação"; `apply_confirmed` applies exactly that or refuses when any of them changed since.

## Part 2. The split, by the screen and by the assistant (#121, #130, #138)

| # | Rule | State | Where |
|---|---|---|---|
| AC-20 | Fill contracts in sequence: the suggestion fills the oldest open contract (by `delivery_from`, then registration) up to its remaining quantity, then the next; never written by itself [confirmed 2026-12-11] | **[built: B4]** sale (owner, or `sale:read` + `contract:read`, confirmed 2026-12-14 group B); **[specified]** purchase (ADR 0041 A1, P2) | sale-allocations AC-27a, AC-27c; purchase-split AC-2 |
| AC-21 | "Contrato completo" never suggested; over-delivery: the rest goes to the next contract; **with no next contract, allowed with a warning** ("Acima do contrato", with confirmation) [G-14, 2026-12-14 evening; AC-11 of 2026-12-01 kept] | **[built: B2/B4]** sale; **[specified]** purchase | sale-allocations AC-11, AC-27b; purchase-split AC-6, AC-6a |
| AC-22 | Sum of parts ≤ the ticket's final weight; a remainder stays "Não alocado" (sale) or "Em depósito" (purchase) | **[built: B4]** sale (the "Com saldo não alocado" filter leaves out producer sales, confirmed group B); **[specified]** purchase | sale-allocations AC-5, AC-6, AC-7; purchase-split AC-4 |
| AC-23 | Each part's contract matches product, harvest and partner (one partner per contract, AC-42) | **[built: B4]** sale; **[specified]** purchase | sale-allocations AC-9, AC-10; purchase-split AC-5 |
| AC-24 | Each part shows which NF covers it ("NF {número} · por sacas", "· por ticket", or "Sem nota") [confirmed 2026-12-11], **for notes issued by the system only, for now** (D-9); the past loads' notes (not in `fiscal`) are identified through the money linked (AC-2, AC-3) | fiscal side **[built: `agent/fx1-fiscal`]**; finance side B5a, index swap FX3 **[specified]** | sale-allocations AC-21 to AC-21c; purchase-split AC-10 |
| AC-25 | Works for sales and purchases: one purchase per part on the purchase side [confirmed 2026-12-11] | sale **[built: B4]** (`Pending` only until B5a); purchase backend **missing** (ADR 0041 P1a, P1b, P2, P3-fin, FX2), its screens **[built: fe-split, MSW only]** | purchase-split |
| AC-26 | `PATCH /sales/{id}` `contract_id` stays the "whole ticket, one part" shortcut; it warns before ending a split (`confirm_end_allocations`; confirmed group B) | **[built: B4]** | sale-allocations AC-23, AC-40 |
| AC-27 | The money source per part (Part 1) | **[new]** | AC-1 to AC-19 |

### The assistant (#138)

- **AC-28 [built API: B2/B4; MCP not built]** Given a member with `sale:read`, then the assistant reads a sale's parts (contract, quantity, price, value, unpriced quantity, receivable, commission with `commission:read`) and `unallocated_quantity`; the NF per part once B5a exists, the money linked once Part 1 exists; purchases through `GET /purchase-splits/{ticket_id}` once built. Needs the routes in `openapi.json` and classified in `assistant-operations.txt`.
- **AC-29 [specified: sale-allocations AC-25, ADR 0037 D12/B6; not built]** Given a member with `sale:update`, when asked to split a sale, then one `preview_write` of `PUT /sales/{id}/allocations` shows "Venda do ticket {código} ({sc} sc): contrato {nº} → {sc} sc a R$ {preço}; …; sem contrato: {sc} sc", the receivables created or "Estornado", the commissions reversed, the "Acima do contrato" warnings, the reason of a correction; `apply_confirmed` sends exactly that list or refuses when the sale's `version` changed. Adding, changing or removing one part is the same PUT with the whole list; the preview shows "parte adicionada / alterada / removida". Replaces the request's separate per-part writes (the atomic list is the decided API, 2026-12-01; the Architect confirms).
- **AC-30 [new]** Given a member with `sale:read` and `contract:read`, when asked for a suggestion **with an ordered list of contracts**, then the suggestion fills **those contracts in that order**, each up to its remaining quantity, the rest "Não alocado"; contracts failing AC-23 are refused with the reason per contract. Without a list, AC-20's order. An optional `contract_ids[]` is added to the built route, classified `read`.
- **AC-31 [specified: purchase-split AC-13, ADR 0041 PS6; not built]** Given a member with `purchase:create`, then `finance_purchase_split` previews and applies a purchase split; closed until its enricher exists.
- **AC-32 [new]** Given the assistant's tools for this feature, then each has a pt-BR label and description ("Dividir venda entre contratos", "Sugerir divisão da venda", "Dividir ticket de compra entre contratos", "Ver partes da venda") and none reads or returns staff, time-clock or payroll data (P-016, confirmed again 2026-12-14 H-5).

### Acceptance cases (the user's, Milho safrinha 2026, SAÍDA tab)

The quantities are the user's; prices other than 1014's, terms and buyers are the test's own data [illustrative].

| Ticket | Parts (sacas → contract) | Check |
|---|---|---|
| 832 | 330,33 → 007/2026 · 981,67 → 008/2026 | sale-allocations 832-a to 832-e **[specified; built in B4 tests]** |
| 876 | 144,00 → 008 · 154,66 → 009 · 596,01 → 010 | sale-allocations 876-a to 876-d **[specified]**; tests to complete |
| 1006 | 367,34 → 012 (CTR1263) · 164,99 → 013 (CTR1264) | **[new]** 1006-a: 22.040,4 kg + 9.899,4 kg = 31.939,8 kg saved in one PUT; 012 and 013 `delivered` grow by their part; "Alocada" when the ticket's final weight is 31.939,8 kg, otherwise "Parcialmente alocada" |
| 1014 | 824,00 → 014 (CTR1268) · 28,00 → 013 (CTR1264); prices R$ 62,50 and R$ 64,00 [assumed: 014 at 62,50] | **[new]** 1014-a: two receivables, R$ 51.500,00 and R$ 1.792,00, each with its contract's due date; nothing averaged. 1014-b: if 013's 28,00 sc take it past its quantity and no later contract of the buyer is open, the warning "Acima do contrato" and the confirmation (AC-21). 1014-c (AC-30): "014 depois 013" proposes 824,00 sc to 014 and 28,00 sc to 013 when 014's remaining is 824,00 sc |

- **AC-33 [new]** Given tickets 876 and 1014, then every contract of a ticket must be of the sale's buyer (AC-23). If 008 (RK Transportes) and 009/010, or 013 and 014, are today under different partner records of one customer, the case passes only after Part 3's merge; the dry run (AC-48) says which. [assumption to check]

## Part 3. One partner, several fiscal documents, no "principal" (#139; replaces #124's model where they differ)

[confirmed 2026-12-14; D-11 confirms the reversal of 2026-12-02] **Replaces** the rule of 2026-11-03 (#71: "separate partners first, a group entity later") and, in #124's spec and ADR 0040, the **default establishment** ("Principal", `is_default`, "NULL means the default", the NF-e falling back to it). Rules: [party, Several fiscal documents per partner](../../../backend/crates/party/docs/partners.md#several-fiscal-documents-per-partner-139).

### The documents

- **AC-34 [new; replaces #124 AC-1, AC-7, ADR 0040 §2.2]** Given a partner, then it has **0 to N fiscal documents** ("Documentos fiscais"): each a CPF or CNPJ, an IE (or `ISENTO`), an address, its fiscal data (UF, contribuinte), and a unit name. **No document is principal, primary or default**, none is first, and none is chosen when the user didn't choose one. A partner with no document stays "Cadastro incompleto" (#79).
- **AC-35 [specified in #124 AC-2, AC-6; D-10]** Given a CNPJ document, then its root (first 8 digits) is the partner's root; another root is another partner, never merged into it. A full CNPJ belongs to at most one partner of the company; a CPF partner's documents share its CPF and differ by IE (a producer's farms).
- **AC-36 [new; D-14]** Given an existing partner on the release, then it gets **one** document with its current CPF/CNPJ, IE and address (if it has a CPF/CNPJ), and **no** value of any partner, note, ticket, sale or title changes. The partner's single fields and their unique key stay for old readers (`staff`, `payroll`, exports); dropping or changing them comes back to the user with the list, for explicit approval.
- **AC-37 [new]** Given the partner screen and `GET /partners/{id}`, then the documents are listed **all equal**, ordered by unit name then CNPJ/CPF (no badge or action "Principal"); the partners list shows "{n} documentos" when more than one; search finds a partner by any of its documents and says which matched. Documents are created and edited **only** in the partner page's "Documentos fiscais" section (and its API); no other form (NF-e, settlement, contract, import) edits them, it only picks one or offers "Adicionar como documento", which opens that section (U-11, 2026-12-15).

### Which document, on each operation

- **AC-38 [new; D-11; replaces #124 AC-17, AC-26, ADR 0040 §2.7 and today's implicit recipient]** Given an NF-e issued by the system, then the recipient document is **required** and chosen by the user: with exactly one document it is shown **prefilled** in the issue dialog and the assistant preview, for the user to see before confirming; with two or more nothing is filled and the issue is refused until one is chosen: "Escolha o CNPJ do comprador para esta nota." (the assistant asks the member). A suggestion from the ticket's alias (AC-41) is shown as suggested, never applied silently. The system **never issues an NF-e by itself**: every note is a confirmed action of a user, or of a member through the assistant's preview (U-10, 2026-12-15).
- **AC-39 [specified: #124 AC-22, ADR 0040; adapted]** Given an imported NF-e, then its counterpart is matched to a **document** by full CNPJ (or CPF + IE); a CNPJ not registered whose root is a partner's is proposed as a new document of that partner ("Adicionar como documento de {parceiro}"), never as a new partner; no match never picks a document.
- **AC-40 [new]** Given a settlement and a fixation (sale contract's fixation; purchase part's fixação), then the user **may** choose which of the partner's documents paid, received or fixed (a new optional field); "Não informado" when not chosen, never filled by the system. Contracts stay at partner level.
- **AC-41 [specified: ADR 0040; adapted]** Given a scale participant alias, then it maps to a partner and **optionally** to one of its documents; a ticket whose alias has one carries it as AC-38's suggestion; an alias without one suggests nothing.
- **AC-42 [new; D-13, D-14]** Given a sale contract, then it has **one partner** (`contracts.partner_id` stays; its "principal buyer" meaning goes) and, optionally, the list of **that partner's documents allowed** on it ("Documentos autorizados", all equal; empty = any). An NF-e of a sale allocated to it must name an allowed document (several contracts: allowed on every one). Answers, the assistant's privacy filter and the screens drop `principal` and the "comprador principal" texts; `additional_buyer_ids` gives way to a neutral list of documents. **First** a read-only check of production lists the contracts whose additional buyers have another CNPJ root; same-root ones become documents through the merge; any other-root case comes back to the user before 3-C ships. The old fields stop being read and written and their values go into the audit; `finance.contract_buyers` is dropped only later with the user's explicit approval. Rules: [finance, Several buyers](../../../backend/crates/finance/docs/contracts.md#several-buyers).
- **AC-43 [specified: ADR 0040 §2.5]** Given a tax profile set by hand, then it lives on the **document** when it depends on the establishment (IE, UF, contribuinte) and on the partner otherwise; an existing profile goes to the partner's single document created by AC-36.
- **AC-44 [new; D-12]** Given "principal / primary / main / default" logic about a partner's **document or a contract's buyer** (sites in the gap analysis (d)), then it is removed; where it picked a CNPJ, the user or the assistant is asked. A partner's **primary payment account** (#27) and **principal phone** (#65) keep their mark.

### Merge of duplicates

- **AC-45 [specified in ADR 0040 §3.3, adapted; D-16, D-17]** Given partners that are the same customer (same CNPJ root; first case: the three "Frangos Pioneiro Indústria e Comércio de Alimentos Ltda"), then the owner (only), on the screen, opens "Unificar parceiros", picks the survivor, sees a **preview** of every reference that moves with counts and totals, and confirms. Each merged partner's CPF/CNPJ becomes a document of the survivor; its NF-e keep the CNPJ they carry; its old settlements and fixations get a document only when it is certain (the merged partner had one CNPJ), else "Não informado". Merged partners are removed (soft) with "Unificado em {parceiro} em {data}"; every total per customer is equal before and after. A merge in production runs only after the user's "pode aplicar" on that group's preview.
- **AC-46 [new; D-15; replaces #124 AC-44 "no undo"]** Given a merge, then **nothing is deleted** (balances move by entries, not by deleting rows: ADR 0040 §3.3 to redesign), and the owner can **undo it from its audit record**: what existed at the merge goes back to the merged partners; what was recorded on the survivor after the merge is listed for the owner to assign, **with no limit** on the records listed (U-12). A merged partner can be deleted (purged) only after the owner chooses **"Tornar unificação definitiva"** for that merge, which ends its undo (U-13, 2026-12-15).
- **AC-47 [new; D-16]** Given the merge, then the assistant may only **preview** it; applying is on the screen by the owner. The PIONEIRO sale contract stays out of the system for now (A-18).

## The dry run (deliverable 6)

- **AC-48 [new; D-18]** Given the sheet's tabs (CONTRATOS VENDA, CONTRATOS COMPRA, SAÍDA, TRANSFERÊNCIA, FIXAÇÕES) and the loads of each aggregated payment, **sent by the user next**, as files the report can read, then a **read-only** report per Milho 2026 contract lists: each load of the sheet and the part it would become (or "ticket não encontrado", "contrato não encontrado", "comprador diferente" (AC-33), "venda já precificada" (AC-12)); for each part, the money that would be used, found by the matching rule shown to the user (buyer, amount, date window, NF number and ticket code in the description); what is left "não alocado" on each lançamento; the "Diferença de conciliação"; what can't be matched; the count of the company's sales `Pending` and `Priced`; the contract's delivered, priced and received figures **before and after**; every account's balance before and after (identical, AC-8). It writes nothing; the user's "pode aplicar" names one run. **Excluded:** the loads of CTR2610 (006, Cevamix) and HIPERAGRO-I (015), which stay the producers' withdrawals, and the lançamento "Venda de grão - Cevamix" of R$ 100.973,55, which is **Marco Filho's money, not the Cerealista's** (A-18); ticket 994 (a separate data review).

## Conflicts with earlier decisions and specs (all settled 2026-12-14 evening)

| # | This request | Earlier decision, spec or build | Settled by |
|---|---|---|---|
| C-1 | Undo a part: "soft-delete"; the 658 duplicate "removed" | 12-12 (evening): "Estornado", never removed; B4 soft-deletes | D-1: "Estornado" as the rule; the 658 duplicate removed once by an audited script; B4's removal replaced by B4-item9 |
| C-2 | Re-point a lançamento | 12-12: money rows append-only | D-2: link, never alter |
| C-3 | "Offer reallocating the settlements first" | sale-allocations AC-31 | D-6: reverse first; transfer later (#136) |
| C-4 | Drop the `principal` "DB column" | no such column (computed) | D-14: sequence approved, no drop approved |
| C-5 | No default document | #124 / ADR 0040 default (user 2026-12-02) | D-11: no default ever; ADR 0040 revised; `agent/po124` does not merge as is |
| C-6 | Contract buyers = the partner's documents | #71 slice 1 built: other partners | D-13: one partner per contract after a read-only check |
| C-7 | No root rule stated | #124 same root (2026-12-02) | D-10: same root |
| C-8 | Merge reversible | ADR 0040 deletes stock-balance rows | D-15: nothing deleted, undo from the audit |
| C-9 | Every write to the assistant | #124 / ADR 0040: merge not offered | D-16: preview only |
| C-10 | Suggestion with an ordered list | B4 takes none | AC-30 |
| C-11 | Separate per-part writes | atomic whole-list PUT | AC-29 |
| C-12 | Unallocate a priced sale | B4 guard until B5a | AC-12, D-19 (B5a first) |
| C-13 | Purchase parts change | ADR 0041 PS0/PS3 | D-8 |
| C-14 | NF per part for past loads | A3 covers system-issued notes | D-9 |
| C-15 | Cevamix R$ 100.973,55 | 006 is Marco Filho's (12-11) | D-18: Marco Filho's money, excluded |
| C-16 | Stamp the document on old settlements | no CNPJ recorded | D-17 |
| C-17 | Commission of a part with existing money | rule (a) of 12-12 | D-5 |
| C-18 | "Over-delivery" on the inventory side (#127 recommendation "refuse") | G-14 | AC-21: in sequence; no next contract → allowed with a warning |

## Out of scope

- Credit limits and the economic group (#124 slice 5), the IE check per UF and a unique root key (ADR 0040 Phase D).
- The PIONEIRO contract (A-18: out of the system for now).
- One ticket with grain of several owners (#127 Q-15).
- The fiscal correction of an authorized note (complementary or return).
- Converting the loads of 015 and 006 and ticket 994.
- Moving a settlement to another receivable and the append-only settlement reversals in general (#136).
- A delete button for titles (A-1; the user's 12-12 rule: no title-purge screen).

## Slices (each ≤ 1 day; dependencies)

Integration first: I-0, IN-1, W-1/W-2, FX1, B2, then B3, then B4 (+ b4qa) for `Pending` sales; held: fe-split, R2 links and item 9 slices, B5a, B6/MCP until D-0 re-plans them. `finance` is one lane; `party`, `fiscal`, `weighing`, `mcp` and the frontend are other lanes. Delivery order (D-19): the assistant and priced sales first, then the existing money; partner documents in parallel.

| # | Slice | Owner / lane | ACs | Depends on |
|---|---|---|---|---|
| D-0 | ADR: one insert-only link model (legacy, existing receivables, existing lançamentos), the settlement that refers to a lançamento (shared with ADR 0042 M1's settlement kinds), counting once, undo; ADR 0040 revision (documents, no default, one partner per contract, merge with undo and no deletes); `contract_ids[]` on the suggestion | Software Architect + DBA | all | — |
| 2-A | Acceptance tests 1006, 1014 (and 876) on the sale side | `backend-qa` (finance) | 1006-a, 1014-a/b | B4 integrated |
| 2-B | Assistant: routes in `openapi.json`, classes, split enricher, read of parts, labels | `backend-dev` Owns: mcp (+ integration) | AC-28, AC-29, AC-32 | B4 on `main`; reaches production with R2, after "pode aplicar" on R2's dry run (U-5) |
| 2-C | Ordered suggestion (`contract_ids[]`) | finance lane | AC-30 | B4; then 2-B adds it |
| 2-D | B5a: priced sales split and unallocated, locks per note | finance lane | AC-12, AC-24 | B4, FX1, I-0 |
| 2-E | Purchase split backend and its assistant tool; a priced part changing contract | finance lane + mcp | AC-25, AC-31, AC-17 | ADR 0041 P1a, P1b, P2, P3-fin |
| 1-0 | B4-item9 (reversals: "Estornado", commission reversal) | finance lane | AC-13 | B4 (already planned, R2 §10.10) |
| 1-A | Existing receivable: links, Σ guards, "Diferença de conciliação" | finance lane | AC-1, AC-2, AC-5, AC-11, AC-15 | D-0, 1-0 |
| 1-B | Existing lançamentos: settlement with no bank movement, "Valor não alocado", reports count once | finance lane (may be 2 slices) | AC-3, AC-4, AC-8, AC-9, AC-15 | 1-A |
| 1-C | Contract "Recebido"/"Pago"; list "Diferenças de conciliação" | finance lane | AC-10, AC-5 | 1-B |
| 1-D | Dry-run report (read-only) with the matching rule | `backend-dev` (ops query) | AC-48 | the sheet and the aggregated payments' loads from the user; can start as a pure read before 1-B |
| 1-E | Screens: "Origem do dinheiro", pickers, differences; then fe-split's sale editor | frontend, after the designer | AC-18 | 1-A, 1-B |
| 1-F | Assistant: the money source in the preview | mcp | AC-19 | 1-B, 2-B |
| 1-G | Purchases' money source; Funrural only with the producer's note | finance lane | AC-7 | 1-B, 2-E; #106 for the Funrural rule |
| 1-H | Apply in production: ticket 658 (reallocation + the audited script), then the corn contracts | Maestro, through the screens or the assistant; the script by `backend-dev` | AC-16 | "pode aplicar" on a named 1-D run |
| 3-A | `party`: documents table, backfill one per partner (additive), CRUD, no default, search | `backend-dev` Owns: party | AC-34 to AC-37 | D-0 |
| 3-B | `fiscal`: recipient document required and chosen; import match by document; tax profile per document | fiscal lane | AC-38, AC-39, AC-43 | 3-A |
| 3-C0 | Read-only check: contracts with additional buyers of another root | `backend-dev` (ops query) | AC-42 | none |
| 3-C | `finance`: contract documents, `principal` out of answers and privacy filter, settlement and fixation document | finance lane | AC-40, AC-42, AC-44 | 3-A, 3-C0 |
| 3-D | `weighing`: alias → optional document | weighing lane | AC-41 | 3-A |
| 3-E | Merge preview (read-only; the assistant may call it) | party lane | AC-45, AC-47 | 3-A to 3-D |
| 3-F | Merge apply and undo (`party` + one subscriber slice per module) | each module's lane | AC-45, AC-46 | 3-E |
| 3-G | Screens: partner documents, CNPJ choice on NF-e, settlement, fixation; merge | frontend | AC-37, AC-38, AC-40, AC-45 | 3-A to 3-F; designer |
| 3-H | Frangos Pioneiro merge | the owner, on the screen | AC-45 | 3-F; "pode aplicar" |
| 3-I | Later release: any drop (contract buyers table, partner single fields, unique key) | finance and party lanes | AC-36, AC-42 | the user's explicit approval with the list |

## Decisions (user, 2026-12-14 evening)

Every recommendation accepted, with the changes marked.

| # | Question | Decision | Rejected |
|---|---|---|---|
| D-1 | Ending a part's generated receivable | "Estornado" (no bank movement, never removed) as the rule; the ticket-658 duplicate (R$ 36.639,50) **removed once by an audited script** after "pode aplicar"; **no delete button** (changed) | deleting as a rule; a delete button |
| D-2 | Using a lançamento | link it, never alter or re-point it; counted once | re-pointing |
| D-3 | Difference contract value vs money | shown only, resolved by hand; "Gerar a diferença" **never** for old contracts (their money is already in the bank), only for new operations (changed) | automatic difference |
| D-4 | One receivable for several parts | yes, also parts of several sales; Σ ≤ its amount | one receivable per part |
| D-5 | Commission of a part with existing money | earned as any part | no commission |
| D-6 | Part with a settlement | reverse the settlements first; "Transferir baixa" later | transfer now |
| D-7 | Purchases and Funrural | Funrural **only when the purchase has the producer's note**; "S/ Nota" has none; the same for a sócio's grain (changed, A-7/E-12); with the note, the existing money covers the net | Funrural on every purchase |
| D-8 | A priced purchase part changing contract | allowed while no settlement and no Funrural paid; stock never reversed | never |
| D-9 | NF per part for notes not issued by the system | not now; system-issued notes only | linking kept notes to parts now |
| D-10 | Same CNPJ root | kept | any CNPJ |
| D-11 | Default document | none, ever (reverses 2026-12-02); a single document shows prefilled | a default; always asking with one document |
| D-12 | "No principal" scope | documents and contract buyers only; payment accounts and phones keep it | everything |
| D-13 | Contract buyers | one partner per contract, after a read-only check | "Outros compradores" list |
| D-14 | Drop of the old fields | sequence approved (stop, audit, later drop); **no drop approved** | — |
| D-15 | Undo a merge | restores what existed, lists later records; nothing deleted | undo within N days only |
| D-16 | Merge by the assistant | preview only; the owner applies on the screen | the assistant applies |
| D-17 | Old settlements and fixations | a CNPJ only when certain, else "Não informado" | all "Não informado" |
| D-18 | Sheet and Cevamix | the R$ 100.973,55 Cevamix (CTR2610) is **Marco Filho's**, not the Cerealista's; CTR2610 and HIPERAGRO-I loads stay producer withdrawals; PIONEIRO out of the system for now; the sheet and the aggregated payments' loads come later from the user (changed) | — |
| D-19 | Delivery order | the assistant and priced sales first, then the existing money; partner documents in parallel | one delivery |
| G-14 | Over-delivery | in sequence; with no next contract, allowed with a warning | refusing |

Group B of the same answers (sale side, `sale-allocations.md`, owned on `agent/po-1212`): the "Com saldo não alocado" filter excludes producer sales; freed fixation quantity returns to the contract; the suggestion needs contract read; the commission of unsettled shares is reversed with a kept reversal; a warning before a price PATCH ends allocations; the titles filter "Venda" lists allocation receivables. They agree with AC-20, AC-22, AC-26 and AC-13 here; nothing changes in this spec.

## Decisions (user, 2026-12-15)

From `docs/delivery/questions-2026-12-15.md` section 2 (ADR 0043/0044): every recommendation accepted; U-6 with a condition.

| # | Question | Decision | Where |
|---|---|---|---|
| U-1 | A lançamento of a closed month as a part's money | refused while its account is closed for that month; text approved 2026-12-15 night: "Este lançamento está numa conta fechada nesse mês. Para usá-lo, o dono precisa reabrir a conta." | AC-3 |
| U-2 | "Gerar a diferença" on old contracts (= OQ-1) | hidden on every part paid with existing money (a receivable or lançamentos already in the books), not by a date | AC-5 |
| U-3 | A linked receivable partly received | what was received goes to the oldest part first | AC-10 |
| U-4 | "Funrural só com nota do produtor" for all purchases | designed next (backlog #106) | AC-7 |
| U-5 | When the assistant's split reaches production | kept: with R2, after the user's "pode aplicar" on R2's dry run | slice 2-B |
| U-6 | A purchase part changing contract: the month's Funrural guide | corrected in place, with before/after, only while the guide is unpaid; **accepted only if the monthly guide is a derived value, not a stored ledger entry** (the Architect checks); otherwise back to the user | AC-17 |
| U-7 | Contracts with an additional buyer of another CNPJ root | the read-only check runs first | AC-42, slice 3-C0 |
| U-8 | A ticket reversed after its money came in | listed in "Vendas estornadas com recebimento" (#135) | AC-14 |
| U-9 | A part on a contract a fixar | only "Gerar conta a receber" for now | AC-6 |
| U-10 | NF-e by itself | confirmed: the system never issues an NF-e by itself | AC-38 |
| U-11 | Where a partner's documents are edited | only in "Documentos fiscais" | AC-37 |
| U-12 | Records listed when undoing a merge | no limit | AC-46 |
| U-13 | Deleting a merged partner | only after "Tornar unificação definitiva", owner only | AC-46 |

## Open questions

- ~~OQ-1~~ decided 2026-12-15 (U-2): the money-source reading.
- U-6's condition: the Architect checks whether the month's Funrural guide is derived or stored; AC-17's in-place correction is not built until it is confirmed (if stored, it goes back to the user).

## Ready for

The Software Architect (D-0) and the Database Architect; then `ux-ui-designer` (money source per part, documents on the partner, CNPJ choice, merge); then the lanes of the slice table. Not blocked: the integration of I-0, IN-1, W-1/W-2, FX1, B2, B3, B4, slices 2-A and 3-C0, and 1-D's read part once the user sends the sheet.
