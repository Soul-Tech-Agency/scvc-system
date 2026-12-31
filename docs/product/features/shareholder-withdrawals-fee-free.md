# Sócio withdrawals fee-free

**Status:** **ready**: the rule decided by the user on 2026-12-01 18:20 ([decisions](../../delivery/decisions.md), entry "contracts 045 and 036, partner withdrawals", Q-16) Q-1 to Q-6 answered on 2026-12-02, and the screen texts and Q-26 to Q-28 on 2026-12-02 16:02 (Decisions below) · **Backlog:** #123 · **Track:** Full (money: receivables; a migration adding a Settings column) · **Modules:** `finance` (withdrawals, settings, export, audit), `mcp` (the assistant's previews), frontend (withdrawal screens, settings) · **Company kinds:** those that have withdrawals today ([company kinds](../../../backend/crates/finance/docs/company-kinds.md)); no change

The rules live in [finance, Withdrawal](../../../backend/crates/finance/docs/purchases-sales-withdrawals.md) (Sócios) and [Settings](../../../backend/crates/finance/docs/board-price-and-settings.md#settings); this spec holds the stories, the acceptance criteria and the decisions.

> **Changed by the user on 2026-12-29: no switch.** A shareholder's withdrawal has no fee by default. One withdrawal may have a fee set and taken out by who has `withdrawal:update`, with the history (AC-6, AC-13). The switch left the Settings screen; its column stays and decides nothing; old withdrawals are unchanged; who isn't a shareholder pays as before. This replaces AC-0, AC-11, Q-6 and "the switch on" in every other criterion.

## Problem

Company policy (user, 2026-12-01 18:20): the company's sócios don't pay to take their own grain out of the warehouse. The system does the opposite: every exit from a producer's balance, a sócio's included, becomes a `Withdrawal` with the Settings drying and cleaning fee and a receivable from him ([stock and pricing, step 4](../../../backend/crates/finance/docs/stock-and-pricing.md); [shareholder contracts](shareholder-contracts.md), decision 6a and AC-8). Today the office removes it by hand, one withdrawal at a time (`PATCH /withdrawals/{id}` with fee 0, or cancel). The receivables are wrong until someone does, and they inflate the receivables lists and the category report.

## Who

- The finance clerk, who today zeroes each sócio withdrawal by hand.
- The owner, who sets the policy and reads the receivables.
- The sócios (e.g. Magno, Magno Filho, Clovis), who must not see a debt they don't owe.

## Terms

- **Sócio (partner):** a partner of the company listed in Settings `shareholder_ids` ([board price and settings](../../../backend/crates/finance/docs/board-price-and-settings.md#settings)), the list that already makes his grain count as the house's in the receiving capacity and the harvest position. Nothing else makes a partner a sócio: a partner contract (ADR 0019) is open only to these sócios already.
- **The fee:** the only fee a withdrawal carries, the drying and cleaning fee per saca (`drying_cleaning_fee_per_sack`). There is no storage fee in the system (backlog #24, not charged for now), and a producer's inbound ticket creates no fee; cleaning and drying are billed at receipt only to a service contract's client, through statements (#84), which this feature doesn't touch.
- **Sócio at the withdrawal:** the producer is in `shareholder_ids` when the withdrawal is created (when `finance` applies the exit) (Q-4).
- **The switch:** the Settings field "Retiradas de sócios sem taxa" (`shareholder_withdrawals_fee_free`, name per the Architect), per company, off by default (Q-6). **It decides nothing since 2026-12-29:** every rule below applies always.

## User stories

- **US-1** As the finance clerk, I want a sócio's withdrawal to be created without the fee, so that I don't zero each one by hand.
- **US-2** As the owner, I want to see that a withdrawal was exempt because of the sócio rule, so that I can tell it from a fee forgotten or removed by hand.
- **US-3** As the finance clerk, I want to still charge a fee on a sócio's withdrawal when there is a reason, so that an exception doesn't need a workaround.
- **US-4** As the owner, I want the withdrawals already registered to stay as they are, so that no receivable changes without my decision.

## Acceptance criteria

Texts users read are pt-BR. Quantities are grams in the API, sacas of 60 kg on screen.

**Creation**

- **AC-0** (replaced on 2026-12-29: always without the fee, no switch) (Q-6) Given the release, then every company has the switch **off** (the migration adds it off) and nothing changes until the owner turns it on; a new company starts with it off. The owner (only, like every Settings field) turns it on or off in Settings; the change affects only withdrawals created afterwards and is audited like any Settings update. Decided (user, 2026-12-02): the owner turns it on by hand in Settings only in the grain-merchant company SCVC, after the deploy that carries #123; every other company keeps it off.
- **AC-1** Given Magno in Settings `shareholder_ids` and a drying and cleaning fee of R$ 1,50 per saca, when an exit of 600,00 sc of Magno's balance is applied (an outbound ticket or a manual exit), then the `Withdrawal` is created `Priced` with `fee_per_sack` 0, value 0, **no receivable**, and marked exempt as a sócio (`fee_exemption` = `Shareholder`; the name and storage are the Architect's).
- **AC-2** Given a producer not in `shareholder_ids`, then nothing changes: the Settings fee, the service-contract waiver (#84), the receivable, as today.
- **AC-3** Given a sócio's withdrawal while Settings has no fee set, then it is created `Priced` with fee 0 and the exemption mark, never `Pending` waiting for a fee (Q-3).
- **AC-4** Given a sócio who is also the client of a service contract covering the withdrawal, then the sócio exemption applies first and the withdrawal takes **no** waiver allocation, so the contract's waiver balance is not consumed and no #84 shortfall charge can arise from it (Q-2).
- **AC-5** Given Magno added to `shareholder_ids` on 10/12, then only withdrawals created from then on are exempt; given him removed on 20/12, withdrawals created from then on pay the fee. A Settings change (the sócio list or the switch) never recalculates an existing withdrawal (Q-4).

**After creation**

- **AC-6** Given an exempt withdrawal, when a user with `withdrawal:update` sets a fee above 0 (`PATCH /withdrawals/{id}`, as today), then it is valued and its receivable is created as for any withdrawal; the exemption mark stays as history and the screen shows the fee was set by hand (Q-5). Setting it back to 0 removes the receivable while it has no settlement, as today.
- **AC-7** Given an exempt withdrawal, when its movement is reversed or it is canceled, then it ends `Canceled` with nothing to remove (it has no title).
- **AC-8** Linking an exempt withdrawal to a partner contract (ADR 0019) works as today and creates no title ([shareholder contracts](shareholder-contracts.md) AC-9); this feature replaces decision 6a and AC-8 there for withdrawals created after it is released.

**Existing withdrawals**

- **AC-9** The release changes no existing withdrawal, fee, receivable or settlement (no backfill; [production data](../../../backend/docs/production-data.md)). Sócio withdrawals that still carry a fee stay for the office to handle by hand, as today (Q-1 (c)).
- **AC-9a** (Q-1 (c), the read-only list) Given a user with `withdrawal:read`, when they filter the withdrawals list by "Sócios com taxa" (`shareholder_with_fee=true`), then it lists the withdrawals neither `Canceled` nor `Reverted` (Não cobrada and Desfeita on screen; Q-26 (b)) whose producer is a sócio **now** and whose fee value is above 0, with the receivable's situation (open, partly or fully settled); the page only reads: each line opens the withdrawal, where the office changes the fee or cancels by hand as today (AC-6). No bulk action.

**Reads, screens, export, audit**

- **AC-10** The withdrawal's `get` and `list` answer `fee_exemption` (`shareholder` or `null`); the list filter `fee_exemption=shareholder` lists them. The withdrawal page and list show the badge **Sócio · sem taxa** beside the situation, and on the page: "Retirada de sócio: a taxa de secagem e limpeza não é cobrada (política da empresa)." When a fee above 0 was set by hand afterwards (AC-6), the badge becomes **Sócio · taxa manual** (Q-27) and the page adds: "Retirada de sócio com taxa definida manualmente."; setting the fee back to 0 returns it to **Sócio · sem taxa**. The badge is derived on screen from `fee_exemption` and the fee (ADR 0039), always beside the situation badge, never in its place.
- **AC-10a** (screen texts) The other pt-BR texts of the switch, the badges, the "Sócio" filter, the "Sócios com taxa" worklist and the "Definir taxa" dialog are the ones approved by the user on 2026-12-02 16:02, as written in the screen spec `frontend/docs/design/screens/finance/shareholder-withdrawal-exemption.md` (design UX-123, agent/ux123), which is canonical for them; this spec does not repeat them.
- **AC-11** (replaced on 2026-12-29: one sentence instead of the switch, `frontend/docs/design/screens/finance/shareholder-withdrawal-exemption.md`) The settings page shows, under "Sócios", the switch "Retiradas de sócios sem taxa" (owner only; others see it read-only) with the help text "Quando ligado, as retiradas dos sócios não pagam a taxa de secagem e limpeza. Vale só para as retiradas registradas depois."
- **AC-12** `export_company`: `retiradas.csv` gains the column "Isenção da taxa" (`Sócio` or empty) as its last column, after #84's columns (pt-BR header and values, the export rule; ADR 0039).
- **AC-13** The withdrawal's `finance.withdrawal.register` audit record carries `fee_exemption`; a later fee change is audited as today (`finance.withdrawal.update`), with the sócio in `subject_ids`.
- **AC-14** The assistant's `preview_write` for anything that creates a sócio's withdrawal (a manual exit) says "Retirada de sócio: sem taxa de secagem e limpeza."; the read operations return `fee_exemption`.
- **AC-15** Figures: an exempt withdrawal has no receivable, so it enters no receivables list, category report, or dashboard metric; stock, harvest position and receiving capacity don't change (they never read fees).

**Tests**

Usecase and API: AC-0 (switch off: a sócio pays; on: exempt; off again: pays), AC-1 (sócio, fee set), AC-2 (not a sócio), AC-3 (no fee set), AC-4 (sócio with a service contract), AC-5 (added and removed later, existing withdrawal untouched), AC-6 (manual fee and back to 0), AC-7 (reversal), AC-9 (an existing sócio withdrawal with a fee is untouched by the migration), AC-9a (the list: sócio now, fee above 0; a canceled and a reverted withdrawal are left out).

## Out of scope

- A storage fee (not built for anyone, backlog #24).
- Service-contract statements billed to a sócio (#84): unchanged.
- Changing what makes a partner a sócio, or the partner contract (#122).
- Exempting other producers (e.g. family members not in Settings).
- An attention band (strip line) with a count of sócio withdrawals that still carry a fee: not for now; the "Sócios com taxa" filter covers it (Q-28, user 2026-12-02 16:02).

## Production data

New defaulted columns only: the switch on `finance.settings` (`NOT NULL DEFAULT false`, every company off) and the exemption mark on `finance.withdrawals` (or its equivalent; existing rows read "no exemption"). No row changes (AC-9). Turning the switch on for SCVC is the owner's action in Settings after the deploy, not a migration.

## Decisions (2026-12-02)

| # | Decision | Rejected |
|---|---|---|
| Q-1 | (c) Existing sócio withdrawals don't change; a read-only list for the office (AC-9, AC-9a) | (a) nothing; (b) a one-time action zeroing open fees |
| Q-2 | The sócio rule first; it doesn't consume the service-contract waiver balance (AC-4) | the waiver first |
| Q-3 | No fee in Settings: a sócio's withdrawal is priced at 0, not `Pending` (AC-3) | `Pending` like everyone's |
| Q-4 | Sócio status taken at the withdrawal's creation (AC-5) | at `withdrawn_on`, with a history of the list |
| Q-5 | A fee typed by hand on a sócio's withdrawal is allowed, audited (AC-6) | refused |
| Q-6 | (replaced on 2026-12-29: no switch, always without the fee) A per-company Settings switch "Retiradas de sócios sem taxa", off for new companies; the migration adds it off for everyone; the owner turns it on by hand in Settings only in the grain-merchant company SCVC, after the deploy that carries #123 (confirmed by the user 2026-12-02) (AC-0, AC-11) | always on for every company |
| Texts | The 12 pt-BR texts of the screen spec (UX-123) approved as designed (user, 2026-12-02 16:02) (AC-10a) | — |
| Q-26 | (b) "Sócios com taxa" leaves out reverted withdrawals as well as canceled ones (AC-9a) | (a) only canceled ones left out |
| Q-27 | Yes: the badge **Sócio · taxa manual** when a fee above 0 is set later on a sócio's withdrawal (AC-10) | keep **Sócio · sem taxa** |
| Q-28 | No attention band with a counter for now; the filter covers it (Out of scope) | a strip line with the count |

## Open questions

None.
