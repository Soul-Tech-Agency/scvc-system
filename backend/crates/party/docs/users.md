# party: users and contact change

## Entities

### User

A person who accesses the system. Can be an individual (CPF) or a legal entity (CNPJ), e.g., a contractor hired as a legal entity (PJ). There is no password: access is through a code sent by e-mail or WhatsApp, handled by the `auth` module.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| name | `String` | required, cannot be empty; at most 200 characters, without control characters (see Text fields) |
| email | `Option<Email>` | optional (decided: "not everyone has e-mail, but everyone has WhatsApp"); unique among users when present |
| phone | `Phone` | required; unique among users; the only way in for a user without e-mail |
| document | `Document` | required; CPF or CNPJ; unique among users |
| confirmed_at | `Option<DateTime<Utc>>` | set when the user confirms the sign-up code (event `UserConfirmed`); `None` while unconfirmed |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |
| replacements | `Vec<DateTime<Utc>>` | for an unconfirmed user that replaced others (see Unconfirmed users): when each replacement of its document happened in the last hour, its own included; empty otherwise |

**Unconfirmed users:** they can't log in, be members, or create companies. A daily job (`purge_unconfirmed`) purges the users not confirmed within 24 hours, which frees their e-mail, phone, and document.

**A new sign-up replaces an unconfirmed one with the same document.** Someone who typed a wrong phone (or e-mail) never gets the code, and without this rule his CPF would stay taken for 24 hours. So a sign-up whose document belongs to an unconfirmed user replaces that user, in one transaction:

- `party` purges the unconfirmed user, as `purge_unconfirmed` does, publishing `UserPurged` (so `auth` expires his codes and deletes his tries; the codes stay until `auth`'s cleanup, so the limits per destination still count them, see Security rules in `crates/auth/docs/codes-and-security.md`).
- It then registers the new one, publishing `UserRegistered`.
- The replaced user's e-mail and phone don't count against the new sign-up. Every other user's still do (`email_in_use`, `phone_in_use`).
- A confirmed user's document still answers `document_in_use`.
- Audit: `party.user.purge` of the replaced user (actor `Anonymous`, the replaced user in `subject_ids`), then `party.user.register`.
- A code sent for the replaced account no longer works: its contact now finds no user, or the new one, whose newest code is the one checked.
- At most 3 replacements per document in any rolling hour. The new user carries the times of the replacements of the last hour, its own included (`replacements`); a sign-up that would be the 4th answers 429 `too_many_sign_ups` and changes nothing. Without this cap, each replacement would start a new user, and repeated sign-ups could send codes to one phone without end.

**Known risks** (accepted):

- Someone who knows a person's CPF can take it while that person's sign-up is pending: he replaces the pending sign-up with his own contacts, as he could already hold the CPF for 24 hours by signing up first. A confirmed account is never touched. The new user starts `auth`'s per-user caps from zero, but the limits per destination, the cap of replacements, and `app`'s per-IP budget on `POST /users` still hold.
- The same person can use the 3 replacements of an hour, so the owner of the CPF gets `too_many_sign_ups` for up to an hour.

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
| register | anyone (sign-up) | unique email (when given), phone, and document, except that it replaces an unconfirmed user with the same document (see Unconfirmed users); creates the user unconfirmed; the request carries `confirmation_channel` (`email` or `whatsapp`), where the sign-up code goes: without an e-mail it must be `whatsapp` (`DomainError::Invalid` on `email`, "Informe o e-mail para receber o código por e-mail."); publishes `UserRegistered` |
| get | the user themselves | |
| list | — | don't implement for now |
| update | the user themselves | only the name; the e-mail and the phone change only through Contact change |
| remove | the user themselves | blocked if they are the only owner of any company; also removes their memberships; publishes `UserRemoved` |
| purge | the user themselves | same block as `remove`; deletes the user and their memberships; publishes `UserPurged` |
| confirm | `System` only | `ConfirmUserUseCase`, called by the `UserConfirmed` subscriber; sets `confirmed_at` |
| request_contact_change | the user themselves | `RequestContactChangeUseCase`; see Contact change |
| apply_contact_change | `System` only | `ApplyContactChangeUseCase`, called by the `ContactChangeConfirmed` subscriber; see Contact change |
| purge_unconfirmed | `System` only | `PurgeUnconfirmedUsersUseCase`, called daily by `app`; purges the users not confirmed within 24 hours, publishing `UserPurged` for each one |

## Routes

| Usecases | Routes |
|---|---|
| user register (sign-up) | `POST /users` |
| user get, update, remove, purge (the user themselves) | `GET /me`, `PATCH /me`, `DELETE /me`, `POST /me/purge` |
| user request_contact_change (the user themselves) | `POST /me/contact-changes` (202) |

- `POST /users` takes `email` optional (absent or `null` for none); `GET /me` answers `email: null` for a user without one.

- `POST /me/contact-changes` takes `{ "email": ... }` or `{ "phone": ... }`; neither, both, or any other field answers 400 `bad_request`. It answers the pending change: `id`, `channel` (`email` or `whatsapp`), `destination` (normalized), and `created_at`. There is no route to read a pending change.

## Errors

The codes this module answers besides the kernel's (see Errors in `backend/docs/http.md`):

| Code | Status | Message | When |
|---|---|---|---|
| `email_in_use` | 409 | Este e-mail já está em uso por outra conta. | sign-up with the e-mail of a user not removed |
| `phone_in_use` | 409 | Este telefone já está em uso por outra conta. | sign-up with the phone of a user not removed |
| `document_in_use` | 409 | Este CPF ou CNPJ já está em uso por outra conta. | sign-up with the document of a confirmed user not removed (an unconfirmed one is replaced) |
| `too_many_sign_ups` | 429 | Muitos cadastros com este CPF ou CNPJ. Tente de novo em uma hora. | sign-up that would be the 4th replacement of an unconfirmed user with the same document in the last hour (see Unconfirmed users) |
| `contact_unchanged` | 422 | Este já é o seu contato atual. | `request_contact_change` with the user's current e-mail or phone |
| `contact_in_use` | 422 | Este e-mail ou telefone já está em uso por outra conta. | `request_contact_change` with the e-mail or phone of another user not removed (unconfirmed ones included) |

The 409 answers carry no `field`. Two requests at the same time can still get the kernel's generic 409 `conflict` from the database's unique index.

## Contact change

A user's e-mail or phone changes only after the user confirms a code sent to the new contact. `party` keeps the pending change, and `auth` owns the code, as in sign-up.

1. The user asks for the change (`RequestContactChangeUseCase`), with exactly one of `email` or `phone`. The new contact must differ from the current one (`DomainError::Rule` with code `contact_unchanged`, "Este já é o seu contato atual.") and must not belong to another user not removed (`contact_in_use`, "Este e-mail ou telefone já está em uso por outra conta."). In one transaction, it saves the `ContactChange`, replacing the user's pending one for the same channel, and publishes `ContactChangeRequested`. It answers 202 with the pending change: the user's e-mail or phone doesn't change yet.
2. `auth` sends a `ContactChange` code to the new contact: by e-mail for an e-mail, by WhatsApp for a phone (see Contact change in `crates/auth/docs/confirmations.md`).
3. The user confirms the code in `auth`, which ends the user's other sessions and publishes `ContactChangeConfirmed`.
4. `ApplyContactChangeUseCase` finds the user's pending change for the event's channel:
   - none, one with another destination (a newer request replaced it), or a removed user: it records only the inbox entry;
   - the contact now belongs to another user (taken after the request): it deletes the pending change and leaves the user as is;
   - otherwise: it sets the user's e-mail or phone to the destination and deletes the pending change, in one transaction.

- A user without e-mail adds one the same way (`{ "email": ... }`): there is no current e-mail, so never `contact_unchanged`. There is no way to remove an e-mail.
- A pending change has no expiry of its own: it is applied only with a valid code, which `auth` expires after 10 minutes. For a new code, the user asks for the change again, within `auth`'s limits per destination.
- A pending change doesn't reserve the contact: sign-up and other users' changes check only the users' contacts.
- Pending changes are deleted with the user's purge.
- Audit: `party.contact_change.register` (after: `channel` and `destination`, with `/destination` as a personal field), `party.contact_change.remove` when it is dropped, and `party.user.change_contact` (the user before and after, with its personal fields), all with the user in `subject_ids`.

## Tables

All tables live in the `party` schema (see Migrations in `backend/docs/database.md`) and follow Table design in `backend/docs/database.md`.

| Table | Description |
|---|---|
| `party.users` | users; `email` is nullable (it was `NOT NULL` until accounts without e-mail; dropping the constraint only widens it), and its unique index lets several users have none; `replacements` is a `TIMESTAMPTZ[]`, empty by default |
| `party.contact_changes` | pending contact changes; unique `(user_id, channel)`, so a new request replaces the pending one (an upsert); `user_id` references `party.users` with `ON DELETE CASCADE`, so purging a user deletes their pending changes |
