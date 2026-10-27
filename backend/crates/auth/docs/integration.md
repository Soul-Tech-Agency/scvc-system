# auth: integration

## Ports

Reads this module needs from other modules (see Queries between modules in `backend/docs/events-and-queries.md`).

| Port | Methods | `app` implements it with |
|---|---|---|
| `UserDirectory` | `find_by_contact(contact)`: the user's id, e-mail (`None` for a user without one), whether the e-mail is proven, phone, whether the phone is proven, whether they are confirmed, and the channel chosen at sign-up (`None` for users registered before it was kept) | `party::find_user_by_contact` |
| `AssistantCompanyDirectory` | `companies_of(user_id)`: `Vec<AssistantCompany>` (`company_id`, `name`, `owner`, `assistant_enabled`) of the companies the user is a current member of | `party::find_assistant_companies` |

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
| `authenticate_assistant_token(token)` | `AssistantTokenIdentity` (`connection_id`, `user_id`, `company_id`, `client_id`, `scope`, the scope's `permissions`, `resource`, `expires_at`) of a live `sca_` access token of a connection not revoked; writes the connection's `last_used_at` at most once a minute. Used by `POST /oauth/introspect` and by `app`'s authentication of assistant callers |
| `revoke_assistant_connection(company_id, connection_id)` | revokes one connection as `System` (for `app`, when the member is no longer a member) |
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
| `UserRemoved` | `party` | ends all of the user's sessions |
| `UserPurged` | `party` | deletes the user's sessions and tries, and expires their codes (see Security rules in `docs/codes-and-security.md`) |
| `CompanyRemoved` | `party` | revokes the company's integration keys |
| `CompanyPurged` | `party` | deletes the company's integration keys, revoked ones included; and, as `auth.assistant.CompanyPurged`, its assistant connections, tokens, and requests |
| `CompanyRemoved` | `party` | as `auth.assistant.CompanyRemoved`: revokes the company's assistant connections |
| `CompanyAssistantDisabled` | `party` | as `auth.assistant.CompanyAssistantDisabled`: revokes the company's assistant connections |
| `UserRemoved` | `party` | as `auth.assistant.UserRemoved`: revokes the user's assistant connections |
| `UserPurged` | `party` | as `auth.assistant.UserPurged`: deletes the user's assistant connections, tokens, and requests |

## Tables

All tables live in the `auth` schema (see Migrations in `backend/docs/database.md`) and follow Table design in `backend/docs/database.md`.

| Table | Description |
|---|---|
| `auth.inbox` | events already processed |
| `auth.assistant_*` | see Tables in `docs/assistant.md` |
