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
| Confirmar o pedido para apagar a companhia | `LoginCodePurpose::CompanyPurge` |
| Sessão | `Session` |
| Sair | end the current session |
| Sair de todos os dispositivos | end all sessions |
| Chave de integração | `IntegrationKey` |
| Revogar chave | `remove` an integration key |

## How login works

1. The user types an e-mail or a phone (`POST /auth/codes`). `auth` looks the user up in `party` through the `UserDirectory` port, after normalizing the contact with the kernel's `Email` or `Phone`.
2. If the user exists, `auth` creates a 6-digit code and publishes `LoginCodeRequested`, and `notification` sends it: by e-mail when the user typed an e-mail, by WhatsApp when they typed a phone. For a user who isn't confirmed yet, it is a `SignUp` code; otherwise, a `Login` code.
3. The response is always `202` with the same body, whether the contact exists or not, so nobody can find out who is registered.
4. The user sends the contact and the code (`POST /auth/sessions`). If they match, `auth` marks the code as used, creates a session, and sets the session cookie. A `SignUp` code also publishes `UserConfirmed`, and `party` confirms the account.
   - The contact may be either one of the user's (the e-mail or the phone), whichever the code went to; only the user's newest usable `SignUp` or `Login` code is checked.
   - Every try is counted on that code before it is compared, atomically, so parallel guesses can never get more than 5 tries, and is audited as `auth.login_code.attempt` (the code never goes there).
   - Every try also counts towards the user's cap of wrong tries (see Security rules). While the user is capped, the answer is exactly the one of a wrong code.
5. On every request, `app` authenticates through `auth`'s public queries (see Public queries).

## Sign-up

1. `party` registers the user as unconfirmed and publishes `UserRegistered`, with the channel the user chose for the confirmation (`email` or `whatsapp`).
2. `auth` consumes it and sends a `SignUp` code through that channel.
3. Confirming the code confirms the account and logs the user in (step 4 above).
4. Asking for a new code (`POST /auth/codes`) for an unconfirmed user sends a new `SignUp` code.
5. A user who doesn't confirm within 24 hours is purged by `party`, which frees the e-mail, phone, and document.

## Contact change

A user's new e-mail or phone takes effect only after the user confirms a code sent to it. `party` keeps the pending change (see Contact change in `crates/party/CLAUDE.md`); `auth` owns the code.

1. `party` publishes `ContactChangeRequested`, with the new contact in `destination`.
2. `SendContactChangeCodeUseCase` creates a `ContactChange` code for that destination and channel and publishes `LoginCodeRequested`; `notification` sends it. The Security rules apply: above the limits per destination, it sends nothing and records only the inbox entry. The code's `created_at` is the event's `occurred_at` (when the user asked), so the newest code is the one of the last request even when two requests are handled in swapped order; it still expires 10 minutes after it is generated.
3. The logged-in user sends the new contact and the code (`ConfirmContactChangeUseCase`, with `&Caller`). Only the user's newest `ContactChange` code is checked, and only if it is unused, unexpired, and went to that contact. A contact other than the one that code went to answers `invalid_code` without counting an attempt; a wrong code on the right contact counts the attempt as in a login. While the user is capped (see Security rules), it answers `too_many_attempts`. If it matches, in one transaction: it marks the code used, ends all of the user's other sessions (the current one stays), and publishes `ContactChangeConfirmed` (`user_id`, `channel`, `destination`). `party` then changes the contact.
4. A `ContactChange` code never opens a session: `POST /auth/sessions` answers it with `invalid_code`. `POST /auth/codes` never creates one.

- The confirmation records one `ActionPerformed` (`auth.login_code.confirm_contact_change`), with `/destination` as a personal field and the user in `subject_ids`; the code never goes there.

## Company purge confirmation

An owner's request to purge a company takes effect only after the owner confirms a code. `party` keeps the request (see Purging a company in `crates/party/CLAUDE.md`); `auth` owns the code.

