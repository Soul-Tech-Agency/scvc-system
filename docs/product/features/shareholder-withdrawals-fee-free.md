# Sócio withdrawals fee-free

**Status:** specified: the rule was decided by the user on 2026-12-01 18:20 ([decisions](../../delivery/decisions.md), entry "contracts 015 and 006, partner withdrawals", Q-16); questions Q-1 to Q-6 below are open · **Backlog:** #123 · **Track:** Full (money: receivables) · **Modules:** `finance` (withdrawals, settings, export, audit), `mcp` (the assistant's previews), frontend (withdrawal screens, settings) · **Company kinds:** those that have withdrawals today ([company kinds](../../../backend/crates/finance/docs/company-kinds.md)); no change

The rules will live in [finance, Withdrawal](../../../backend/crates/finance/docs/purchases-sales-withdrawals.md) once the questions are answered; this spec holds the stories, the acceptance criteria and the questions.

## Problem

Company policy (user, 2026-12-01 18:20): the company's sócios don't pay to take their own grain out of the warehouse. The system does the opposite: every exit from a producer's balance, a sócio's included, becomes a `Withdrawal` with the Settings drying and cleaning fee and a receivable from him ([stock and pricing, step 4](../../../backend/crates/finance/docs/stock-and-pricing.md); [shareholder contracts](shareholder-contracts.md), decision 6a and AC-8). Today the office removes it by hand, one withdrawal at a time (`PATCH /withdrawals/{id}` with fee 0, or cancel). The receivables are wrong until someone does, and they inflate the receivables lists and the category report.

## Who

- The finance clerk, who today zeroes each sócio withdrawal by hand.
- The owner, who sets the policy and reads the receivables.
- The sócios (e.g. Marco, Marco Filho, Carlos), who must not see a debt they don't owe.

## Terms

