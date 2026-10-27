# AI assistant through MCP (assistente de IA)

**Status:** specified; slice 1 ready, slice 2 waits for Q-11, HR and time clock blocked by a legal item · **Backlog:** #57 · **Modules:** `auth` (the assistant's connection, consent, and revocation), `app` (the API changes the MCP server needs, the request records), `audit` (the "via assistente" mark), the separate MCP server, and the modules whose usecases it exposes (see Slices) · **Company kinds:** each module's own `COMPANY_KINDS` · **Technical proposal:** [ADR 0001, MCP server](../../adr/0001-mcp-server.md) · **Decisions:** [decisions, 2026-10-26 (afternoon, user): MCP assistant (#57)](../../delivery/decisions.md)

Rules: [authorization](../../../backend/docs/authorization.md) (permissions, owners, integration keys, company kinds), [auth, integration keys](../../../backend/crates/auth/docs/integration-keys.md), [audit](../../../backend/crates/audit/CLAUDE.md) (RequestRecord, ChangeRecord, `ActorKind`, protected values), [gateways and audit](../../../backend/docs/gateways-and-audit.md), [app, middleware](../../../backend/app/docs/middleware.md) (Caller and Actor, rate limits), [staff, employees](../../../backend/crates/staff/docs/employees.md), [staff, time clock](../../../backend/crates/staff/docs/time-clock.md) (TimePunch, TimePunchAdjustment, closing, Errors), [production data](../../../backend/docs/production-data.md).

## Problem

The user's words (2026-10-26): "Um detalhe que eu queria adicionar - MCP - para que você (Claude) consiga adicionar, editar e remover itens. Vamos supor que eu queria que você pegue os documentos dos funcionários e você adiciona pra mim. Vamos supor que eu tenho um caderno de ponto e eu quero que você adicione pra mim retroativamente. Esses são apenas exemplos, mas eu queria que isso fosse possível. Por exemplo também pedir relatórios de análise sobre como está o andamento e você pode ter acesso aos dados."

A member of the company (the owner, a manager) wants to delegate to an AI assistant (Claude, connected through MCP) two kinds of work:

- **Typing work**: registering records from material the system doesn't read (photos of documents, paper notebooks, spreadsheets), and editing them.
- **Analysis**: asking how the company is doing (stock, contracts, payables, the harvest) and getting a report built from the company's data.

Today all of this is done screen by screen.

## Decisions (user, 2026-10-26)

The ten recommendations below (Q-1 to Q-10) were approved, with these changes (A1 to A5 in the decisions log):

