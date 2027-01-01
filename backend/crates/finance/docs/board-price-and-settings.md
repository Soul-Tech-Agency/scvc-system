# Board price (lousa) and settings

A grain merchant's feature on the screens: see `docs/company-kinds.md`.

## Entities

### BoardPrice

The lousa: the price the company posts for a grain. It can change several times in the same day, so it is a price history per product: each entry is the price from a moment on.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| product_id | `Uuid` | a `Grain` product of the company |
| effective_at | `DateTime<Utc>` | when the price takes effect; defaults to now; not in the future; unique together with `company_id` and `product_id` |
| price_per_sack | `i64` | cents; greater than 0 |
| created_at | `DateTime<Utc>` | set in `new` |

- **The lousa in effect at a moment** is the product's entry with the latest `effective_at` at or before that moment. A purchase takes the last one posted when it names none, whatever its date or `purchased_at` (user, 2026-12-29); an entry it names must be that last one or, with `purchased_at`, the one in effect at it (`board_price_not_in_effect`). Without `purchased_at`, a named entry may also be any in effect at some moment of the purchase's date (`DomainError::Rule` with code `board_price_not_in_effect` otherwise). A sale to a producer takes the last one too; a sale load of a contract keeps the lousa in effect at its moment. Without any lousa, a purchase without a typed price is refused (`board_price_missing`) and a sale waits.
- An entry never changes: a new price is a new entry. Every purchase or sale priced by the lousa keeps the entry it used (`board_price_id`) and a copy of its price, so a later entry never changes it.
- The lousa isn't per harvest: one history per product. A lousa per harvest (old and new crop priced differently) may come later as an optional harvest on an entry, which only adds a column.

### Settings

One per company. Until the owner first changes it, `get` answers the defaults (below) without writing a row; the first `update` writes the row.

