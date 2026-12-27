# Sharing links and account offers (ADR 0025 S1-A, #78)

Two companies of the same owner are linked ("vínculo de contas entre companhias"), and each one chooses which of its accounts it offers to the other. The payment with an offered account is S1-B (`docs/adr/0025-shared-company-accounts.md` at the repository root, Decision 3); this file covers the link, the offers, and who sees what. Only **names** cross companies: the other company's name and the offered accounts' names. No route answers the other company's id, an account's balance, kind, or bank data.

## Entities

- `SharingLink`: `id`, the pair in uuid order (`low_company_id < high_company_id`, so A–B is B–A), `created_by`, `created_at`, and a removal (`removed_by`, `removed_at`). `new` refuses a company linked to itself (`invalid` on `company_id`, "Escolha outra companhia."). `other_side(company)` is the other company, `None` for a company that is not a side.
- `AccountOffer`: `id`, `link_id`, `account_id`, `account_company_id` (the active company when offered), `offered_to_company_id` (the link's other side, never an input), `created_by`, `created_at`, and a withdrawal (`withdrawn_by`, `withdrawn_at`). `new` refuses a company outside the link or a removed link.

## Who may do what

| Route | Who | Checks, in order |
|---|---|---|
| `POST /sharing-links` `{ company_id }` | a user who is an owner of the active company and of `company_id` | `require_user` and `require_owner` (403); `OwnerDirectory::is_owner(company_id, user)` (403, the same answer for not an owner there, not a member there, and no such company); the active company itself (422 `invalid`, `company_id`); a live link of the pair (409 `company_link_exists`, "Estas companhias já estão vinculadas.") |
| `DELETE /sharing-links/{id}` | an owner of either side | 403; a link of which the active company is not a side, or removed: 404. Soft: the link and its live offers in one commit (204) |
| `POST /sharing-links/{id}/offers` `{ account_id }` | an owner of the account's company (the active one) | 403; link 404; the account not the active company's, or removed: 404; the companies no longer share an owner: 422 `link_owner_not_shared` ("As companhias não têm mais um dono em comum."); a live offer of the account on the link: 409 `account_already_offered` ("Esta conta já está oferecida a esta companhia."). Answers 201 with the link |
| `DELETE /sharing-links/{id}/offers/{account_id}` | an owner of the account's company | 403; link 404; no live offer of an own account on the link: 404. Soft (204). It also withdraws the offer of an account removed since (that offer is listed nowhere and cannot be used) |
| `GET /sharing-links` | an owner | the live links of the active company, `created_at` DESC, `id` DESC: `id`, `other_company.name`, `shared_owner`, `created_at`, `offered_by_us` and `offered_to_us` (`account_id`, `account_name`, by account name). A link whose other company is removed is left out, and so is the offer of a removed account (a removed account is no longer offered). While `shared_owner` is `false`, `offered_to_us` is `[]` (Delta 6); the flag, the name and `offered_by_us` stay |
| `GET /offered-accounts` | an owner or `shared_account:use` | the live offers to the active company on live links whose companies still share an owner (`share_an_owner`), of accounts not removed: `account_id`, `account_name`, `company_name`, ordered by company name, then account name |

Restoring a removed account (`POST /accounts/{id}/restore`, owner or `account:delete`) withdraws its live offers on every link in the same commit, by the user who restores it: the account comes back without sharing, and the owner offers it again. Payments already made with it don't change and read the same in both companies. An account with a live offer is restored only by a user (an integration key gets 403); without one, a key restores it as any other caller. The route is mounted by `sharing_router`.

Bodies are `deny_unknown_fields` (400 on any other field). Integration keys, `System` and the assistant never write a link or an offer: `require_user`, and the four write operations are `closed` in `assistant-operations.txt`; the two lists are `full_read` (Delta 6).

`shared_account:use` ("Usar conta de outra companhia") is granted only by an owner (party) and never to an integration key (auth): `shared_kernel::value_objects::OWNER_GRANTED_PERMISSIONS`, re-exported by this crate.

## Concurrency (ADR 0025 Delta 3a, DBA Addendum 2)

The writes go through the `UnitOfWork`: `Changes.sharing_links` and `Changes.account_offers` are written first in `commit`, before any account row (global order: link, then offer, then account).
- A new link is an `INSERT`; two at the same time meet at `sharing_links_live_uq` (409 `company_link_exists`).
- A link removal `UPDATE`s the live link (none: 409), then withdraws its live offers (`FOR UPDATE` in id order).
- A new offer is one `INSERT ... SELECT` from the link and the account, `FOR SHARE OF l, a`, with the target computed from the link. No row (the link removed meanwhile, or the account removed or not the company's) or the account FK (`23503`) answers 404; `account_offers_live_uq` answers 409 `account_already_offered`. A link removal waits for the insert and then withdraws the new offer.
- An offer withdrawal locks the link `FOR SHARE`, then updates the live offer (none: 409).
- An account `restore` withdraws the account's live offers in link order, each as above, before the account row; an offer withdrawn meanwhile answers 409.
- An account `purge` deletes the account's offers, withdrawn ones included, at the top of the commit, before the account (`account_offers_account` is a plain FK).
- The company purge (`CompanyPurged`) first locks the links where the company is a side (`ORDER BY id FOR UPDATE`, so two purges at once never take them in opposite orders), then deletes them; their offers, of either company, follow by the link's `ON DELETE CASCADE`; then the accounts.

## Audit

Each write records one `ActionPerformed` per company, the active company's first, each with its own `company_id` and the other company's **name** (`other_company_name`), never its id: `finance.sharing_link.create` / `.remove` (entity `sharing_link`; the removal lists `withdrawn_offer_ids`) and `finance.account_offer.create` / `.remove` (entity `account_offer`; a restore writes one `.remove` pair per offer withdrawn, after `finance.account.restore`; `account_name` marked personal; `account_id` only in the account company's copy).

## Tables

| Table | Description |
|---|---|
| `finance.sharing_links` | the links; one live link per pair (`sharing_links_live_uq`) |
| `finance.account_offers` | the offers; one live offer per account and target company (`account_offers_live_uq`); `(account_id, account_company_id)` references `finance.accounts (id, company_id)` (`accounts_id_company_key`) |

## Not yet (other slices)

The payment with an offered account and its reversal are in `docs/intercompany-payments.md` (S1-B). The export of links and offers (S3) is `export_sharing` (see Public queries in `docs/integration.md`). Removing a company, before its purge, changes no row here: its links and offers are out of the lists, new payments and the paying company's reversal answer 422 `account_not_offered`, and past payments read the same (S4). The assistant's gate (S5) is not built.
