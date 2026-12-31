# The expenses of a talhão (plantio)

A farm ties a service or an expense to a talhão in a safra, a plantio of `farming` (`crates/farming/CLAUDE.md`): aerial spraying, a hired harvest, a soil analysis. `farming` then counts it in that plantio's cost, at its total, paid or not (see `crates/farming/docs/costs-and-yield.md`).

## Linking

- `Title.planting_id` and `Transaction.planting_id`: `Option<Uuid>`. Only a manual payable (a `Payable` with origin `Manual`) and a manual outgoing lançamento (`Out`, origin `Manual`) take it; any other title or transaction answers `invalid` on `planting_id` ("Só contas a pagar e saídas lançadas à mão podem ser de um talhão.").
- The plantio is checked with `PlantingDirectory` when it is set or changed: it exists in the company and isn't removed (404 `not_found`). A grain merchant has no plantios, so any id answers 404. An `update` that sends the plantio the title already has doesn't check it again, so a title whose plantio was removed meanwhile keeps it and its other fields still change.
- A title's `register` and `update` set it, change it, or clear it (`null`) at any time, settled or not, like its category; a lançamento's is set by its `register` and set, changed, or cleared (`null`) by its correction (`PATCH /transactions/{id}`, ADR 0022 AC-2); a manual `In` never takes one (`invalid` on `planting_id`).
- One plantio per expense: an expense of several talhões isn't split.
- Nothing else changes: the title's and the lançamento's rules are the same as without a plantio.

## The same expense twice (2026-12-29)

A product bought as an input purchase enters a plantio's cost when it is applied. The same purchase also typed as a payable or an outgoing lançamento of that plantio would count twice. The system warns, and never refuses; no figure changes.

- `GET /input-purchases/alike?supplier_id=&category_id=` finds the `Registered` input purchases of the last 120 days (a proposal), today included, of that supplier **or** of that category: `total`, and up to 10 in `purchases` (`id`, `purchased_on`, `supplier_name`, `category_name`, `total`), latest first. Without either parameter it finds none.
- It is for who may write the expense: the owner, or `title:create`, `title:update`, `transaction:create`, or `transaction:update`. Without `input_purchase:read` the answer says only whether there is one: `total` is 0 or 1, never the count, and `purchases` is empty, so nobody learns supplier by supplier how often the company buys inputs.
- The forms ask it once a talhão is chosen. A lançamento has no supplier, so only its category counts.
- On the other side, the form of an application lists the expenses already linked to that plantio, for who has `field_cost:read` (`crates/farming/docs/costs-and-yield.md`).

## Routes

- `POST /titles`, `PATCH /titles/{id}`, and `POST /transactions` take the optional `planting_id`.
- A title and a transaction carry `planting_id` and `planting_name` (`{talhão} · {safra}`, from `PlantingDirectory` and `HarvestCatalog`), `null` when they name none or `farming` no longer finds it; a removed plantio keeps its name.
- `GET /titles` and `GET /transactions` take the filter `planting_id`.

## Public query

`find_planting_expenses(company_id, planting_ids)` (see Public queries in `docs/integration.md`): for each plantio, its titles not removed (`kind` `title`, `id`, `description`, `category_name`, `date` = the first installment's due date, `amount` = the title's total, `category_name` = its category's name, removed or not) and its manual lançamentos not removed (`kind` `transaction`, `id`, `description`, `category_name`, `date` = `occurred_on`, `amount`). Each live refund on a card is a line of its own, `kind` `transaction`, with `amount` below zero; one of a payment with another company's card has no transaction here, so its `id` is the refund's and its `description` is "Reembolso no cartão". `payroll` is true for a title or a refund of an employee's payment and for any expense in a payroll category; who shows them checks `payroll:read`.

## General expenses (user, 2026-12-29)

`find_general_expenses(company_id, from, to)` sums what the company spent in the period that belongs to no plantio: the installments of payables by due date, paid or not, and the manual outgoing lançamentos by their date, less the live refunds on a card by theirs. Only expense categories count. It leaves out:

- payroll, for everyone;
- grain purchases, withheld taxes and the inter-company categories, as the expense report does;
- the payables of input purchases and of their carrier's freight, whose products are in the stock's cost. Of an undone purchase, what was paid counts (never what was forgiven, not charged or reversed), since the money left and the products are out of the stock, and what is still open does not (it is in the forecast's `undone`);
- payables marked as a partner's personal expense, removed ones, and those reversed by an offset;
- transfers between accounts.

A stock entry typed with a cost, without an input purchase, and its bill typed apart count in both lines of the comparison; the screen says so.

A loan installment or a partner's withdrawal typed as an ordinary expense, without that mark, can't be told apart and counts.

## Audit

`planting_id` is an id, not personal data; a title's or lançamento's records carry it in `before` and `after` as any field.

## Data export

`titulos.csv` and `lancamentos.csv` carry `Id do plantio`, after `Id da origem` and `Id da categoria` respectively, empty when there is none.

## Tables

| Table | Description |
|---|---|
| `finance.titles`, `finance.transactions` | a nullable `planting_id` (`UUID`, no foreign key: the plantio is another module's), each with an index where it is set; added by a migration, with no constraint over the existing rows, which keep `NULL`; the rule of which records take it is the usecases' |
