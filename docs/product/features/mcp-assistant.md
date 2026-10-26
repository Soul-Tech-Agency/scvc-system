# AI assistant through MCP (assistente de IA)

**Status:** specified, blocked by the open questions · **Backlog:** #57 · **Modules:** `auth` (how the assistant authenticates, revoking its access), `app` (the MCP endpoint, limits, the request records), `audit` (marking what came through the assistant), and every module whose usecases it exposes (first `staff`, then the others; see Slices) · **Company kinds:** each module's own `COMPANY_KINDS` · **Technical proposal:** by the Software Architect, in parallel (not received yet when this spec was written)

Rules: [authorization](../../../backend/docs/authorization.md) (permissions, owners, integration keys, company kinds), [auth, integration keys](../../../backend/crates/auth/docs/integration-keys.md), [audit](../../../backend/crates/audit/CLAUDE.md) (RequestRecord, ChangeRecord, `ActorKind`, protected values), [gateways and audit](../../../backend/docs/gateways-and-audit.md), [app, middleware](../../../backend/app/docs/middleware.md) (Caller and Actor, rate limits, uploads), [staff, employees](../../../backend/crates/staff/docs/employees.md), [staff, time clock](../../../backend/crates/staff/docs/time-clock.md) (TimePunch, TimePunchAdjustment, closing, Errors), [production data](../../../backend/docs/production-data.md).

## Problem

The user's words (2026-10-26): "Um detalhe que eu queria adicionar - MCP - para que você (Claude) consiga adicionar, editar e remover itens. Vamos supor que eu queria que você pegue os documentos dos funcionários e você adiciona pra mim. Vamos supor que eu tenho um caderno de ponto e eu quero que você adicione pra mim retroativamente. Esses são apenas exemplos, mas eu queria que isso fosse possível. Por exemplo também pedir relatórios de análise sobre como está o andamento e você pode ter acesso aos dados."

A member of the company (the owner, a manager) wants to delegate to an AI assistant (Claude, connected through MCP) two kinds of work:

- **Typing work**: registering records from material the system doesn't read (photos of employees' documents, the paper time-clock notebook), editing and removing records.
- **Analysis**: asking how the company is doing (stock, contracts, payables, the harvest, the time clock) and getting a report built from the company's data.

Today all of this is done screen by screen.

## Principles (proposed; confirmed by the user only where marked)

- **P-1. No new rule paths.** The assistant can do only what the system's usecases already do, through the same usecases, with the same validations, permissions, company isolation, company kinds, error codes, and audit. It never reaches the database, and it never does what a screen can't (e.g., a punch is never deleted, only disregarded; a closed month never changes).
- **P-2. Never more than the person.** Whatever identity is chosen (Q-1), the assistant never has a permission the member who connected it lacks, and losing that member's access ends the assistant's access.
- **P-3. Owner-only operations stay human.** The company purge, the purge of any record, and the other owner-only operations (`actor.require_owner()`) are never offered to the assistant, as with integration keys.
- **P-4. Traceable.** Every request and every change made through the assistant is recorded in `audit` and shows who connected it (Q-6).
- **P-5. Data leaves the system.** What the assistant reads (names, CPFs, amounts) is sent to the AI provider the member uses. This is a processing of personal data under the LGPD (Q-5).

## Users

| Who | Wants |
|---|---|
| Owner | to connect the assistant, ask for analyses, register in bulk, and decide whether the company's members may use it |
| Manager (a `Restricted` member) | the same, within his own permissions |
| Employee (only "Meu ponto") | not a user of this feature in the first slices (see Out of scope) |

## User stories

- **US-1.** As an owner, I want to connect my AI assistant to my company, so that it can work on the company's data for me.
- **US-2.** As a member, I want to ask the assistant for an analysis of how the company is doing, so that I get a report without opening each screen.
- **US-3.** As a manager, I want to give the assistant photos of a new employee's documents and have it register him, so that I don't type his data.
- **US-4.** As a manager, I want to give the assistant the paper time-clock notebook and have it add the past punches, so that the digital sheet matches the notebook.
- **US-5.** As a member, I want the assistant to edit and remove records when I ask, so that I fix many things at once.
- **US-6.** As an owner, I want to see what the assistant did and revoke its access, so that I stay in control.

