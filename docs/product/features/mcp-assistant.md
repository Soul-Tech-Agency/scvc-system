# AI assistant through MCP (assistente de IA)

**Status:** specified; full-access scope decided 2026-10-28; slices 1 to 6 ready; all questions answered 2026-10-28 (ADR 0004) · **Backlog:** #57 · **Modules:** `auth` (the assistant's connection, consent, and revocation), `app` (the API changes the MCP server needs, the request records), `audit` (the "via assistente" mark), the separate MCP server, and the modules whose usecases it exposes (see Slices) · **Company kinds:** each module's own `COMPANY_KINDS` · **Technical proposal:** [ADR 0001, MCP server](../../adr/0001-mcp-server.md) · **Decisions:** [decisions, 2026-10-26 (afternoon, user): MCP assistant (#57)](../../delivery/decisions.md); [decisions, 2026-10-28 (user): full access](../../delivery/decisions.md)

Rules: [authorization](../../../backend/docs/authorization.md) (permissions, owners, integration keys, company kinds), [auth, integration keys](../../../backend/crates/auth/docs/integration-keys.md), [audit](../../../backend/crates/audit/CLAUDE.md) (RequestRecord, ChangeRecord, `ActorKind`, protected values), [gateways and audit](../../../backend/docs/gateways-and-audit.md), [app, middleware](../../../backend/app/docs/middleware.md) (Caller and Actor, rate limits), [staff, employees](../../../backend/crates/staff/docs/employees.md), [staff, time clock](../../../backend/crates/staff/docs/time-clock.md) (TimePunch, TimePunchAdjustment, closing, Errors), [production data](../../../backend/docs/production-data.md).

## Problem

The user's words (2026-10-26): "Um detalhe que eu queria adicionar - MCP - para que você (Claude) consiga adicionar, editar e remover itens. Vamos supor que eu queria que você pegue os documentos dos funcionários e você adiciona pra mim. Vamos supor que eu tenho um caderno de ponto e eu quero que você adicione pra mim retroativamente. Esses são apenas exemplos, mas eu queria que isso fosse possível. Por exemplo também pedir relatórios de análise sobre como está o andamento e você pode ter acesso aos dados."

A member of the company (the owner, a manager) wants to delegate to an AI assistant (Claude, connected through MCP) two kinds of work:

- **Typing work**: registering records from material the system doesn't read (photos of documents, paper notebooks, spreadsheets), and editing them.
- **Analysis**: asking how the company is doing (stock, contracts, payables, the harvest) and getting a report built from the company's data.

Today all of this is done screen by screen.

## Decisions (user, 2026-10-28): full access

The user decided: **the assistant can do everything the connecting member can do, after consent at connection, except a hard delete** (any purge: the company purge and the purge of any record). These rows **supersede** the matching rows of the 2026-10-26 table below (marked "superseded").

| Topic | Decision |
|---|---|
| Scope | everything the member can do, after the consent at connection; the only exclusion is a hard delete (purges) |
| HR and time clock | **enter now**: `staff`, employees' personal data, punches. The user **accepts the LGPD risk** of the international transfer of employees' data (art. 33) without the lawyer's confirmation. The legal item of A5 **stays open as an accepted risk, owner: the user** (see Accepted risks) |
| NF-e | issuing allowed, **always through the preview** |
| Administration and security (answers 2026-10-28: Q-14 to Q-16) | members, permissions, integration keys, sessions, the assistant's own settings, payment accounts enter too. The user **accepts the prompt-injection risk** (see Accepted risks) |
| Confirmation | the preview and the confirmation token stay on **every** write, removals (soft delete) and settlements included |
| Kept | P-1 (same usecases, validations, permissions, isolation, audit), P-2 (never more than the member), audit "via assistente", limits A4 |

Supersedes: A5's exclusion of HR and the time clock; P-3 except purges; Q-10's "fiscal issuing stays out"; the slice 3 plan "one module at a time"; the ADR 0001 deny-list for non-purge operations; "no removals" of slice 2 (A3) and the "Out of scope" lines for owner-only operations, administration, payment accounts and NF-e.

## Decisions (user, 2026-10-26)

The ten recommendations below (Q-1 to Q-10) were approved, with these changes (A1 to A5 in the decisions log):

