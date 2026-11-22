# Module: auth

Login without passwords, confirmation of new accounts, of new contacts, and of company purges, sessions, and integration keys. It also authenticates every request for `app`.

**Not this module's responsibility:**
- User data (name, e-mail, phone, document): `party` module
- Sending e-mails and WhatsApp messages: `notification` module
- Memberships, roles, and permissions inside a company: `party` module

## Glossary

Business terms (as users say them, in Portuguese) and their names in code.

| Business term (pt-BR) | Code name |
|---|---|
| Código de acesso | `LoginCode` |
| Confirmar cadastro | `LoginCodePurpose::SignUp` |
| Entrar | `LoginCodePurpose::Login` |
| Confirmar novo e-mail ou telefone | `LoginCodePurpose::ContactChange` |
| Confirmar o pedido para apagar a empresa | `LoginCodePurpose::CompanyPurge` |
| Confirmar a exclusão definitiva da própria conta | `LoginCodePurpose::UserPurge` |
| Contato verificado | `ContactVerified` |
| Sessão | `Session` |
| Sair | end the current session |
| Sair de todos os dispositivos | end all sessions |
| Chave de integração | `IntegrationKey` |
| Revogar chave | `remove` an integration key |

## How login works

1. The user types an e-mail or a phone (`POST /auth/codes`). `auth` looks the user up in `party` through the `UserDirectory` port, after normalizing the contact with the kernel's `Email` or `Phone`.
2. If the user exists, `auth` creates a 6-digit code and publishes `LoginCodeRequested`, and `notification` sends it: by e-mail when the user typed an e-mail, by WhatsApp when they typed a phone. For a user who isn't confirmed yet, it is a `SignUp` code; otherwise, a `Login` code.
3. The response is always `202` with the same body, whether the contact exists or not, so nobody can find out who is registered by its content. Its response time may still differ when the contact exists (a code is created and an event published): accepted by the user (2026-11-22, board question 3), since sign-up already reveals a registered e-mail, phone, or document; the times are not equalized.
4. The user sends the contact and the code (`POST /auth/sessions`). If they match, `auth` marks the code as used, creates a session, and sets the session cookie. A `SignUp` code also publishes `UserConfirmed`, and `party` confirms the account. Every confirmed `SignUp` or `Login` code also publishes `ContactVerified` (see Verified contacts).
5. On every request, `app` authenticates through `auth`'s public queries (see Public queries).

## Sign-up

1. `party` registers the user as unconfirmed and publishes `UserRegistered`, with the channel the user chose for the confirmation (`email` or `whatsapp`).
2. `auth` consumes it and sends a `SignUp` code through that channel.
3. Confirming the code confirms the account and logs the user in (step 4 above).
4. Asking for a new code (`POST /auth/codes`) for an unconfirmed user sends a new `SignUp` code.
5. A user who doesn't confirm within 24 hours is purged by `party`, which frees the e-mail, phone, and document.

## Verified contacts

Decided (2026-11-22, board question 6): `party` keeps when each of a user's contacts was last proved to be theirs (`email_verified_at`, `phone_verified_at`; see Verified contacts in `crates/party/CLAUDE.md`), because member registration accepts only verified contacts. Sign-up doesn't confirm both contacts (rejected).

- A contact is verified when the user confirms a code sent to it: a `SignUp` code (the channel chosen at sign-up), a `Login` code (the contact they typed to log in), or a `CompanyPurge` or `UserPurge` code (their own e-mail or phone). In the same transaction that marks the code used, `auth` publishes `ContactVerified` (`user_id`, `channel`, `destination`).
- A `ContactChange` code verifies the new contact through `ContactChangeConfirmed`, which `party` applies (no `ContactVerified`).
- So a user verifies the contact they didn't use at sign-up by logging in with it once.

## Contact change

A user's new e-mail or phone takes effect only after the user confirms a code sent to it. `party` keeps the pending change (see Contact change in `crates/party/CLAUDE.md`); `auth` owns the code.

1. `party` publishes `ContactChangeRequested`, with the new contact in `destination`.
2. `SendContactChangeCodeUseCase` creates a `ContactChange` code for that destination and channel and publishes `LoginCodeRequested`; `notification` sends it. The Security rules apply: above the limits per destination, it sends nothing and records only the inbox entry.
3. The logged-in user sends the new contact and the code (`ConfirmContactChangeUseCase`, with `&Caller`). It accepts only an unused, unexpired `ContactChange` code of that user for that destination; anything else gets `invalid_code`, and wrong attempts count as in a login. If it matches, in one transaction: it marks the code used, ends all of the user's other sessions (the current one stays), and publishes `ContactChangeConfirmed` (`user_id`, `channel`, `destination`). `party` then changes the contact.
4. A `ContactChange` code never opens a session: `POST /auth/sessions` answers it with `invalid_code`. `POST /auth/codes` never creates one.