## Slices

| Slice | What | Depends on | Status |
|---|---|---|---|
| 1 | Connecting and revoking (US-1, US-6), and **reads** across the modules the member can see (US-2) | Q-1, Q-5, Q-6, Q-7; the architect's proposal | specified, blocked by the questions |
| 2 | **Writes in `staff`**: register an employee (partner + employment) from documents (US-3) and add past punches (US-4) | slice 1; Q-2, Q-3, Q-4, Q-8, Q-9 | specified, blocked by the questions |
| 3 | Writes in the other modules (US-5), module by module, each listed with its usecases before it starts | slice 2; Q-2, Q-8 | idea |

No slice is `ready` while its questions are open.

## Acceptance criteria

### Connecting and access (slice 1)

- **AC-1.** Given a member of a company, when he connects the assistant (the flow depends on Q-1), then the assistant works on that company only, and the connection shows in the system with the member's name, the date, and the company. Rule: [authorization](../../../backend/docs/authorization.md#authorization).
- **AC-2.** Given a member of several companies, when the assistant acts, then every call names one company the member belongs to, and data of another company is never read or changed (the usecases filter by the `Actor`'s company). Rule: [authorization](../../../backend/docs/authorization.md#authorization).
- **AC-3.** Given the assistant connected by a member, when it calls an operation the member's permissions don't allow, then the call fails with the same 403 `forbidden` the screen gets, and nothing changes. Rule: P-2.
- **AC-4.** Given the assistant, when it lists what it can do, then owner-only operations and purges are not offered, and calling them fails with 403. Rule: P-3.
- **AC-5.** Given a module that doesn't serve the company's kind (the scale for a farm), when the assistant calls it, then it gets the same 404 `not_found` as the screens, and the module's operations are not offered for that company. Rule: [Company kinds](../../../backend/docs/authorization.md#company-kinds).
- **AC-6.** Given a connected assistant, when the member revokes it, or the member is removed from the company, or loses the permission, or the company is removed, then its next call fails (401 or 403) at once. Rule: P-2; [integration keys](../../../backend/crates/auth/docs/integration-keys.md) (revocation).
- **AC-7.** Given an owner, when he opens the connections, then he sees each member's assistant connection and can revoke any of them.

### Reads and analysis (slice 1)

- **AC-8.** Given a member who asks for an analysis, when the assistant reads the data, then it gets exactly what the screens would show the member: the same lists, filters, and protected values (a CPF, a payment account, or the sheet's documents are `null` without the permission that shows them). Rule: [staff, Routes](../../../backend/crates/staff/docs/time-clock.md#routes); [audit, protected values](../../../backend/crates/audit/CLAUDE.md).
- **AC-9.** Given any read by the assistant, then it is recorded as a `RequestRecord` like any request, marked as made through the assistant (Q-6). Rule: [audit, RequestRecord](../../../backend/crates/audit/CLAUDE.md).
- **AC-10.** Given a read of a large list, then it is paginated as in the API, so one request never returns the whole company at once. Rule: [http](../../../backend/docs/http.md).

### Writes, common (slices 2 and 3)

- **AC-11.** Given a write by the assistant, then it runs the same usecase as the screen, and an invalid input gets the same error code and pt-BR message (e.g., `invalid` on `punched_at`: "O horário não pode ser no futuro nem fora do período de trabalho do funcionário."). Rule: P-1.
- **AC-12.** Given a write by the assistant, then its `ChangeRecord` names the member who connected it and marks it as made through the assistant (Q-6). Rule: [audit, ChangeRecord](../../../backend/crates/audit/CLAUDE.md).
- **AC-13.** Given a write the system considers sensitive (Q-2: removals, disregards, closings and reopenings, and batches over the limit), when the assistant asks for it, then nothing changes until the member confirms it, after seeing what will change. The exact mechanism comes from the architect's proposal.
- **AC-14.** Given a batch of writes (e.g., 40 punches from the notebook), when some fail, then each item answers on its own (created, or its error), the ones created stay created, and the assistant can report which failed and why. Nothing is half-written within one item.
- **AC-15.** Given the limits (Q-8), when the assistant exceeds them, then it gets 429 with the API's message, and nothing beyond the limit is written.

### Employees from their documents (slice 2)

- **AC-16.** Given photos of a person's documents, when the member asks to register him as an employee, then the assistant fills the same fields the screen asks (the partner of type Funcionário with name, CPF, phone; the employment with kind, function, admission) and registers them through the existing usecases; a field the document doesn't show is asked of the member, never invented. Rule: [staff, Employee](../../../backend/crates/staff/docs/employees.md).
- **AC-17.** Given a CPF already registered as a partner, when the assistant registers him, then it uses the existing partner instead of creating a duplicate, and an existing current employee gets `employee_exists`. Rule: [staff, Employee](../../../backend/crates/staff/docs/employees.md) (Uniqueness).
- **AC-18.** Given the document photos, then the system doesn't store them in this slice (Q-9 recommendation): only the typed fields are saved.

### Past punches from the notebook (slice 2)

- **AC-19.** Given the notebook's lines, when the member asks to add them, then each one is a manager's `add` (origin `Manager`, an `Add` adjustment) with the reason decided in Q-3 (proposed: "Lançado do caderno de ponto"), never an employee's own punch. Rule: [TimePunch, TimePunchAdjustment](../../../backend/crates/staff/docs/time-clock.md#entities).
- **AC-20.** Given a punch in a closed month, then it gets `month_closed` ("Este mês já foi fechado. Reabra o mês para ajustar."), and the assistant reports it without reopening the month (Q-4). Rule: [Closing](../../../backend/crates/staff/docs/time-clock.md#the-monthly-sheet-espelho-de-ponto).
- **AC-21.** Given a punch already in the system at the same minute for the same employee, when the assistant adds the notebook's line, then it is skipped and reported as a duplicate, so the notebook typed twice doesn't double the hours. (Proposal: the usecase has no such rule today; Q-3.)
- **AC-22.** Given a punch before `admitted_on`, after `terminated_on`, or in the future, then it gets `invalid` on `punched_at`. Rule: [TimePunch](../../../backend/crates/staff/docs/time-clock.md#timepunch).
- **AC-23.** Given the punches added, then the sheet shows each as "Ajustado", with the member who connected the assistant as `adjusted_by`, and the employee sees the same. Rule: [TimePunchAdjustment](../../../backend/crates/staff/docs/time-clock.md#timepunchadjustment).

## Out of scope

- The employee's own operations (`register_own`, "Meu ponto") through the assistant: a punch at the server's time is the employee's own act.
- Owner-only operations and purges (P-3); managing integration keys or the assistant's own access through the assistant (as keys can't carry `integration_key:*`).
- Changing where a partner's money goes (`partner_payment_account:create/update/delete`), as for integration keys, unless the user decides otherwise.
- Any rule or field that doesn't exist on the screens; storing the documents' photos (unless Q-9 decides so).
- An AI inside the system's screens (a chat in the app): the assistant is the member's own Claude, connected from outside.
- Fiscal issuing (NF-e) through the assistant: proposed out until the user decides (see slice 3).

## Open questions

1. **Q-1. Who the assistant acts as.**
   - (a) **As the member himself** (he logs in through the assistant, OAuth-like, with his own permissions, revoked when his membership goes). Simple to understand ("it can do what I can"), P-2 by construction; the audit shows the member, with a mark.
   - (b) **A dedicated integration key** with its own permissions (exists today, for programs). Narrower permissions are possible, but a key has no person behind it, the audit shows the key and not who used it, and anyone with the key's secret acts as it.
   - (c) **The member, narrowed**: (a), with the member choosing a subset of his permissions when connecting (e.g., only reads).
   - **Recommendation: (c)**, with "only reads" the default; (a) if the user wants it simpler. Not (b): keys are for programs with no person behind them.
2. **Q-2. Confirmation before writes.** (a) every write; (b) only removals, disregards, closings/reopenings, and batches over N items; (c) none, relying on the assistant asking in the chat. Every write here is reversible through a usecase except what a removal hides. **Recommendation: (b)**, with the system showing a summary of what will change and the member confirming; single creations and edits go straight, as on the screens.
3. **Q-3. Past punches from the notebook.** Confirm: (i) they are manager adjustments (`Add`) with a reason; (ii) the reason text, proposed "Lançado do caderno de ponto" (the member may type another); (iii) a punch at the same minute for the same employee is skipped as a duplicate (a new rule; only for the assistant, or for the screen too?). **Recommendation:** yes to the three, with (iii) for both, since a double punch at the same minute is never real.
4. **Q-4. Closed months.** (a) the assistant never reopens: it reports `month_closed` and the member reopens on the screen; (b) it may reopen with a reason after the member's confirmation. **Recommendation: (a)**: a closed month was signed by the employee on paper, and reopening it should stay a human act.
5. **Q-5. Personal data and the LGPD.** What the assistant reads goes to the AI provider (Anthropic, for Claude), outside the system. (a) the owner enables the assistant for the company, with a notice that the data is shared with the member's AI provider, and members can't connect before; (b) any member connects without the owner. Also: which data may be read: (i) all the member can see on screens, or (ii) the same without CPFs, phones, and payment accounts. **Recommendation: (a) and (i)**: the screens' rules already protect values by permission, and the owner decides once, as controller. The privacy notice to employees should mention it (for the accountant or lawyer to confirm; doesn't block).
6. **Q-6. Marking "via assistente" in the audit.** (a) the records show the member as actor plus a mark "via assistente" (and which connection); (b) a new actor kind for the assistant. **Recommendation: (a)**: the person is responsible, and the mark tells what came from the assistant. The adjustments' "Ajustado por" on the sheet shows the member's name only (or "{nome} (via assistente)"? the user decides).
7. **Q-7. Which reads in slice 1.** (a) every module's reads the member has; (b) a chosen set (e.g., stock, contracts, payables, time clock). **Recommendation: (a)**: reads go through permissions anyway, and the user's example ("como está o andamento") crosses modules.
8. **Q-8. Limits.** A batch size and a rate per member for the assistant's writes. **Recommendation:** at most 100 items per batch and a write budget per member per hour, values to be proposed by the architect from the server's capacity; reads follow the API's pagination. No numbers are decided.
9. **Q-9. Document photos.** (a) the assistant reads the photos on the member's side and fills the fields; the system stores nothing; (b) the system also stores the photos with the employee's record (needs file storage, #33, a retention rule, and more LGPD care: an RG or CTPS image is personal data). **Recommendation: (a)** in slice 2; (b) as its own backlog item if the user wants the documents kept.
10. **Q-10. Slice 3's modules.** Which modules get writes after `staff`, in order (proposed: `inventory` and `weighing` corrections, `finance` contracts and payables, `tasks`), and whether fiscal issuing is ever allowed. **Recommendation:** decide after slice 2 is in use.

## Notes for the docs, once decided

- `backend/docs/authorization.md`: the assistant as a way of acting (Q-1) and what it may never do (P-3).
- `crates/auth/docs/`: the connection, its revocation, and its permissions (a new topic file, if (a) or (c)).
- `crates/audit/CLAUDE.md`: the mark on `RequestRecord` and `ChangeRecord` (Q-6), additive only, as `docs/production-data.md` requires (existing records keep no mark).
- `crates/staff/docs/time-clock.md`: the notebook's reason and the duplicate rule (Q-3), the assistant not reopening (Q-4).
