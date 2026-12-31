# auth: login, sign-up, and sessions

## How login works

1. The user types an e-mail or a phone (`POST /auth/codes`). `auth` looks the user up in `party` through the `UserDirectory` port, after normalizing the contact with the kernel's `Email` or `Phone`.
   - An unproven e-mail (see Proven e-mail in `crates/party/docs/users.md`) is a contact nobody has: the uniform `202`, and nothing is sent.
   - An unproven phone (slice 4 of `docs/product/features/accounts-without-email.md`) (see Proven phone in `crates/party/docs/users.md`) is the same: the uniform `202`, nothing is sent, and `POST /auth/sessions` with it answers `invalid_code`.
2. If the user exists, `auth` creates a 6-digit code and publishes `LoginCodeRequested`, and `notification` sends it: by e-mail when the user typed an e-mail, by WhatsApp when they typed a phone. For a user who isn't confirmed yet, it is a `SignUp` code; otherwise, a `Login` code.
3. The response is always `202` with the same body, whether the contact exists or not, so nobody can find out who is registered.
4. The user sends the contact and the code (`POST /auth/sessions`). If they match, `auth` marks the code as used, creates a session, and sets the session cookie and the browser's (`device`, see Security rules in `docs/codes-and-security.md`). A `SignUp` code also publishes `UserConfirmed`, and `party` confirms the account.
   - The contact may be either one of the user's (the e-mail or the phone), whichever the code went to; only the user's newest usable `SignUp` or `Login` code is checked. A user without e-mail, or with an unproven one, logs in with his phone only: that e-mail is nobody's, so `POST /auth/codes` gets the uniform `202` and sends nothing, and `POST /auth/sessions` answers `invalid_code`, as for a contact without an account.
   - Every try is counted on that code before it is compared, atomically, so parallel guesses can never get more than 5 tries, and is audited as `auth.login_code.attempt` (the code never goes there).
   - Every try also counts towards the user's cap of wrong tries (see Security rules in `docs/codes-and-security.md`). While the user is capped, the answer is exactly the one of a wrong code.
5. On every request, `app` authenticates through `auth`'s public queries (see Public queries in `docs/integration.md`).

## Sign-up