- The confirmation records one `ActionPerformed` (`auth.login_code.confirm_contact_change`), with `/destination` as a personal field and the user in `subject_ids`; the code never goes there.

## Company purge confirmation

An owner's request to purge a company takes effect only after the owner confirms a code. `party` keeps the request (see Purging a company in `crates/party/CLAUDE.md`); `auth` owns the code.

1. `party` publishes `CompanyPurgeRequested` (`purge_request_id`, `company_id`, `user_id`, `channel`, and the owner's own e-mail or phone as `destination`).
2. `SendCompanyPurgeCodeUseCase` creates a `CompanyPurge` code for that user, destination, and channel, keeping the request in its `purge_request_id`, and publishes `LoginCodeRequested`; `notification` sends it. The Security rules apply.
3. The logged-in owner sends the request's id and the code (`ConfirmCompanyPurgeUseCase`, `POST /auth/company-purge-confirmations`, with `&Caller`). It accepts only an unused, unexpired `CompanyPurge` code of that user for that request; anything else gets `invalid_code`, and wrong attempts count as in a login. If it matches, in one transaction, it marks the code used and publishes `CompanyPurgeConfirmed` (`purge_request_id`, `user_id`). `party` then schedules the purge.
4. A `CompanyPurge` code never opens a session, and `POST /auth/codes` never creates one.

- The confirmation records one `ActionPerformed` (`auth.login_code.confirm_company_purge`), with the user in `subject_ids`; the code never goes there.

## User purge confirmation

Decided (2026-11-22, board question 7 and its follow-up): purging one's own account (`POST /me/purge`) takes effect only after the user confirms a code, and then waits 24 hours, cancelable, like the company purge. `party` keeps the request (see Purging one's own account in `crates/party/CLAUDE.md`); `auth` owns the code. `DELETE /me` needs no code.

