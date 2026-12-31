# auth: integration

## Ports

Reads this module needs from other modules (see Queries between modules in `backend/docs/events-and-queries.md`).

| Port | Methods | `app` implements it with |
|---|---|---|
| `UserDirectory` | `find_by_contact(contact)`: the user's id, e-mail (`None` for a user without one), whether the e-mail is proven, phone, whether the phone is proven, whether they are confirmed, and the channel chosen at sign-up (`None` for users registered before it was kept) | `party::find_user_by_contact` |
| `AssistantCompanyDirectory` | `companies_of(user_id)`: `Vec<AssistantCompany>` (`company_id`, `name`, `owner`, `assistant_enabled`) of the companies the user is a current member of; `company_names(company_ids)`: `Vec<AssistantCompanyName>` (`company_id`, `name`) of the given companies that still exist, member or not (names in the member's connections list and the consent's `replaces_connection`) | `party::find_assistant_companies`, `party::find_companies` |

## Gateways

| Gateway | Does | `app` builds it with |
|---|---|---|
| `ClientMetadataGateway` | `fetch(client_id)`: the assistant client's metadata document (CIMD), see `docs/assistant.md` | `auth::HttpClientMetadataGateway::new()` |

## Public queries

The first two are used by `app`'s middleware to authenticate every request.

| Query | Returns |
|---|---|
| `authenticate_session(token)` | the session's id and `user_id`, if the session exists, hasn't ended, and hasn't expired |
| `authenticate_key(key)` | the key's id, `company_id`, and permissions, if the key exists and isn't revoked |
| `authenticate_assistant_token(token)` | `AssistantTokenIdentity` (`connection_id`, `user_id`, `client_id`, `resource`, `expires_at`, `ever_multi_company`: the connection ever had more than one company row (the stored `ever_multi_company` flag, set when a second row is inserted and never cleared, so removed or purged rows still count), and `companies`: the active rows as `AssistantTokenCompany` (`row_id`, `company_id`, `scope`, the scope's fixed `permissions`, empty for `full`), oldest first, never empty) of a live `sca_` access token of a connection not revoked with at least one active row; `None` otherwise; writes the connection's `last_used_at` at most once a minute. Used by `POST /oauth/introspect` and by `app`'s authentication of assistant callers, which picks the row of the request's company (ADR 0005, Decision 2) |
| `record_assistant_company_use(row_id)` | writes the row's `last_used_at` at most once a minute, only on an active row (for `app`, after picking the request's company) |
| `remove_assistant_connection_company(request_id, connection_id, row_id, reason)` | as `System`, in one transaction: locks the connection, removes the row with `reason` (`AssistantCompanyRemovalReason`; `app` uses `MembershipLost` or `CompanyDisabled`, on definitive answers only), repoints the legacy mirror, and revokes the connection (`no_company`) when no active row is left; one `auth.assistant_connection.remove_company` (and `revoke`) action under the removed company. Answers `AssistantCompanyRemoval`: `NotActive` (nothing changed), `Removed`, or `ConnectionRevoked`; an error removes nothing |
| `assistant_scope_permissions()` and `ASSISTANT_NEVER_GRANTED` | the scope catalog and the permissions never granted, for `app`'s catalog test |
| `find_integration_keys(company_id, ids)` | `Vec<IntegrationKeySummary>` (`id`, `name`) of the company's keys, revoked ones included; used by `audit`, through its `ActorDirectory` port, to name who did each record |

## Events

**Publishes**

| Event | When | Payload | Consumed by |
|---|---|---|---|
| `LoginCodeRequested` | a code is created, of any purpose | `user_id`, `purpose`, `channel`, `destination`, `code`, `expires_at` | `notification` (sends it); a sensitive event (see Events in `backend/docs/events-and-queries.md`) |
| `UserConfirmed` | a `SignUp` code is confirmed | `user_id`, `channel` (the code's) | `party` (confirms the account; an `email` channel also proves the e-mail) |
| `ContactChangeConfirmed` | a `ContactChange` code is confirmed | `user_id`, `channel`, `destination` | `party` (changes the contact) |
| `CompanyPurgeConfirmed` | a `CompanyPurge` code is confirmed | `purge_request_id`, `user_id` | `party` (schedules the purge) |

**Consumes**

| Event | Source module | What it does |
|---|---|---|
| `UserRegistered` | `party` | sends a `SignUp` code through the chosen channel |
| `ContactChangeRequested` | `party` | sends a `ContactChange` code to the new contact (see Contact change in `docs/confirmations.md`) |
| `CompanyPurgeRequested` | `party` | sends a `CompanyPurge` code to the owner (see Company purge confirmation in `docs/confirmations.md`) |
| `UserRemoved` | `party` | as `auth.assistant.UserRemoved`: revokes the user's assistant connections (`user_removed`) |
| `UserPurged` | `party` | deletes the user's sessions, tries, login activity, and login warning, and expires their codes (see Security rules in `docs/codes-and-security.md`) |
| `CompanyRemoved` | `party` | as `auth.assistant.CompanyRemoved`: removes the company's rows from assistant connections (`company_removed`); a connection left without an active row is revoked (`no_company`) |
| `CompanyPurged` | `party` | deletes the company's integration keys, revoked ones included; and, as `auth.assistant.CompanyPurged`, the company's rows in assistant connections (a connection left with no row at all is deleted with its tokens; a mirror on the company is repointed or NULLed), its confirmations, and the requests that named it |
| `CompanyRemoved` | `party` | as `auth.assistant.CompanyRemoved`: revokes the company's assistant connections |
| `CompanyAssistantDisabled` | `party` | as `auth.assistant.CompanyAssistantDisabled`: removes the company's rows from assistant connections (`company_disabled`); a connection left without an active row is revoked (`no_company`) |
| `UserRemoved` | `party` | as `auth.assistant.UserRemoved`: revokes the user's assistant connections |
| `UserPurged` | `party` | as `auth.assistant.UserPurged`: deletes the user's assistant connections, tokens, and requests |

## Tables

All tables live in the `auth` schema (see Migrations in `backend/docs/database.md`) and follow Table design in `backend/docs/database.md`.

| Table | Description |
|---|---|
| `auth.inbox` | events already processed |
| `auth.assistant_*` | see Tables in `docs/assistant.md` |
