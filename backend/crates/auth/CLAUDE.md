# Module: auth

Login without passwords, confirmation of new accounts, sessions, and integration keys. It also authenticates every request for `app`.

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
5. On every request, `app` authenticates through `auth`'s public queries (see Public queries).

## Sign-up

1. `party` registers the user as unconfirmed and publishes `UserRegistered`, with the channel the user chose for the confirmation (`email` or `whatsapp`).
2. `auth` consumes it and sends a `SignUp` code through that channel.
3. Confirming the code confirms the account and logs the user in (step 4 above).
4. Asking for a new code (`POST /auth/codes`) for an unconfirmed user sends a new `SignUp` code.
5. A user who doesn't confirm within 24 hours is purged by `party`, which frees the e-mail, phone, and document.

## Entities

### LoginCode

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| user_id | `Uuid` | |
| purpose | `LoginCodePurpose` | `SignUp` or `Login` |
| channel | `Channel` (shared_kernel) | `Email` or `WhatsApp` |
| destination | `String` | the e-mail or phone it was sent to; personal data |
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
| ended_at | `Option<DateTime<Utc>>` | set by logout, by "end all sessions", or when the user is removed |

### IntegrationKey

The credential of a program that calls the API with no person behind it, such as the scale automation. It belongs to one company and carries a fixed list of permissions.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new`; also the public part of the key |
| company_id | `Uuid` | |
| name | `String` | required; unique within the company among keys not revoked (e.g., "Automação da balança") |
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

### Value objects

- `LoginCodePurpose`, `Channel`, and `Permission`: from `shared_kernel` (`notification` also uses the first two).

## Security rules

- Codes have 6 digits, drawn uniformly from the operating system's random generator (`OsRng`), keeping leading zeros.
- A code is valid for 10 minutes and works once. Five wrong attempts invalidate it. Asking for a new code invalidates the user's previous unused codes.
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
| get / list / update / remove / purge | — | not exposed |

### Session

| Usecase | Who can | Rules |
|---|---|---|
| register | anyone with a valid code | `POST /auth/sessions`; confirms the code, creates the session, and sets the cookie; a `SignUp` code also publishes `UserConfirmed` |
| list | the user themselves | their active sessions (not ended, not expired), never the token |
| remove | the user themselves | ends one of their sessions; `DELETE /auth/sessions/current` ends the current one (logout) |
| remove_all | the user themselves | ends all of their sessions ("sair de todos os dispositivos"); a usecase of its own, `RemoveAllSessionsUseCase` |
| get / update / purge | — | not exposed |

### IntegrationKey

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `integration_key:create` | name unique within the company; see the rules for a key's permissions; the response has `data` (the key without the secret) and `key` (the full key, the only time it is shown) |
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

Used by `app`'s middleware to authenticate every request.

| Query | Returns |
|---|---|
| `authenticate_session(token)` | the session's id and `user_id`, if the session exists, hasn't ended, and hasn't expired |
| `authenticate_key(key)` | the key's id, `company_id`, and permissions, if the key exists and isn't revoked |

## Events

**Publishes**

| Event | When | Payload | Consumed by |
|---|---|---|---|
| `LoginCodeRequested` | a code is created | `user_id`, `purpose`, `channel`, `destination`, `code`, `expires_at` | `notification` (sends it); a sensitive event (see Events in `backend/CLAUDE.md`) |
| `UserConfirmed` | a `SignUp` code is confirmed | `user_id` | `party` (confirms the account) |

**Consumes**

| Event | Source module | What it does |
|---|---|---|
| `UserRegistered` | `party` | sends a `SignUp` code through the chosen channel |
| `UserRemoved` | `party` | ends all of the user's sessions |
| `UserPurged` | `party` | deletes the user's sessions and codes |
| `CompanyRemoved` | `party` | revokes the company's integration keys |
| `CompanyPurged` | `party` | deletes the company's integration keys |

## Tables

All tables live in the `auth` schema (see Migrations in `backend/CLAUDE.md`) and follow Table design in `backend/CLAUDE.md`.

| Table | Description |
|---|---|
| `auth.login_codes` | codes; indexes on `(user_id, created_at)` and `(destination, created_at)` for the limits |
| `auth.sessions` | sessions; unique `token_hash` |
| `auth.integration_keys` | keys; unique `(company_id, name)` among keys not revoked |
| `auth.inbox` | events already processed |

## Pending (do not implement until defined)

1. **Account recovery:** what happens when a user loses access to both their e-mail and their phone?