1. `party` publishes `UserPurgeRequested` (`purge_request_id`, `user_id`, `channel`, and the user's own e-mail or phone as `destination`).
2. `SendUserPurgeCodeUseCase` creates a `UserPurge` code for that user, destination, and channel, keeping the request in its `purge_request_id`, and publishes `LoginCodeRequested`; `notification` sends it. The Security rules apply.
3. The logged-in user sends the request's id and the code (`ConfirmUserPurgeUseCase`, `POST /auth/user-purge-confirmations`, with `&Caller`). It accepts only an unused, unexpired `UserPurge` code of that user for that request; anything else gets `invalid_code`, and wrong attempts count as in a login. If it matches, in one transaction, it marks the code used and publishes `UserPurgeConfirmed` (`purge_request_id`, `user_id`). `party` then schedules the purge for 24 hours later.
4. A `UserPurge` code never opens a session, and `POST /auth/codes` never creates one.

- The confirmation records one `ActionPerformed` (`auth.login_code.confirm_user_purge`), with the user in `subject_ids`; the code never goes there.

## Entities

### LoginCode

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| user_id | `Uuid` | |
| purpose | `LoginCodePurpose` | `SignUp`, `Login`, `ContactChange`, `CompanyPurge`, or `UserPurge` |
| purge_request_id | `Option<Uuid>` | only for `CompanyPurge` and `UserPurge`: the `party` purge request it confirms |
| channel | `Channel` (shared_kernel) | `Email` or `WhatsApp` |
| destination | `String` | the e-mail or phone it was sent to (for `ContactChange`, the new one); personal data |
| code_hash | `String` | HMAC-SHA256 of the code with the secret `AUTH_CODE_SECRET`; the code itself is never stored |
| attempts | `i16` | wrong attempts; at 5 the code stops working |
| expires_at | `DateTime<Utc>` | 10 minutes after creation |
| used_at | `Option<DateTime<Utc>>` | set when the code is confirmed; a code works only once |
| created_at | `DateTime<Utc>` | set in `new` |

### Session

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| user_id | `Uuid` | |
| token_hash | `String` | SHA-256 of the token; the token itself is never stored |
| ip | `Option<String>` | personal data |
| user_agent | `Option<String>` | personal data |
| created_at | `DateTime<Utc>` | set in `new` |
| expires_at | `DateTime<Utc>` | 30 days after creation; never extended |
| ended_at | `Option<DateTime<Utc>>` | set by logout, by "end all sessions", when the user is removed, or when the user confirms a new contact (every session but the current one) |

### IntegrationKey

The credential of a program that calls the API with no person behind it, such as the scale automation. It belongs to one company and carries a fixed list of permissions.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new`; also the public part of the key |
| company_id | `Uuid` | |
| name | `String` | required; at most 100 characters (decided 2026-11-22, board question 5: `DomainError::Invalid` on `name`, "O nome pode ter até 100 caracteres.", approved); unique within the company among keys not revoked (e.g., "Automação da balança"). The limit is checked on `register` and `update`; `restore` accepts a longer name already stored, and no database `CHECK` is added over existing rows |
| secret_hash | `String` | SHA-256 of the secret; the secret itself is never stored |
| last_four | `String` | the last 4 characters of the secret, to tell keys apart on screen |
| permissions | `Vec<Permission>` (shared_kernel) | at least one; each must exist in the catalog; see the rules below |
| created_by | `Uuid` | the user who created it |
| created_at | `DateTime<Utc>` | set in `new` |
| revoked_at | `Option<DateTime<Utc>>` | set by `remove`; a revoked key stops working at once |

- The full key is `<id>.<secret>`, where the secret is 32 random bytes in base64url. It is returned only once, in the `register` response, and can't be recovered: a lost key is revoked and replaced.
- When a key was last used is in the `audit` request records (actor `Integration`), so `auth` doesn't track it.

Rules for a key's permissions:
- A key can never carry `integration_key:*` permissions, so a program can't manage keys.
- A `Restricted` member can only create or update a key whose permissions are all among their own. The owner has no such limit.
- Owner-only operations can't be given to a key, because they aren't permissions.
- A permission of a module that doesn't serve the key's company kind is refused, in `register` and `update` (decided 2026-11-22, board question 36: `DomainError::Rule` with code `permission_not_for_company_kind`, as in `party`; a key already holding one keeps it, ignored, and an `update` that resends it is accepted).

### Value objects

- `LoginCodePurpose`, `Channel`, and `Permission`: from `shared_kernel` (`notification` also uses the first two).

## Security rules

- Codes have 6 digits, drawn uniformly from the operating system's random generator (`OsRng`), keeping leading zeros.
- A code is valid for 10 minutes and works once. Five wrong attempts invalidate it. Asking for a new code invalidates the user's previous unused codes of the same purpose.
- At most 1 code per minute and 5 per hour for the same destination. Above that, `POST /auth/codes` still answers `202` but sends nothing.
- A wrong code, an expired code, and a contact that doesn't exist all get the same answer: `DomainError::Rule` with code `invalid_code`.
- Session tokens are 32 random bytes from `OsRng`. Codes, tokens, and key secrets are compared in constant time.
- Codes, tokens, and key secrets never appear in logs, in audit records, or in any event other than `LoginCodeRequested`. The only exception: when `APP_ENV=development`, the code is also printed in the log, so `auth` can be used before `notification` exists.
- The session cookie is named `session`, with `HttpOnly`, `Secure`, `SameSite=Lax`, `Path=/`, and a `Max-Age` of 30 days.
- A daily job (`CleanUpUseCase`, actor `System`) deletes codes older than 24 hours and sessions that ended or expired more than 30 days ago.

## This module's permissions

Exported in `pub const PERMISSIONS`:

```
integration_key:create  integration_key:read  integration_key:update  integration_key:delete
```

## Usecases

### LoginCode

| Usecase | Who can | Rules |
|---|---|---|
| register | anyone | `POST /auth/codes`; see How login works and Security rules; always answers `202` |
| send_contact_change_code | `System` only | `SendContactChangeCodeUseCase`, called by the `ContactChangeRequested` subscriber; see Contact change |
| confirm_contact_change | the user themselves | `ConfirmContactChangeUseCase`, `POST /auth/contact-changes` with the new contact and the code; see Contact change |
| send_company_purge_code | `System` only | `SendCompanyPurgeCodeUseCase`, called by the `CompanyPurgeRequested` subscriber; see Company purge confirmation |
| confirm_company_purge | the user themselves | `ConfirmCompanyPurgeUseCase`, `POST /auth/company-purge-confirmations` with the request's id and the code; see Company purge confirmation |
| send_user_purge_code | `System` only | `SendUserPurgeCodeUseCase`, called by the `UserPurgeRequested` subscriber; see User purge confirmation |
| confirm_user_purge | the user themselves | `ConfirmUserPurgeUseCase`, `POST /auth/user-purge-confirmations` with the request's id and the code; see User purge confirmation |
| get / list / update / remove / purge | — | not exposed |

### Session

| Usecase | Who can | Rules |
|---|---|---|
| register | anyone with a valid code | `POST /auth/sessions`; confirms the code (`SignUp` or `Login` only), creates the session, and sets the cookie; a `SignUp` code also publishes `UserConfirmed` |
| list | the user themselves | `GET /auth/sessions`; their active sessions (not ended, not expired), never the token |
| remove | the user themselves | `DELETE /auth/sessions/{id}`; ends one of their sessions; `DELETE /auth/sessions/current` ends the current one (logout) |
| remove_all | the user themselves | `DELETE /auth/sessions`; ends all of their sessions ("sair de todos os dispositivos"); a usecase of its own, `RemoveAllSessionsUseCase` |
| get / update / purge | — | not exposed |

### IntegrationKey

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `integration_key:create` | name unique within the company (`DomainError::Rule` with code `name_in_use`, "Já existe uma chave com este nome."); see the rules for a key's permissions; the response has `data` (the key without the secret) and `key` (the full key, the only time it is shown) |
| get / list | owner or `integration_key:read` | never returns the secret |
| update | owner or `integration_key:update` | only the name and the permissions can change; see the rules for a key's permissions |
| remove | owner or `integration_key:delete` | revokes the key |
| purge | — | not exposed; keys are purged together with the company |

## Ports

Reads this module needs from other modules (see Queries between modules in `backend/CLAUDE.md`).

| Port | Methods | `app` implements it with |
|---|---|---|
| `UserDirectory` | `find_by_contact(contact)`: the user's id, e-mail, phone, and whether they are confirmed | `party::find_user_by_contact` |

## Public queries

Used by `app`: the middleware authenticates every request, and the adapters read key names for other modules.

| Query | Returns | Used by |
|---|---|---|
| `authenticate_session(token)` | the session's id and `user_id`, if the session exists, hasn't ended, and hasn't expired | `app`'s middleware |
| `authenticate_key(key)` | the key's id, `company_id`, and permissions, if the key exists and isn't revoked | `app`'s middleware |
| `find_key_names(company_id, key_ids)` | `HashMap<Uuid, String>`: the name of each of those integration keys of the company, revoked keys included; keys of other companies and unknown ids absent (U2) | `audit`, through its name directory (see The actor's name in `crates/audit/CLAUDE.md`) |

## Events

**Publishes**

| Event | When | Payload | Consumed by |
|---|---|---|---|
| `LoginCodeRequested` | a code is created, of any purpose | `user_id`, `purpose`, `channel`, `destination`, `code`, `expires_at` | `notification` (sends it); a sensitive event (see Events in `backend/CLAUDE.md`) |
| `UserConfirmed` | a `SignUp` code is confirmed | `user_id` | `party` (confirms the account) |
| `ContactChangeConfirmed` | a `ContactChange` code is confirmed | `user_id`, `channel`, `destination` | `party` (changes the contact) |
| `CompanyPurgeConfirmed` | a `CompanyPurge` code is confirmed | `purge_request_id`, `user_id` | `party` (schedules the purge) |
| `UserPurgeConfirmed` | a `UserPurge` code is confirmed | `purge_request_id`, `user_id` | `party` (schedules the purge) |
| `ContactVerified` | a `SignUp`, `Login`, `CompanyPurge`, or `UserPurge` code is confirmed | `user_id`, `channel`, `destination` | `party` (marks the contact verified) |

**Consumes**

| Event | Source module | What it does |
|---|---|---|
| `UserRegistered` | `party` | sends a `SignUp` code through the chosen channel |
| `ContactChangeRequested` | `party` | sends a `ContactChange` code to the new contact (see Contact change) |
| `CompanyPurgeRequested` | `party` | sends a `CompanyPurge` code to the owner (see Company purge confirmation) |
| `UserPurgeRequested` | `party` | sends a `UserPurge` code to the user (see User purge confirmation) |
| `UserRemoved` | `party` | ends all of the user's sessions |
| `UserPurged` | `party` | deletes the user's sessions and codes |
| `CompanyRemoved` | `party` | revokes the company's integration keys |
| `CompanyPurged` | `party` | deletes the company's integration keys |

## Tables

All tables live in the `auth` schema (see Migrations in `backend/CLAUDE.md`) and follow Table design in `backend/CLAUDE.md`.

| Table | Description |
|---|---|
| `auth.login_codes` | codes; indexes on `(user_id, created_at)` and `(destination, created_at)` for the limits; a `CHECK` that `purge_request_id` is set only, and always, for `company_purge` and `user_purge` (the `purpose` values only grow: `user_purge` is added) |
| `auth.sessions` | sessions; unique `token_hash` |
| `auth.integration_keys` | keys; unique `(company_id, name)` among keys not revoked |
| `auth.inbox` | events already processed |

## Pending (do not implement until defined)

1. **Account recovery:** decided: a user who lost access to both their e-mail and their phone contacts the platform's support, which gives the account back after checking an identity document that proves it is them. How (a platform admin, above companies) is proposed in `docs/product/features/platform-admin.md` (at the repository root), not approved yet.
