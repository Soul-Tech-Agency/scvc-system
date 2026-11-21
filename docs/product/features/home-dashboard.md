# Home dashboard

**Status:** specified (open questions below) · **Modules:** `inventory`, `finance`, `weighing` (one summary read each); `party` (the member's own permissions, Q8); a home for the saved dashboards (Q20); frontend · **Company kinds:** `Farm` (stock, finance), `GrainMerchant` (stock, finance, scale tickets)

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
- **US-11** As an owner, I want my members to start from a dashboard I prepared for the company, and each to adjust their own, so that nobody starts from an empty screen (holds under Q13's recommendation).

## Acceptance criteria

Texts in quotes are what the user reads; they are provisional until the user approves them (Q12). "Today" is the current date in Brasília time (`America/Sao_Paulo`), from 00:00 to 24:00, never UTC ([backend, Conventions](../../../backend/CLAUDE.md#conventions)).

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

- **AC-8** Given tickets weighed today, then the metrics are: the number of tickets, split into "Entradas" and "Saídas", and the total net weight of each direction (unit: Q4; per product: Q3).
- **AC-9** Given a pesagem avulsa (`third_party`) weighed today, then it is counted apart as "Avulsas" and not in the weights of AC-8, since it never moves the stock (provisional, Q3).
- **AC-10** Given tickets that need a person (`stock_status` `AwaitingLinks` or `Rejected`), then the metric "Precisam de atenção" counts them, with a link to the ticket list filtered by those statuses; whether it counts only today's tickets or all of them is Q5.
- **AC-11** Given a retroactive ticket imported today with a `second_weighing_at` of an earlier day, then it doesn't count as today's.
- **AC-12** Given no ticket weighed today, then a card of today's tickets shows "Nenhum ticket pesado hoje.", and a number card shows 0.
- **AC-13** Given at 00:00 in Brasília, then the next load counts the new day; a ticket weighed at 22:30 in Brasília (01:30 UTC of the next day) counts in the day it was weighed in Brasília.

### Metrics of Financeiro (US-4)

Rules in [finance, Installment](../../../backend/crates/finance/CLAUDE.md#installment) (overdue: not settled and `due_on` before today) and [Account](../../../backend/crates/finance/CLAUDE.md#account) (balance computed, never stored).

- **AC-14** Given installments not settled, then the metrics are, for "A pagar" and "A receber" each, "Vencidas" (`due_on` before today) and "Vencem hoje" (`due_on` today), each with the number of installments and their total; the amount is what each installment still owes (`amount - settled`) (provisional, Q6).
- **AC-15** Given the company's accounts not removed, then the metrics are the total balance of the accounts and each account's balance (provisional, Q6); a negative balance shows with its sign.
- **AC-16** Given a member who holds only one of the finance permissions (Q1), then only the metrics of that permission are available.
- **AC-17** Given nothing overdue and nothing due today, then a card of titles shows "Nada vencido nem vencendo hoje."; given no account, a card of accounts shows "Nenhuma conta cadastrada." with the link "Cadastrar conta" (only with `account:create`).
- **AC-18** Given a title removed, or an installment fully settled, then it never counts.

### Metrics of Estoque (US-5)

Rules in [inventory, StockBalance](../../../backend/crates/inventory/CLAUDE.md#stockbalance), [Stock and owners](../../../backend/crates/inventory/CLAUDE.md#stock-and-owners), [Quantities](../../../backend/crates/inventory/CLAUDE.md#quantities).

- **AC-19** Given balances of `Grain` products, then the metrics are, per product, the total quantity in the company, split into "Próprio" (`owner_id` `None`) and "De terceiros" (every partner), all harvests and sem safra together (content and unit: Q2, Q4).
- **AC-20** Given a product whose balances are all zero, or a removed product, then it doesn't appear in lists and charts (provisional; the same choice as the open board question 21 on `GET /stock-balances`); a card over that one product: Q17.
- **AC-21** Given no grain in stock, then a card of stock shows "Nenhum grão em estoque."
- **AC-22** Given products outside `Grain` (inputs), then which metrics exist for them is Q2; none until decided.

### Company, links, refresh (US-6, US-7)

- **AC-23** Given a user of exactly one company, then after login they land on its dashboard; given several, the company is chosen as Q7 decides; given none, the screen asks them to create a company ("Você ainda não faz parte de nenhuma empresa." with "Cadastrar empresa"); the onboarding itself is out of scope.
- **AC-24** Given a user switches the active company, then the dashboard of the new company is loaded (each company has its own layout, Q13), with the metrics of its kind and the member's permissions there, and no number of the previous company stays on screen, not even while loading.
- **AC-25** Given a card over one metric, then the card links to that metric's full screen already filtered (e.g., "Vencidas" a receber → titles with `kind=receivable&status=overdue`); a formula card has no link; a link to a screen not built yet is hidden until it exists.
- **AC-26** Given the dashboard is open, then it shows "Atualizado às HH:MM" (Brasília) and a button "Atualizar"; whether it also refreshes by itself is Q9.
- **AC-27** The dashboard shows totals only: no producer, customer, or supplier names, no plates, no documents (provisional, Q10). The accounts' and products' names are the company's, not personal data.

### Customizing (US-8, US-9, US-11)

- **AC-28** Given a user with at least one source, when they press "Editar painel", then they can add a card ("Adicionar card"), remove it, move it, and resize it on the grid, and "Salvar" or "Cancelar"; after "Salvar" the layout is the same on any computer they log in from (stored in the backend, Q20); after "Cancelar" nothing changes.
- **AC-29** Given "Adicionar card", then the user picks the card type (Q14), then the metric(s) from a catalog that lists only the metrics of the sources they can see in the active company (AC-2 to AC-4), grouped by "Balança hoje", "Financeiro", and "Estoque"; a metric per product or per account is picked with the product or account (e.g., "Estoque total de Milho").
- **AC-30** Given a card, then the user can give it a title (up to 60 characters; default: the metric's name) and, for quantities, see the metric's unit (Q4).
- **AC-31** Given a chart card, then it shows only data of a single moment (now, or today), e.g., stock per product, own versus third parties, inbound versus outbound per product today; charts over time are Q14.
- **AC-32** Given the user has never edited the dashboard, then they see the default (Q13); given "Restaurar padrão", after a confirmation ("Seu painel volta ao padrão. Continuar?"), their layout is replaced by the default.
- **AC-33** Given the company default exists (under Q13 (c)), when its editor (Q19) changes it, then members who never edited theirs see the new default; members who edited theirs keep their own.
- **AC-34** Given two tabs editing the same dashboard, when both save, then the second save is refused with "Seu painel foi alterado em outra janela. Recarregue para ver a versão atual." and nothing is lost silently.
- **AC-35** Given a member removed from the company, then their dashboard of that company is deleted with the membership; a user's purge deletes all of theirs; a company's purge deletes the company's (and it goes in its data export only if Q20 says so).
- **AC-36** Saving a dashboard records one `ActionPerformed` (audit), with the layout before and after; it holds no personal data (metric ids, constants, titles typed by the user).

### Formula cards (US-10)

- **AC-37** Given "Adicionar card" with type "Fórmula", then the user writes an expression with metrics from their catalog, numeric constants typed with a decimal comma ("2,5"), the operators `+`, `−`, `×`, `÷`, and parentheses (provisional, Q15), and gives the card a title and a format (Q15).
- **AC-38** Given the expression "Estoque total de Milho (sacas) × 2,5" and 1.200,0 sacas of corn, then the card shows 3.000,0 with the chosen format; the metric enters the formula in the unit shown next to its name in the editor (Q15).
- **AC-39** Given a formula that is not valid (unbalanced parentheses, an operator without an operand, a constant that isn't a number), then "Salvar" is blocked and the editor shows "Fórmula inválida: {onde}".
- **AC-40** Given a division by zero at load time, then the card shows "—" with the hint "Divisão por zero"; given an input that failed to load, the card shows "Não foi possível calcular." and "Tentar de novo".
- **AC-41** Given a formula card one of whose inputs comes from a source the member no longer sees (permission lost, or a company of another kind), then the card behaves as Q16 decides; its value is never computed with that input missing or zeroed, and the missing input's value never reaches the browser.
- **AC-42** Computation uses exact decimals (no floating point, as the backend's money rules), and rounds half up only for display, to the decimals of the format (Q15).

### Reads (for `backend-dev`, after the questions)

- **AC-43** Each source's metrics come from one summary read of its own module, behind that module's permissions and `COMPANY_KINDS`, so a source a member can't see answers 403 (or 404 for the scale in a farm) and the frontend never computes totals by paging through lists (see Gaps). Formulas are computed over those summaries, in the browser, from values the member may already read.
- **AC-44** The summary reads change no data, so they record no `ActionPerformed`; each request is still recorded by the audit as any `GET` ([audit](../../../backend/crates/audit/CLAUDE.md)).
- **AC-45** Integration keys: as Q11 decides; dashboards are only for people (a key has no layout).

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

## Proposed slices

The user chooses the split (Q18). Recommended:

1. **A, fixed dashboard:** the screen with a default layout nobody can edit yet, the permission and kind rules (AC-1 to AC-7, AC-23 to AC-27), the member's own permissions (Q8), and the three sources' metrics with their summary reads (AC-8 to AC-22). It answers "como está o dia" for everyone at once.
2. **B, customizing:** edit the grid, number and list cards from the catalog, restore the default, the company default (AC-28 to AC-36), with the storage (Q20).
3. **C, charts:** the chart types of Q14 (AC-31).
4. **D, formula cards:** AC-37 to AC-42.

Each slice is usable alone; A can even ship one source at a time (scale first: the grain merchant's busiest daily screen).

## Out of scope

- Data other than stock, finance, and today's tickets: contracts, fixations, the lousa, purchases and sales pending pricing, notes (NF-e), certificate warnings; the position per harvest is backlog #21.
- History and comparisons (yesterday, last harvest) and periods other than today, unless Q14 brings charts over time.
- Sharing a dashboard between users other than through the company default; several dashboards per user.
- Formulas over other formulas, functions (`SOMA`, `SE`...), and formulas that reference a card on another user's dashboard.
- Lists of names (largest debtors, producers with most stock), unless Q10 changes.
- Notifications or alerts from the dashboard (e.g., "avisar quando a fórmula passar de X").
- The company picker and company creation themselves (only their entry points).

## Open questions

1. **Which permission gives each source?**
   - (a) One permission per source: Balança hoje `ticket:read`; Financeiro `title:read` or `account:read`, each metric by its own (titles by `title:read`, balances by `account:read`); Estoque `stock_balance:read`. No new permission.
   - (b) A new permission per source (`dashboard_stock:read`, ...). More control, but more to grant, and a member could see totals of data they can't open.
   - (c) One `dashboard:read` for everything. Simple, but leaks the money to a scale clerk.
   - **Recommended: (a)**: it reuses what members already have, matches "by permission" literally, and every number links to a screen the member can open.
2. **Which stock metrics?**
   - (a) Grain only: per product, total, own, and producers' (third parties), all harvests together.
   - (b) (a) plus inputs (fuel, fertilizer...) with quantity and value at average cost.
   - (c) (a) split per harvest.
   - **Recommended: (a)** first: it is the grain merchant's daily question ("quanto tenho no armazém e quanto é meu"); inputs matter more to a farm and can come next (b); per harvest belongs to #21.
3. **Which scale metrics?**
   - (a) Count of tickets, inbound and outbound, total net weight per direction, avulsas apart and out of the weights, and "Precisam de atenção".
   - (b) (a) plus totals per product (milho, soja...), by the product linked to the ticket's product alias (one not yet linked goes in "Sem produto vinculado").
   - (c) (a) with the final weight (after discounts) instead of the net weight.
   - **Recommended: (b)** with the net weight: per product is what the yard asks ("quanto de soja entrou hoje"), and the net weight is what moves the stock ([weighing, Stock](../../../backend/crates/weighing/CLAUDE.md#stock)); the final weight can be a second metric later.
4. **Unit of grain quantities on the dashboard?**
   - (a) Sacas of 60 kg, one decimal.
   - (b) Kilograms.
   - (c) Tons, one decimal.
   - (d) Sacas with kg under it.
   - **Recommended: (a)** for stock and (c) for the scale: stock is talked about in sacas (the lousa is per saca), the yard in tons; the API keeps grams and kilograms ([inventory, Quantities](../../../backend/crates/inventory/CLAUDE.md#quantities)), conversion is display only. With customization, the unit could also be a choice per card, later.
5. **"Precisam de atenção": today's tickets or all?**
   - (a) All tickets not removed in `AwaitingLinks` or `Rejected`, of any day.
   - (b) Only today's.
   - **Recommended: (a)**: a ticket stuck since yesterday still keeps grain out of the stock, and the alert job chases it every 24 hours ([weighing, Alerts](../../../backend/crates/weighing/CLAUDE.md#alerts)); only today's would hide it.
6. **Which finance metrics?**
   - (a) Payables and receivables: overdue and due today (count and what is still owed); accounts: total balance and each account.
   - (b) (a) plus due in the next 7 days.
   - (c) (a) without per-account balances.
   - **Recommended: (b)**: "próximos 7 dias" lets the owner plan the week's cash with the same `due_on` rule; per-account balances stay because companies split bank and caixa.
7. **Which company opens after login for a member of several?**
   - (a) The last company used on that browser; the first time, the company picker.
   - (b) Always the picker.
   - (c) A default company the user marks (a new field in `party`).
   - **Recommended: (a)**: no backend change and one click less every day.
8. **How does the frontend learn the member's own permissions?** (blocks slice A)
   - (a) A new read of the logged-in user's membership in the active company (role and permissions), without needing `member:read`.
   - (b) The frontend calls each source's read and hides it on 403.
   - **Recommended: (a)**: the whole frontend needs it (menus, buttons, the metric catalog), not only the dashboard; (b) flashes cards, writes a 403 audit record on every load, and can't tell "no permission" from "not this kind". The member already knows their own permissions, so nothing new is revealed.
9. **Refresh?**
   - (a) Only on load and with "Atualizar".
   - (b) (a) plus every 5 minutes while the tab is visible.
   - (c) (a) plus every minute for the scale only.
   - **Recommended: (b)**: the yard changes during the day and the screen stays open at the scale office; every request is kept in the audit forever for now (#4), so a 1-minute poll per open screen would fill it fast.
10. **Names on the dashboard (LGPD)?**
   - (a) Totals only, never names, plates, or documents; names are on the full screens, behind their permissions.
   - (b) Short lists (e.g., the 5 largest overdue receivables with the partner's name).
   - **Recommended: (a)**: the home screen is the one most often left open on a shared office computer; (b) can come later as a link to the filtered list.
11. **Integration keys and the summary reads?**
   - (a) Same rules as any read: a key holding the source's permission can call the summary; dashboards are for people only.
   - (b) Summaries for users only (`Forbidden` for keys), as ticket `update` does.
   - **Recommended: (a)**: the summaries reveal nothing the key can't already read through the lists, and a special case costs code and tests.
12. **Screen texts.** Approve or rewrite the pt-BR texts in quotes in the acceptance criteria (titles, metric names, empty states, errors, edit buttons, formula messages). **Recommended:** approve; `ux-ui-designer` may shorten them for the layout and send changes back for approval.
13. **Whose dashboard is it?**
   - (a) Per user, per company: each user builds their own; everyone starts from a fixed system default.
   - (b) Per company: one dashboard for all members, each seeing only the cards their permissions allow.
   - (c) Both: a company default, which members start from and adjust into their own copy, with "Restaurar padrão".
   - **Recommended: (c)**: the owner prepares the screen once for the yard and the office (US-11), and each person still adjusts it; (a) leaves every new member with the system default; (b) makes one member's change move everyone's screen.
14. **Card and chart types in the first customizable slices?**
   - (a) Number card (one metric, with its unit), list card (e.g., stock per product), bar chart, and pie/donut chart, all on current or today's data.
   - (b) (a) plus line/area charts over time (e.g., stock in the last 30 days, tickets per day of the week).
   - (c) Number and list cards only, charts later.
   - **Recommended: (a)**: bar (per product, inbound versus outbound) and donut (own versus third parties, payables versus receivables) answer the user's "vários tipos de gráfico" with today's data; (b) needs history the sources don't summarize yet (new reads over movements, tickets, and settlements per day, and a period chooser) and goes beyond the decided "today", so it deserves its own decision later.
15. **What may a formula hold, in which unit, how rounded?**
   - (a) Metrics of the user's catalog, numeric constants, `+ − × ÷` and parentheses; each metric enters in the unit shown in the editor (sacas, t, R$, count); the result has a format the user picks (número, R$, sacas, kg, t, %) and 0 to 2 decimals; no unit checking (the user is responsible for "sacas × R$").
   - (b) (a) with unit checking (refuse adding R$ to sacas, compute "sacas × R$/saca = R$").
   - (c) (a) plus functions (`SOMA`, `MÉDIA`, `SE`) and references to other formula cards.
   - **Recommended: (a)**: it covers "sacas de milho × 2,5" and similar estimates, works like a calculator people already know, and keeps one rule of rounding (half up, at display only, exact decimals); (b) is a much bigger rule set for little gain; (c) can come later without changing saved formulas.
16. **A formula card when the member loses access to one of its inputs?**
   - (a) The card stays, without a value, with "Você não tem mais acesso a um dos dados desta fórmula." and its formula editable (the inaccessible metric shown as "Dado sem acesso").
   - (b) The card disappears, like any card over a source the member can't see (AC-3), and comes back if the permission returns.
   - (c) The card is computed without that input (as 0).
   - **Recommended: (a)**: the user understands why the number is gone and can fix the formula; (b) makes a card vanish with no explanation and the user may rebuild it; (c) shows a wrong number, which is worse than none, and is never acceptable for money. In every option the value of the missing input never reaches the browser (AC-41).
17. **A simple card whose metric no longer exists** (a removed product, a removed account, or a permission lost)?
   - (a) Lost permission: hidden (AC-3). Removed product or account: the card shows "Este dado não existe mais." with "Remover card".
   - (b) Hidden in every case.
   - **Recommended: (a)**: hiding follows the decided "a member without the permission doesn't see it"; for a removed record, the user is told and cleans up.
18. **How to split the work?**
   - (a) Fixed dashboard first (slice A), then customizing (B), charts (C), formulas (D), as in Proposed slices.
   - (b) Customizing from the start: the grid and number cards in the first slice, with the default as its seed; charts and formulas next.
   - (c) Everything in one delivery.
   - **Recommended: (a)**: A delivers the decided home screen soonest, its summary reads are the base every later card needs, and the customization questions (13 to 17, 19, 20) can be decided while A is built; (b) delays the first usable screen by the editor and the storage; (c) is the largest risk.
19. **Who edits the company default** (under Q13 (c))?
   - (a) Owners only.
   - (b) Owners and members with a new permission `dashboard_default:update`.
   - **Recommended: (a)**: it is a company-wide setting, rarely changed, and needs no new permission; (b) can be added later. A member editing the default still only places metrics they can see, and each member sees only what their own permissions allow.
20. **Is a saved dashboard part of the company's data export (#14), and where does it live?**
   - (a) Yes, in the export (the company's default and each member's layout, without personal data), kept by a new small module (`dashboard`, kinds `Farm` and `GrainMerchant`), its storage designed by the backend.
   - (b) Not exported (a screen preference, not business data), kept in the same new module.
   - **Recommended: (b)**: layouts are preferences with no value outside the system and no personal data; the export stays business data. The place (a new module, rather than `party`, whose scope is the organization) is a technical choice for the architect; the PO only states the need.
