# Gateways and audit

## Gateways

External services (SMTP, the WhatsApp API, SEFAZ) are called only through a gateway: a trait in `application/gateways/`, an implementation in `infra/gateways/`, and a fake. `app` builds the implementations from environment variables. Credentials never go to the database, the repository, or a log; the only exception is each company's A1 certificate, kept encrypted by `fiscal`. A failed call returns `UseCaseError::Gateway`.

## Audit

The `audit` module records every request and every change.

- Every usecase that changes data builds an `ActionPerformed`, and every repository write method takes it as a required parameter, so a change without an audit record doesn't compile. Reads don't build one.

```rust
let action = ActionPerformed::new(actor, "party.partner.update", "partner", partner.id())
    .before(before)
    .after(after)
    .personal_fields(["/name", "/phone", "/document"])
    .subject_ids([partner.id()]);
```

- The action is `<module>.<entity>.<usecase>`. `before` and `after` are `serde_json::Value`s built in `application` from the entity's getters (entities don't derive serde); `register` has no `before`, and `purge` has no `after`.
- `personal_fields` are the JSON Pointer paths (RFC 6901) of every value in `before`/`after` that holds personal data, one per list element (`/participants/0/name`). Personal data: names of users and partners, e-mails, phones, documents, state registrations, addresses (street, number, complement, district, and CEP; the city, its code, and the state don't identify a person on their own), plates, codes that may hold a document (a scale's participant code), every free text a user types (descriptions, notes, reasons), IPs, and user agents.
- `subject_ids` are the ids of the people the data is about (users, partners).
- `read_permission` (optional, `.read_permission("partner_payment_account:read")`) is the permission a reader of the audit needs to see the record's personal values: `audit` shows them as `"[restricted]"` to a reader without it (see Protected values in `crates/audit/CLAUDE.md`). Set it on every record of data more sensitive than the audit itself, which a member with `change_record:read` must not read without the subject's own read permission: a partner's payment accounts (`partner_payment_account:read`), and later salaries or biometric photos. Without it, the record shows as stored to anyone who reads the audit.
- A subscriber that deletes or unlinks data because of `UserPurged`, `PartnerPurged`, or `CompanyPurged` records one `ActionPerformed` for the whole operation: action `<module>.<event in snake_case>` (`weighing.partner_purged`), the entity and id of what was purged, and only counts in `after`.
- Access codes, session tokens, and key secrets never go into an audit record, an event (except `LoginCodeRequested`), or a log.
- Fakes keep the `ActionPerformed`s and events they receive, so tests can assert on them.
