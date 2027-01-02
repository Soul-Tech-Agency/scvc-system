# party: users and contact change

## Entities

### User

A person who accesses the system. Can be an individual (CPF) or a legal entity (CNPJ), e.g., a contractor hired as a legal entity (PJ). There is no password: access is through a code sent by e-mail or WhatsApp, handled by the `auth` module.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| name | `String` | required, cannot be empty; at most 200 characters, without control characters (see Text fields) |
| email | `Option<Email>` | optional (decided: "not everyone has e-mail, but everyone has WhatsApp"); unique among users when present |
| email_proven_at | `Option<DateTime<Utc>>` | when a code sent to the current e-mail was confirmed; `None` for an unproven e-mail and for a user without one (see Proven e-mail) |
| phone | `Phone` | required; unique among the users that proved it (see Whose phone it is); the only way in for a user without e-mail |
| confirmation_channel | `Option<Channel>` | the channel the user chose for the sign-up code (`email` or `whatsapp`), set in `new`; `None` for users registered before it was kept. `auth` sends an unconfirmed user's codes only through it (see Sign-up in `crates/auth/docs/login-and-sessions.md`) |
| document | `Document` | required; CPF or CNPJ; unique among confirmed users (several unconfirmed users can hold it, see Taking a CPF back from a pending sign-up) |
| confirmed_at | `Option<DateTime<Utc>>` | set when the user confirms the sign-up code (event `UserConfirmed`); `None` while unconfirmed |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |
| replacements | `Vec<DateTime<Utc>>` | no longer written (it held the replacements of the old rule, removed 2026-10-26); the column stays: dropping it needs the user's approval (`backend/docs/production-data.md`) |

**Unconfirmed users:** they can't log in, be members, or create companies. A daily job (`purge_unconfirmed`) purges the users not confirmed within 24 hours, which frees their e-mail, phone, and document.

