# auth: integration keys

## Entities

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
- A key can never carry `partner_payment_account:create`, `:update`, or `:delete`, so a program can't change where the company sends a partner's money; `partner_payment_account:read` is allowed. A `register` or an `update` of the permissions with one of them is `invalid` on `permissions` ("Uma chave de integração não pode cadastrar, alterar nem remover contas para pagamento dos parceiros."), for the owner too. The rule is checked when permissions are given, not when a stored key is read: a key that already had one keeps it, and changing that key's permissions requires leaving it out.
- A key can never carry a permission of `OWNER_GRANTED_PERMISSIONS` (`shared_account:use`, ADR 0025 D1.2; `shareholder_account:read` and `shareholder_account:post`, ADR 0042 D8.1; `tax_rule:create`, `tax_rule:update`, `tax_rule:delete`, `fiscal_profile:read`, `product_tax:update`, `tax_profile:create`, `tax_profile:update`, `tax_profile:delete`, `partner_tax_profile:update`, `withholding_tax:create`, `withholding_tax:update`, and `withholding_tax:delete`): `invalid` on `permissions`, checked like the rule above, with "Chaves de integração não usam conta de outra companhia." for `shared_account:use` and "Chaves de integração não acessam a conta corrente de sócios." (proposed text, for the PO to confirm) for a `shareholder_account:*` permission, and "Chaves de integração não alteram dados fiscais nem leem o perfil fiscal." (approved by the user, 2026-12-16) for the fiscal ones; a stored key that already holds one keeps it until its permissions change, and `tax_rule:read`, `product_tax:read`, `tax_profile:read`, `partner_tax_profile:read`, and `withholding_tax:read` stay allowed; with both, the first in code order (`shared_account:use`) answers.
- A key can never carry a permission starting with a prefix of `KEY_FORBIDDEN_PERMISSION_PREFIXES` (ADR 0033 D8.1, #85 B11; ADR 0049 D5): `invalid` on `permissions`, with the prefix's own text: "Chaves de integração não acessam câmeras nem gravações." for `camera:` and `camera_recording:` (decided by the user 2026-11-27, Phase 0 review, P-118), "Chaves de integração não criam ticket manual." for `manual_ticket:` (Security L-4), "Chaves de integração não desfazem ticket ligado a nota, contrato ou conta." for `linked_ticket:`, "Chaves de integração não enviam nem conciliam extratos." (proposed text, for the PO to confirm) for `bank_statement:` (ADR 0045 R2.9 F9), "Chaves de integração não acessam modelos nem documentos para impressão." for `printable_form:` and `printable_form_template:` (ADR 0035 A2.9: no key builds, issues or reads a printable document, and none of its routes serves a key), and "Chaves de integração não registram recebimento de insumos." for `input_receipt:` (#107: receiving is of a person). Checked on `register` and on an `update` of the permissions, before the owner-granted rule above, so `manual_ticket:create`, `bank_statement:create` and `bank_statement:reconcile` (also owner-granted) answer their own text; a stored key is read back unchanged.
- `price:negotiate` (#97) is an ordinary permission for a key: allowed, and never on a key it was not given to.
- A `Restricted` member can only create or update a key whose permissions, with everything they imply, are all among their own (#158: who sees the bills without the pay can't give a key the pay, nor leave a key seeing it in Lançamentos, Baixas or Auditoria without Contas a pagar: `Actor::require_pay_to_open`, `crates/shared_kernel/docs/caller-and-actor.md`; a key that already saw it can still be renamed and changed). The owner has no such limit.
- Only who approves a manual ticket (an owner, or `manual_ticket:manage`) gives a key `ticket:create`, on `register` or by adding it on `update`: a ticket sent by a key counts as the scale's and enters the stock with no approval (Approval in `backend/crates/weighing/docs/manual-tickets.md`), so a key would otherwise be a way around it. The member needs that permission besides `ticket:create` itself. A key that already has `ticket:create` keeps sending, whoever created it, and who can't approve can still rename it, narrow it, change its other permissions (within the rule above) and revoke it.
- Owner-only operations can't be given to a key, because they aren't permissions.

## This module's permissions

Exported in `pub const PERMISSIONS`:

```
integration_key:create  integration_key:read  integration_key:update  integration_key:delete
```

## Usecases

### IntegrationKey

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `integration_key:create` | name unique within the company; at most 50 keys not revoked per company (`KEYS_OF_A_COMPANY`), counted in the same transaction, under an advisory lock of the company; see the rules for a key's permissions; the response has `data` (the key without the secret) and `key` (the full key, the only time it is shown) |
| get / list | owner or `integration_key:read` | never returns the secret |
| update | owner or `integration_key:update` | only the name and the permissions can change; see the rules for a key's permissions |
| remove | owner or `integration_key:delete` | revokes the key |
| revoke_of_company | `System` only | `RevokeCompanyKeysUseCase`, called by the `CompanyRemoved` subscriber: revokes every key of the company; one `ActionPerformed` (`auth.company_removed`) with the count |
| purge_of_company | `System` only | `PurgeCompanyKeysUseCase`, called by the `CompanyPurged` subscriber: deletes every key of the company, revoked ones included (the keys are all `auth` keeps of a company); one `ActionPerformed` (`auth.company_purged`) with the count; without keys it records only the inbox entry |
| purge | — | not exposed; keys are purged together with the company |

## Routes

| Usecases | Routes |
|---|---|
| integration key register, list, get, update, remove | `POST /integration-keys` (201, `data` and `key`), `GET /integration-keys`, `GET /integration-keys/{id}`, `PATCH /integration-keys/{id}`, `DELETE /integration-keys/{id}`; they act on the active company |

- `PATCH` bodies carry only the fields that change; an unknown field answers 400 `bad_request`. An update that changes nothing writes nothing and records no `ActionPerformed`.
- `PATCH /integration-keys/{id}` also takes the values the client read: `current_name` and `current_permissions` (in any order), each optional. When one is sent and isn't what is stored, the answer is 409 `conflict` and nothing is written. An update also conflicts when the key changes between its read and its write.

## Errors

The codes this module answers besides the kernel's (see Errors in `backend/docs/http.md`):

| Code | Status | Message | When |
|---|---|---|---|
| `integration_key_name_in_use` | 409 | Já existe uma chave de integração com este nome nesta companhia. | integration key `register` or `update` with the name of another key of the company, not revoked |
| `integration_key_limit` | 422 | Esta companhia já tem 50 chaves de integração, o máximo. Revogue uma que não usa mais para criar outra. | integration key `register` in a company that already has 50 keys not revoked |

- The 409 answers carry no `field`. Two requests at the same time can still get the kernel's generic 409 `conflict` from the database's unique index.
- A `Restricted` member breaking the rules for a key's permissions gets 403 `forbidden`. For `ticket:create` given by who can't approve, the message is "Um ticket enviado por uma chave entra no estoque sem aprovação. Por isso, só um dono ou quem aprova ticket manual pode dar a uma chave a permissão "Criar" em Tickets."

## Tables

All tables live in the `auth` schema (see Migrations in `backend/docs/database.md`) and follow Table design in `backend/docs/database.md`.

| Table | Description |
|---|---|
| `auth.integration_keys` | keys; unique `(company_id, name)` among keys not revoked |