- **Sócio (partner):** a partner of the company listed in Settings `shareholder_ids` ([board price and settings](../../../backend/crates/finance/docs/board-price-and-settings.md#settings)), the list that already makes his grain count as the house's in the receiving capacity and the harvest position. Nothing else makes a partner a sócio: a partner contract (ADR 0019) is open only to these sócios already.
- **The fee:** the only fee a withdrawal carries, the drying and cleaning fee per saca (`drying_cleaning_fee_per_sack`). There is no storage fee in the system (backlog #24, not charged for now), and a producer's inbound ticket creates no fee; cleaning and drying are billed at receipt only to a service contract's client, through statements (#84), which this feature doesn't touch.
- **Sócio at the withdrawal:** the producer is in `shareholder_ids` when the withdrawal is created (when `finance` applies the exit).

## User stories

- **US-1** As the finance clerk, I want a sócio's withdrawal to be created without the fee, so that I don't zero each one by hand.
- **US-2** As the owner, I want to see that a withdrawal was exempt because of the sócio rule, so that I can tell it from a fee forgotten or removed by hand.
- **US-3** As the finance clerk, I want to still charge a fee on a sócio's withdrawal when there is a reason, so that an exception doesn't need a workaround.
- **US-4** As the owner, I want the withdrawals already registered to stay as they are, so that no receivable changes without my decision.

## Acceptance criteria

Texts users read are pt-BR. Quantities are grams in the API, sacas of 60 kg on screen.

**Creation**

- **AC-1** Given Marco in Settings `shareholder_ids` and a drying and cleaning fee of R$ 1,50 per saca, when an exit of 600,00 sc of Marco's balance is applied (an outbound ticket or a manual exit), then the `Withdrawal` is created `Priced` with `fee_per_sack` 0, value 0, **no receivable**, and marked exempt as a sócio (`fee_exemption` = `Shareholder`; the name and storage are the Architect's).
- **AC-2** Given a producer not in `shareholder_ids`, then nothing changes: the Settings fee, the service-contract waiver (#84), the receivable, as today.
- **AC-3** Given a sócio's withdrawal while Settings has no fee set, then it is created `Priced` with fee 0 and the exemption mark, never `Pending` waiting for a fee (recommended in Q-3).
- **AC-4** Given a sócio who is also the client of a service contract covering the withdrawal, then the sócio exemption applies first and the withdrawal takes **no** waiver allocation, so the contract's waiver balance is not consumed (recommended in Q-2).
- **AC-5** Given Marco added to `shareholder_ids` on 10/12, then only withdrawals created from then on are exempt; given him removed on 20/12, withdrawals created from then on pay the fee. A Settings change never recalculates an existing withdrawal (Q-4).

**After creation**

- **AC-6** Given an exempt withdrawal, when a user with `withdrawal:update` sets a fee above 0 (`PATCH /withdrawals/{id}`, as today), then it is valued and its receivable is created as for any withdrawal; the exemption mark stays as history and the screen shows the fee was set by hand (recommended in Q-5). Setting it back to 0 removes the receivable while it has no settlement, as today.
- **AC-7** Given an exempt withdrawal, when its movement is reversed or it is canceled, then it ends `Canceled` with nothing to remove (it has no title).
- **AC-8** Linking an exempt withdrawal to a partner contract (ADR 0019) works as today and creates no title ([shareholder contracts](shareholder-contracts.md) AC-9); this feature replaces decision 6a and AC-8 there for withdrawals created after it is released.

**Existing withdrawals**

- **AC-9** The release changes no existing withdrawal, fee, receivable or settlement (no backfill; [production data](../../../backend/docs/production-data.md)). Sócio withdrawals that still carry a fee stay for the office to handle by hand, as today, unless the user chooses otherwise in Q-1.

**Reads, screens, export, audit**

- **AC-10** The withdrawal's `get` and `list` answer `fee_exemption` (`shareholder` or `null`); the list filter `fee_exemption=shareholder` lists them. The withdrawal page and list show the badge **Sócio · sem taxa** beside the situation, and on the page: "Retirada de sócio: a taxa de secagem e limpeza não é cobrada (política da empresa)." When a fee was set by hand afterwards (AC-6): "Retirada de sócio com taxa definida manualmente."
- **AC-11** The settings page shows, under "Sócios", the line "Retiradas dos sócios não pagam a taxa de secagem e limpeza." (and the Q-6 switch, if chosen).
- **AC-12** `export_company`: `retiradas.csv` gains `isencao_taxa` (`socio` or empty) as its last column.
- **AC-13** The withdrawal's `finance.withdrawal.register` audit record carries `fee_exemption`; a later fee change is audited as today (`finance.withdrawal.update`), with the sócio in `subject_ids`.
- **AC-14** The assistant's `preview_write` for anything that creates a sócio's withdrawal (a manual exit) says "Retirada de sócio: sem taxa de secagem e limpeza."; the read operations return `fee_exemption`.
- **AC-15** Figures: an exempt withdrawal has no receivable, so it enters no receivables list, category report, or dashboard metric; stock, harvest position and receiving capacity don't change (they never read fees).

**Tests**

Usecase and API: AC-1 (sócio, fee set), AC-2 (not a sócio), AC-3 (no fee set), AC-4 (sócio with a service contract), AC-5 (added and removed later, existing withdrawal untouched), AC-6 (manual fee and back to 0), AC-7 (reversal), AC-9 (an existing sócio withdrawal with a fee is untouched by the migration).

## Out of scope

- A storage fee (not built for anyone, backlog #24).
- Service-contract statements billed to a sócio (#84): unchanged.
- Changing what makes a partner a sócio, or the partner contract (#122).
- Exempting other producers (e.g. family members not in Settings).

## Production data

A new nullable or defaulted column on `finance.withdrawals` (or its equivalent), existing rows read "no exemption"; no row changes (AC-9). Q-1 (b) would change existing receivables and needs the user's explicit approval for it.

## Questions for the user

- **Q-1 Withdrawals already registered.** (a) None changes; the office keeps zeroing the open ones by hand, as today; (b) a one-time action, run by the owner after "pode aplicar", that zeroes the fee of sócio withdrawals whose receivable has no settlement (removing those receivables), audited, listing them before; (c) a read-only list of sócio withdrawals still carrying a fee, for the office to handle by hand. **Recommendation: (c)**: nothing changes without a person deciding each one, and the office sees what's left. (b) changes production data and needs your explicit OK.
- **Q-2 A sócio who is also a service-contract client.** (a) The sócio rule first: no waiver allocation, the contract's waiver balance kept; (b) the service-contract waiver first, the sócio rule on the rest. **Recommendation: (a)**: the result for the sócio is the same (no fee), and (a) doesn't consume a balance that has no use for him; it also keeps the #84 shortfall charges out of a sócio's withdrawals.
- **Q-3 No fee set in Settings.** A sócio's withdrawal: (a) `Priced` with fee 0 right away; (b) `Pending` like everyone's, priced 0 when the fee is set. **Recommendation: (a)**: there is nothing to wait for.
- **Q-4 Sócio at which moment.** (a) At the withdrawal's creation (adding or removing a sócio affects only later withdrawals); (b) at the withdrawal's date (`withdrawn_on`), which needs a history of the sócio list. **Recommendation: (a)**: Settings keeps no history, and nothing is recalculated.
- **Q-5 A fee typed by hand on a sócio's withdrawal.** (a) Allowed, as for any withdrawal, audited, with the "set by hand" text; (b) refused. **Recommendation: (a)**: it keeps a way out for an exception (e.g. grain he bought to withdraw).
- **Q-6 Every company or a setting.** The system serves several companies. (a) A Settings switch "Retiradas de sócios sem taxa", off for new companies, turned on by the owner (you turn it on for yours); (b) always on for every company. **Recommendation: (a)**: it is your company's policy; another company may charge its sócios, and the switch costs little.