**Taking a CPF back from a pending sign-up** (decided by the user, 2026-10-26, #46; it replaces the old rule, where a new sign-up replaced the unconfirmed one at once, its cap of 3 replacements per hour, and the accepted risk S-2). An unconfirmed sign-up holds its document for at most 24 hours (`purge_unconfirmed`). Meanwhile the real owner of the document takes it back by proving a phone on WhatsApp, and nobody loses a pending sign-up just because someone else typed the same document:

- A sign-up whose document belongs only to unconfirmed users is a **claim**: it registers the new user unconfirmed, beside them, and publishes `UserRegistered`; the pending users stay as they are, and each one can still ask for codes and confirm.
- A claim's code always goes by WhatsApp, to the claim's phone: `confirmation_channel` `email` answers 422 `invalid` on `confirmation_channel`, "Este CPF ou CNPJ tem um cadastro esperando confirmação. Receba o código pelo WhatsApp para confirmar que é seu.", and creates nothing.
- The first of them to confirm a `SignUp` code takes the document. `ConfirmUserUseCase` confirms that user and, in the same transaction, purges every other unconfirmed user with the same document, as `purge_unconfirmed` does (`UserPurged`, so `auth` expires their codes and ends their sessions; the codes stay until `auth`'s cleanup, so the limits per destination still count them, see Security rules in `crates/auth/docs/codes-and-security.md`). Audit: `party.user.purge` of each of them (actor `System`, the purged user in `subject_ids`).
- `register` and `confirm` take a transaction advisory lock on the document (`pg_advisory_xact_lock(hashtext('party.users.document'), hashtext(document))`), so a claim registered while another user of the document is being confirmed waits for it: if that user ends confirmed, the claim answers the generic 409 `conflict` and is not created; if the claim lands first, the confirmation retries and purges it too (security L-2, 2026-10-26).
- If two users of the same document confirm at about the same time, the first `UserConfirmed` that `party` applies wins; the other finds the document confirmed by someone else and is purged (`UserPurged`), so the session `auth` gave it ends.
- The claim's e-mail and phone must still be free: every user's e-mail, pending ones included, answers `email_in_use`; a phone answers `phone_in_use` as in any sign-up (see Whose phone it is).
- A confirmed user's document still answers `document_in_use`, and a confirmed account is never touched by a claim.
- No cap per document: the limits per destination (a phone gets at most 5 codes an hour), the per-user caps, and `app`'s per-IP budget on `POST /users` bound the codes; every unconfirmed user, claim or not, is purged after 24 hours.

**Known risks** (accepted):

- Whoever has a CPF and a WhatsApp number can confirm an account with that CPF first, as with any sign-up: the system doesn't check that the document belongs to the person. The real owner then has a confirmed account against him and goes to support (Pending 1 in `crates/party/CLAUDE.md`).

**Proven e-mail** (decided by the user, 2026-10-26, finding I-2). An e-mail is a login channel only after a code sent to it has been confirmed. Otherwise a WhatsApp sign-up could carry someone else's e-mail: Pedro signs up with José's CPF and phone and his own e-mail, José confirms by WhatsApp, and Pedro logs in by e-mail.

- `email_proven_at` is set when the user confirms a `SignUp` code that went by e-mail (`UserConfirmed` from an e-mail code), when a contact change to an e-mail is applied (the new e-mail is proven), and when the user confirms their current unproven e-mail (see Contact change). A sign-up confirmed by WhatsApp with an e-mail, every claim included, keeps it unproven.
- Changing the e-mail sets the proof of the new one; changing the phone never touches it.
- An unproven e-mail is not a way in: `auth` treats it as a contact nobody has (see How login works in `crates/auth/docs/login-and-sessions.md`). It still belongs to the user: unique among users, as any e-mail (`email_in_use`, `contact_in_use`; decided 2026-10-26), and shown in `GET /me`.
- **Other uses** (decided 2026-10-26; slice 5 of `docs/product/features/accounts-without-email.md`, AC-25 to AC-29): an unproven e-mail counts as no e-mail. The company purge code can't go to it (see Purging a company in `docs/company-purge.md`); the notices meant "by e-mail and by WhatsApp" go to that user by WhatsApp only (see How a message is sent in `crates/notification/CLAUDE.md`); adding a member by it answers `user_not_found`, as for an e-mail nobody has (see Member in `docs/companies-and-members.md`). Codes that prove it (Contact change) still go to it. Once proven, every use applies, with nothing else to do.
- Accounts that exist at the release (decided 2026-10-26): a user whose sign-up code went by e-mail, or whose e-mail came from a confirmed contact change, has it proven; every other e-mail (a WhatsApp sign-up's) is unproven. The migration only fills `email_proven_at`, changes no stored e-mail, phone, or `confirmed_at`, and runs only after the user approves it. `party` keeps no record of how an e-mail was proven, so the fill (`20261027120100_fill_user_email_proven_at`, apart from the column's migration) reads `audit.change_records`, the only place it survives: the user's last `auth.login_code.attempt` of purpose `sign_up` up to `confirmed_at` went by `email` to the current e-mail, or a `party.user.change_contact` set the current e-mail; `email_proven_at` takes the latest such time. It does nothing when the audit table doesn't exist. Reading another module's table breaks the boundary rule once, for this fill only.
- An e-mail sign-up's phone isn't proven either: see Proven phone.

**Proven phone** (decided by the user, 2026-10-26; slice 4 of `docs/product/features/accounts-without-email.md`, AC-18 to AC-24). The same rule as Proven e-mail, the other way round: a phone is a login channel only after a WhatsApp code sent to it has been confirmed. Otherwise an e-mail sign-up could carry someone else's phone: Pedro signs up with José's CPF and e-mail and his own phone, José confirms by e-mail, and Pedro logs in by phone.

- The phone is proven when the user confirms a `SignUp` code that went by WhatsApp (every sign-up without e-mail and every claim), when a contact change to a phone is applied (the new phone is proven), and when the user confirms their current unproven phone (see Contact change). A sign-up confirmed by e-mail keeps its phone unproven.
- Changing the phone sets the proof of the new one; changing the e-mail never touches it. So every confirmed user has at least one proven contact: the one their sign-up code went to.
- An unproven phone is not a way in: `auth` treats it as a contact nobody has (see How login works in `crates/auth/docs/login-and-sessions.md`). It stays on the account as it was typed, and is shown in `GET /me` with `phone_proven: false`, but it isn't the user's: see Whose phone it is.
- **Whose phone it is** (decided by the user, 2027-01-02; it replaces the rule of 2026-10-26, where an unproven phone still belonged to its user). A phone belongs only to the user who proved it by WhatsApp, and that user keeps it.
  - Several users can have the same phone typed; at most one of them has it proven (`users_proven_phone_key`). Any look-up by phone (sign-in, codes, adding a member, the time clock's invitation) finds the user who proved it, and each caller ignores an unproven one.
  - A phone typed by an account whose code went by e-mail, confirmed or not, blocks nobody: others sign up with it, change to it, and prove it. When someone else proves it, nothing stored on the first account changes, and it keeps signing in by e-mail; proving that phone later answers `contact_in_use`.
  - A sign-up waiting for its WhatsApp code holds the phone against other sign-ups (`phone_in_use`) until it is confirmed or purged (`purge_unconfirmed`), so a sign-up code always has one account to confirm. It doesn't hold it against a contact change, which proves the phone.
  - `register` takes a transaction advisory lock on the phone, after the document's, and checks it again: of two WhatsApp sign-ups at the same time, one gets the generic 409 `conflict`.
  - Two users proving the same phone at about the same time: the first event that `party` applies wins, by the unique index, and the other event is tried again. A sign-up that lost is purged (`UserPurged`), as with the document; a contact change that lost is dropped, and its user keeps the phone they had.
- **Other uses** (decided 2026-10-27; slice 6 of `docs/product/features/accounts-without-email.md`, AC-31 to AC-35): an unproven phone counts as no phone. The company purge code can't go to it (see Purging a company in `docs/company-purge.md`); the notices meant "by e-mail and by WhatsApp" go to that user by e-mail only, and a WhatsApp-only alert isn't sent to them (see How a message is sent in `crates/notification/CLAUDE.md`); adding a member by it answers `user_not_found`, as for a phone nobody has (see Member in `docs/companies-and-members.md`). Codes that prove it (Contact change) still go to it. Once proven, every use applies, with nothing else to do.
- `phone_proven_at` is set when the user confirms a `SignUp` code that went by WhatsApp (`UserConfirmed` from a WhatsApp code), when a contact change to a phone is applied (the new phone is proven), and when the user confirms their current unproven phone by a contact change to it. A `UserConfirmed` without a `channel` (stored before slice 3) proves neither contact (decided by the user 2026-11-27, Phase 0 review, P-008; the user confirmed 2026-10-27 that there is no production yet, so no account existed before slice 3).
- Accounts that exist at the release: nothing stored changes (e-mail, phone, `confirmed_at`, whether the e-mail is proven). A phone is proven when the user's sign-up code went by WhatsApp, when the phone came from a confirmed contact change, or when the user's e-mail isn't proven (so nobody loses access; decided 2026-10-27); every other phone is unproven. The migration only fills `phone_proven_at`, changes no stored e-mail, phone, or `confirmed_at`, and runs only after the user approves it: approved by the user on 2026-10-27 (`20261028000100_fill_user_phone_proven_at`, committed as `2967c8c`). It fills the confirmed accounts in two steps: (1) a phone whose user's last `auth.login_code.attempt` of purpose `sign_up` up to `confirmed_at` went by `whatsapp` to the current phone, or a `party.user.change_contact` that set the current phone, gets the latest such time; (2) any remaining confirmed account with no proven e-mail gets `confirmed_at`. Step 1 reads `audit.change_records` as the e-mail fill does (`20261027120100_fill_user_email_proven_at`, see Accounts that exist at the release above), and does nothing when that table doesn't exist; step 2 still runs.

### ContactChange

A user's request to change their e-mail or phone, waiting for the code sent to the new contact (see Contact change).

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| user_id | `Uuid` | one pending change per user and `channel` |
| channel | `Channel` (shared_kernel) | `Email` for a new e-mail, `WhatsApp` for a new phone; also where the code goes |
| destination | `String` | the new e-mail or phone, normalized with the kernel's `Email` or `Phone`; personal data |
| created_at | `DateTime<Utc>` | set in `new` |

## Usecases

### User

Actions on one's own user don't depend on company permissions.

| Usecase | Who can | Rules |
|---|---|---|
| register | anyone (sign-up) | unique email (when given), phone (see Whose phone it is), and document, except that a document held only by unconfirmed users makes it a claim (see Taking a CPF back from a pending sign-up); creates the user unconfirmed; the request carries `confirmation_channel` (`email` or `whatsapp`), where the sign-up code goes: without an e-mail it must be `whatsapp` (`DomainError::Invalid` on `email`, "Informe o e-mail para receber o código por e-mail."); publishes `UserRegistered` |
| get | the user themselves | |
| list | — | don't implement for now |
| update | the user themselves | only the name; the e-mail and the phone change only through Contact change |
| remove | the user themselves | blocked if they are the only owner of any company; also removes their memberships; publishes `UserRemoved`, and one `MemberRemoved` per membership ended |
| purge | the user themselves | same block as `remove`; deletes the user and their memberships; publishes `UserPurged`, and one `MemberRemoved` per membership still active |
| confirm | `System` only | `ConfirmUserUseCase`, called by the `UserConfirmed` subscriber; sets `confirmed_at` and purges the other unconfirmed users with the same document; a user whose document another user confirmed first is purged instead (see Taking a CPF back from a pending sign-up) |
| request_contact_change | the user themselves | `RequestContactChangeUseCase`; see Contact change |
| apply_contact_change | `System` only | `ApplyContactChangeUseCase`, called by the `ContactChangeConfirmed` subscriber; see Contact change |
| purge_unconfirmed | `System` only | `PurgeUnconfirmedUsersUseCase`, called daily by `app`; purges the users not confirmed within 24 hours, publishing `UserPurged` for each one |

## Routes

| Usecases | Routes |
|---|---|
| user register (sign-up) | `POST /users` |
| user get, update, remove, purge (the user themselves) | `GET /me`, `PATCH /me`, `DELETE /me`, `POST /me/purge` |
| user request_contact_change (the user themselves) | `POST /me/contact-changes` (202) |

- `POST /users` takes `email` optional (absent or `null` for none); `GET /me` answers `email: null` for a user without one, and `email_proven` (`true` only when `email_proven_at` is set); `phone_proven` likewise (see Proven phone).

- `POST /me/contact-changes` takes `{ "email": ... }` or `{ "phone": ... }`; neither, both, or any other field answers 400 `bad_request`. It answers the pending change: `id`, `channel` (`email` or `whatsapp`), `destination` (normalized), and `created_at`. There is no route to read a pending change.

## Errors

The codes this module answers besides the kernel's (see Errors in `backend/docs/http.md`):

| Code | Status | Message | When |
|---|---|---|---|
| `email_in_use` | 409 | Este e-mail já está em uso por outra conta. | sign-up with the e-mail of a user not removed |
| `phone_in_use` | 409 | Este telefone já está em uso por outra conta. | sign-up with the phone another user proved, or that another sign-up waits to confirm by WhatsApp (see Whose phone it is) |
| `document_in_use` | 409 | Este CPF ou CNPJ já está em uso por outra conta. | sign-up with the document of a confirmed user not removed (one held only by unconfirmed users makes a claim) |
| `contact_unchanged` | 422 | Este já é o seu contato atual. | `request_contact_change` with the user's current proven phone, or current proven e-mail |
| `contact_in_use` | 422 | Este e-mail ou telefone já está em uso por outra conta. | `request_contact_change` with the e-mail of another user not removed (unconfirmed ones included), or with the phone another user proved |

The 409 answers carry no `field`. Two requests at the same time can still get the kernel's generic 409 `conflict` from the database's unique index.

## Contact change

A user's e-mail or phone changes only after the user confirms a code sent to the new contact. `party` keeps the pending change, and `auth` owns the code, as in sign-up.

1. The user asks for the change (`RequestContactChangeUseCase`), with exactly one of `email` or `phone`. The new contact must differ from the current one (`DomainError::Rule` with code `contact_unchanged`, "Este já é o seu contato atual.") and must not be the e-mail of another user not removed, or a phone another user proved (`contact_in_use`, "Este e-mail ou telefone já está em uso por outra conta."). In one transaction, it saves the `ContactChange`, replacing the user's pending one for the same channel, and publishes `ContactChangeRequested`. It answers 202 with the pending change: the user's e-mail or phone doesn't change yet.
2. `auth` sends a `ContactChange` code to the new contact: by e-mail for an e-mail, by WhatsApp for a phone (see Contact change in `crates/auth/docs/confirmations.md`).
3. The user confirms the code in `auth`, which ends the user's other sessions and publishes `ContactChangeConfirmed`.
4. `ApplyContactChangeUseCase` finds the user's pending change for the event's channel:
   - none, one with another destination (a newer request replaced it), or a removed user: it records only the inbox entry;
   - the contact is now another user's e-mail or proven phone (taken after the request): it deletes the pending change and leaves the user as is;
   - otherwise: it sets the user's e-mail or phone to the destination (for an e-mail, also `email_proven_at`) and deletes the pending change, in one transaction.

- A user without e-mail adds one the same way (`{ "email": ... }`): there is no current e-mail, so never `contact_unchanged`. There is no way to remove an e-mail.
- A user proves their current unproven e-mail the same way, with that e-mail (`{ "email": <current> }`): it never answers `contact_unchanged`, the code goes to it, and applying the change sets `email_proven_at` (step 4), ending the user's other sessions as any contact change. Built on this route (AC-14 of `docs/product/features/accounts-without-email.md`).
- A user proves their current unproven phone the same way, with that phone (`{ "phone": <current> }`): never `contact_unchanged`, the code goes to it by WhatsApp, and applying the change proves it (AC-21 of the feature).
- A pending change has no expiry of its own: it is applied only with a valid code, which `auth` expires after 10 minutes. For a new code, the user asks for the change again, within `auth`'s limits per destination.
- A pending change doesn't reserve the contact: sign-up and other users' changes check only the users' contacts.
- Pending changes are deleted with the user's purge.
- Audit: `party.contact_change.register` (after: `channel` and `destination`, with `/destination` as a personal field), `party.contact_change.remove` when it is dropped, and `party.user.change_contact` (the user before and after, with its personal fields), all with the user in `subject_ids`.

## Tables

All tables live in the `party` schema (see Migrations in `backend/docs/database.md`) and follow Table design in `backend/docs/database.md`.

| Table | Description |
|---|---|
| `party.users` | users; `email` is nullable (it was `NOT NULL` until accounts without e-mail; dropping the constraint only widens it), and its unique index lets several users have none; `email_proven_at` and `phone_proven_at` (`TIMESTAMPTZ`) and `confirmation_channel` (`TEXT`, `email` or `whatsapp`) are nullable; the unique index on `document` covers only confirmed users not removed (`users_confirmed_document_key`, which replaced `users_document_key` with the claims); the one on `phone` covers only proven phones of users not removed (`users_proven_phone_key`, which replaced `users_phone_key`); `replacements` is a `TIMESTAMPTZ[]`, empty by default |
| `party.contact_changes` | pending contact changes; unique `(user_id, channel)`, so a new request replaces the pending one (an upsert); `user_id` references `party.users` with `ON DELETE CASCADE`, so purging a user deletes their pending changes |
