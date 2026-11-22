# Home dashboard

**Status:** decided (2026-11-22; Q1–Q20 with the recommended options) · **Modules:** `inventory`, `finance`, `weighing` (one summary read each); `party` (the member's own permissions, Q8); a home for the saved dashboards (Q20); frontend · **Company kinds:** `Farm` (stock, finance), `GrainMerchant` (stock, finance, scale tickets)

Rules: [backend, Authorization](../../../backend/CLAUDE.md#authorization), [backend, Company kinds](../../../backend/CLAUDE.md#company-kinds), [backend, Conventions](../../../backend/CLAUDE.md#conventions) (Brasília dates), [inventory, StockBalance](../../../backend/crates/inventory/CLAUDE.md#stockbalance), [inventory, permissions](../../../backend/crates/inventory/CLAUDE.md#this-modules-permissions), [finance, Account](../../../backend/crates/finance/CLAUDE.md#account), [finance, Installment](../../../backend/crates/finance/CLAUDE.md#installment), [finance, permissions](../../../backend/crates/finance/CLAUDE.md#this-modules-permissions), [weighing, Stock](../../../backend/crates/weighing/CLAUDE.md#stock), [weighing, permissions](../../../backend/crates/weighing/CLAUDE.md#this-modules-permissions), [party, Member](../../../backend/crates/party/CLAUDE.md#member), [app, middleware](../../../backend/app/CLAUDE.md) (active company, `X-Company-Id`).

## Problem

After login the owner of a grain merchant or farm wants, in one look, the state of the business today: how much grain is in the warehouse, what has to be paid or received (and what is late), and what went over the scale today. Today each answer is a separate screen and a list of many pages. Members see only what their permissions allow, so a scale clerk shouldn't see the bank balances, and the office clerk may not need the scale. Each person also looks at different numbers, and some want a number the system doesn't have, computed from the ones it has (e.g., "sacas de milho em estoque × 2,5").

User decisions (2026-11-21):
- The home screen after login is a dashboard with three sources of data: stock, finance, and today's scale tickets.
- Each source appears only to a member with the permission for it.
- The dashboard is customizable: the user builds it on a grid, choosing which information appears, with cards and several kinds of charts, and can add cards that compute a value from the information shown (a formula such as "total de sacas de milho × 2,5"). The data available stays stock, finance, and today's scale tickets, limited by the member's permissions.

## User stories

- **US-1** As an owner, I want a home screen with stock, finance, and today's scale tickets, so that I see the day's position without opening three screens.
- **US-2** As a restricted member, I want to see only what my permissions allow, so that I'm not shown data I can't access (and the company's money stays private).
- **US-3** As a scale operator or office clerk of a grain merchant, I want today's tickets in numbers (how many, inbound and outbound, how much weight, how many waiting for a fix), so that I know the day's flow and what to fix before evening.
- **US-4** As an owner or financial clerk, I want what is overdue and what falls due today, payables and receivables, and the balance of my accounts, so that I decide what to pay and whom to charge today.
- **US-5** As an owner or warehouse clerk, I want the grain in the warehouse per product, the company's own and the producers', so that I know how much I hold and how much of it is mine.
- **US-6** As a member of several companies, I want the dashboard of the company I'm working in, and to switch companies from it, so that I never mix two companies' numbers.
- **US-7** As a user, I want to go from a number to its full screen, so that I can act on it.
- **US-8** As a user, I want to add, remove, move, and resize cards on a grid, choosing each card's information from what I'm allowed to see, so that my home screen shows what matters to my job.
- **US-9** As a user, I want charts (e.g., stock per product, own versus third parties, inbound versus outbound today), so that I compare at a glance.
- **US-10** As an owner, I want a card whose value is a formula over the dashboard's numbers and constants (e.g., "sacas de milho em estoque × 2,5"), so that I see figures the system doesn't compute, such as a quick estimate of value or of a commitment.
- **US-11** As an owner, I want my members to start from a dashboard I prepared for the company, and each to adjust their own, so that nobody starts from an empty screen (Q13).

## Acceptance criteria

Texts in quotes are what the user reads, approved (Q12). "Today" is the current date in Brasília time (`America/Sao_Paulo`), from 00:00 to 24:00, never UTC ([backend, Conventions](../../../backend/CLAUDE.md#conventions)).

### Showing the dashboard (US-1, US-2)

- **AC-1** Given a logged-in user with an active company, when they open the home screen (after login, or with "Início" in the menu), then they see the title "Início", the company's name, and their dashboard: the cards they placed, or, before any change, the default dashboard (Q13).
- **AC-2** Given the company's owner, then every metric of every source that applies to the company's kind is available: an owner has every permission ([backend, Authorization](../../../backend/CLAUDE.md#authorization)).
- **AC-3** Given a `Restricted` member, then each source's metrics are available only when the member holds its permission (Q1); a card over a source they can't see is not shown at all (no locked card, no "sem permissão" placeholder; for formula cards, Q16), and its data is never requested.
- **AC-4** Given a `Farm`, then the scale's metrics never exist, even for the owner or a member holding `ticket:read`: `weighing` serves only `GrainMerchant`, and its routes answer 404 for a farm ([backend, Company kinds](../../../backend/CLAUDE.md#company-kinds)).
- **AC-5** Given a member who can see no source, then the screen shows "Você ainda não tem acesso a estoque, financeiro ou balança nesta empresa. Fale com o dono da empresa para liberar." and no card, and the "Editar painel" button is hidden.
- **AC-6** Given the server refuses a source's read (403, because the member's permissions changed after the screen loaded), then that source's cards disappear (formula cards: Q16) and the others stay; given any other failure, the affected cards show "Não foi possível carregar este dado." with the button "Tentar de novo", and the others stay.
- **AC-7** Given the cards load, then each source loads on its own: a slow or failing source never blocks the others.

### Metrics of Balança hoje (US-3), `GrainMerchant` only

Rules in [weighing, Stock](../../../backend/crates/weighing/CLAUDE.md#stock) and [Ticket](../../../backend/crates/weighing/CLAUDE.md#ticket). A ticket counts as today's when its `second_weighing_at` falls today in Brasília time; removed tickets never count.

- **AC-8** Given tickets weighed today, then the metrics are: the number of tickets, split into "Entradas" and "Saídas", and the total net weight of each direction (in tons, Q4), and the same per product (Q3).
- **AC-9** Given a pesagem avulsa (`third_party`) weighed today, then it is counted apart as "Avulsas" and not in the weights of AC-8, since it never moves the stock (Q3).
- **AC-10** Given tickets that need a person (`stock_status` `AwaitingLinks` or `Rejected`), then the metric "Precisam de atenção" counts them, with a link to the ticket list filtered by those statuses; it counts every such ticket not removed, of any day (Q5).
- **AC-11** Given a retroactive ticket imported today with a `second_weighing_at` of an earlier day, then it doesn't count as today's.
- **AC-12** Given no ticket weighed today, then a card of today's tickets shows "Nenhum ticket pesado hoje.", and a number card shows 0.
- **AC-13** Given at 00:00 in Brasília, then the next load counts the new day; a ticket weighed at 22:30 in Brasília (01:30 UTC of the next day) counts in the day it was weighed in Brasília.

### Metrics of Financeiro (US-4)

Rules in [finance, Installment](../../../backend/crates/finance/CLAUDE.md#installment) (overdue: not settled and `due_on` before today) and [Account](../../../backend/crates/finance/CLAUDE.md#account) (balance computed, never stored).

- **AC-14** Given installments not settled, then the metrics are, for "A pagar" and "A receber" each, "Vencidas" (`due_on` before today) and "Vencem hoje" (`due_on` today), each with the number of installments and their total; the amount is what each installment still owes (`amount - settled`); the same for "Próximos 7 dias" (`due_on` in the 7 days after today) (Q6).
- **AC-15** Given the company's accounts not removed, then the metrics are the total balance of the accounts and each account's balance (Q6); a negative balance shows with its sign.
- **AC-16** Given a member who holds only one of the finance permissions (Q1), then only the metrics of that permission are available.
- **AC-17** Given nothing overdue and nothing due today, then a card of titles shows "Nada vencido nem vencendo hoje."; given no account, a card of accounts shows "Nenhuma conta cadastrada." with the link "Cadastrar conta" (only with `account:create`).
- **AC-18** Given a title removed, or an installment fully settled, then it never counts.

### Metrics of Estoque (US-5)

Rules in [inventory, StockBalance](../../../backend/crates/inventory/CLAUDE.md#stockbalance), [Stock and owners](../../../backend/crates/inventory/CLAUDE.md#stock-and-owners), [Quantities](../../../backend/crates/inventory/CLAUDE.md#quantities).

- **AC-19** Given balances of `Grain` products, then the metrics are, per product, the total quantity in the company, split into "Próprio" (`owner_id` `None`) and "De terceiros" (every partner), all harvests and sem safra together, in sacas with one decimal (Q2, Q4). Since #32 (decided 2026-11-23, N10), these are net sums, so a negative grain balance lowers them, and a metric "Produtores devendo" shows the sum of the partners' negative balances per product ([negative-grain-balance](negative-grain-balance.md), AC-12).
- **AC-20** Given a product whose balances are all zero, or a removed product, then it doesn't appear in lists and charts (board question 21, decided 2026-11-22: the same default as `GET /stock-balances`); a card over that one product: Q17.
- **AC-21** Given no grain in stock, then a card of stock shows "Nenhum grão em estoque."
- **AC-22** Given products outside `Grain` (inputs), then they have no metric (Q2).

### Company, links, refresh (US-6, US-7)

- **AC-23** Given a user of exactly one company, then after login they land on its dashboard; given several, they land on the last company used on that browser, or the company picker the first time (Q7); given none, the screen asks them to create a company ("Você ainda não faz parte de nenhuma empresa." with "Cadastrar empresa"); the onboarding itself is out of scope.
- **AC-24** Given a user switches the active company, then the dashboard of the new company is loaded (each company has its own layout, Q13), with the metrics of its kind and the member's permissions there, and no number of the previous company stays on screen, not even while loading.
- **AC-25** Given a card over one metric, then the card links to that metric's full screen already filtered (e.g., "Vencidas" a receber → titles with `kind=receivable&status=overdue`); a formula card has no link; a link to a screen not built yet is hidden until it exists.
- **AC-26** Given the dashboard is open, then it shows "Atualizado às HH:MM" (Brasília) and a button "Atualizar"; it also refreshes by itself every 5 minutes while the tab is visible (Q9).
- **AC-27** The dashboard shows totals only: no producer, customer, or supplier names, no plates, no documents (Q10). The accounts' and products' names are the company's, not personal data.

### Customizing (US-8, US-9, US-11)

- **AC-28** Given a user with at least one source, when they press "Editar painel", then they can add a card ("Adicionar card"), remove it, move it, and resize it on the grid, and "Salvar" or "Cancelar"; after "Salvar" the layout is the same on any computer they log in from (stored in the backend, Q20); after "Cancelar" nothing changes.
- **AC-29** Given "Adicionar card", then the user picks the card type (Q14), then the metric(s) from a catalog that lists only the metrics of the sources they can see in the active company (AC-2 to AC-4), grouped by "Balança hoje", "Financeiro", and "Estoque"; a metric per product or per account is picked with the product or account (e.g., "Estoque total de Milho").
- **AC-30** Given a card, then the user can give it a title (up to 60 characters; default: the metric's name) and, for quantities, see the metric's unit (Q4).
- **AC-31** Given a chart card, then it shows only data of a single moment (now, or today), e.g., stock per product, own versus third parties, inbound versus outbound per product today; charts over time are out of scope (Q14).
- **AC-32** Given the user has never edited the dashboard, then they see the default (Q13); given "Restaurar padrão", after a confirmation ("Seu painel volta ao padrão. Continuar?"), their layout is replaced by the default.
- **AC-33** Given the company default exists (Q13), when its editor (Q19) changes it, then members who never edited theirs see the new default; members who edited theirs keep their own.
- **AC-34** Given two tabs editing the same dashboard, when both save, then the second save is refused with "Seu painel foi alterado em outra janela. Recarregue para ver a versão atual." and nothing is lost silently.
- **AC-35** Given a member removed from the company, then their dashboard of that company is deleted with the membership; a user's purge deletes all of theirs; a company's purge deletes the company's (dashboards are not in the company's data export, Q20).
- **AC-36** Saving a dashboard records one `ActionPerformed` (audit), with the layout before and after; it holds no personal data (metric ids, constants, titles typed by the user).

### Formula cards (US-10)

- **AC-37** Given "Adicionar card" with type "Fórmula", then the user writes an expression with metrics from their catalog, numeric constants typed with a decimal comma ("2,5"), the operators `+`, `−`, `×`, `÷`, and parentheses (Q15), and gives the card a title and a format (Q15).
- **AC-38** Given the expression "Estoque total de Milho (sacas) × 2,5" and 1.200,0 sacas of corn, then the card shows 3.000,0 with the chosen format; the metric enters the formula in the unit shown next to its name in the editor (Q15).
- **AC-39** Given a formula that is not valid (unbalanced parentheses, an operator without an operand, a constant that isn't a number), then "Salvar" is blocked and the editor shows "Fórmula inválida: {onde}".
- **AC-40** Given a division by zero at load time, then the card shows "—" with the hint "Divisão por zero"; given an input that failed to load, the card shows "Não foi possível calcular." and "Tentar de novo".
- **AC-41** Given a formula card one of whose inputs comes from a source the member no longer sees (permission lost, or a company of another kind), then the card stays without a value, with "Você não tem mais acesso a um dos dados desta fórmula." (Q16); its value is never computed with that input missing or zeroed, and the missing input's value never reaches the browser.
- **AC-42** Computation uses exact decimals (no floating point, as the backend's money rules), and rounds half up only for display, to the decimals of the format (Q15).

### Reads (for `backend-dev`)

- **AC-43** Each source's metrics come from one summary read of its own module, behind that module's permissions and `COMPANY_KINDS`, so a source a member can't see answers 403 (or 404 for the scale in a farm) and the frontend never computes totals by paging through lists (see Gaps). Formulas are computed over those summaries, in the browser, from values the member may already read.
- **AC-44** The summary reads change no data, so they record no `ActionPerformed`; each request is still recorded by the audit as any `GET` ([audit](../../../backend/crates/audit/CLAUDE.md)).
- **AC-45** Integration keys: a key holding a source's permission can call that source's summary (Q11); dashboards are only for people (a key has no layout).

## Gaps against what the APIs expose

From the wave 2 contract (`docs/architecture/wave-2-contract.md`, sections 4 and 6) and wave 1 (`docs/architecture/wave-1-contract.md`, routes). Lists are paginated (`per_page` at most 100).

| Need | What exists | Enough? |
|---|---|---|
| Balança hoje | `GET /tickets?from=&to=` (on `second_weighing_at`, date-times with offset), with `direction`, `third_party`, `stock_status`; `meta.total` gives a count per filter | counts yes, one call per counter (about 5 calls); **net weight totals and totals per product no**: they need a sum over every ticket of the day. Gap: a summary read in `weighing` |
| Financeiro | `GET /titles?status=overdue&kind=` and `due_from`/`due_to`; installments with `settled` and `overdue` inside each title; `GET /accounts` with `balance` | counts of titles yes, but a title can have installments overdue and not; **totals no** without paging every title. Accounts yes (one page). Gap: a summary read in `finance` (titles) |
| Estoque | `GET /stock-balances` with `category`, per (product, owner, harvest), paginated | **no**: one row per producer and harvest, hundreds of rows in a grain merchant. Gap: a summary read in `inventory` (per product, own versus third parties) |
| Which sources to offer | `GET /companies` gives `owner: bool` and the kind; a `Restricted` member's own permissions are **not exposed** (member `get`/`list` needs `member:read`; `Membership` is internal to `app`) | **no**. Gap: Q8 |
| Saved dashboards | nothing | **no**: a place to keep each user's (and the company's default) layout per company, with a version for AC-34. Gap: Q20 |

A single cross-module `GET /dashboard` in `app` would put business logic in the wiring and needs three ports; one summary per module fits the boundary rules and the permission per source. The API design is the backend's.

## Slices

Decided (Q18):

1. **A, fixed dashboard:** the screen with a default layout nobody can edit yet, the permission and kind rules (AC-1 to AC-7, AC-23 to AC-27), the member's own permissions (Q8), and the three sources' metrics with their summary reads (AC-8 to AC-22). It answers "como está o dia" for everyone at once.
2. **B, customizing:** edit the grid, number and list cards from the catalog, restore the default, the company default (AC-28 to AC-36), with the storage (Q20).
3. **C, charts:** the chart types of Q14 (AC-31).
4. **D, formula cards:** AC-37 to AC-42.

Each slice is usable alone; A can even ship one source at a time (scale first: the grain merchant's busiest daily screen).

## Out of scope

- Data other than stock, finance, and today's tickets: contracts, fixations, the lousa, purchases and sales pending pricing, notes (NF-e), certificate warnings; the position per harvest is backlog #21.
- History and comparisons (yesterday, last harvest) and periods other than today (Q14).
- Sharing a dashboard between users other than through the company default; several dashboards per user.
- Formulas over other formulas, functions (`SOMA`, `SE`...), and formulas that reference a card on another user's dashboard.
- Lists of names (largest debtors, producers with most stock) (Q10).
- Notifications or alerts from the dashboard (e.g., "avisar quando a fórmula passar de X").
- The company picker and company creation themselves (only their entry points).

## Decisions

All decided by the user on 2026-11-22 with the recommended options. The numbering is kept, so the "Qn" references above point here.

1. **Permission per source:** one existing permission per source, no new permission: Balança hoje `ticket:read`; Financeiro by metric, titles by `title:read` and account balances by `account:read`; Estoque `stock_balance:read`.
2. **Stock metrics:** `Grain` only: per product, the total, the company's own, and the producers' (third parties), all harvests and sem safra together. Inputs (rejected (b)) and per harvest (rejected (c), backlog #21) are out.
3. **Scale metrics:** count of tickets, inbound and outbound, total net weight per direction, and per product (by the `inventory` product linked to the ticket's product alias; a ticket whose alias isn't linked counts in "Sem produto vinculado"); avulsas (`third_party`) counted apart and out of the weights; "Precisam de atenção". Net weight, not final weight (rejected (c)).
4. **Units:** stock in sacas of 60 kg with one decimal; the scale in tons with one decimal. The API keeps grams; conversion is display only.
5. **"Precisam de atenção":** every ticket not removed in `AwaitingLinks` or `Rejected`, of any day.
6. **Finance metrics:** for payables and receivables each: overdue, due today, and due in the next 7 days (the 7 days after today), each with the count of installments and what they still owe (`amount - settled`); accounts: the total balance and each account's balance.
7. **Company after login** for a member of several: the last company used on that browser; the first time, the company picker. No backend change.
8. **The member's own permissions:** a new read of the logged-in user's membership in the active company (role and permissions), which needs no `member:read`. Needed by the whole frontend. Written as a need in [party, The member's own membership](../../../backend/crates/party/CLAUDE.md#the-members-own-membership).
9. **Refresh:** on load, with "Atualizar", and every 5 minutes while the tab is visible.
10. **Names (LGPD):** totals only, never names, plates, or documents.
11. **Integration keys:** same rules as any read: a key holding the source's permission can call the summary; dashboards (layouts) are for people only.
12. **Screen texts:** the texts in quotes are approved; `ux-ui-designer` may shorten them for the layout and sends any change back for approval.
13. **Whose dashboard:** both: a company default, which each member starts from and adjusts into their own copy, with "Restaurar padrão".
14. **Card types:** number card, list card, bar chart, and pie/donut chart, all on current or today's data. Charts over time (rejected (b)) need their own decision later.
15. **Formulas:** metrics of the user's catalog, numeric constants, `+ − × ÷`, and parentheses; each metric enters in the unit shown in the editor; the result has a format the user picks (número, R$, sacas, kg, t, %) and 0 to 2 decimals; no unit checking; exact decimals, rounded half up only for display.
16. **Formula card that lost an input:** the card stays, without a value, with "Você não tem mais acesso a um dos dados desta fórmula." and its formula editable (the inaccessible metric shown as "Dado sem acesso"); the missing input's value never reaches the browser.
17. **Simple card whose metric no longer exists:** lost permission: hidden (AC-3); removed product or account: "Este dado não existe mais." with "Remover card".
18. **Split:** slice A (fixed dashboard), then B (customizing), C (charts), D (formulas), as in Slices.
19. **Who edits the company default:** owners only.
20. **Storage and export:** a saved dashboard is a screen preference, **not** part of the company's data export; it is kept by a new small module (`dashboard`, kinds `Farm` and `GrainMerchant`). Its design is a need for the Architect (see Needs for other roles).

## Needs for other roles

- **Architect:** a new module `dashboard` (Q20): each user's layout per company and the company default, with a version for AC-34, deleted with the membership, the user's purge, and the company's purge (AC-35), not exported. Its place and storage are the Architect's and the backend's choice.
- **`party` / `auth`:** the read of the member's own membership (Q8), written in [party, The member's own membership](../../../backend/crates/party/CLAUDE.md#the-members-own-membership).
- **Summary reads** (AC-43), written in each module's doc: [weighing, Ticket usecases](../../../backend/crates/weighing/CLAUDE.md#ticket-1) (`summary`), [finance, Title usecases](../../../backend/crates/finance/CLAUDE.md#title-1) (`summary`), [inventory, StockBalance usecases](../../../backend/crates/inventory/CLAUDE.md#stockbalance-1) (`summary`).