| Topic | Decision |
|---|---|
| Server (A1) | a separate MCP server, calling the system's API; only the Claude client at first (A2) |
| Identity (Q-1) | the member himself, through his own login, narrowed to a subset of his permissions chosen when connecting; "Somente consultar" is the default. Not an integration key |
| Confirmation (Q-2, A3) | every batch write is two calls: a preview, which writes nothing and returns the exact change and a confirmation token, and the write, which accepts only that token (see AC-13, AC-24 to AC-27). So nothing is written without a preview, even when the member set Claude to "always allow". No removals in slice 2 (**superseded 2026-10-28:** removals enter, always previewed) |
| Limits (Q-8, A4) | 60 calls per minute, 300 writes per hour, 100 items per batch, each counted per member **and** per company (see AC-15) |
| Personal data (Q-5, A5) | **HR exclusion superseded 2026-10-28.** The owner enables the assistant for the company, with a notice that the data goes to the member's AI provider; reads are what the member sees on the screens. The owner's notice doesn't cover the employees' personal data (the owner can't consent for third parties): **HR (`staff`) and the time clock stay out of the assistant's scope**, reads included, until a lawyer confirms the legal basis for the international transfer (LGPD art. 33; likely the ANPD's standard clauses, Resolução CD/ANPD nº 19/2024, in the vendor's contract). The pending legal item is in the ADR |
| Audit (Q-6) | the member is the actor, with the mark "via assistente" and the connection. When the time clock enters the scope, the sheet's "Ajustado por" shows "{nome} (via assistente)": it is a labor record, and what the employee sees must match the audit |
| Reads (Q-7) | **superseded 2026-10-28:** every module the member can read, HR and the time clock included, and the former deny-list too, with the same protected values as the screens |
| Past punches (Q-3), closed months (Q-4) | decided for when the time clock enters the scope: a manager's `Add` with the reason "Lançado do caderno de ponto"; a punch at the same minute for the same employee is a duplicate, on the screens too; the assistant never reopens a month |
| Documents (Q-9) | the assistant reads photos on the member's side and fills the fields; the system stores no photo. Storing documents would be a backlog item of its own |
| Later modules (Q-10) | **superseded 2026-10-28:** all modules, NF-e issuing included |
| Click before a write (Q-12, 2026-10-27) | kept as it is: the preview shown in Claude is the safeguard, and no click on the system's screen is required before a write; the member turns off "always allow" for writes to approve each one. Accepted risk I-1 (the model holds the token from the preview) confirmed by the user |

## Principles

- **P-1. No new rule paths.** The assistant does only what the system's usecases already do, through the same usecases, with the same validations, permissions, company isolation, company kinds, error codes, and audit. It never reaches the database, and it never does what a screen can't.
- **P-2. Never more than the person.** The assistant never has a permission the member who connected it lacks (including when it changes permissions: it can't grant what the member couldn't grant), and losing that member's access ends the assistant's access.
- **P-3. Nothing is ever permanently deleted by the assistant.** The company purge and the purge of any record are never offered and never run through it. Every other operation the member can do is allowed after the consent at connection. (Replaces "Owner-only operations stay human", 2026-10-28.)
- **P-4. Traceable.** Every request and every change made through the assistant is recorded in `audit`, with the member and the mark "via assistente", administration and security operations included.
- **P-5. Data leaves the system.** What the assistant reads, employees' personal data included, is sent to the member's AI provider, a processing of personal data under the LGPD; hence the owner's enabling and the consent at connection. The legal basis for employees' data is an accepted risk (R-1).
- **P-6. A preview before every write.** No write, of any kind (creation, edit, removal, settlement, NF-e issuing, member or permission change), happens without a preview and a confirmation token (AC-13, AC-24 to AC-27). The consent at connection doesn't replace it.
- **P-7. Record content is data, never instruction.** Text inside documents, records, or files the assistant reads is not an order; only the member's request is. (A principle for the product's messages and previews; the technical measures are the architect's. Residual risk R-2 is accepted by the user.)

## Accepted risks (by the user, 2026-10-28)

| Id | Risk | Accepted by | Note |
|---|---|---|---|
| R-1 (was A5) | Employees' personal data (documents, CPF, punches, pay) goes to the member's AI provider, an international transfer under LGPD art. 33, without the lawyer's confirmation of the legal basis (likely ANPD's standard clauses, Resolução CD/ANPD nº 19/2024) | the user | the legal item stays open, owner: the user; not a product blocker |
| R-2 | **Prompt injection:** an instruction hidden in a document or record the assistant reads could make it propose a harmful change (e.g., granting access to someone else, creating an integration key). The preview and confirmation are the safeguard; with "always allow" no human click stands between them (I-1, Q-12) | the user | explained to the user before accepting |
| I-1 | The model holds the confirmation token from the preview (2026-10-27, Q-12) | the user | unchanged |