| Topic | Decision |
|---|---|
| Server (A1) | a separate MCP server, calling the system's API; only the Claude client at first (A2) |
| Identity (Q-1) | the member himself, through his own login, narrowed to a subset of his permissions chosen when connecting; "Somente consultar" is the default. Not an integration key |
| Confirmation (Q-2, A3) | every batch write is two calls: a preview, which writes nothing and returns the exact change and a confirmation token, and the write, which accepts only that token (see AC-13, AC-24 to AC-27). So nothing is written without a preview, even when the member set Claude to "always allow". No removals in slice 2 |
| Limits (Q-8, A4) | 60 calls per minute, 300 writes per hour, 100 items per batch, each counted per member **and** per company (see AC-15) |
| Personal data (Q-5, A5) | the owner enables the assistant for the company, with a notice that the data goes to the member's AI provider; reads are what the member sees on the screens. The owner's notice doesn't cover the employees' personal data (the owner can't consent for third parties): **HR (`staff`) and the time clock stay out of the assistant's scope**, reads included, until a lawyer confirms the legal basis for the international transfer (LGPD art. 33; likely the ANPD's standard clauses, Resolução CD/ANPD nº 19/2024, in the vendor's contract). The pending legal item is in the ADR |
| Audit (Q-6) | the member is the actor, with the mark "via assistente" and the connection. When the time clock enters the scope, the sheet's "Ajustado por" shows "{nome} (via assistente)": it is a labor record, and what the employee sees must match the audit |
| Reads (Q-7) | every module the member can read, except HR and the time clock (A5) and the ADR's deny-list (files, integration keys, sessions, the audit itself, payment accounts) |
| Past punches (Q-3), closed months (Q-4) | decided for when the time clock enters the scope: a manager's `Add` with the reason "Lançado do caderno de ponto"; a punch at the same minute for the same employee is a duplicate, on the screens too; the assistant never reopens a month |
| Documents (Q-9) | the assistant reads photos on the member's side and fills the fields; the system stores no photo. Storing documents would be a backlog item of its own |
| Later modules (Q-10) | decided after the first write slice is in use; fiscal issuing stays out |

## Principles

- **P-1. No new rule paths.** The assistant can do only what the system's usecases already do, through the same usecases, with the same validations, permissions, company isolation, company kinds, error codes, and audit. It never reaches the database, and it never does what a screen can't.
- **P-2. Never more than the person.** The assistant never has a permission the member who connected it lacks, and losing that member's access ends the assistant's access.
- **P-3. Owner-only operations stay human.** The company purge, the purge of any record, and the other owner-only operations are never offered to the assistant.
- **P-4. Traceable.** Every request and every change made through the assistant is recorded in `audit`, with the member and the mark "via assistente".
- **P-5. Data leaves the system.** What the assistant reads is sent to the member's AI provider, a processing of personal data under the LGPD; hence the owner's enabling and A5.

## Users

| Who | Wants |
|---|---|
| Owner | to enable the assistant for the company, connect his own, ask for analyses, register in bulk, see and revoke every connection |
| Manager (a `Restricted` member) | the same, within his own permissions, once the owner enabled it |
| Employee (only "Meu ponto") | not a user of this feature |

## User stories

- **US-1.** As an owner, I want to enable the assistant for my company and connect mine, so that it can work on the company's data for me.
- **US-2.** As a member, I want to ask the assistant for an analysis of how the company is doing, so that I get a report without opening each screen.
- **US-3.** As a manager, I want to give the assistant photos of a new employee's documents and have it register him, so that I don't type his data. (HR slice, blocked by A5.)
- **US-4.** As a manager, I want to give the assistant the paper time-clock notebook and have it add the past punches, so that the digital sheet matches the notebook. (HR slice, blocked by A5.)
- **US-5.** As a member, I want the assistant to register and edit records from my papers and spreadsheets, so that I fix or type many things at once.
- **US-6.** As an owner, I want to see what the assistant did and revoke its access, so that I stay in control.

## Slices

| Slice | What | Depends on | Status |
|---|---|---|---|
| 1 | Enabling, connecting, and revoking (US-1, US-6), and **reads** across the modules the member can see, HR and the time clock excluded (US-2) | the ADR's checks "Before slice 1" | ready |
| 2 | **First writes, outside HR** (US-5): creations and edits, no removals, through preview and confirmation. Proposed: `party` partners that aren't employees (producers, buyers, suppliers, carriers) and `finance` manual payables and receivables (títulos) (Q-11) | slice 1 in use; Q-11; the ADR's elicitation check | specified, waits for Q-11 |
| 3 | Writes in more modules, one at a time, each listed with its usecases before it starts (Q-10) | slice 2 in use | idea |
| 4 | **HR and the time clock**: reads of `staff`, employees from their documents (US-3), past punches from the notebook (US-4) | the lawyer's confirmation of the legal basis (A5); the duplicate-punch rule in `staff` | specified, blocked by the legal item |

## Acceptance criteria

### Enabling and connecting (slice 1)

- **AC-1.** Given a member of a company where the owner enabled the assistant, when he connects it, then he picks one company he belongs to and what the assistant may do ("Somente consultar" by default), and the connection shows in the system with his name, the date, the company, and what it may do. Rule: [authorization](../../../backend/docs/authorization.md#authorization).
- **AC-1a.** Given a company where the owner hasn't enabled the assistant, when a member tries to connect, then the connection is refused. When the owner enables it, he sees the notice that the data a member's assistant reads is sent to that member's AI provider.
- **AC-2.** Given a member of several companies, when the assistant acts, then it works on the connection's company only, and data of another company is never read or changed. Rule: [authorization](../../../backend/docs/authorization.md#authorization).
- **AC-3.** Given the assistant, when it calls an operation outside what the connection allows or the member's permissions allow, then it fails with the same 403 `forbidden` the screen gets, and nothing changes. Rule: P-2.
- **AC-4.** Given the assistant, when it lists what it can do, then owner-only operations, purges, and removals are not offered. Rule: P-3.
- **AC-5.** Given a module that doesn't serve the company's kind (the scale for a farm), then its operations are not offered and a call gets the same 404 `not_found` as the screens. Rule: [Company kinds](../../../backend/docs/authorization.md#company-kinds).
- **AC-6.** Given a connected assistant, when the member revokes it, or is removed from the company, or loses the permission, or the owner disables the assistant, or the company is removed, then its next call fails at once (401 or 403). Rule: P-2.
- **AC-7.** Given an owner, when he opens the connections, then he sees every member's connection to the company and can revoke any of them.

### Reads and analysis (slice 1)

- **AC-8.** Given a member who asks for an analysis, when the assistant reads the data, then it gets what the screens show the member: the same lists, filters, and protected values (a CPF or another protected value is `null` without the permission that shows it). Payment accounts, files, integration keys, sessions, and the audit itself are not read. Rule: [audit, protected values](../../../backend/crates/audit/CLAUDE.md); [ADR 0001](../../adr/0001-mcp-server.md).
- **AC-8a.** Given HR and the time clock out of scope (A5), when the assistant tries to read `staff` (employees, punches, sheets, the day view), then it isn't offered and a call fails with 403; partners of type `Funcionário` are dropped from partner lists and their details are refused, and the employees' pay in `finance` (`EmployeePayment`) is left out the same way. Rule: decision A5; [ADR 0001, Decision 7](../../adr/0001-mcp-server.md).
- **AC-9.** Given any read by the assistant, then it is recorded as a `RequestRecord`, with the member and the mark "via assistente". Rule: [audit, RequestRecord](../../../backend/crates/audit/CLAUDE.md).
- **AC-10.** Given a read of a large list, then it is paginated as in the API (at most 100 per page), and one call never returns the whole company at once; an answer over 1 MB is refused with "Peça uma página menor." Rule: [http](../../../backend/docs/http.md).

### Writes, common (slice 2 on)

- **AC-11.** Given a write by the assistant, then it runs the same usecase as the screen, and an invalid input gets the same error code and pt-BR message. Rule: P-1.
- **AC-12.** Given a write by the assistant, then its `ChangeRecord` names the member, with the mark "via assistente" and the connection. Rule: [audit, ChangeRecord](../../../backend/crates/audit/CLAUDE.md).
- **AC-13.** Given any write by the assistant, single or batch, then it happens only through a preview and a confirmation (AC-24 to AC-27): nothing changes in the preview, and the write changes exactly what the preview showed. Rule: decision A3.
- **AC-14.** Given a confirmed batch (e.g., 40 payables from a spreadsheet), when some items fail, then each item answers on its own (created, or its error code and message), the ones created stay created, and nothing is half-written within one item. Each item runs at most once: sending it again with the same token (a retry, the batch re-sent) returns its first answer instead of running again (once every item of the batch has finished, the token answers "Esta confirmação já foi usada."), and a repeat while it is still running gets 409. An item interrupted by a failure of the server is reported as "não confirmado; confira na tela" and is never retried with that token.
- **AC-15.** Given the limits (A4): 60 calls per minute, 300 writes per hour (each item of a batch counts as one write), and 100 items per batch, each counted per member and per company. When the assistant exceeds one of them, then it gets 429 with "Muitas solicitações do assistente. Tente novamente em instantes.", and nothing beyond the limit is written; an item refused by a limit stays pending and can be sent again with the same token while it is valid. A preview of more than 100 items is refused whole. One member's assistant reaching the company's budget stops every assistant of that company until the window passes; the screens are never limited by it.

### Preview and confirmation (slice 2 on; decision A3)

- **AC-24.** Given a write, when the assistant asks for its preview, then nothing is written in the modules, and the answer shows each item as it will be saved (and, for an edit, its value before and after) and a confirmation token. The rules are checked when each item is written (AC-11, AC-14), not in the preview. Rule: [ADR 0001, Decision 4](../../adr/0001-mcp-server.md).
- **AC-25.** Given a confirmation token, then the system issues and checks it, and it is valid for 10 minutes, only for the exact batch it previewed (by its hash, item by item), and only for the member, the company, and the connection it was issued to. Each of its items runs at most once (AC-14); once every item has run or failed, the token is used. The model holds the token from the preview: with "always allow" the preview is visible, but no human click stands between preview and write (accepted risk I-1, 2026-10-27; see Q-12).
- **AC-26.** Given any write by the assistant (every request but a read), when it carries no token, then the system refuses it. When the batch differs in anything from the previewed one (an item added, removed, or changed), then nothing is written: "O lote mudou depois da prévia. Gere uma nova prévia." Expired: "A confirmação expirou. Gere uma nova prévia." Used: "Esta confirmação já foi usada." Issued to another member, company, or connection: answered as not found.
- **AC-27.** Given a member who set Claude to "always allow", then the two calls still happen: the write is always preceded by its preview, and the member sees the preview in the conversation.

### Slice 2: partners and payables/receivables (proposed; waits for Q-11)

- **AC-28.** Given a list of people or companies (e.g., producers from a spreadsheet), when the member asks to register them, then each becomes a partner through the existing usecase, with its types (never `Funcionário`, A5); one whose document is already a partner of the company gets `partner_document_in_use` and is not duplicated. Rule: [party, partners](../../../backend/crates/party/docs/partners.md).
- **AC-29.** Given bills or a spreadsheet of payables or receivables, when the member asks to register them, then each becomes a manual title (origin `Manual`) through `finance`'s existing usecase, with its partner (never one of type `Funcionário`, A5), category, amount, and due dates; a field the source doesn't show is asked of the member, never invented. A title for a partner the same batch creates needs two previews (the partners first, then the titles), since a preview can't refer to a record not yet made. Rule: [finance, titles](../../../backend/crates/finance/docs/titles-and-settlements.md).
- **AC-30.** Given slice 2, then edits are allowed through the same usecases as the screens, and removals, settlements (baixa and estorno), and cancels are not offered.

### HR and the time clock (slice 4; blocked by A5)

Kept from the first version, decided, waiting for the legal item:

- **AC-16.** Given photos of a person's documents, when the member asks to register him as an employee, then the assistant fills the same fields the screen asks (the partner of type Funcionário with name, CPF, phone; the employment with kind, function, admission) and registers them through the existing usecases; a field the document doesn't show is asked of the member, never invented. Rule: [staff, Employee](../../../backend/crates/staff/docs/employees.md).
- **AC-17.** Given a CPF already registered as a partner, then the assistant uses the existing partner instead of creating a duplicate, and an existing current employee gets `employee_exists`. Rule: [staff, Employee](../../../backend/crates/staff/docs/employees.md) (Uniqueness).
- **AC-18.** Given the document photos, then the system doesn't store them: only the typed fields are saved (Q-9).
- **AC-19.** Given the notebook's lines, when the member asks to add them, then each one is a manager's `add` (origin `Manager`, an `Add` adjustment) with the reason "Lançado do caderno de ponto", never an employee's own punch. Rule: [TimePunch, TimePunchAdjustment](../../../backend/crates/staff/docs/time-clock.md#entities).
- **AC-20.** Given a punch in a closed month, then it gets `month_closed` ("Este mês já foi fechado. Reabra o mês para ajustar."), and the assistant reports it without reopening the month (Q-4). Rule: [Closing](../../../backend/crates/staff/docs/time-clock.md#the-monthly-sheet-espelho-de-ponto).
- **AC-21.** Given a punch already in the system at the same minute for the same employee, when one is added (by the assistant or on the screen), then it is refused as a duplicate, so the notebook typed twice doesn't double the hours (Q-3; a new rule in `staff`, to be written there when slice 4 starts).
- **AC-22.** Given a punch before `admitted_on`, after `terminated_on`, or in the future, then it gets `invalid` on `punched_at`. Rule: [TimePunch](../../../backend/crates/staff/docs/time-clock.md#timepunch).
- **AC-23.** Given the punches added, then the sheet shows each as "Ajustado", with "Ajustado por" as "{nome} (via assistente)", and the employee sees the same. Rule: [TimePunchAdjustment](../../../backend/crates/staff/docs/time-clock.md#timepunchadjustment); decisions, Time sheet.

## Out of scope

- HR and the time clock until the legal item is resolved (A5): `staff`, the employees' pay in `finance`, and partners of type `Funcionário`.
- The employee's own operations (`register_own`, "Meu ponto").
- Owner-only operations and purges (P-3); managing integration keys or the assistant's own connections through the assistant; adding or changing members (they get messages; out until decided, per the ADR).
- Changing where a partner's money goes (payment accounts), reads included.
- Removals in slice 2; storing documents' photos; fiscal issuing (NF-e).
- An AI inside the system's screens: the assistant is the member's own Claude, connected from outside. Other AI clients than Claude (A2).

## Open questions

1. **Q-11. The new slice 2 (A5 took HR out).** Which writes come first:
   - (a) **`party` partners (not employees) and `finance` manual payables and receivables**, creations and edits only. The most typing today (producers, suppliers, the month's bills and boletos), each fixable on the screens, and no stock or cost touched.
   - (b) `finance` purchase and sale contracts. High value, but a contract drives the stock, the payables, the brokerage, and the harvest position: a wrong one spreads further.
   - (c) `procurement` purchase requests and `tasks` (tasks, observations). Low risk, but less typing saved.
   - (d) `inventory` movements. Changes the stock and the average cost; a mistake needs an estorno.
   - **Recommendation: (a)**, then (b) or (c) in slice 3 as the user prefers; (d) last.
2. **Q-12. A click on the system's screen before a write (I-1).** Today the model holds the confirmation token from the preview, so with "always allow" nothing human stands between preview and write (decision A3 required the preview, not a click):
   - (a) keep it as is: the preview shown in Claude is the safeguard; the user turns off "always allow" for writes if they want to approve each one.
   - (b) require the member to confirm each batch on the system's screen (a link in the preview) before the token works. Safer, but every write needs a trip to the browser.
   - **Recommendation: (a)** for slice 2's low-risk writes (partners, manual titles, fixable on the screens); revisit (b) before contracts or stock writes.

## Notes for the docs (when each slice starts)

- `backend/docs/authorization.md`: the assistant as a way of acting (the member, narrowed) and what it may never do (P-3).
- `crates/auth/docs/`: the connection, the owner's enabling, revocation, the confirmation token (a new topic file).
- `crates/audit/CLAUDE.md`: the "via assistente" mark on `RequestRecord` and `ChangeRecord`, additive only (`docs/production-data.md`).
- `crates/staff/docs/time-clock.md` (slice 4): the notebook's reason, the duplicate-punch rule, the assistant not reopening, "{nome} (via assistente)".
