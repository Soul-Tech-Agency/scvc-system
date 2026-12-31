# party: integration

## Concurrency

- There is no `MemberRepository` for writes. Members are saved by the `CompanyRepository`, together with the company.
- Operations that change members (add, change role, remove, purge) load the `Company` with its members, apply the change through the entity's methods, which enforce the owner rule, and save with version control (see Concurrency in `backend/docs/database.md`).
- Removing or purging a user checks all of the user's companies before writing anything, and writes everything in a single transaction.

## Ports

Reads this module needs from other modules (see Queries between modules in `backend/docs/events-and-queries.md`). `PartnerPurgeGuard` holds the first and the last, for the partner `purge` (ADR 0058), which asks them again inside its transaction: `app` answers them over connections apart from the pool (ADR 0045 R2.3).

| Port | Methods | `app` implements it with |
|---|---|---|
| `StockDirectory` | `has_partner_balance(company_id, partner_id)`: the partner has a balance other than 0, of any product and harvest | `inventory::has_partner_balance` |
| `PaymentAccountChangeDirectory` | `changed_since(company_id, since, limit)`: the payment accounts registered or changed, one item for each account and author, newest first, and how many there are; never the key, the account, or the holder | `AuditPaymentAccountChanges`, over `audit::latest_changes_by_author` |
| `FinanceDirectory` | `partner_open_items(company_id, partner_id)`: `title` and `contract`, whether he has an open one | `finance::find_partner_open_items` |

## Public queries

Read-only queries this module offers to other modules and to `app` (see Queries between modules in `backend/docs/events-and-queries.md`).