1. `party` registers the user as unconfirmed and publishes `UserRegistered`, with the channel the user chose for the confirmation (`email` or `whatsapp`; always `whatsapp` for a user without e-mail).
2. `auth` consumes it and sends a `SignUp` code through that channel, to the event's `email` or `phone`. An `email` channel with no `email` in the event (never published by `party`) is an error: the subscriber returns a fixed text (never the payload), records no inbox entry, and sends nothing. The outbox retries it and finally keeps it as failed, so a publisher bug shows instead of leaving a user stuck without a code.
3. Confirming the code confirms the account and logs the user in (step 4 above).
4. Asking for a new code (`POST /auth/codes`) for an unconfirmed user sends a new `SignUp` code, only through the channel chosen at registration (always WhatsApp for a claim): the contact of the other channel gets the uniform `202` and nothing is sent (finding M-1; decided by the user 2026-11-27, Phase 0 review, P-004), so a sign-up chosen by WhatsApp is never confirmed by an e-mail code. **To change (user, 2026-11-27, Phase 0 review, row P-005 answered NO; not built, backlog #110):** a person who mistyped the chosen contact (an e-mail) at sign-up can correct it before confirming, with no 24 h lockout; the rejected provisional rule (Maestro, 2026-10-26: he waits until the pending sign-up expires in 24 h) no longer stands. How the correction is proven is for the spec to follow. `party` keeps the chosen channel (`confirmation_channel`) and `UserDirectory` returns it; a user registered before it was kept (`None`) gets codes through either contact, as before. `POST /auth/sessions` applies the same rule, so the other contact answers `invalid_code`.
   - Confirming a `SignUp` code that went by e-mail also proves the e-mail; one that went by WhatsApp leaves it unproven and proves the phone (one by e-mail leaves the phone unproven) (`UserConfirmed` carries the code's `channel`; see Proven e-mail in `crates/party/docs/users.md`).
5. A user who doesn't confirm within 24 hours is purged by `party`, which frees the e-mail, phone, and document.
6. Someone who typed a wrong contact, or the real owner of a document someone else signed up with, signs up again with the same document while that sign-up is pending: `party` registers a claim beside it (see Taking a CPF back from a pending sign-up in `crates/party/docs/users.md`), and `auth` sends the claim's `SignUp` code by WhatsApp, as for any `UserRegistered`. Confirming any of them publishes `UserConfirmed` as always; `party` then purges the other pending users of that document, and `auth` handles each `UserPurged` (expiring their codes, deleting their sessions and tries). The limits per destination and per user apply as always, and the purged users' expired codes still count in the limits per destination (`docs/codes-and-security.md`).

## Entities

### Session

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| user_id | `Uuid` | |
| token_hash | `String` | SHA-256 of the token; the token itself is never stored |
| device_hash | `Option<String>` | SHA-256 of the `device` cookie of the browser it was opened with; empty in the sessions opened before that cookie existed |
| ip | `Option<String>` | personal data; trimmed, with control characters stripped |
| user_agent | `Option<String>` | personal data; trimmed, with control characters stripped, and cut at 500 characters (a technical guard) |
| created_at | `DateTime<Utc>` | set in `new` |
| expires_at | `DateTime<Utc>` | 30 days after creation; never extended |
| ended_at | `Option<DateTime<Utc>>` | set by logout, by "end all sessions", when the user is removed, or when the user confirms a new contact (every session but the current one) |

## Usecases

### LoginCode

| Usecase | Who can | Rules |
|---|---|---|
| register | anyone | `POST /auth/codes`; see How login works and Security rules in `docs/codes-and-security.md`; always answers `202` |
| send_sign_up_code | `System` only | `SendSignUpCodeUseCase`, called by the `UserRegistered` subscriber: a `SignUp` code through the channel the user chose; the Security rules (`docs/codes-and-security.md`) apply (above the limits it sends nothing and records only the inbox entry) |
| get / list / update / remove / purge | — | not exposed |

### Session

| Usecase | Who can | Rules |
|---|---|---|
| register | anyone with a valid code | `POST /auth/sessions`; confirms the code (`SignUp` or `Login` only), creates the session, and sets its cookie and the browser's; a `SignUp` code also publishes `UserConfirmed` |
| list | the user themselves | their active sessions (not ended, not expired), never the token; paginated (`page`, `per_page`), newest first |
| remove | the user themselves | ends one of their sessions; `DELETE /auth/sessions/current` ends the current one (logout) |
| remove_all | the user themselves | ends all of their sessions ("sair de todos os dispositivos"); a usecase of its own, `RemoveAllSessionsUseCase` |
| end_of_user | `System` only | `EndUserSessionsUseCase`, called by the `UserRemoved` subscriber: ends all of the user's active sessions; one `ActionPerformed` (`auth.user_removed`) with the count |
| purge_user_credentials | `System` only | `PurgeUserCredentialsUseCase`, called by the `UserPurged` subscriber: deletes the user's sessions, tries, login activity, and login warning, and expires their codes (kept until the cleanup, see Security rules in `docs/codes-and-security.md`); one `ActionPerformed` (`auth.user_purged`) with the counts |
| get / update / purge | — | not exposed |

## Routes

| Usecases | Routes |
|---|---|
| login code register | `POST /auth/codes` (202, always the same body) |
| session register (log in) | `POST /auth/sessions` (201, sets the `session` and `device` cookies) |
| session list | `GET /auth/sessions`; each item has `current: true` when it is the session of the request |
| session remove | `DELETE /auth/sessions/{id}`; `DELETE /auth/sessions/current` ends the session of the request (logout); both clear the cookie when they end the session of the request |
| session remove_all | `DELETE /auth/sessions`: ends every session of the user, the one of the request included, and clears the cookie |

## Tables

All tables live in the `auth` schema (see Migrations in `backend/docs/database.md`) and follow Table design in `backend/docs/database.md`.

| Table | Description |
|---|---|
| `auth.sessions` | sessions; unique `token_hash`; `device_hash`, the browser each was opened with |