| Field | Type | Rules |
|---|---|---|
| company_id | `Uuid` | the primary key |
| withdrawal_markup_per_sack | `i64` | cents, greater than or equal to 0; what a producer pays above the lousa for grain he buys to withdraw; default `1000` (R$ 10,00) |
| drying_cleaning_fee_per_sack | `Option<i64>` | cents, greater than or equal to 0; the default drying and cleaning fee of a withdrawal; while it isn't set, withdrawals wait as `Pending` |
| shareholder_ids | `Vec<Uuid>` | the sócios: partners of the company (`PartnerDirectory.exists`) whose grain is the house's, like the company's own: it never counts as third parties' (see `docs/receiving-capacity.md` and `docs/harvest-position.md`); a repeated id is kept once; at most 50 (more answers 422 `invalid` on `shareholder_ids`, "Informe no máximo 50 sócios."); default empty |
| shareholder_withdrawals_fee_free | `bool` | the old switch "Retiradas de sócios sem taxa" (#123, 2026-12-02). **Decides nothing since 2026-12-29 (user):** a sócio's new withdrawal has no fee whatever it says (see Sócios fee-free in `docs/purchases-sales-withdrawals.md`), and no screen shows it. The column, the API field (`PATCH` with `null` or without it leaves it unchanged, a non-boolean answers 400) and the last column of `configuracoes.csv` (`Sim`/`Não`) stay, with the stored values |
| buyer_payment_business_days | `Option<i32>` | "Prazo do comprador", the business days buyers take to pay the company; 0 to 365; default unset. The due date of a sale's receivable without a contract, counted from the later of the sale and its price (FIN-02; see Default term in `docs/stock-and-pricing.md`), and one of the receiving capacity's terms. Unset or 0, that receivable is due on the sale's day |
| producer_payment_business_days | `Option<i32>` | "Prazo do produtor", the business days the company takes to pay producers; the same rules, for a purchase's payable without a contract |
| shortfall_charge_term_business_days | `Option<i32>` | "Prazo da cobrança de isenção" (#84 Q-W12, decided 2026-12-01 17:40): the business days after a waiver shortfall charge's approval for its proposed due date (see WaiverShortfallCharge in `docs/service-contracts.md`); 0 to 365; default unset (due on the approval date); editable at each approval |

## Usecases

### BoardPrice and Settings

| Usecase | Who can | Rules |
|---|---|---|
| board price register | owner or `board_price:create` | see BoardPrice; then prices the waiting sales made from its moment on, for which it is in effect (see `docs/stock-and-pricing.md`) |
| board price get / list | owner or `board_price:read` | filters: `product_id`, a period by `effective_at`, and `in_effect_at` (a moment: for each product, only the entry in effect then); ordered by `effective_at DESC, id DESC` |
| board price update | — | not exposed: a new price is a new entry |
| board price remove | owner or `board_price:delete` | only an entry no purchase or sale used (`board_price_in_use`); a hard delete |
| settings get | any member of the company | |
| default due (`DefaultDueUseCase`) | any member of the company, as the terms themselves | for the day the term counts from, each term and the date it gives a bill without a contract; `null` when the term is unset or 0 |
| settings update | owner only | writes only the fields the request changes, so two updates of different fields at the same time both land; setting `drying_cleaning_fee_per_sack` values the `Pending` withdrawals, but the ones of a closed month (`withdrawn_on`), which stay `Pending` and are counted in the answer's `meta.withdrawals_in_closed_months` (also when the same fee is sent again, which writes nothing): after the reopen, each is priced by withdrawal update ("Definir taxa"); `shareholder_ids` is sent whole (`[]` empties it), and a partner that doesn't exist in the company answers 404 `not_found` (the new ids are checked with one `PartnerDirectory.names` call); `null` clears a payment term or `shortfall_charge_term_business_days`; answers the settings as stored after the change |

### Routes

- `GET` and `PATCH /finance/settings` answer `withdrawal_markup_per_sack`, `drying_cleaning_fee_per_sack`, `shareholders` (each `partner_id` and `partner_name`, from `PartnerDirectory.names`, `null` when `party` no longer finds him; ordered by name), `buyer_payment_business_days`, `producer_payment_business_days`, `shortfall_charge_term_business_days`, `shareholder_withdrawals_fee_free`, and `input_receipts_active` (the server's switch, the same for every company and not kept in the settings: an input purchase may be registered before its goods come, see `docs/input-purchases.md`). `PATCH` takes the sócios as `shareholder_ids`.
- `GET /finance/default-due?on={date}` answers `sale` and `purchase`, each `{ business_days, due_on }` or `null`. It is what a write without `due_on` gets, so a screen never counts holidays by itself. `date` is the operation's day or, when an operation saved before is priced now, the later of that day and today.
- **Who sees the sócios' names** (decided by the user, 2026-10-26, security L-2): `partner_name` is filled only for an owner and for a caller (member or integration key) with `partner:read` or `receiving_capacity:read`. Any other caller gets each sócio with `partner_name: null` and only the `partner_id`, ordered by id; `PartnerDirectory.names` isn't called for them. This holds for `GET` and for the answer of `PATCH` (which only an owner sends).
- The sócios start empty for every company, and so do the terms: the owner registers the sócios before giving anyone `receiving_capacity:read` (see `docs/receiving-capacity.md`).

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `board_price_exists` | 409 | Já existe uma lousa deste produto valendo a partir desse momento. | board price `register` at a moment another entry of the product already takes effect |
| `board_price_missing` | 422 | Não há lousa de {produto} em vigor nesse momento. | pricing by the lousa with no entry posted |
| `board_price_not_in_effect` | 422 | Essa lousa não estava em vigor nessa data para este produto. / Essa lousa não estava em vigor nesse horário para este produto. | a purchase naming an entry not in effect at any moment of its date or, when it has `purchased_at`, at that moment; or of another product |
| `board_price_in_use` | 422 | Esta lousa já foi usada em compras ou vendas e não pode ser apagada. | board price `remove` of an entry a purchase or sale used |

## Tables

| Table | Description |
|---|---|
| `finance.board_prices` | the lousa's history; unique `(company_id, product_id, effective_at)`, which also serves the "in effect at" lookup |
| `finance.settings` | one row per company; `buyer_payment_business_days`, `producer_payment_business_days`, and `shortfall_charge_term_business_days` nullable (a new nullable column, no backfill); `shareholder_withdrawals_fee_free` `NOT NULL DEFAULT false` |
| `finance.settings_shareholders` | the sócios; primary key `(company_id, partner_id)` |
