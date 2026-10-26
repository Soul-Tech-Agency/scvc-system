# Port adapters

Each adapter implements a module's port by calling another module's public query, in `src/adapters/`.

| Port | Adapter | Calls |
|---|---|---|
| `weighing::PartnerDirectory`, `inventory::PartnerDirectory`, and `finance::PartnerDirectory` | `PartyPartnerDirectory` | `party::find_partners`, and for `finance`'s `primary_payment_accounts`, `party::find_primary_payment_accounts` (the holder's document without punctuation) |
| `inventory::MembershipDirectory` and `weighing::MembershipDirectory` | `PartyMembershipDirectory` | `party::find_membership`, and for `weighing`'s `names`, `party::find_member_contacts` |
| `notification::RecipientDirectory` | `PartyRecipientDirectory` | `party::find_member_contacts`, `party::find_owner_contacts`, and `party::find_user_contacts` |
| `auth::UserDirectory` | `PartyUserDirectory` | `party::find_user_by_contact` |
| `audit::ActorDirectory` | `PartyAuthActorDirectory` | `party::find_user_contacts` and `auth::find_integration_keys` |
| `weighing::ProductCatalog`, `finance::ProductCatalog`, and `fiscal::ProductCatalog` | `InventoryProductCatalog` | `inventory::find_products`; for `weighing`, `measured_in_kilograms` is `unit == "kilogram"` |
| `weighing::HarvestCatalog` and `finance::HarvestCatalog` | `InventoryHarvestCatalog` | `inventory::find_harvests` |
| `finance::StockDirectory` | `InventoryStockDirectory` | `inventory::find_balances` |
| `inventory::CompanyDirectory`, `fiscal::CompanyDirectory`, and `tasks::CompanyDirectory` | `PartyCompanyDirectory` | `party::find_companies` (companies not removed; for `tasks`, the name) |
| `tasks::MemberDirectory` | `PartyMemberDirectory` | `party::find_member_contacts` of the `company_id` it receives, names only (`members`, and `people`: a current member gets his name and `member: true`; anyone else, a member who left included, gets `name: None` and `member: false`, so no name crosses companies). `allowed` (`party::find_membership`) and the names of members who left come with the slices that need them; the latter needs a `party` query scoped to the company that includes removed members |
| `finance::TicketDirectory` and `fiscal::TicketDirectory` | `WeighingTicketDirectory` | `weighing::find_tickets`; for `finance`, the direction becomes its own `TicketDirection`; for `fiscal`, the plates are the tractor's, then the trailers' |
| `fiscal::FinanceDirectory` | `FinanceOperationDirectory` | `finance::find_sales` (the freight terms `cif`/`fob` become `fiscal`'s `FreightTerms`) and `finance::find_operation_ids` |
| `fiscal::PartnerDirectory` | `PartyPartnerDetails` | `party::find_partner_details` |
| `data_export::CompanyDirectory` | `PartyCompanyDocument` | `party::find_company_document` (also a removed company) |
| `data_export::CompanyDataSource` | one per module, in the order of the .zip: `PartyCompanyData` (`companhia`), `InventoryCompanyData` (`estoque`), `WeighingCompanyData` (`balanca`), `FinanceCompanyData` (`financeiro`), `FiscalCompanyData` (`fiscal`), `TasksCompanyData` (`tarefas`), and `AuditCompanyData` (`auditoria`) | `party::export_company`, `inventory::export_company`, `weighing::export_company`, and `finance::export_company` (everything on page 1); `fiscal::export_company_page`, `tasks::export_company_page`, and `audit::export_company_page` (paged) |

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
