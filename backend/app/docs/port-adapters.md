# Port adapters

Each adapter implements a module's port by calling another module's public query, in `src/adapters/`.

| Port | Adapter | Calls |
|---|---|---|
| `weighing::PartnerDirectory`, `inventory::PartnerDirectory`, `finance::PartnerDirectory`, and `staff::PartnerDirectory` | `PartyPartnerDirectory` | `party::find_partners` (for `staff`, with `party::find_partner_details` for the document as stored, both of the `company_id` it receives), and for `finance`'s `primary_payment_accounts`, `party::find_primary_payment_accounts` (the holder's document without punctuation) |
| `inventory::MembershipDirectory`, `weighing::MembershipDirectory`, `staff::MembershipDirectory`, `drying::MembershipDirectory`, and `procurement::MemberDirectory` | `PartyMembershipDirectory` | for `drying`'s `names`, the same as `weighing`'s: active members of that company only; for `procurement`'s `names`, `party::find_user_contacts` (users not removed, names only), and its `approvers`, the owners from `party::find_member_contacts` plus each other member whose `party::find_membership` holds `purchase_approval:create`; `party::find_membership` (and `staff`'s `is_member`), and for `weighing`'s `names` and `staff`'s `phones`, `party::find_member_contacts`, both of the `company_id` they receive; for `staff`'s `user_names`, `party::find_user_contacts`, names only |
| `staff::FinanceDirectory` | `FinanceSalaryDirectory` | `finance::find_categories` (kind `expense`/`income`; an unknown kind is dropped) and `finance::find_scheduled_salary_payment_states` (the payment and live payable of each scheduled-salary launch, overdue computed with Brasília's today) |
| `notification::RecipientDirectory` | `PartyRecipientDirectory` | `party::find_member_contacts`, `party::find_owner_contacts`, and `party::find_user_contacts` |
| `finance::OwnerCount` | `PartyOwnerCount` | `party::find_owner_contacts` (the live owners of the `company_id` it receives), counted |
| `auth::UserDirectory` | `PartyUserDirectory` | `party::find_user_by_contact` |
| `auth::AssistantCompanyDirectory` | `PartyAssistantCompanyDirectory` | `party::find_assistant_companies` (the user's active memberships in companies not removed, with `owner` and `assistant_enabled`) |
| `audit::ActorDirectory` | `PartyAuthActorDirectory` | `party::find_user_contacts` and `auth::find_integration_keys` |
| `weighing::ProductCatalog`, `finance::ProductCatalog`, `fiscal::ProductCatalog`, `drying::ProductCatalog`, and `procurement::ProductCatalog` | `InventoryProductCatalog` | `inventory::find_products`; for `weighing`, `measured_in_kilograms` is `unit == "kilogram"` |
| `weighing::HarvestCatalog`, `finance::HarvestCatalog`, and `farming::HarvestCatalog` | `InventoryHarvestCatalog` | `inventory::find_harvests` (not removed, of the `company_id` it receives; for `finance`, with `starts_on` and `ends_on`; for `farming`, also the `season`); `weighing`'s `harvest_at` is `inventory::find_entry_harvest_at` |
| `finance::StockDirectory` | `InventoryStockDirectory` | `inventory::find_balances` |
| `inventory::CompanyDirectory`, `fiscal::CompanyDirectory`, `tasks::CompanyDirectory`, `staff::CompanyDirectory`, and `procurement::CompanyDirectory` | `PartyCompanyDirectory` | `party::find_companies` (companies not removed; for `procurement`, only the company asked for, its name; for `tasks`, the name; for `staff`, only the company asked for, its name and document as stored) |
| `tasks::MemberDirectory` and `finance::MemberDirectory` | `PartyMemberDirectory` | `party::find_member_contacts` of the `company_id` it receives, names only (`members`, and `people`: a current member gets his name and `member: true`; anyone else, a member who left included, gets `name: None` and `member: false`, so no name crosses companies). `allowed` (`party::find_membership`) and the names of members who left come with the slices that need them; the latter needs a `party` query scoped to the company that includes removed members. **To change (user, 2026-11-27, Phase 0 review, row P-100 answered NO; not built, backlog #118):** for `tasks`, a member who left gets his name (from that company-scoped query) with `member: false`, so the task's history shows "{nome} (não é mais membro)" (see People in `crates/tasks/CLAUDE.md`); a purged user stays `name: None`. The rejected provisional rule (night mode, 2026-10-25: no name for a member who left) no longer stands. For `finance`, `names` is `party::find_user_contacts` of only the ids it receives (the stored `closed_by`/`reopened_by`), users not removed, names only |
| `weighing::TicketLinkDirectory` | `FinanceTicketLinkDirectory` | `finance::ticket_commercial_links`, then `fiscal::active_issued_invoices_for_sales` of its sales (each NF-e as `nfe`, `reference` its number, `detail` its `number`, `series`, `status`), and `inventory::find_harvests` for the closings' harvests: a `harvest_closing` or `closed_harvest` link's `reference` is the harvest's name (none when the harvest is removed). Each `finance` link keeps its kind, `reference`, and `record_id`; its `detail` holds the contract, the fixation ids, and the title (`title_role`: `sale_receivable`, `withdrawal_fee`, a freight's payable as `other`), or is `None` without any of them. Every read is of the `company_id` it receives; a failing read is an error, never an empty list |
| `finance::TicketDirectory`, `fiscal::TicketDirectory`, and `drying::TicketDirectory` | `WeighingTicketDirectory` | `weighing::find_tickets`; for `drying`, `weighing::find_inbound_totals` of the `company_id` it receives; for `finance`, `refused_own_stock_exits` is `weighing::find_refused_own_stock_exits` of the `company_id` it receives, same fields, and the direction becomes its own `TicketDirection`; `service_tickets` and `search_service_tickets` are `weighing::find_service_tickets` and `weighing::search_service_tickets` of the `company_id` it receives, same fields, the direction becomes its own `TicketDirection` and the stock status its `TicketStockStatus` (`posted` is `Posted`, any other `Other`); for `fiscal`, the plates are the tractor's, then the trailers' |
| `fiscal::FinanceDirectory` | `FinanceOperationDirectory` | `finance::find_sales` (the freight terms `cif`/`fob` become `fiscal`'s `FreightTerms`) and `finance::find_operation_ids` |
| `drying::FinanceDirectory` | `FinanceCostDirectory` | `finance::find_categories`, `finance::find_category_expenses`, and `finance::find_settings` (its `drying_cleaning_fee_per_sack`), each of the `company_id` it receives |
| `farming::FinanceDirectory` | `FinancePlantingExpenses` | none yet: `planting_expenses` answers no expenses until `finance` links titles and lançamentos to plantios and publishes `find_planting_expenses` (see `crates/finance/docs/planting-expenses.md`); then it calls that query with the `company_id` it receives |
| `fiscal::PartnerDirectory` | `PartyPartnerDetails` | `party::find_partner_details` |
| `fiscal::TaxRuleHistory` | `AuditTaxRuleHistory` | `audit::entity_changes` of the `company_id` it receives, entity `tax_rule`, prefix `fiscal.tax_rule.` (a failing read is 502 `Gateway { service: "audit" }`), and `audit::ActorDirectory::user_names` (`PartyAuthActorDirectory`) for the users' names; an integration key or the system has no name. `fiscal::router_with_history` gets it |
| `payroll::CompanyDirectory` | `PartyCompanyDirectory` | `party::find_companies` (the company's kind, not removed) |
| `payroll::PartnerDirectory` | `PartyPartnerDirectory` | `find_by_documents`: `party::find_partners_by_document` (valid CPFs/CNPJs only, partners not removed); `names`: `party::find_employee_partners` filtered to the ids asked for, so a removed partner keeps its name and only a purged one is absent (ADR 0017 A4-1, Amendment 7) |
| `payroll::EmployeeDirectory` | `StaffPayrollEmployeeDirectory` | `staff::find_payroll_employees` (`registered` is `kind == "registered"`, `cost_center_id` is `None` and `count_with_cost_center` answers 0 until P8) |
| `payroll::FarmingDirectory` | `FarmingFieldDirectory` | `farming::find_field` |
| `payroll::FinanceDirectory` | `FinancePayrollDirectory` | `finance::find_payroll_titles`, `finance::find_payroll_employee_payments` (kind `salary`/`thirteenth_salary`/other; `adjustment_of` is the `origin_id` of a `payroll_adjustment` payment; a canceled payment, which has no live payable, takes its reference month as `due_on`, and payroll never uses a canceled payment), and `finance::find_unlinked_payroll_titles` (ADR 0017 Amendment 6) |
| `data_export::CompanyDirectory` | `PartyCompanyDocument` | `party::find_company_document` (also a removed company) |
| `data_export::CompanyDataSource` | one per module, in the order of the .zip: `PartyCompanyData` (`companhia`), `InventoryCompanyData` (`estoque`), `WeighingCompanyData` (`balanca`), `FinanceCompanyData` (`financeiro`), `FiscalCompanyData` (`fiscal`), `ProcurementCompanyData` (`compras_internas`), `TasksCompanyData` (`tarefas`), `FarmingCompanyData` (`lavoura`), `StaffCompanyData` (`funcionarios`), `PayrollCompanyData` (`folha`), `DryingCompanyData` (`secagem`), `MonitoringCompanyData` (`cameras`), and `AuditCompanyData` (`auditoria`) | `party::export_company`, `inventory::export_company`, `weighing::export_company`, `finance::export_company`, `procurement::export_company`, `staff::export_company`, `drying::export_company`, `farming::export_company`, `payroll::export_company`, and `monitoring::export_company` (everything on page 1); `fiscal::export_company_page`, `tasks::export_company_page`, and `audit::export_company_page` (paged) |

`adapters::fiscal_ports(pool)` builds `fiscal::FiscalPorts` and `adapters::company_data_sources(pool)` the sources in that order, so the router and the jobs build them the same way.

```rust
pub struct PartyPartnerDirectory {
    pool: PgPool,
}

#[async_trait]
impl weighing::PartnerDirectory for PartyPartnerDirectory {
    async fn exists(&self, company_id: Uuid, partner_id: Uuid) -> Result<bool, UseCaseError> {
        Ok(!party::find_partners(&self.pool, company_id, &[partner_id]).await?.is_empty())
    }

    async fn names(&self, company_id: Uuid, ids: &[Uuid]) -> Result<HashMap<Uuid, String>, UseCaseError> {
        let partners = party::find_partners(&self.pool, company_id, ids).await?;
        Ok(partners.into_iter().map(|p| (p.id, p.name)).collect())
    }
}
```
