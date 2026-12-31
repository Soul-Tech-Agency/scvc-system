# auth: contact change and company purge confirmations

## Contact change

A user's new e-mail or phone takes effect only after the user confirms a code sent to it. `party` keeps the pending change (see Contact change in `crates/party/docs/users.md`); `auth` owns the code.

1. `party` publishes `ContactChangeRequested`, with the new contact in `destination`.
2. `SendContactChangeCodeUseCase` creates a `ContactChange` code for that destination and channel and publishes `LoginCodeRequested`; `notification` sends it. The Security rules (`docs/codes-and-security.md`) apply: above the limits per destination, or the sum of these codes in the whole system, it sends nothing and records only the inbox entry. The code's `created_at` is the event's `occurred_at` (when the user asked), so the newest code is the one of the last request even when two requests are handled in swapped order; it still expires 10 minutes after it is generated.
3. The logged-in user sends the new contact and the code (`ConfirmContactChangeUseCase`, with `&Caller`). Only the user's newest `ContactChange` code is checked, and only if it is unused, unexpired, and went to that contact. A contact other than the one that code went to answers `invalid_code` without counting an attempt; a wrong code on the right contact counts the attempt as in a login. While the user is capped (see Security rules in `docs/codes-and-security.md`), it answers `too_many_attempts`. If it matches, in one transaction: it marks the code used, ends all of the user's other sessions (the current one stays), and publishes `ContactChangeConfirmed` (`user_id`, `channel`, `destination`). `party` then changes the contact.
4. A `ContactChange` code never opens a session: `POST /auth/sessions` answers it with `invalid_code`. `POST /auth/codes` never creates one.

- The confirmation records one `ActionPerformed` (`auth.login_code.confirm_contact_change`), with `/destination` as a personal field and the user in `subject_ids`; the code never goes there.

## Company purge confirmation

An owner's request to purge a company takes effect only after the owner confirms a code. `party` keeps the request (see Purging a company in `crates/party/docs/company-purge.md`); `auth` owns the code.

1. `party` publishes `CompanyPurgeRequested` (`purge_request_id`, `company_id`, `user_id`, `channel`, and the owner's own e-mail or phone as `destination`).
2. `SendCompanyPurgeCodeUseCase` creates a `CompanyPurge` code for that user, destination, and channel, keeping the request in its `purge_request_id`, and publishes `LoginCodeRequested`; `notification` sends it. The Security rules (`docs/codes-and-security.md`) apply. As in a contact change, the code's `created_at` is the event's `occurred_at` (when the owner asked), so the newest code of a request is the one asked last even when two are handled in swapped order; it still expires 10 minutes after it is generated.
3. The logged-in owner sends the request's id and the code (`ConfirmCompanyPurgeUseCase`, `POST /auth/company-purge-confirmations`, with `&Caller`). The newest code is per purge request: only the user's newest `CompanyPurge` code for that request is checked, and only if it is unused and unexpired, so an owner confirms the purges of two companies independently. A request with no code of that user answers `invalid_code` without counting an attempt; a wrong code counts the attempt as in a login. While the user is capped (see Security rules in `docs/codes-and-security.md`), it answers `too_many_attempts`. If it matches, in one transaction, it marks the code used and publishes `CompanyPurgeConfirmed` (`purge_request_id`, `user_id`). `party` then schedules the purge.
4. A `CompanyPurge` code never opens a session, and `POST /auth/codes` never creates one.

- The confirmation records one `ActionPerformed` (`auth.login_code.confirm_company_purge`), with the user in `subject_ids`; the code never goes there.

## Usecases

### LoginCode

| Usecase | Who can | Rules |
|---|---|---|
| send_contact_change_code | `System` only | `SendContactChangeCodeUseCase`, called by the `ContactChangeRequested` subscriber; see Contact change |
| confirm_contact_change | the user themselves | `ConfirmContactChangeUseCase`, `POST /auth/contact-changes` with the new contact and the code; see Contact change |
| send_company_purge_code | `System` only | `SendCompanyPurgeCodeUseCase`, called by the `CompanyPurgeRequested` subscriber; see Company purge confirmation |
| confirm_company_purge | the user themselves | `ConfirmCompanyPurgeUseCase`, `POST /auth/company-purge-confirmations` with the request's id and the code; see Company purge confirmation |

## Routes

| Usecases | Routes |
|---|---|
| login code confirm_contact_change | `POST /auth/contact-changes` (200), with `{ "email", "code" }` or `{ "phone", "code" }`; answers `channel` and `destination` of the confirmed contact; needs the `session` cookie, whose session is the one kept |
| login code confirm_company_purge | `POST /auth/company-purge-confirmations` (200), with `{ "purge_request_id", "code" }`; answers the confirmed `purge_request_id`; needs a logged-in user |

- `POST /auth/contact-changes` takes exactly one of `email` or `phone`, plus `code`; anything else (neither, both, or another field) answers 400 `bad_request`.
- `POST /auth/company-purge-confirmations` takes exactly `purge_request_id` and `code`; a missing or unknown field answers 400 `bad_request`.
