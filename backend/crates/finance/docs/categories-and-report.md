# Categories and the report

## Entities

### Category

What a payable, a receivable, or a manual transaction is for (the sector of the spending), so the company sees how much goes to each one.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| name | `String` | required; unique within the company among categories not removed |
| kind | `CategoryKind` | `Expense` or `Income` |
| system_key | `Option<SystemCategory>` | marks the category the system uses for its own titles; at most one per key in the company; such a category can be renamed but not removed |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

The company's categories are created the first time they are read: the system ones, `Compra de grão` (`GrainPurchase`, expense), `Venda de grão` (`GrainSale`, income), `Frete` (`Freight`, expense), `Taxa de secagem e limpeza` (`DryingCleaningFee`, income), `Comissão de corretagem` (`BrokerCommission`, expense: the brokers' commissions, see `docs/brokerage.md`), and `Impostos retidos` (`WithheldTax`, expense: the taxes withheld from producers and paid to the government, see `docs/withholdings.md`), and these suggestions: `Energia`, `Salários`, `Combustível`, `Manutenção`, `Impostos`, and `Outras despesas` (expenses), and `Outras receitas` (income). With service contracts (#84, S13; not built): `Receita de limpeza` and `Receita de secagem` (income) join the suggestions, ordinary categories, not system ones, created by a service contract register when the company has no service contract row at all (removed ones included), in its transaction, with `INSERT … ON CONFLICT (company_id, name) WHERE deleted_at IS NULL DO NOTHING` (each only if no category with that name exists, not removed), recorded with the existing action `finance.category.register_defaults` only for the rows actually inserted (ADR 0034 D5); the categories' read creates neither, so a farm, or a grain merchant that never registers a service contract, never gets them.

The two inter-company system categories, `Acerto entre companhias (a receber)` (`IntercompanyReceivable`, income) and `Acerto entre companhias (a pagar)` (`IntercompanyPayable`, expense), are never among the defaults: the first payment with another company's account creates each in the company that needs it (ADR 0025, `docs/intercompany-payments.md`). The report by category leaves them out, with every amount of their titles.

The two of a contract closed short (#148), `Diferença de contrato (a receber)` (`ContractShortfallReceivable`, `contract_shortfall_receivable`, income) and `Diferença de contrato (a pagar)` (`ContractShortfallPayable`, `contract_shortfall_payable`, expense), aren't among the defaults either: the first charge that needs one creates it. Unlike the inter-company ones, they count in every figure.

A company whose categories already exist gets a system category added later (such as `Comissão de corretagem` and `Impostos retidos`) the next time its categories are read, or when a title needs it, recorded as `finance.category.register_system`. If it already has a category of that name, not removed: when it has the same kind and no system key, it becomes the system category; otherwise the new one is named with ` (sistema)` after the name.

### Value objects

- `CategoryKind`: `Expense` or `Income`. Stored as `expense` / `income`.
- `SystemCategory`: `GrainPurchase`, `GrainSale`, `Freight`, `DryingCleaningFee`, `BrokerCommission`, or `WithheldTax`. Stored as `grain_purchase` / `grain_sale` / `freight` / `drying_cleaning_fee` / `broker_commission` / `withheld_tax`.

## Usecases

### Category and report

The report by category has no screen since 2026-12-24 (user, improvement round item 2); its route stays for the assistants and the integration keys.

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `category:create` | see Category |
| get / list | owner or `category:read` | ordered by `kind, name, id`; filter: `kind`. `get` adds `forgiven_payables` `{ count, amount }`: the category's live payables with a live `creditor_forgave` amount above 0 and the sum of those amounts (`{0,0}` when none), `null` unless the actor is an owner (ADR 0042 amendment #140 A16.7); the list doesn't carry it. Who may not see each person's pay (#158, `docs/routes-and-permissions.md`) doesn't get the payroll categories, neither here nor in `update` and `remove` (`not_found`), unless they have `employee_payment:create`, for the form of a payment to an employee. Any other record that names one (a bill, by hand or from a note, a lançamento, a card's entry, an input purchase) refuses it as `not_found` (`named_category`) |
| update | owner or `category:update` | the name; `is_payroll` (owner only, expense categories). The answer (`CategoryUpdateData`) adds `warnings` (always present, `[]` when none): `forgiven_category_made_payroll` `{ code, count, amount, message }` when `is_payroll` goes from off to on while the category holds forgiven payables (`count` > 0, read after the change), with the message "Esta categoria tem {n} contas com R$ X perdoados pelo credor, e contas de folha de pagamento não podem ser perdoadas. A mudança é permitida, e o valor perdoado continua registrado." ("1 conta" in the singular, X in reais, pt-BR format). Never refused because of it; the audit is unchanged (#140 A16.7) |
| remove | owner or `category:delete` | not a system category (`system_category`), and only while no title or transaction not removed uses it (`category_in_use`) |
| report | owner or `finance_report:read` | `CategoryReportUseCase`, `GET /finance/reports/categories?from=&to=`: for each category, `due` (its titles' installments due in the period, less what a reversal took from them; of an undone operation's bill, only what was paid or received once `UNDONE_LEFT_ZERO_ACTIVE`, `docs/titles-and-settlements.md`) and `done` (what was settled in the period on its titles, `amount + interest - discount`, plus its manual transactions in the period; never a "Não cobrar"), and `not_charged` ("Não cobrado": the live `not_charged`, `creditor_forgave` and `intercompany_not_charged` settled in the period on its titles, #140), and `reversed` ("Estornado": what reversals took back in the period, by `settled_on`; already out of `due`, never deducted from it again) | `paid_by_other` is the part of `done` that someone else paid and the company will not pay back (`docs/paid-by-other.md`). In a call of the assistant whose period isn't whole months that ended (`report_without_payroll`), no payroll: neither its categories nor an employee's pay in another one, for the reason in `docs/expense-report.md` (`personnel`); the answer then has `payroll_left_out: true` beside `data`, which only the assistant ever gets.

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `category_name_in_use` | 409 | Já existe uma categoria com este nome nesta companhia. | category `register` or `update` with the name of another category not removed |
| `category_kind_mismatch` | 422 | Use uma categoria de despesa para saídas e contas a pagar, e uma de receita para entradas e contas a receber. | a title, transaction, or input purchase with a category of the other kind |
| `system_category` | 422 | Esta categoria é usada pelo sistema e não pode ser removida. | category `remove` of a system category |
| `category_in_use` | 422 | A categoria está em uso em contas ou lançamentos e não pode ser removida. | category `remove` while a title or manual transaction not removed uses it |

## Tables

| Table | Description |
|---|---|
| `finance.categories` | categories; unique `(company_id, name)` among those not removed, and `(company_id, system_key)` where `system_key` is set |