| Query | Returns | Used by |
|---|---|---|
| `find_partners(company_id, ids)` | `Vec<PartnerSummary>` (`id`, `name`, `types`) of the partners that exist and are not removed | `weighing`, `inventory`, `finance`, and `staff`, through their `PartnerDirectory` ports; `dashboard`, through its `PartnerNames` port, inside its own transaction (ADR 0030 D13.11) |
| `search_partner_ids(company_id, term, limit)` | `Vec<Uuid>` of the company's partners whose `normalized_name` contains the term normalized with `normalize_for_search`; the name only, never a document, phone or other field; removed partners included; `[]` without querying when the normalized term is empty; `%`, `_` and `\` escaped (`LIKE ... ESCAPE '\'`); `ORDER BY normalized_name, id LIMIT limit` | `weighing`, through its `PartnerDirectory::search_ids` port (manual tickets' search by name, ADR 0049 D9) |
| `find_employee_partners(company_id, former_ids)` | `Vec<EmployeePartner>` (`id`, `name`, `document` as stored, `None` when the partner has none) of the company's partners of type `employee` or among `former_ids`, removed ones included; who has several CNPJs comes once for each | `app`, for the MCP server's employee filter (`GET /assistant/employees`) and `payroll`'s payees |
| `find_partner_namesakes(company_id, partner_ids)` | the names (`Vec<String>`) of the company's other live partners that hold, as whole words, the full name of one of `partner_ids`, in the order of the name; at most 2 searches run at a time in the process, and one that waits more than 2 seconds for its turn, or takes more than 2, gives none | the same route, so that a homonym is not hidden |
| `find_partner_documents(company_id, ids)` | `Vec<PartnerDocument>` (`id`, `name`, `document`) of the partners that exist and are not removed; a partner without a document, or a stored document that is not valid, is `None` instead of an error; reads nothing else | `finance`, through its `PartnerDirectory.summaries` (a sale contract's buyers) and its `OwnerDirectory.farms_by_cpf` (the sócio whose CPF is a farm's; only compared in `app`) |
| `find_fiscal_documents(company_id, partner_ids)` | `Vec<FiscalDocument>` (`id`, `partner_id`, `unit_name`, `document`, `state_registration`, `address`, `removed`): every fiscal document of the partners, removed ones included, in the order of the screen; `address` is the document's own, and the partner's only when he never had another document, because his record keeps the address of a removed branch; `[]` without querying for no ids | nobody yet: the branches on the note, the bill, the contract and the print (`customer-branches.md`, slices 3 and 7 to 9) |
| `find_partner_details(company_id, ids)` | `Vec<PartnerDetails>` (`id`, `name`, `document`, `state_registration`, `address`) of the partners that exist and are not removed; `document` is `Option<Document>`, `None` when the partner has none (a stored value that is not valid is still an error) | `fiscal` and `staff`, through their `PartnerDirectory` ports |
| `find_partners_for_print(company_id, ids)` | `Vec<PartnerPrint>` (`id`, `name`, `document`, `state_registration`, `address`, `phone`, `removed`) of the company's partners among `ids`, removed ones included with `removed: true`; `phone` is the principal phone (`party.partners.phone`), `None` for a phoneless partner (`phone = ''`); a stored document or address that is not valid is `None`, never an error; a partner with more than one active fiscal document (`party.partner_documents`, `removed_at IS NULL`) answers `document`, `state_registration` and `address` as `None`, since the unit to print would be ambiguous (ADR 0035 A2.6); one left with a single document that has no address of its own, after having had others, answers no `address`: the one on his record may be a removed branch's | `app`, for `printable_forms`' `PartnerPrintSource`, the contract's broker name, and the phone of `staff`'s `PartnerDirectory` |
| `find_partners_by_document(company_id, documents)` | `Vec<PartnerRef>` (`id`, `name`, `document`, `removed`) of the partners whose document, or one of whose active CNPJs when he has several, is exactly one of `documents` (a partner without a document never matches) (canonical `Document`, so a CNPJ with letters matches too; a branch never matches its head office), removed ones included, with the CNPJs they had when removed; for each document the live partner comes first, then the removed ones, newest removal first; one query per batch | `fiscal`, through its `PartnerDirectory::by_documents` port (invoice import, ADR 0018 Decision 6); `app`, for `finance`'s note reader, `payroll`'s payees and the farm's link (`partner_is_the_farm`) |
| `find_primary_payment_accounts(company_id, partner_ids)` | `Vec<PaymentAccountSummary>` (`partner_id`, `account_id`, `method`, `pix_key_type`, `pix_key`, `bank_code`, `branch`, `number`, `account_kind`, `holder_name`, `holder_document`, `notes`) of the primary account of each partner that exists, isn't removed, and has one | `finance`, through its `PartnerDirectory` port, for a payable's screen |
| `find_membership(company_id, user_id)` | the member's role and permissions and the company's `kind`, or `None` if the user is not a member or the company is removed | `app`, to build the `Actor`, and `inventory`, `weighing`, and `staff`, through their `MembershipDirectory` ports |
| `find_assistant_companies(user_id)` | `Vec<AssistantCompany>` (`company_id`, `name`, `owner`, `assistant_enabled`) of the companies the user is a current member of (memberships and companies not removed, as `find_membership`), ordered by name, then id | `auth`, through a port, for the AI assistant's connection (`docs/adr/0001-mcp-server.md`, Decision 2) |
| `find_member_contacts(company_id)` | `Vec<MemberContact>` (`user_id`, `name`, `email: Option`, `email_proven`, `phone`, `phone_proven`, `owner`, `joined_on`: the Brasília day the current membership began) of the company's members, users not removed; empty if the company is removed | `notification`, through its `RecipientDirectory` port; `staff`, through its `MembershipDirectory` port (the linked account's phone, whether it is an owner, and `joined_on`) |
| `find_current_member_names(company_id)` | `Vec<MemberName>` (`user_id`, `name`) of the company's current members (memberships and users not removed), even when the company is removed; no contact | `app`, for `printable_forms`' `MemberNames`: the company's data export is built after the company is removed |
| `find_member_people(company_id, user_ids)` | `Vec<MemberPerson>` (`user_id`, `name`, `current`) of the ids that are or were members of that company, `current` telling who still is; a purged user, a removed account, a purged membership, someone who was never its member, and a removed company answer nothing; no contact | `tasks`, through its `MemberDirectory` port (`people`), so its records keep the name of who left (#118) |
| `find_companies(ids)` | `Vec<CompanySummary>` (`id`, `name`, `document`, `kind`) of the companies that exist and are not removed | `app`, for the kind of an integration key's company, and `inventory`, `fiscal`, and `staff`, through their `CompanyDirectory` ports; `finance`, through its `OwnerDirectory`; `notification`, through its `RecipientDirectory`, for the company's name |
| `find_company_links_of_farm(farm_company_id)` | `Vec<CompanyLinkSummary>` (`link_id`, `grain_merchant_company_id`, `grain_merchant_name`, `partner_id`, `partner_removed`) of the farm's links whose two companies aren't removed (see `docs/company-links.md`) | `farming`, through its `GrainMerchantTickets` port (the ticket of a colheita); `inventory`, through its `CompanyLinkDirectory` port (the balance at the cerealista, #61); later `weighing` (#50) |
| `find_user_by_contact(contact)` | `Option<UserSummary>` (`id`, `email: Option`, `email_proven`, `phone`, `phone_proven`, `confirmed`, `confirmation_channel: Option`) of a user that is not removed, found by e-mail or phone | `auth`, through its `UserDirectory` port |
| `find_user_contacts(ids)` | `Vec<UserContact>` (`user_id`, `name`, `email: Option`, `email_proven`, `phone`, `phone_proven`) of the users that exist and are not removed | `notification`, through its `RecipientDirectory` port, for messages about a company already removed; `audit`, through its `ActorDirectory` port, `procurement`, through its `MemberDirectory` port (who chose and who decided on a purchase), and `staff`, through its `MembershipDirectory` port (who adjusted a punch or closed a month), for the users' names only |
| `find_owner_contacts(company_id)` | `Vec<UserContact>` (`user_id`, `name`, `email: Option`, `email_proven`, `phone`, `phone_proven`) of the company's owners (memberships and users not removed), even when the company is removed | `notification`, through its `RecipientDirectory` port, to tell the owners of a removed company about its purge |
| `find_current_member_ids(company_id)` | `Vec<Uuid>`, the user ids of the company's current members (memberships and users not removed), even when the company is removed; no name and no contact | `app`, for the dashboards in the company's data export, which is built after the company is removed |
| `count_owners(company_id)` | `u32`, the number of the company's owners, with the same filters as `find_owner_contacts` (memberships and users not removed, even when the company is removed); it reads no contact, so a stored contact that no longer validates never fails it | `finance`, through its `OwnerCount` port (ADR 0045 R13.7) |
| `find_company_document(company_id)` | `Option<Document>` of the company, removed or not; `None` once it is purged | `data_export`, for the .zip's name and `LEIA-ME.txt` |
| `export_company(company_id)` | the company's files for its data export, in `companhia/`: `companhia.csv` (id, name, document, kind, created at, removed at), `membros.csv` (member id, user id, name, e-mail (empty for a user without one), phone, role, permissions, created at, removed at), `parceiros.csv` (id, name, document (empty when the partner has none), phone (the main one), other phones ("Outros telefones": the partner's other phones in one cell, in their order, separated by `; `, empty when none; AC-22b), types, state registration, the address in one column per field, created at, removed at), `documentos_fiscais.csv` (the partners' fiscal documents, #139: id, partner id, unit name, document, state registration, the address in one column per field, created at, removed at; removed ones included), and `contas_de_pagamento_dos_parceiros.csv` (id, partner id, method, PIX key type, PIX key, bank code, branch, number, account kind, holder's name, holder's document, notes, primary, created at, removed at; a PIX key of type CPF/CNPJ or phone, and the holder's document, formatted as below; the bank code exactly as stored (`001`); a removed account keeps the primary it had), and `vinculos_entre_companhias.csv` (id, farm id, cerealista id, the other company's name, partner id (empty on the farm's side), created at; the links where the company is either side, see `docs/company-links.md`), in the format of `crates/data_export/docs/contents-and-format.md`, read in one `REPEATABLE READ` transaction; removed members and partners are included with the date they were removed; documents, phones, and CEPs as the screens show them (CPF `000.000.000-00`, CNPJ `00.000.000/0000-00`, alphanumeric too; a Brazilian phone as `(14) 99999-9999` or `(14) 3333-2222`, a foreign one as stored, so it keeps the formula guard's `'` in front (`'+12025550123`); CEP `00000-000`), so a spreadsheet keeps their leading zeros; permissions as the screens show them ("Todas" for an owner, "Nenhuma", or "Parceiros: Ver, Criar; Tickets: Ver", with the code for a resource without a label; `partner_payment_account` reads "Contas para pagamento dos parceiros"); it reads a removed company | `data_export`, through its `CompanyDataSource` port |

## Events

**Publishes**

| Event | When | Payload | Consumed by |
|---|---|---|---|
| `UserRegistered` | after user `register` | `user_id`, `email: Option` (`None` for a user without e-mail), `phone`, `confirmation_channel` | `auth` (sends the sign-up code) |
| `ContactChangeRequested` | after `request_contact_change` | `user_id`, `channel`, `destination` (the new contact) | `auth` (sends the code to the new contact) |
| `UserRemoved` | after user `remove` | `user_id` | `auth` (ends sessions) |
| `UserPurged` | after user `purge` and `purge_unconfirmed` | `user_id` | `auth` (deletes sessions, expires codes), `notification` (deletes deliveries), `audit` (anonymizes), and `data_export` (ends the user's access to the exports) |
| `MemberAdded` | after member `register` | `company_id`, `company_name`, `user_id` | `notification` (tells the person) |
| `MemberRemoved` | whenever an active membership ends, one per membership, in the same transaction: member `remove` (by a manager or the member leaving), `remove_employee_access` (a termination that took effect), user `remove` (one per company, beside `UserRemoved`), member `purge` and user `purge` of a membership still active (see Ended memberships) | `company_id`, `user_id`, `removed_at` (the member's `deleted_at`; the purge's time for a purge) | `dashboard` (ADR 0030 D8) and `app` (upload sessions, ADR 0029 D9, and the time clock) |
| `CompanyRemoved` | after company `remove`, and when a scheduled purge starts | `company_id` | `auth` (revokes the company's integration keys) |
| `CompanyAssistantDisabled` | after company `update_assistant` turns the assistant off (`true` to `false`); never when turning it on or when nothing changes | `company_id` | `auth` (revokes every assistant connection of the company) |
| `CompanyPurgeRequested` | after `request_purge` | `purge_request_id`, `company_id`, `user_id`, `channel`, `destination` (the owner's e-mail or phone) | `auth` (sends the confirmation code) |
| `CompanyPurgeScheduled` | after `confirm_purge` | `company_id`, `company_name`, `requested_by`, `purge_at` | `notification` (tells the owners) |
| `CompanyPurgeCanceled` | after `cancel_purge` of a scheduled request, or when `start_scheduled_purges` cancels it | `company_id`, `company_name`, `canceled_by: Option<Uuid>` | `notification` (tells the owners) |
| `CompanyExportRequested` | when a scheduled purge starts | `purge_request_id`, `company_id`, `company_name`, `requested_by`, `owner_ids: Vec<Uuid>` | `data_export` (builds the .zip) |
| `CompanyPurged` | after company `purge` | `company_id` | `weighing`, `inventory`, `finance`, `fiscal`, `procurement`, `staff`, and `auth` (purge the company's data), `audit` (clears the company's change records) and `app` (uploads in parts and outbox) |
| `PartnerPurged` | after partner `purge` | `partner_id`, `company_id` | `weighing` (unlinks aliases), `staff` (clears an employee's texts, keeps his records, deletes his photos), `inventory` (replaces the reasons of his grain-debt waivers), and `audit` (anonymizes) |
| `PartnerPaymentAccountChanged` | after a payment account's `register`, and its `update` when anything changes (see `docs/payment-accounts.md`) | `company_id`, `company_name`, `partner_id`, `partner_name`, `account_id`, `method` (as stored), `change` (`added` or `updated`), `primary` (whether it is the primary after the change), `changed_by: Option<Uuid>` (the user; `None` for an integration key) | `notification` (only records it; the bell tells the owners) |

**Ended memberships** (ADR 0030 D8): every transaction that ends a membership publishes one `MemberRemoved` per membership it ends, in that same transaction. The event is built from the transition from active to ended, never from the rows a `DELETE` returns:

- a membership already ended publishes nothing, so purging a removed member, or the old row of a member added again, publishes no event;
- `purge_unconfirmed` ends no membership (an unconfirmed user has none), and neither does a company `remove`; a company `purge` publishes only `CompanyPurged`;
- the rule binds every future path: one that ends a membership, such as `remove_employee_access` (`EmployeeTerminated`), uses the same save or publishes the same event in its transaction.

**Port** `EmployeeDirectory` (`is_linked(company_id, employee_id, user_id)`), implemented by `app` over `staff::is_employee_linked`: whether the employee is linked to the account now, for `add_employee_access`. `party::subscribers` takes it.

**Consumes**

| Event | Source module | What it does |
|---|---|---|
| `UserConfirmed` | `auth` | sets the user's `confirmed_at`, `email_proven_at` when the event's `channel` is `email`, and `phone_proven_at` when it is `whatsapp` |
| `ContactChangeConfirmed` | `auth` | applies the pending contact change (see Contact change in `docs/users.md`) |
| `CompanyPurgeConfirmed` | `auth` | schedules the purge (see `docs/company-purge.md`) |
| `CompanyExportReady` | `data_export` | purges the company (see `docs/company-purge.md`) |
| `EmployeeTerminated` | `staff` | removes the former employee's membership and publishes `MemberRemoved` (ADR 0030 D8) (see `remove_employee_access` in `docs/companies-and-members.md`) |
| `TimeClockReleased` | `staff` | adds the employee's account as a member without permissions and publishes `MemberAdded` (see `add_employee_access` in `docs/companies-and-members.md`) |

## Tables

All tables live in the `party` schema (see Migrations in `backend/docs/database.md`) and follow Table design in `backend/docs/database.md`.

| Table | Description |
|---|---|
| `party.inbox` | events already processed (see Events in `backend/docs/events-and-queries.md`) |
