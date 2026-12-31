# auth: codes and security rules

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
| created_at | `DateTime<Utc>` | set in `new`; for a `ContactChange` or `CompanyPurge` code, the `occurred_at` of its `ContactChangeRequested` or `CompanyPurgeRequested` (never later than when the code is generated), which decides which code is the newest (see Contact change and Company purge confirmation in `docs/confirmations.md`) |

### Value objects

- `LoginCodePurpose`, `Channel`, and `Permission`: from `shared_kernel` (`notification` also uses the first two).

## Security rules

- Codes have 6 digits, drawn uniformly from the operating system's random generator (`OsRng`), keeping leading zeros.
- A code is valid for 10 minutes and works once. Five wrong attempts invalidate it. Asking for a new code invalidates the user's previous unused codes of the same purpose: only the newest code of a user and purpose can be confirmed. For `CompanyPurge`, the newest code is per purge request (user, purpose, and `purge_request_id`), so the codes of two requests don't replace each other.
- At most 1 code per minute and 5 per hour for the same destination. The limit counts the codes of every purpose sent to that destination (`SignUp`, `Login`, `ContactChange`, and `CompanyPurge` together). Above that, `POST /auth/codes` still answers `202` but sends nothing, and the subscribers send nothing and record only the inbox entry.
- On top of that, at most 20 codes per user in any rolling 24 hours, across destinations and purposes, with the same outcome above it. Like the limits per destination, it is checked under locks taken in a fixed order (the destination, the user, then the user's tries), so parallel requests can't pass it.
- In the whole system, at most 100 `SignUp` codes in any hour and 300 in any 24 hours by each channel, with the same outcome above it; the codes by e-mail at their limit leave the ones by WhatsApp open, and the opposite. They are the codes of every account not confirmed yet, together: the one of `POST /users` and the ones asked at `POST /auth/codes`. The code of a confirmed account never counts in these sums and is never held back by them.
- In the whole system, at most 100 `ContactChange` codes in any 24 hours, both channels together, with the same outcome above it. No other code counts in this sum or is held back by it.
- Each sum of the whole system is checked under one more lock, taken after the others. When one holds a code back, `auth` logs an error with the code's purpose and channel, once in each hour for each sum.
- At most 20 wrong tries per user in any rolling 24 hours, across the codes of every purpose. Every try is recorded in `auth.login_code_attempts` (user, code, and time) in the same transaction that counts it on the code, under a lock per user, so parallel tries can't pass the cap. When a code is used, every try recorded for it is removed in the transaction that uses it, so neither the right try nor parallel submissions of the right code count. This also forgives the user's wrong tries on that same code, which is accepted: whoever holds the right code is done anyway, so it can't be used to reset the count. Once the user has 20 in the last 24 hours, every confirmation of that user is refused without comparing the code and without counting a try on it, until the oldest of them is more than 24 hours old.
- While the user is at either cap (20 codes or 20 wrong tries in the last 24 hours), code requests send nothing, for every purpose: `POST /auth/codes` answers the uniform `202`, and the subscribers record only the inbox entry. The check takes the same locks in the same order (the destination, the user, then the user's tries), so a code is never sent past a cap.
- What a capped user sees:
  - `POST /auth/sessions` (no login yet): exactly the answer of a wrong code (`invalid_code`), so the cap never tells whether a contact has an account. `POST /auth/codes` keeps the uniform `202` and sends nothing.
  - `POST /auth/contact-changes` and `POST /auth/company-purge-confirmations` (logged in, so not an oracle): `too_many_attempts` when the user reached the cap of wrong tries, and also when the user reached the cap of codes and has no code to check: the code of the last request was never sent, or, for a contact change, the user typed a contact other than the one their valid code went to. A code sent before the cap of codes was reached can still be confirmed with its own contact.
- Reaching a cap sends no notification to the user for now: it would need a new notification template. Known risk: an anonymous outsider who knows a user's e-mail or phone can lock that user out of every code confirmation for 24 hours with about 25 requests (asking for codes for that contact and sending wrong ones until the user has 20 wrong tries), and repeat it every day. The limits per destination never did this: they only hold back new codes for up to an hour. The user decided to replace the per-user caps (see Lock-out protection below); until that is turned on, the caps above stay as they are.
- A wrong code, an expired code, and a contact that doesn't exist all get the same answer: `DomainError::Rule` with code `invalid_code`. An unproven e-mail counts as a contact that doesn't exist, on `POST /auth/codes` and `POST /auth/sessions` alike, so neither tells that it belongs to an account (see Proven e-mail in `crates/party/docs/users.md`); the same holds for an unconfirmed user's contact of the channel not chosen at registration on `POST /auth/codes`.
- **Constant time (SEC-04, user, 2026-11-27; backlog #89):** `POST /auth/sessions` answers in the same time, not only with the same body, for a contact without an account (an unproven contact included), a capped user (or, once Lock-out protection is turned on, a locked IP or device), and a wrong, expired, used, or replaced code. The unknown and capped cases do the same work as a wrong code (a code hash is computed and compared in constant time against a dummy) and wait for the same delays, so neither the time nor the answer tells whether a contact has an account.
  - How it is built: every refusal of `POST /auth/sessions` (`invalid_code`) is answered no sooner than 1 second after the request reached the usecase, a floor above the time of the slowest refusal (a wrong code: the lookup in `party`, the newest codes, and the transaction that counts the try). The wait happens after the work is done, so it holds no database connection or transaction, and it is an async timer (`tokio::time`) that never blocks a worker thread (user, 2026-11-27). A refusal that never reached the real comparison (a contact without an account, no usable code, a capped user) compares the submitted code against a dummy hash instead, so every refusal computes one code hash. A refusal that takes longer than the floor is answered at the next whole multiple of it (2 s, 3 s, and so on) and logs a warning (without the contact or the code). An unexpected error (a repository that fails) waits the same way and stays a 500. The right code is not held by the floor: it is not an oracle, since only whoever holds the code gets it. Lock-out protection (switched off) adds its delays to this floor, keyed on the submitted contact rather than on a found user, so a contact without an account waits the same.
- **`POST /auth/codes` uses the same floor (user, 2026-12-24):** every answer after the contact is parsed, an unexpected error included (it stays a 500), comes no sooner than 1 second after the request reached the usecase, or at the next whole multiple, with the same wait as above (`answer_floor`).
- **The logged-in confirmations are not equalized (user, 2026-12-03, #89 (a)):** `POST /auth/contact-changes` and `POST /auth/company-purge-confirmations` keep different answers for "the contact doesn't match, or there is no code to check" and "wrong code (a try counted)". Accepted: the caller is logged in and the difference concerns only the caller's own pending code, so it tells nothing about another account. Whether the contact-change **request** (the new contact's uniqueness check in `party`) tells that a contact belongs to an account is a separate analysis (backlog #125, Phase 2).
- Session tokens are 32 random bytes from `OsRng`. Codes, tokens, and key secrets are compared in constant time.
- Codes, tokens, and key secrets never appear in logs, in audit records, or in any event other than `LoginCodeRequested`. The `Debug` of every request or response body that carries one (`POST /auth/sessions`, `/auth/contact-changes`, `/auth/company-purge-confirmations`, and the new key of `POST /integration-keys`) shows it as `[redacted]`, and leaves out the contact. The only exception: when `APP_ENV=development`, the code is also printed in the log, so `auth` can be used before `notification` exists.
- The session cookie is named `session`, with `HttpOnly`, `Secure`, `SameSite=Lax`, `Path=/`, and a `Max-Age` of 30 days.
- The browser's cookie is named `device`: 32 random bytes, with `HttpOnly`, `Secure`, `SameSite=Lax`, `Path=/auth`, and a `Max-Age` of 60 days. Only a successful `POST /auth/sessions` sets it, in a second `Set-Cookie` header beside the session's: it keeps a well-formed value that the browser sent, or makes a new one. Only its SHA-256 is stored, with the session, so an account knows a browser while it has a session opened with it, ended or not (`SessionRepository::knows_device`). It opens nothing. Neither the cookie nor its hash goes to the log, the audit, an event, or an answer.
- An answer that carries a key secret or sets the session cookie (`POST /integration-keys`, `POST /auth/sessions`) has `Cache-Control: no-store` and `Pragma: no-cache`, so no cache keeps it.
- When a user is purged (`UserPurged`), their codes are expired, not deleted: they can't be confirmed, but the limits per destination still count them. The destination of a purged user's code is kept at most 24 hours after the purge, only for those limits, and the daily job deletes it. Otherwise the purge of the pending sign-ups of a document when one of them is confirmed (see Taking a CPF back from a pending sign-up in `crates/party/docs/users.md`) would erase the count, and repeated sign-ups could flood one phone with codes. This holds for every `UserPurged` (the other pending sign-ups of a confirmed document, the daily purge of unconfirmed users, and `POST /me/purge`), since the event doesn't say which one it is.
- A daily job (`CleanUpUseCase`, actor `System`) deletes codes, tries, login activity, and login warnings older than 24 hours, and sessions that ended or expired more than 30 days ago.

## Lock-out protection (R-01)

Decided by the user on 2026-11-27 (rules and values); how it is built is in ADR 0014, Amendment 1 (`docs/adr/0014-platform-admin.md`; backlog #90, spec `docs/product/features/login-lockout-protection.md`, all at the repository root). **In code, switched off** (`LOCKOUT_PROTECTION_ACTIVE` in `usecases/lockout_protection.rs`): everything below but the notice to the owner. Until the protection is turned on, the per-user caps of Security rules stay as they are; then they are replaced as below.

| Rule | Decided |
|---|---|
| No lock per account | Wrong tries on an account never block that account's confirmations. The cap of 20 wrong tries per user, and its 24-hour refusal, go away. |
| Delay per account | Counted over the wrong tries for one account in the last hour: the first 5 have no delay; from the 6th, each further wrong confirmation is answered after 2, 4, 8, 16 seconds, then 30 seconds for every later one (the cap); the right code is always answered at once. The account is the contact typed; a browser that already signed in to it counts only its own tries. The count restarts once an hour passes without a wrong try, or, for that browser, at its login. |
| Delay per IP | The same curve, counted over the wrong tries sent from one IP, across accounts, in the last hour, starting after the 10th. When both apply, the longer wait is used. |
| Lock per IP or device | After 30 wrong tries in one hour from one IP or one device, that IP or device is locked for 1 hour: its confirmations are refused without comparing the code (`invalid_code` on `POST /auth/sessions`, `too_many_attempts` on the logged-in confirmations). Other IPs and devices are not affected. |
| What identifies a device | The IP plus a device cookie (a random id, `HttpOnly`, `Secure`, set by `auth` on the browser at a login). The lock follows the cookie when it already signed in to the account being tried; any other try counts on its IP. A browser whose cookie already signed in to an account keeps working for that account even while its IP is locked. |
| Codes per IP or device | The cap of 20 codes in any rolling 24 hours counts per IP or device, no longer per user: past it, code requests from that IP or device send nothing (`POST /auth/codes` keeps the uniform `202`). Every request with a valid contact counts, sent or not. The codes of a contact change and of a company purge, which only the signed-in person can ask for, keep a cap of 20 in 24 hours per user, counted over those two purposes. |
| Notice to the owner | When an account reaches the delay (its 6th wrong try in one hour), its owner is told, at most once every 24 hours: by e-mail to a proven e-mail, otherwise by WhatsApp to a proven phone. Text: subject "Tentativas de entrada na sua conta"; body "Alguém tentou entrar na sua conta do {app_name} com códigos errados. Ninguém entrou: sem o código, não é possível acessar a conta. Se foi você, não precisa fazer nada. Nunca passe seus códigos para ninguém." It never carries a code, the IP, or a place. It needs a new `notification` template and event. |
| With SEC-04 | The delay per account and the lock give a contact without an account the same delays, answer, and time as one with an account (see Constant time in Security rules). |

The limits per destination (1 code per minute, 5 per hour), the sums of the `SignUp` and `ContactChange` codes, and the 5 tries per code are unchanged.

## Errors

The codes this module answers besides the kernel's (see Errors in `backend/docs/http.md`):

| Code | Status | Message | When |
|---|---|---|---|
| `invalid_code` | 422 | Código incorreto ou vencido. Confira os números ou peça um novo código. | `POST /auth/sessions` with a wrong, expired, used, or replaced code, a code of another purpose, or a contact without an account (see Security rules); `POST /auth/contact-changes` with a wrong, expired, used, or replaced `ContactChange` code, or a contact other than the one the user's newest `ContactChange` code went to; `POST /auth/company-purge-confirmations` with a wrong, expired, used, or replaced `CompanyPurge` code, or a request for which the user has no `CompanyPurge` code |
| `too_many_attempts` | 429 | Muitas tentativas. Tente de novo mais tarde. | `POST /auth/contact-changes` and `POST /auth/company-purge-confirmations` while the user has 20 wrong tries in the last 24 hours, or 20 codes in the last 24 hours and no code to check (see Security rules); never on `POST /auth/sessions`, which answers `invalid_code` |

- `too_many_attempts` is the kernel's `UseCaseError::RateLimited`, so it answers 429 with its own code, unlike the 429 `too_many_requests` of `app`'s limit per IP.

## Tables

All tables live in the `auth` schema (see Migrations in `backend/docs/database.md`) and follow Table design in `backend/docs/database.md`.

| Table | Description |
|---|---|
| `auth.login_codes` | codes; indexes on `(user_id, created_at)` and `(destination, created_at)` for the limits per user and per destination; a `CHECK` that `purge_request_id` is set only, and always, for `company_purge` |
| `auth.login_code_attempts` | the tries of every code (user, code, and time), for the cap of wrong tries; the tries of a code are removed when the code is used; index on `(user_id, attempted_at)`; no foreign key to `auth.login_codes`, because a try counts for 24 hours from when it was made and may outlive its code |
| `auth.login_activity` | the requests that Lock-out protection counts, one row each: the kind (`login_try`, `confirmation_try`, `code_request`), keyed hashes of the account and of the source, the user when there is one, and the time; never the contact, the browser, or the address. Indexes on `(account_key, occurred_at)`, `(source_key, occurred_at)`, and `(user_id, occurred_at)`, and on `(occurred_at)` for the daily job. Empty until the protection is turned on |
| `auth.login_notices` | when each user was last warned of tries on the account. Empty until the warning is built |