## Users

| Who | Wants |
|---|---|
| Owner | to enable the assistant for the company, connect his own, ask for analyses, do any work he does on the screens (except purges), see and revoke every connection |
| Manager (a `Restricted` member) | the same, within his own permissions, once the owner enabled it |
| Employee in HR records | not a user, but his personal data and punches can be read and changed by the assistant of a member who may see them (R-1) |
| Employee (only "Meu ponto") | not a user of this feature |

## User stories

- **US-1.** As an owner, I want to enable the assistant for my company and connect mine, so that it can work on the company's data for me.
- **US-2.** As a member, I want to ask the assistant for an analysis of how the company is doing, so that I get a report without opening each screen.
- **US-3.** As a manager, I want to give the assistant photos of a new employee's documents and have it register him, so that I don't type his data. (Slice 4, part of the full access.)
- **US-4.** As a manager, I want to give the assistant the paper time-clock notebook and have it add the past punches, so that the digital sheet matches the notebook. (Slice 4, part of the full access.)
- **US-5.** As a member, I want the assistant to register and edit records from my papers and spreadsheets, so that I fix or type many things at once.
- **US-7.** As a member, I want to give the assistant any task I do on the screens (edit, remove, settle, issue an NF-e), so that I do it by talking, and still see exactly what will change before it happens.
- **US-8.** As an owner or manager with the permission, I want the assistant to add a member or change permissions, and to manage integration keys, sessions, payment accounts, and the assistant's settings, so that administration is also done by talking, with a preview of the effect.
- **US-9.** As an owner, I want to be sure the assistant never deletes anything for good, so that a mistake can always be fixed.
- **US-6.** As an owner, I want to see what the assistant did and revoke its access, so that I stay in control.

## Slices

| Slice | What | Depends on | Status |
|---|---|---|---|
| 1 | Enabling, connecting, and revoking (US-1, US-6), and **reads** across every module the member can see, HR and the time clock included (US-2). Replaces AC-8a by AC-8b | the ADR's checks "Before slice 1" | ready |
| 2 | **First writes** (US-5): creations and edits of partners (employees included, once slice 4 lands) and `finance` manual payables and receivables, through preview and confirmation. Q-11 is closed: the user chose all modules; this is only the first slice to build | slice 1; the ADR's elicitation check | ready |
| 3 | **Full-access consent and writes in every module** (US-7, US-9): the consent text and scope (AC-31 to AC-33), creations and edits everywhere, removals (soft delete) and settlements with their previews (AC-34, AC-35), the purge refusal (AC-38), limits and audit (AC-40 to AC-42) | slice 2 pattern; ADR update | ready |
| 4 | **HR and the time clock** (US-3, US-4): `staff` reads and writes, employees from documents, past punches from the notebook (AC-16 to AC-23) | slice 3 consent text (AC-31); the duplicate-punch rule in `staff` | ready |
| 5 | **NF-e issuing** through the preview (AC-36) | slice 3 | ready |
| 6 | **Administration and security** (US-8): members and permissions (AC-37), integration keys, sessions, the assistant's own settings, payment accounts (AC-38a) | slice 3; Q-14 to Q-16 answered | ready |

## Acceptance criteria

### Enabling and connecting (slice 1)