1. `party` publishes `CompanyPurgeRequested` (`purge_request_id`, `company_id`, `user_id`, `channel`, and the owner's own e-mail or phone as `destination`).
2. `SendCompanyPurgeCodeUseCase` creates a `CompanyPurge` code for that user, destination, and channel, keeping the request in its `purge_request_id`, and publishes `LoginCodeRequested`; `notification` sends it. The Security rules apply. As in a contact change, the code's `created_at` is the event's `occurred_at` (when the owner asked), so the newest code of a request is the one asked last even when two are handled in swapped order; it still expires 10 minutes after it is generated.
3. The logged-in owner sends the request's id and the code (`ConfirmCompanyPurgeUseCase`, `POST /auth/company-purge-confirmations`, with `&Caller`). The newest code is per purge request: only the user's newest `CompanyPurge` code for that request is checked, and only if it is unused and unexpired, so an owner confirms the purges of two companies independently. A request with no code of that user answers `invalid_code` without counting an attempt; a wrong code counts the attempt as in a login. While the user is capped (see Security rules), it answers `too_many_attempts`. If it matches, in one transaction, it marks the code used and publishes `CompanyPurgeConfirmed` (`purge_request_id`, `user_id`). `party` then schedules the purge.
4. A `CompanyPurge` code never opens a session, and `POST /auth/codes` never creates one.

- The confirmation records one `ActionPerformed` (`auth.login_code.confirm_company_purge`), with the user in `subject_ids`; the code never goes there.

## Entities

### LoginCode

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| user_id | `Uuid` | |
| purpose | `LoginCodePurpose` | `SignUp`, `Login`, `ContactChange`, or `CompanyPurge` |
| purge_request_id | `Option<Uuid>` | only for `CompanyPurge`: the `party` purge request it confirms |
| channel | `Channel` (shared_kernel) | `Email` or `WhatsApp` |
| destination | `String` | the e-mail or phone it was sent to (for `ContactChange`, the new one); personal data |
| code_hash | `String` | HMAC-SHA256 of the code with the secret `AUTH_CODE_SECRET`; the code itself is never stored |
| attempts | `i16` | tries, each counted before the code is compared; at 5 the code stops working, so five wrong tries invalidate it (a right try uses the code) |
| expires_at | `DateTime<Utc>` | 10 minutes after the code is generated |
| used_at | `Option<DateTime<Utc>>` | set when the code is confirmed; a code works only once |
| created_at | `DateTime<Utc>` | set in `new`; for a `ContactChange` or `CompanyPurge` code, the `occurred_at` of its `ContactChangeRequested` or `CompanyPurgeRequested` (never later than when the code is generated), which decides which code is the newest (see Contact change and Company purge confirmation) |

### Session

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| user_id | `Uuid` | |
| token_hash | `String` | SHA-256 of the token; the token itself is never stored |
| ip | `Option<String>` | personal data; trimmed, with control characters stripped |
| user_agent | `Option<String>` | personal data; trimmed, with control characters stripped, and cut at 500 characters (a technical guard) |
| created_at | `DateTime<Utc>` | set in `new` |
| expires_at | `DateTime<Utc>` | 30 days after creation; never extended |
| ended_at | `Option<DateTime<Utc>>` | set by logout, by "end all sessions", when the user is removed, or when the user confirms a new contact (every session but the current one) |

### IntegrationKey

The credential of a program that calls the API with no person behind it, such as the scale automation. It belongs to one company and carries a fixed list of permissions.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new`; also the public part of the key |
| company_id | `Uuid` | |
| name | `String` | required; at most 200 characters, without control characters, with party's messages for names (a technical guard); unique within the company among keys not revoked (e.g., "Automação da balança") |
| secret_hash | `String` | SHA-256 of the secret; the secret itself is never stored |
| last_four | `String` | the last 4 characters of the secret, to tell keys apart on screen |
| permissions | `Vec<Permission>` (shared_kernel) | at least one; each must exist in the catalog; see the rules below |
| created_by | `Uuid` | the user who created it |
| created_at | `DateTime<Utc>` | set in `new` |
| revoked_at | `Option<DateTime<Utc>>` | set by `remove`; a revoked key stops working at once, and is never changed again (an update read before the revocation is refused) |

- The full key is `<id>.<secret>`, where the secret is 32 random bytes in base64url. It is returned only once, in the `register` response, and can't be recovered: a lost key is revoked and replaced.
- When a key was last used is in the `audit` request records (actor `Integration`), so `auth` doesn't track it.

Rules for a key's permissions:
- A key can never carry `integration_key:*` permissions, so a program can't manage keys.
- A `Restricted` member can only create or update a key whose permissions are all among their own. The owner has no such limit.
- Owner-only operations can't be given to a key, because they aren't permissions.

### Value objects

- `LoginCodePurpose`, `Channel`, and `Permission`: from `shared_kernel` (`notification` also uses the first two).

## Security rules

- Codes have 6 digits, drawn uniformly from the operating system's random generator (`OsRng`), keeping leading zeros.
- A code is valid for 10 minutes and works once. Five wrong attempts invalidate it. Asking for a new code invalidates the user's previous unused codes of the same purpose: only the newest code of a user and purpose can be confirmed. For `CompanyPurge`, the newest code is per purge request (user, purpose, and `purge_request_id`), so the codes of two requests don't replace each other.
- At most 1 code per minute and 5 per hour for the same destination. The limit counts the codes of every purpose sent to that destination (`SignUp`, `Login`, `ContactChange`, and `CompanyPurge` together). Above that, `POST /auth/codes` still answers `202` but sends nothing, and the subscribers send nothing and record only the inbox entry.
- On top of that, at most 20 codes per user in any rolling 24 hours, across destinations and purposes, with the same outcome above it. Like the limits per destination, it is checked under locks taken in a fixed order (the destination, the user, then the user's tries), so parallel requests can't pass it.
- At most 20 wrong tries per user in any rolling 24 hours, across the codes of every purpose. Every try is recorded in `auth.login_code_attempts` (user, code, and time) in the same transaction that counts it on the code, under a lock per user, so parallel tries can't pass the cap. When a code is used, every try recorded for it is removed in the transaction that uses it, so neither the right try nor parallel submissions of the right code count. This also forgives the user's wrong tries on that same code, which is accepted: whoever holds the right code is done anyway, so it can't be used to reset the count. Once the user has 20 in the last 24 hours, every confirmation of that user is refused without comparing the code and without counting a try on it, until the oldest of them is more than 24 hours old.
- While the user is at either cap (20 codes or 20 wrong tries in the last 24 hours), code requests send nothing, for every purpose: `POST /auth/codes` answers the uniform `202`, and the subscribers record only the inbox entry. The check takes the same locks in the same order (the destination, the user, then the user's tries), so a code is never sent past a cap.
- What a capped user sees:
  - `POST /auth/sessions` (no login yet): exactly the answer of a wrong code (`invalid_code`), so the cap never tells whether a contact has an account. `POST /auth/codes` keeps the uniform `202` and sends nothing.
  - `POST /auth/contact-changes` and `POST /auth/company-purge-confirmations` (logged in, so not an oracle): `too_many_attempts` when the user reached the cap of wrong tries, and also when the user reached the cap of codes and has no code to check: the code of the last request was never sent, or, for a contact change, the user typed a contact other than the one their valid code went to. A code sent before the cap of codes was reached can still be confirmed with its own contact.
- Reaching a cap sends no notification to the user for now: it would need a new notification template. Known risk, open in Pending: an anonymous outsider who knows a user's e-mail or phone can lock that user out of every code confirmation for 24 hours with about 25 requests (asking for codes for that contact and sending wrong ones until the user has 20 wrong tries), and repeat it every day. The limits per destination never did this: they only hold back new codes for up to an hour.
- A wrong code, an expired code, and a contact that doesn't exist all get the same answer: `DomainError::Rule` with code `invalid_code`.
- Session tokens are 32 random bytes from `OsRng`. Codes, tokens, and key secrets are compared in constant time.
- Codes, tokens, and key secrets never appear in logs, in audit records, or in any event other than `LoginCodeRequested`. The `Debug` of every request or response body that carries one (`POST /auth/sessions`, `/auth/contact-changes`, `/auth/company-purge-confirmations`, and the new key of `POST /integration-keys`) shows it as `[redacted]`, and leaves out the contact. The only exception: when `APP_ENV=development`, the code is also printed in the log, so `auth` can be used before `notification` exists.
- The session cookie is named `session`, with `HttpOnly`, `Secure`, `SameSite=Lax`, `Path=/`, and a `Max-Age` of 30 days.
- An answer that carries a key secret or sets the session cookie (`POST /integration-keys`, `POST /auth/sessions`) has `Cache-Control: no-store` and `Pragma: no-cache`, so no cache keeps it.
- A daily job (`CleanUpUseCase`, actor `System`) deletes codes and tries older than 24 hours and sessions that ended or expired more than 30 days ago.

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
| send_sign_up_code | `System` only | `SendSignUpCodeUseCase`, called by the `UserRegistered` subscriber: a `SignUp` code through the channel the user chose; the Security rules apply (above the limits it sends nothing and records only the inbox entry) |
| send_contact_change_code | `System` only | `SendContactChangeCodeUseCase`, called by the `ContactChangeRequested` subscriber; see Contact change |
| confirm_contact_change | the user themselves | `ConfirmContactChangeUseCase`, `POST /auth/contact-changes` with the new contact and the code; see Contact change |
| send_company_purge_code | `System` only | `SendCompanyPurgeCodeUseCase`, called by the `CompanyPurgeRequested` subscriber; see Company purge confirmation |
| confirm_company_purge | the user themselves | `ConfirmCompanyPurgeUseCase`, `POST /auth/company-purge-confirmations` with the request's id and the code; see Company purge confirmation |
| get / list / update / remove / purge | — | not exposed |

### Session

| Usecase | Who can | Rules |
|---|---|---|
| register | anyone with a valid code | `POST /auth/sessions`; confirms the code (`SignUp` or `Login` only), creates the session, and sets the cookie; a `SignUp` code also publishes `UserConfirmed` |
| list | the user themselves | their active sessions (not ended, not expired), never the token; paginated (`page`, `per_page`), newest first |
| remove | the user themselves | ends one of their sessions; `DELETE /auth/sessions/current` ends the current one (logout) |
| remove_all | the user themselves | ends all of their sessions ("sair de todos os dispositivos"); a usecase of its own, `RemoveAllSessionsUseCase` |
| end_of_user | `System` only | `EndUserSessionsUseCase`, called by the `UserRemoved` subscriber: ends all of the user's active sessions; one `ActionPerformed` (`auth.user_removed`) with the count |
| purge_user_credentials | `System` only | `PurgeUserCredentialsUseCase`, called by the `UserPurged` subscriber: deletes the user's sessions, codes, and tries; one `ActionPerformed` (`auth.user_purged`) with the counts |
| get / update / purge | — | not exposed |

### IntegrationKey

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `integration_key:create` | name unique within the company; see the rules for a key's permissions; the response has `data` (the key without the secret) and `key` (the full key, the only time it is shown) |
| get / list | owner or `integration_key:read` | never returns the secret |
| update | owner or `integration_key:update` | only the name and the permissions can change; see the rules for a key's permissions |
| remove | owner or `integration_key:delete` | revokes the key |
| revoke_of_company | `System` only | `RevokeCompanyKeysUseCase`, called by the `CompanyRemoved` subscriber: revokes every key of the company; one `ActionPerformed` (`auth.company_removed`) with the count |
| purge_of_company | `System` only | `PurgeCompanyKeysUseCase`, called by the `CompanyPurged` subscriber: deletes every key of the company, revoked ones included (the keys are all `auth` keeps of a company); one `ActionPerformed` (`auth.company_purged`) with the count; without keys it records only the inbox entry |
| purge | — | not exposed; keys are purged together with the company |

## Routes

| Usecases | Routes |
|---|---|
| login code register | `POST /auth/codes` (202, always the same body) |
| login code confirm_contact_change | `POST /auth/contact-changes` (200), with `{ "email", "code" }` or `{ "phone", "code" }`; answers `channel` and `destination` of the confirmed contact; needs the `session` cookie, whose session is the one kept |
| login code confirm_company_purge | `POST /auth/company-purge-confirmations` (200), with `{ "purge_request_id", "code" }`; answers the confirmed `purge_request_id`; needs a logged-in user |
| session register (log in) | `POST /auth/sessions` (201, sets the `session` cookie) |
| session list | `GET /auth/sessions`; each item has `current: true` when it is the session of the request |
| session remove | `DELETE /auth/sessions/{id}`; `DELETE /auth/sessions/current` ends the session of the request (logout); both clear the cookie when they end the session of the request |
| session remove_all | `DELETE /auth/sessions`: ends every session of the user, the one of the request included, and clears the cookie |
| integration key register, list, get, update, remove | `POST /integration-keys` (201, `data` and `key`), `GET /integration-keys`, `GET /integration-keys/{id}`, `PATCH /integration-keys/{id}`, `DELETE /integration-keys/{id}`; they act on the active company |

- `PATCH` bodies carry only the fields that change; an unknown field answers 400 `bad_request`. An update that changes nothing writes nothing and records no `ActionPerformed`.
- `POST /auth/contact-changes` takes exactly one of `email` or `phone`, plus `code`; anything else (neither, both, or another field) answers 400 `bad_request`.
- `POST /auth/company-purge-confirmations` takes exactly `purge_request_id` and `code`; a missing or unknown field answers 400 `bad_request`.
- The `/auth/*` routes take only the `Caller`, so they ignore `X-Company-Id`.

## Errors

The codes this module answers besides the kernel's (see Errors in `backend/CLAUDE.md`):

| Code | Status | Message | When |
|---|---|---|---|
| `invalid_code` | 422 | Código incorreto ou vencido. Confira os números ou peça um novo código. | `POST /auth/sessions` with a wrong, expired, used, or replaced code, a code of another purpose, or a contact without an account (see Security rules); `POST /auth/contact-changes` with a wrong, expired, used, or replaced `ContactChange` code, or a contact other than the one the user's newest `ContactChange` code went to; `POST /auth/company-purge-confirmations` with a wrong, expired, used, or replaced `CompanyPurge` code, or a request for which the user has no `CompanyPurge` code |
| `too_many_attempts` | 429 | Muitas tentativas. Tente de novo mais tarde. | `POST /auth/contact-changes` and `POST /auth/company-purge-confirmations` while the user has 20 wrong tries in the last 24 hours, or 20 codes in the last 24 hours and no code to check (see Security rules); never on `POST /auth/sessions`, which answers `invalid_code` |
| `integration_key_name_in_use` | 409 | Já existe uma chave de integração com este nome nesta companhia. | integration key `register` or `update` with the name of another key of the company, not revoked |

- `too_many_attempts` is the kernel's `UseCaseError::RateLimited`, so it answers 429 with its own code, unlike the 429 `too_many_requests` of `app`'s limit per IP.
- The 409 answers carry no `field`. Two requests at the same time can still get the kernel's generic 409 `conflict` from the database's unique index.
- A `Restricted` member breaking the rules for a key's permissions gets 403 `forbidden`.

## Ports

Reads this module needs from other modules (see Queries between modules in `backend/CLAUDE.md`).

| Port | Methods | `app` implements it with |
|---|---|---|
| `UserDirectory` | `find_by_contact(contact)`: the user's id, e-mail, phone, and whether they are confirmed | `party::find_user_by_contact` |

## Public queries

The first two are used by `app`'s middleware to authenticate every request.

| Query | Returns |
|---|---|
| `authenticate_session(token)` | the session's id and `user_id`, if the session exists, hasn't ended, and hasn't expired |
| `authenticate_key(key)` | the key's id, `company_id`, and permissions, if the key exists and isn't revoked |
| `find_integration_keys(company_id, ids)` | `Vec<IntegrationKeySummary>` (`id`, `name`) of the company's keys, revoked ones included; used by `audit`, through its `ActorDirectory` port, to name who did each record |

## Events

**Publishes**

| Event | When | Payload | Consumed by |
|---|---|---|---|
| `LoginCodeRequested` | a code is created, of any purpose | `user_id`, `purpose`, `channel`, `destination`, `code`, `expires_at` | `notification` (sends it); a sensitive event (see Events in `backend/CLAUDE.md`) |
| `UserConfirmed` | a `SignUp` code is confirmed | `user_id` | `party` (confirms the account) |
| `ContactChangeConfirmed` | a `ContactChange` code is confirmed | `user_id`, `channel`, `destination` | `party` (changes the contact) |
| `CompanyPurgeConfirmed` | a `CompanyPurge` code is confirmed | `purge_request_id`, `user_id` | `party` (schedules the purge) |

**Consumes**

| Event | Source module | What it does |
|---|---|---|
| `UserRegistered` | `party` | sends a `SignUp` code through the chosen channel |
| `ContactChangeRequested` | `party` | sends a `ContactChange` code to the new contact (see Contact change) |
| `CompanyPurgeRequested` | `party` | sends a `CompanyPurge` code to the owner (see Company purge confirmation) |
| `UserRemoved` | `party` | ends all of the user's sessions |
| `UserPurged` | `party` | deletes the user's sessions, codes, and tries |
| `CompanyRemoved` | `party` | revokes the company's integration keys |
| `CompanyPurged` | `party` | deletes the company's integration keys, revoked ones included |

## Tables

All tables live in the `auth` schema (see Migrations in `backend/CLAUDE.md`) and follow Table design in `backend/CLAUDE.md`.

| Table | Description |
|---|---|
| `auth.login_codes` | codes; indexes on `(user_id, created_at)` and `(destination, created_at)` for the limits per user and per destination; a `CHECK` that `purge_request_id` is set only, and always, for `company_purge` |
| `auth.login_code_attempts` | the tries of every code (user, code, and time), for the cap of wrong tries; the tries of a code are removed when the code is used; index on `(user_id, attempted_at)`; no foreign key to `auth.login_codes`, because a try counts for 24 hours from when it was made and may outlive its code |
| `auth.sessions` | sessions; unique `token_hash` |
| `auth.integration_keys` | keys; unique `(company_id, name)` among keys not revoked |
| `auth.inbox` | events already processed |

## Pending (do not implement until defined)

1. **Account recovery:** decided: a user who lost access to both their e-mail and their phone contacts the platform's support, which gives the account back after checking an identity document that proves it is them. How (a platform admin, above companies) is proposed in `docs/product/features/platform-admin.md` (at the repository root), not approved yet.
2. **Account enumeration (SEC-04):** part of the open question about sign-up enumeration: whether to equalize the timing of login confirmations for unknown, capped and wrong-code cases. Today `POST /auth/sessions` gives the same answer in all three, but not in the same time.
3. **Lock-out by an outsider (R-01):** the caps of 20 codes and 20 wrong tries per user let an anonymous outsider who knows a contact lock that user out for 24 hours, every day (see Security rules). Count wrong tries per network with a higher per-user ceiling, notify the user when a cap is reached, or use longer codes?