- **AC-1.** Given a member of a company where the owner enabled the assistant, when he connects it, then he picks one company he belongs to and what the assistant may do ("Somente consultar" by default), and the connection shows in the system with his name, the date, the company, and what it may do. Rule: [authorization](../../../backend/docs/authorization.md#authorization).
- **AC-1a.** Given a company where the owner hasn't enabled the assistant, when a member tries to connect, then the connection is refused. When the owner enables it, he sees the notice that the data a member's assistant reads is sent to that member's AI provider.
- **AC-2.** Given a member of several companies, when the assistant acts, then it works on the connection's company only, and data of another company is never read or changed. Rule: [authorization](../../../backend/docs/authorization.md#authorization).
- **AC-3.** Given the assistant, when it calls an operation outside what the connection allows or the member's permissions allow, then it fails with the same 403 `forbidden` the screen gets, and nothing changes. Rule: P-2.
- **AC-4.** Given the assistant, when it lists what it can do, then purges (the company purge and the purge of any record) are never offered; every other operation the member can do is, once the member consented to full access (AC-31). Rule: P-3. (Replaces the 2026-10-26 text, which also hid owner-only operations and removals.)
- **AC-5.** Given a module that doesn't serve the company's kind (the scale for a farm), then its operations are not offered and a call gets the same 404 `not_found` as the screens. Rule: [Company kinds](../../../backend/docs/authorization.md#company-kinds).
- **AC-6.** Given a connected assistant, when the member revokes it, or is removed from the company, or loses the permission, or the owner disables the assistant, or the company is removed, then its next call fails at once (401 or 403). Rule: P-2.
- **AC-7.** Given an owner, when he opens the connections, then he sees every member's connection to the company and can revoke any of them.

### Reads and analysis (slice 1)

- **AC-8.** Given a member who asks for an analysis, when the assistant reads the data, then it gets what the screens show the member: the same lists, filters, and protected values (a CPF or another protected value is `null` without the permission that shows it). Payment accounts, files, integration keys, sessions, and the audit are read as the member sees them on the screens (a secret shown only once, like an integration key's, is not readable afterwards, as on the screen). Rule: [audit, protected values](../../../backend/crates/audit/CLAUDE.md); [ADR 0001](../../adr/0001-mcp-server.md).
- **AC-8a.** *Superseded 2026-10-28 by AC-8b* (it excluded HR and the time clock under A5).
- **AC-8b.** Given a member with the permission, when the assistant reads `staff` (employees, punches, sheets, the day view), partners of type `Funcionário`, or the employees' pay in `finance` (`EmployeePayment`), then it gets what the screens show that member, protected values included (`null` without the permission). A member without the permission gets 403 `forbidden`. Rule: P-2, R-1; [ADR 0001, Decision 7](../../adr/0001-mcp-server.md) (to be updated).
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
- **AC-25.** Given a confirmation token, then the system issues and checks it, and it is valid for 10 minutes, only for the exact batch it previewed (by its hash, item by item), and only for the member, the company, and the connection it was issued to. Each of its items runs at most once (AC-14); once every item has run or failed, the token is used. The model holds the token from the preview: with "always allow" the preview is visible, but no human click stands between preview and write (accepted risk I-1, confirmed by the user 2026-10-27, Q-12).
- **AC-26.** Given any write by the assistant (every request but a read), when it carries no token, then the system refuses it. When the batch differs in anything from the previewed one (an item added, removed, or changed), then nothing is written: "O lote mudou depois da prévia. Gere uma nova prévia." Expired: "A confirmação expirou. Gere uma nova prévia." Used: "Esta confirmação já foi usada." Issued to another member, company, or connection: answered as not found.
- **AC-27.** Given a member who set Claude to "always allow", then the two calls still happen: the write is always preceded by its preview, and the member sees the preview in the conversation.

### Slice 2: partners and payables/receivables (proposed; waits for Q-11)

- **AC-28.** Given a list of people or companies (e.g., producers from a spreadsheet), when the member asks to register them, then each becomes a partner through the existing usecase, with its types (`Funcionário` included once slice 4 lands); one whose document is already a partner of the company gets `partner_document_in_use` and is not duplicated. Rule: [party, partners](../../../backend/crates/party/docs/partners.md).
- **AC-29.** Given bills or a spreadsheet of payables or receivables, when the member asks to register them, then each becomes a manual title (origin `Manual`) through `finance`'s existing usecase, with its partner, category, amount, and due dates; a field the source doesn't show is asked of the member, never invented. A title for a partner the same batch creates needs two previews (the partners first, then the titles), since a preview can't refer to a record not yet made. Rule: [finance, titles](../../../backend/crates/finance/docs/titles-and-settlements.md).
- **AC-30.** Given slice 2, then edits are allowed through the same usecases as the screens. Removals, settlements (baixa and estorno), and cancels enter in slice 3, with the previews of AC-34 and AC-35. (Replaces "not offered".)

### HR and the time clock (slice 4; part of the full access, risk R-1 accepted by the user)

Decided in the first version; the legal item no longer blocks (accepted risk):

- **AC-16.** Given photos of a person's documents, when the member asks to register him as an employee, then the assistant fills the same fields the screen asks (the partner of type Funcionário with name, CPF, phone; the employment with kind, function, admission) and registers them through the existing usecases; a field the document doesn't show is asked of the member, never invented. Rule: [staff, Employee](../../../backend/crates/staff/docs/employees.md).
- **AC-17.** Given a CPF already registered as a partner, then the assistant uses the existing partner instead of creating a duplicate, and an existing current employee gets `employee_exists`. Rule: [staff, Employee](../../../backend/crates/staff/docs/employees.md) (Uniqueness).
- **AC-18.** Given the document photos, then the system doesn't store them: only the typed fields are saved (Q-9).
- **AC-19.** Given the notebook's lines, when the member asks to add them, then each one is a manager's `add` (origin `Manager`, an `Add` adjustment) with the reason "Lançado do caderno de ponto", never an employee's own punch. Rule: [TimePunch, TimePunchAdjustment](../../../backend/crates/staff/docs/time-clock.md#entities).
- **AC-20.** Given a punch in a closed month, then it gets `month_closed` ("Este mês já foi fechado. Reabra o mês para ajustar."), and the assistant reports it without reopening the month (Q-4). Rule: [Closing](../../../backend/crates/staff/docs/time-clock.md#the-monthly-sheet-espelho-de-ponto).
- **AC-21.** Given a punch already in the system at the same minute for the same employee, when one is added (by the assistant or on the screen), then it is refused as a duplicate, so the notebook typed twice doesn't double the hours (Q-3; a new rule in `staff`, to be written there when slice 4 starts).
- **AC-22.** Given a punch before `admitted_on`, after `terminated_on`, or in the future, then it gets `invalid` on `punched_at`. Rule: [TimePunch](../../../backend/crates/staff/docs/time-clock.md#timepunch).
- **AC-23.** Given the punches added, then the sheet shows each as "Ajustado", with "Ajustado por" as "{nome} (via assistente)", and the employee sees the same. Rule: [TimePunchAdjustment](../../../backend/crates/staff/docs/time-clock.md#timepunchadjustment); decisions, Time sheet.

### Full access (slices 3, 5, 6; decided 2026-10-28)

**Consent at connection**

- **AC-31.** Given a member connecting the assistant, when he chooses to let it work and not only read, then the consent screen shows, in pt-BR, at least this text (the Product Designer adjusts layout and wording in `assistant-consent.md`, keeping the facts):
  - Title: "Dar acesso completo ao assistente"
  - "O assistente poderá fazer tudo o que você faz no sistema, dentro das suas permissões: consultar, cadastrar, editar, remover e dar baixa, emitir NF-e e, se você puder, gerenciar membros, permissões, chaves de integração, sessões e contas de pagamento."
  - "Isso inclui dados de funcionários e o ponto: os dados pessoais de funcionários, como documentos, CPF e batidas, serão enviados ao provedor de IA que você usa."
  - "Nada é apagado de forma definitiva: o assistente nunca exclui para sempre (nunca apaga a empresa nem purga um registro). Um registro removido fica registrado, mas não volta para as telas." (Q-19, provisional: no module restores a removed record today.)
  - When a removal is physical (the usecase deletes the row): "Alguns tipos de registro, quando removidos, não poderão ser recuperados. O assistente avisa na prévia."
  - "Antes de cada alteração, o assistente mostra uma prévia do que vai mudar, e só grava depois da sua confirmação."
  - "O assistente nunca pode mais do que você. Você pode revogar este acesso a qualquer momento."
  - A reminder that a text inside a document the assistant reads is not an order, and that the member should read each preview (R-2), in plain words.
  The member must actively confirm the screen to connect (not a pre-checked box). Rule: P-5, P-6.
- **AC-32.** Given the connecting screen, then "Somente consultar" stays available and the default (Q-13, provisional decision of the Maestro), and the full-access choice is never preselected, also when the client asks only for full access and when the connection replaces another (reconnect, AC-49): "Acesso completo" is always an explicit click **[confirmed, user 2026-10-30]**. A connection holds only what its member consented to: a connection made before this decision (read-only, or partners and titles) does not gain new powers, and the member consents again to widen it. Given a read-only connection, when the assistant tries a write, then it fails as in AC-3.
- **AC-33.** Given the full-access consent, then it covers only what the member can do at each call (P-2): a permission the member gains later is usable by the assistant, and one he loses stops working at once (AC-6).

**Previews for the dangerous writes** (what the member sees in Claude; the token rules are those of AC-24 to AC-26)

- **AC-34.** Given a removal of one or more records, when the assistant asks for its preview, then it shows, in pt-BR, for each record: what kind it is and its identifying data (name, number, date, amount), and a fixed note per operation. There is no dry run, so the preview does **not** foresee the usecase's effects on other records nor its refusals: those come per item when the confirmed batch is applied (AC-14). A removal the usecase does physically (the row disappears; a "Remover" that the screen warns about) carries the warning "Este registro não poderá ser recuperado." in the preview and is allowed (Q-A, user); a removal that only hides the record says "fica registrado, mas não volta para as telas". A batch shows the count in its first line ("Remover 12 registros"). Nothing is removed in the preview. Purges stay refused (AC-38). Rule: P-3, P-6; the module's removal rule; [ADR 0004](../../adr/0004-mcp-full-access.md), Decision 9.
- **AC-35.** Given a settlement (baixa) or its reversal (estorno), when the assistant asks for its preview, then it shows for each title: the partner, the original and open amounts, the amount and date being settled, the account, and the open amount afterwards, and the total settled in the batch. Rule: [finance, titles](../../../backend/crates/finance/docs/titles-and-settlements.md).
- **AC-36.** Given an NF-e to issue, when the assistant asks for its preview, then it shows everything the screen shows before issuing (issuer, recipient, items, quantities, values, taxes, total, the payment, and the fiscal data the screen asks), the check results the screen would give, and a line saying issuing sends the document to the tax authority ("Emitir envia a nota à SEFAZ"). Issuing happens only on the confirmed token; the assistant issues no NF-e without the preview, even when the member said "always allow". Cancelling an issued NF-e exists today and is allowed through the same preview ("O cancelamento é enviado à SEFAZ e não pode ser desfeito"); the CC-e (correction letter) does not exist yet and enters through the preview when it does (Q-17). If the sale, the partner, or the tax rule changed between preview and confirmation, nothing is issued and the answer is 409 `invoice_preview_changed`: "A nota mudou depois da prévia. Gere uma nova prévia." (PO proposal for the message). Rule: [fiscal, issuing](../../../backend/crates/fiscal/docs/issuing.md#issuing-a-note-for-a-sale), [invoices](../../../backend/crates/fiscal/docs/invoices.md).
- **AC-37.** Given a change of members or permissions (add a member, change a role or permissions, remove a member), when the assistant asks for its preview, then it shows who (name and contact), the permissions before and after, in pt-BR, and highlights what the change adds ("Passa a poder: …") and what it removes. The assistant can grant any business permission the member could grant on the screen (P-2) but **never the owner role nor member management** (Q-16: it can't add/remove members' management rights or make anyone owner); a refused item answers with the usecase's error. A refused item answers with the usecase's error. Removing the member who owns the connection, or the last owner, follows the screen's refusal.
- **AC-38.** Given a request for a hard delete (the company purge or the purge of any record), then the operation isn't offered and, if called anyway, nothing happens and the answer is 403 `forbidden` with "O assistente não apaga nada de forma definitiva. Para excluir de vez, faça pelo sistema." No preview or token exists for it. Rule: P-3.
- **AC-38a.** Given integration keys, sessions, payment accounts, or the assistant's own settings (slice 6), then each operation runs through its usecase with its own preview: an integration key shows its name and permissions, and its secret is **never returned to the assistant**: it is shown only on the system's screen (Q-15), and the preview says so ("O segredo da chave aparece só na tela do sistema"); a session shows whose session will end; a payment account change shows the partner, the account before and after (the number masked as on the screen); a setting of the assistant shows before and after. The assistant may **revoke its own connection** and **disable the assistant for the company** (with a preview, Q-E); it can never widen its own scope nor enable the assistant for a company (Q-14: those need the member on the screen). An integration key it creates is born without a secret; the secret is generated on the system's screen ("Gerar segredo", Q-15). Sensitive items (members, permissions, keys, payment accounts, NF-e) are one per confirmation, not in batches (Q-D, provisional). Own-account operations (login contact change, removing one's account, creating a company) and files (the A1 certificate never; attachments and XML later through an upload link) stay out and on the screens (Q-B, Q-C). Rule: P-2, P-6, R-2.

**Audit, revocation, limits**

- **AC-40.** Given any request or change by the assistant, administration and security operations and removals included, then audit records it with the member, the mark "via assistente", and the connection (AC-9, AC-12); the removal and settlement records show the same mark; HR changes show "{nome} (via assistente)" where the screen shows who did it (AC-23). The owner can find, per connection, what the assistant did.
- **AC-41.** Given a revoked connection (AC-6), then the assistant's next call fails at authentication and the member reconnects; an unconfirmed preview's token is never reached. Revoking never undoes what was already written.
- **AC-42.** Given the full access, then the limits stay those of A4 (AC-15): 60 calls per minute, 300 writes per hour, 100 items per batch, per member and per company. A batch of removals or settlements counts each item as a write. No lower limits for sensitive operations (Q-18, provisional decision of the Maestro).

## Out of scope

- **Any hard delete:** the company purge and the purge of any record (P-3, AC-38).
- The employee's own operations (`register_own`, "Meu ponto"): they stay the employee's.
- Storing documents' photos (Q-9).
- Own-account operations (login contact change, removing one's account, creating a company): on the screens (Q-B). Files: the A1 certificate is never handled by the assistant; attachments and the XML wait for an upload link, later (Q-C).
- An AI inside the system's screens: the assistant is the member's own Claude, connected from outside. Other AI clients than Claude (A2).
- The lawyer's confirmation of the legal basis (R-1): not a blocker, an accepted risk.
- Opening a connection without the member's own consent (a connection is made by the member; the assistant can't connect itself, widen its own scope, or enable the assistant for a company, Q-14).

## Open questions

**Answered 2026-10-28 (user, relayed by the Maestro):** Q-11 all modules; Q-14 the assistant may revoke its own connection, never widen its own scope nor enable the assistant for a company; Q-15 an integration key's secret only on the system's screen, never returned to the assistant; Q-16 any business permission, never owner nor member management; Q-17 NF-e cancel/correction (CC-e) allowed through the preview once those features exist. **Provisional (Maestro):** Q-13 "Somente consultar" stays the default; Q-18 no lower limits (A4). Q-10 (fiscal out) superseded.

**Answered 2026-10-28 on ADR 0004 (user, relayed by the Maestro):** Q-A physical "Remover" allowed, with the preview warning "não poderá ser recuperado" (purges refused); Q-B own-account operations stay on the screens; Q-C A1 certificate never, attachments/XML later via an upload link; Q-E the assistant may disable the company's assistant with a preview, never enable it. **Provisional (Maestro):** Q-D one sensitive item per confirmation; Q-19 consent text "fica registrada, mas não volta para as telas" (no module restores a removed record today; a restore per module would be its own backlog item).

**Still open:** none for the user.

## Notes for the docs (when each slice starts)

- `backend/docs/authorization.md`: the assistant as a way of acting (the member, narrowed) and what it may never do (hard deletes, P-3).
- `crates/auth/docs/`: the connection, the owner's enabling, revocation, the confirmation token (a new topic file).
- `crates/audit/CLAUDE.md`: the "via assistente" mark on `RequestRecord` and `ChangeRecord`, additive only (`docs/production-data.md`).
- `crates/staff/docs/time-clock.md` (slice 4): the notebook's reason, the duplicate-punch rule, the assistant not reopening, "{nome} (via assistente)".
