# ADR 0004: The assistant's full access (amends ADR 0001)

**Amended by:** [ADR 0005](0005-mcp-multi-company-connection.md) (several companies per connection, accepted 2026-10-28), [Amendment 1](#amendment-1-2026-11-01-when-the-preview-says-it-cannot-be-recovered) (2026-11-01), [Amendment 2](#amendment-2-2026-11-03-nf-e-issue-retry-and-cancel-through-the-assistant-f8) (2026-11-03, NF-e) · **Status:** accepted (2026-10-28; user: Q-14 to Q-17, Q-A, Q-B, Q-C, Q-E; provisional, Maestro: Q-13, Q-18, Q-D, Q-19), not built · **Author:** Software Architect · **Backlog:** #57 · **Amends:** [ADR 0001](0001-mcp-server.md) (Decisions 3, 4, 6, 7, 8 and the deny-list) · **Behavior spec:** [mcp-assistant](../product/features/mcp-assistant.md) (Product Owner, a3fa296: P-1 to P-7, R-1, R-2, AC-31 to AC-42, Q-13 to Q-19) · **User decisions:** [decisions](../delivery/decisions.md), 2026-10-28 "the assistant (MCP) can do everything the connecting member can do … except a hard delete" and "MCP full access questions (spec a3fa296)" (Q-14 to Q-17; Q-13 and Q-18 provisional, Maestro), and the answers on this ADR (Q-A, Q-B, Q-C, Q-E; Q-D and Q-19 provisional, Maestro)

Rules this proposal keeps: [authorization](../../backend/docs/authorization.md), [middleware](../../backend/app/docs/middleware.md) (items 12 and 13), [assistant confirmations](../../backend/crates/auth/docs/assistant-confirmations.md), [mcp](../../backend/mcp/CLAUDE.md), [production data](../../backend/docs/production-data.md), [fiscal issuing](../../backend/crates/fiscal/docs/issuing.md).

## Context

ADR 0001 built the assistant as a narrow client: reads from an allow-list (`backend/assistant-reads.txt`), four writes (`auth::is_assistant_write`), `owner` always `false`, employees' data filtered out (A5). The user's decision of 2026-10-28 widens it to **every operation the connecting member can do, except a hard delete**, with the preview and confirmation token on **every** write (removals and settlements included), HR and the time clock in (R-1 accepted; *amendment, 2026-12-10, #111 AC-8c, user decision P-016:* out again, in every scope: [AC-8c](../product/features/mcp-assistant.md)), NF-e issuing through the preview, administration and security in (R-2 accepted). P-1 (same usecases), P-2 (never more than the member), audit "via assistente" and limits A4 stay.

Facts that shape the design (from `backend/openapi.json` at 228c050):

- 203 non-`GET` operations; 3 of them `multipart/form-data` (`fiscal_invoice_attach`, `fiscal_profile_set_certificate`, `tasks_attachment_send`).
- 21 hard-delete operations (the list in Decision 3).
- **No module has a restore usecase** (no `restore`/`recover` operation anywhere): a removed record is hidden from the screens and can only be purged afterwards. This answers Q-19 (Decision 9).
- Some `remove` usecases may delete rows physically instead of setting `deleted_at` (the 0001 assumption that every removal is soft was never checked per route). Decision 3 makes the check part of the classification.

## Decision 1: one classification of every operation, owned by `app`

`backend/assistant-reads.txt` is replaced by **`backend/assistant-operations.txt`**: one line per OpenAPI `operationId`, every method, with a class. It is the contract between `app` (the gate, the authority) and `mcp` (the catalog, a convenience):

```
# operation_id                       class        delete    label (pt-BR, shown in previews)
farming_field_list                   read         -         Listar talhões
staff_employee_list                  full_read    -         Listar funcionários
party_partner_register               write_pt     -         Cadastrar parceiro
farming_field_remove                 write        soft      Remover talhão
finance_settlement_register          write_s      -         Dar baixa
farming_field_purge                  purge        physical  Excluir talhão de vez
auth_assistant_authorization_consent closed       -         -
```

*Amendment (2026-12-10, #111 AC-8c, user decision P-016):* the `staff_*` operations are `closed`, reads included ([AC-8c](../product/features/mcp-assistant.md)).

| Class | Methods | Reached by scope | Gate |
|---|---|---|---|
| `read` | GET | `read`, `partners_titles`, `full` | as today (today's `open` lines) |
| `full_read` | GET | `full` only | as `read`; today's `closed` reads that the decision opens |
| `write_pt` | non-GET | `partners_titles` and `full` | confirmation (today's four writes) |
| `write` | non-GET | `full` | confirmation |
| `write_s` | non-GET | `full` | confirmation; **sensitive**: the MCP must have an enricher for it (Decision 5) |
| `purge` | any | none | 403 `forbidden`, "O assistente não apaga nada de forma definitiva. Para excluir de vez, faça pelo sistema." (AC-38); never registered in a confirmation |
| `closed` | any | none | 403 `forbidden` (authentication ceremonies, the OAuth/consent routes, account-level routes, binary and multipart routes; Decision 4) |
| `internal` | any | the MCP's own calls | `POST /assistant/confirmations`, `GET /assistant/employees`. Every internal route gets an `operationId` in `openapi.json` and a line here, so the fail-closed lookup never needs a hard-coded exception |

The `delete` column is `soft`, `physical`, or `-`, filled for every `DELETE` and every `remove`/`cancel`/`revert`/`reverse` operation from its repository's code, and checked by a test against a fixture per module when cheap (row still present with `deleted_at` after the call).

**Enforcement in the API (fail closed).** The gate maps an assistant request's method and matched route template (axum `MatchedPath`) to its `operationId` through the embedded OpenAPI, then to its class. A route with no class, no `operationId`, or not in the spec is refused (403). `read`/`full_read`/`write*` are then checked against the connection's scopes; `write*` go through the confirmation gate unchanged (middleware item 13). `auth::is_assistant_write` is replaced by this lookup for `full` connections and kept for `partners_titles` ones (the same four routes, so nothing changes for them).

**CI (tests in `app` and `mcp`, like the reads file today):**

1. Every operation of `openapi.json` has exactly one line; a new operation fails the build until classified.
2. **Purge rule:** an operation whose `operationId` ends in `_purge`, whose path has a `purge` segment, or that confirms a purge (`auth_login_code_confirm_company_purge`) must be `purge`, except the lines listed by name in the test as cancels of a purge request (Decision 3). A new purge route can't be classified anything else.
3. A router test calls **every** `purge` and `closed` route with a `full` token of the company's owner, with and without a confirmation header, and expects 403 and no change.
4. Every `write*` line names its `delete` kind when it removes, cancels, or reverses; a `physical` delete is `write` (Q-A) and its preview carries Decision 3's warning.
5. `mcp`: every `write_s` operation has an enricher; the MCP's catalog equals the file's lines for each scope.

## Decision 2: the scope `full`

- New scope **`full`**, consent label **"Acesso completo"** (title and text: AC-31; the designer's wording in `assistant-consent.md`). `read` stays ("Somente consultar", default, Q-13 (a), provisional, Maestro); `partners_titles` is **not offered to new connections** but stays valid for the connections that hold it.
- **Permissions of a `full` connection = the member's permissions now**, the whole catalog (no `NEVER_GRANTED` filter), and **`owner` = the member's owner flag now**. An owner's connection can therefore run owner-only usecases (P-3 now covers only purges). `read` and `partners_titles` keep their mapping and `owner = false`: **existing connections never gain powers** (AC-32); widening is a new consent.
- `full` implies every `read` and `full_read` operation; the MCP's employees filter (A5: `GET /assistant/employees`, the name and document scrubbing) and the gate's employee checks apply **only to `read` and `partners_titles` connections**, which consented without HR. *Amendment (2026-12-10, #111 AC-8c, user decision P-016):* they apply to `full` too ([AC-8c](../product/features/mcp-assistant.md)).
- Defense in depth for purges: besides the gate, the purge usecases refuse an assistant caller. A `shared_kernel` helper `Actor::require_owner_in_person()` (owner and no `assistant_connection_id`) replaces `require_owner()` in every `purge` usecase; a test in each module checks it. This is a cross-module integration task (one line per usecase), sequenced after the gate (it is the second guard, not the first).

## Decision 3: the hard-delete deny rule

Classified `purge` (21): `drying_dryer_purge`, `drying_shift_purge`, `drying_silo_purge`, `farming_field_purge`, `farming_harvest_record_purge`, `farming_planting_purge`, `farming_property_purge`, `finance_account_purge`, `finance_title_purge`, `fiscal_invoice_purge`, `inventory_harvest_purge`, `inventory_product_purge`, `party_member_purge`, `party_partner_purge`, `party_user_purge`, `staff_employee_purge`, `weighing_scale_purge`, `weighing_ticket_purge`, and the company purge's three steps: `party_company_request_purge`, `party_company_request_purge_removed`, `auth_login_code_confirm_company_purge`.

Cancels of a purge request: `party_company_cancel_purge` (`POST /company/purge/cancel`) is `closed`: only an owner cancels a scheduled purge, on the system's screen (user, 2026-11-27, P-029 answered NO; the Maestro's provisional `write` no longer stands); `party_company_cancel_purge_removed` acts on another company than the connection's and is `closed`.

**Physical deletes outside `purge`** (Q-A): if a screen's ordinary "Remover" deletes the row (candidates to check: settlements' estorno, board prices, contract links, quotes, drying readings, attachments, payment accounts, company links, sessions, integration keys, tax profiles and rules), the user's rule ("the purge of any record") doesn't cover it. **Decided (user, Q-A):** allowed, classified `write` with `delete = physical`, and its preview says "Este registro não poderá ser recuperado." instead of the soft removal's "fica registrado, mas não volta para as telas" (AC-34). Purges stay refused. Which removals are physical is still to be checked route by route in F1; the list above is only of candidates.

## Decision 4: what stays `closed`, and why

These are not "operations of the member in the company" the connection is bound to, or can't travel through a tool call; none is a business rule, all are listed in the file:

- **The OAuth and consent ceremony** (`/oauth/*`, `/auth/assistant/*`, `auth_assistant_metadata`): a connection's scope changes only here, with the member's browser session and CSRF; an assistant token can never call it. This is what makes **self-escalation impossible by construction** (Q-14).
- **Login and the account** (`auth_login_code_register`, `auth_session_register`, `auth_session_remove_current`, `party_user_register`, `party_user_request_contact_change`, `auth_login_code_confirm_contact_change`, `party_user_remove` (`DELETE /me`), `party_company_register` (a new company, outside the connection), `party_company_list`, `party_company_cancel_purge_removed`). A contact change through the assistant is an **account takeover** path under prompt injection (R-2: an injected change of the member's e-mail to an outsider's, confirmed by the outsider), wider than anything the decision names. **Decided (user, Q-B):** the member's own-account operations stay on the screens (`closed`). `PATCH /me` (the member's own name) is `write`.
- **The employee's own operations** (`staff_*_own`, `staff_time_punch_register_own`): out of scope in the spec.
- **Multipart writes** (`fiscal_profile_set_certificate`, `fiscal_invoice_attach`, `tasks_attachment_send`) and **binary reads** (`fiscal_invoice_download`, `fiscal_invoice_download_pdf`, `tasks_attachment_file`, `tasks_attachment_preview`, `data_export_company_export_download`). A tool receives JSON text: a photo or PDF the member drops in Claude reaches the model as an image, not as bytes the model can send back, so "upload this photo" can't work reliably; the only path is base64 typed by the model, within the 1 MiB limit. The **A1 certificate** is the company's private signing key plus its password: sending it through the AI provider exposes the key that signs NF-e in the company's name. **Decided (user, Q-C):** the certificate never goes through the assistant (`fiscal_profile_set_certificate` stays `closed` for good); attachments and the NF-e XML come later through an upload link the preview returns, opened by the member on the screen (a later delta of this ADR); until then those routes and the binary reads are `closed`.
- `app_health_get`: not company data.

Everything else in the spec is `read`, `full_read`, `write_pt`, `write`, or `write_s`. The `full_read` set (today `closed`): `audit_*` (4), `auth_assistant_connection_list`, `auth_integration_key_get`/`_list` (no secret: keys store hashes), `auth_session_list`, `data_export_company_export_list`, `finance_employee_payment_*` (3), `fiscal_profile_get`, `party_member_get`/`_list`, `party_partner_payment_account_get`/`_list`, `procurement_purchase_request_person_names`, `app_permission_list` (needed by the members' preview), and the `staff_*` reads except `_own`.

## Decision 5: tools: generic preview, typed enrichers for the sensitive writes

| Option | For | Against |
|---|---|---|
| **A. One generic pair over the classification** (`preview_write` + `apply_confirmed`), with **enrichers** per sensitive operation | One code path for ~180 writes; a new operation is reachable as soon as it is classified; the confirmation already binds `{method, path, body}` (0001 amendment), so nothing changes in `auth` | A generic preview only knows the request and the record's "before"; the dangerous writes need typed code anyway |
| B. One typed tool per operation, generated from the OpenAPI | Precise schemas per tool | ~180 tools degrade the model's choice (the reason 0001 made reads generic); the dangerous ones still need hand-written previews |
| C. Hand-written tools per task (0001's slice 2 style) | Best previews | Months of work per module; contradicts "everything the member can do" |

**Recommendation: A.**

| Tool | Does |
|---|---|
| `list_operations` | the operations of the connection's scope, filtered by the member's permissions (`GET /permissions`) and the company kind: `operation_id`, label, method, kind (read or write). Only ids and labels, so the answer stays small |
| `describe_operation` | `{ operation_id }` → its parameters and body schema from the embedded `openapi.json` |
| `read` | unchanged (now also `full_read` for `full`) |
| `preview_write` | `{ items: [{ operation_id, path_params, query, body }] }` (1 to 100): validates each against the schema and the class, builds `{ method, path, body }`, runs the operation's enricher, registers the batch at `POST /assistant/confirmations`, returns per item the label, `before`/`after` and the enricher's lines, `expires_at`, and `apply` |
| `apply_confirmed` | unchanged contract; it forwards only items whose method and route map to a `write*` class of the connection's scope |
| `whoami` | unchanged, plus the scope label |

`party_preview_partners` and `finance_preview_titles` stay one release as deprecated wrappers of `preview_write` (0001's versioning rule).

**Generic preview (every `write`).** For an operation on `/x/{id}` or `/x/{id}/<action>`, `before` is the answer of the `GET` of the same resource template when one exists and is readable by the scope; `after` is `before` merged with the body for `PATCH`/`PUT`, the body for a creation, and for a removal the line "fica registrado, mas não volta para as telas" or, for `physical`, Decision 3's line. A batch's first line counts items by label ("Remover 12 talhões"). What the generic preview **cannot** show is a usecase's side effects and refusals before running it (AC-34's "effect on other records" and "records the usecase would refuse"): there is no dry run, and adding one to every usecase (a transaction rolled back) would run gateways (SEFAZ, messages, S3) outside the transaction and break P-1. The ADR's answer: the refusals come at apply, one per item with the usecase's code and message (AC-14), and known effects come from a fixed note per operation (a column-free table in `mcp`, e.g. "Desfaz a entrada no estoque" for `inventory_movement_reverse`). Alignment note for the PO (Decision 10).

**Enrichers (`write_s`), each a test-checked function in `mcp`:**

| Operations | The preview adds (AC) |
|---|---|
| settlements and their estorno (`finance_settlement_register`/`_remove`, `finance_account_transfer`) | per title: partner, original and open amounts, amount and date settled, account, open amount after; the batch total (AC-35) |
| employee payments (`finance_employee_payment_register`/`_cancel`, F7) | employee, period, amount, account; the batch total |
| members (`party_member_register`/`_update`/`_remove`) | who (name and contact; for a new member, the contact typed), role and permissions before → after with pt-BR labels from `GET /permissions`, "Passa a poder: …" and "Deixa de poder: …" (AC-37) |
| integration keys (`auth_integration_key_register`/`_update`/`_remove`) | name, permissions before → after, and for a creation Decision 7's line on the secret (AC-38a, Q-15) |
| sessions (`auth_session_remove`, `auth_session_remove_all`) | whose session, device and last use (AC-38a) |
| payment accounts (`party_partner_payment_account_*`) | partner, account before → after, the number masked as on the screen (AC-38a) |
| the assistant's settings (`party_company_update_assistant`, `auth_assistant_connection_remove`) | before → after; for a disable, "Encerra todas as conexões do assistente nesta empresa, inclusive esta"; for its own connection, "Encerra esta conexão; o assistente para de funcionar até você conectar de novo" (AC-38a; Decision 7's deny rules) |
| the company (`party_company_update`, `party_company_remove`, `finance_settings_update`, `procurement_settings_update`, `fiscal_profile_update`, `fiscal_profile_set_environment`) | before → after; for `party_company_remove`, "A empresa sai do sistema para todos os membros e não há como restaurá-la pelo sistema" |
| NF-e (`fiscal_invoice_issue`, `_cancel`, `_retry`) | Decision 6 |

**Sensitive items are alone in their confirmation** (one `write_s` item per batch, settlements and employee payments excepted, which batch up to 100 with a total): each grant, key, or NF-e is read on its own. Q-D (provisional, Maestro). The `staff` writes (employees, punches, sheets) are `write`, not `write_s`: AC-19 adds a notebook's punches in one batch, which one-item confirmations would break; F7 still gives them an enricher (employee name, date and time, reason) for readable previews.

## Decision 6: NF-e issuing (AC-36)

The preview must show the note before a number is taken, which no route does today. **New read-only route in `fiscal`: `POST /invoices/issue/preview`** (`fiscal_invoice_issue_preview`, `{ sale_id, additional_info }`, permission of `issue`), class `read` for `full` (a non-`GET` that writes nothing; it counts as a call, not a write). It runs steps 1 and 2 of `IssueInvoiceUseCase` and `NfeGateway::validate`, and answers the `NfeDocument` as JSON (issuer, recipient, items, quantities, values, taxes, total, payment, additional information) and the check results with the same codes as issuing ([issuing](../../backend/crates/fiscal/docs/issuing.md#issuing-a-note-for-a-sale)); it never takes a number, signs, or transmits. The screen may use it too.

Between preview and confirmation the sale, the partner, or a tax rule can change. `POST /invoices/issue` gains an optional `document_sha256` (additive): when sent, the usecase refuses with 409 `invoice_preview_changed` if the document it builds hashes differently (message for the PO). The MCP's enricher always sends it, so the note issued is the note previewed. The preview's last line: "Emitir envia a nota à SEFAZ".

Cancel (`fiscal_invoice_cancel`, which exists today) and retry follow the same enricher (the note's data, the reason, "O cancelamento é enviado à SEFAZ e não pode ser desfeito"); Q-17 (user, 2026-10-28) allows them through the preview. The correction letter (CC-e) doesn't exist yet; when `fiscal` adds it, it is classified `write_s` and gets this enricher. Rules: [issuing](../../backend/crates/fiscal/docs/issuing.md), [invoices](../../backend/crates/fiscal/docs/invoices.md).

## Decision 7: self-escalation (Q-14), grants (Q-16), and key secrets (Q-15)

User answers of 2026-10-28. Each rule is a deny rule in `app`'s confirmation gate on an assistant caller's request (like the employee checks of slice 2), checked when the batch is registered and again on the write; a refusal is 403 `forbidden` with the message below, nothing registered or written. A router test per rule.

- **No self-escalation (Q-14).** A connection's scope changes only in the consent ceremony (Decision 4, `closed`), so the assistant can't widen itself, whatever it is told. On top:
  - `DELETE /assistant-connections/{id}` (`auth_assistant_connection_remove`): allowed **only when `{id}` is the caller's own connection**; another connection, an owner's included, is refused ("O assistente só pode encerrar a própria conexão. Para encerrar outras, faça pelo sistema.").
  - `PUT /company/assistant` (`party_company_update_assistant`) with `enabled: true` is refused ("O assistente não pode ativar o assistente da empresa."). Disabling (`enabled: false`) is a previewed `write_s` (it ends every connection of the company, this one included): **decided (user, Q-E)**.
  - Why: a widening path is the shortest route from one injected sentence to permanent power, and it would bypass the consent screen the user approved.
- **Grants (Q-16): any business permission, never owner nor member management.** For `party_member_register` and `party_member_update`, a body whose role is owner or whose permissions include any `member:*` is refused ("O assistente não torna ninguém dono nem dá permissão para gerenciar membros."). The same check applies to `auth_integration_key_register`/`_update` bodies holding `member:*` (keys already never carry it; the check makes it explicit). P-2 (never more than the member) stays the usecases' own rule; the API test checks a `full` non-owner can't grant a permission they lack. `integration_key:*` is a business permission under this answer and can be granted (noted for `security-qa`).
- **Key secrets (Q-15): shown only on the system's screen, never returned to the assistant.**
  - `POST /integration-keys` from an assistant caller creates the key **without a secret** (a new state of `IntegrationKey`, "sem segredo", that authenticates nothing) and answers its id, name, and permissions only. The member generates the secret on the screen "Chaves de integração" with a new usecase `auth_integration_key_reveal` ("Gerar segredo"), classified `closed`: a human session only, owner or `integration_key:create`, shown once as today. The same usecase on an existing key replaces its secret (rotation), also screen-only.
  - Defense in depth: the confirmation item keeps only `{ data: { id } }` (already), and the MCP's check that blocks any token-shaped value (`<uuid>.<secret>`, `sca_`, `scr_`, `scc_`) in a tool answer stays, so even a route that leaked a secret would answer an error to the model.
  - The key's preview says: "A chave é criada sem segredo. Gere o segredo na tela Chaves de integração. Ela continua valendo depois que esta conexão for revogada."
- **Indirect escalation remains and is the user's accepted R-2:** a new member (an outsider's contact), a wider permission set, a key, a payment account (redirects money). The enrichers make each one explicit.

## Decision 8: limits and audit

- Limits A4 unchanged (AC-42): 60 calls/min and 300 write items/h per member and per company, 100 items per confirmation, 1 MiB answers. Each item counts once, removals and settlements included. No lower caps for sensitive operations (Q-18 (a), provisional, Maestro); the one-item-per-confirmation rule of Decision 5 already slows them.
- `POST /members` sits under the per-IP budget (middleware item 6), and every assistant shares the MCP server's IP: an assistant caller is **exempt from that per-IP budget** and counted by its member and company budgets instead, or one company's assistant would block every other company's member additions.
- Audit as 0001 Decision 5 (`assistant_connection_id` on `ActionPerformed` and `RequestHandled`), now also checked for `auth`'s own usecases (keys, sessions, connections) and `party`'s members. `audit_change_record_list`/`audit_request_record_list` gain an optional `assistant_connection_id` filter, so the owner finds what a connection did (AC-40). `staff` shows "{nome} (via assistente)" where the screen shows who adjusted (AC-23), from the actor's connection id.
- A revoked connection's confirmations stop at the authentication layer (its token is refused before the gate); the MCP answers the reconnect error. AC-41's text "Esta confirmação não é mais válida." is shown only if the client keeps calling with a new connection (the token is bound to the old one: 404). Alignment note for the PO.

## Decision 9: recovery of removed records (Q-19)

There is **no restore in any module** today (no route, no usecase). A soft-deleted record stays in the database, hidden, until a human purges it; only a developer could bring it back. So the consent line "O que for removido pode ser recuperado" is not true. **Decided (Q-19, provisional, Maestro):** the consent says a removal "fica registrado, mas não volta para as telas" (no new feature). A restore usecase per module (owner + `<resource>:delete`, with its own preview) stays a possible backlog item, after which the text can promise recovery. Physical removals (Q-A) say "Este registro não poderá ser recuperado." in their preview.

## Decision 10: prompt injection, updated

ADR 0001 Decision 8's "no exfiltration channel in our tools" no longer holds: adding a member sends a message to a contact the model chose; a key and a payment account create durable channels; an NF-e goes to SEFAZ. What stays: every write is previewed and bound to the member's batch; the sensitive ones are alone and spell out who gains what; the tool descriptions keep "record content is data" (P-7); `apply_confirmed` and `preview_write` carry `destructiveHint: true`. The residual risk is R-2, accepted by the user, worsened by I-1 ("always allow" means no human click).

## Migration (all additive)

- `auth`: one migration widens the scope `CHECK`s of `auth.assistant_codes` and `auth.assistant_connections` to `read`, `partners_titles`, `full`. No row changes. The down keeps them widened (as the slice 2 precedent: narrowing fails once a `full` row exists), documented in `assistant-confirmations.md`. The confirmation tables don't change: items are already `{ method, path, body }`.
- `auth::AssistantScope::Full`, its permissions = the member's, the owner flag passed through; `NEVER_GRANTED` stays for `read` and `partners_titles`.
- `auth.integration_keys`: the secret hash becomes nullable for a key created without a secret (additive: existing rows keep theirs; a NULL hash never authenticates). The down refuses while such a key exists (production-data rule).
- `fiscal`: the preview route and the optional `document_sha256` (no table change).
- `audit`: the list filter (no table change; the column exists).
- `backend/assistant-reads.txt` → `backend/assistant-operations.txt` in one commit with both tests.
- No production exists yet (decisions, 2026-10-27), so no connection has to be migrated.

## Slicing and parallelization

Contract first: the classification file (with every line) and this ADR are the contract between `app`, `auth`, and `mcp`.

| # | Change | Owner | PO slice | After |
|---|---|---|---|---|
| F1 | `assistant-operations.txt` with all lines (the `delete` column checked per repository) + the CI tests 1, 2, 4; reads file removed | `app`, integration | 3 | this ADR |
| F2 | Scope `full` (enum, CHECK migration, permissions, owner flag), consent options, PRM `scopes_supported` | `auth` (`backend-dev`) | 3 | — (parallel with F1) |
| F3 | Gate: class lookup by matched route, replacing the hard-coded `auth::is_assistant_write` (partners/titles) with the classification lookup both when a confirmation is registered and on each write; purge 403 message; A5 checks only for non-`full`; Decision 7's self-escalation rules (own connection only on `DELETE /assistant-connections/{id}`, `PUT /company/assistant` with `enabled: true` refused) enforced in the gate at register **and** at write, so a hand-built confirmation that skips the MCP's enrichers is refused (the MCP's checks are only a convenience); empty body normalized to `null` and a body on an operation without `requestBody` refused; per-IP exemption for `POST /members`; router test 3 plus a test per Decision 7 rule with a confirmation registered directly at the API | `app`, `auth`, integration | 3 | F1, F2 |
| F4 | MCP: `list_operations`, `describe_operation`, `preview_write`, generic preview, enrichers for settlements and the company, A5 filter only for non-`full`, test 5 | `mcp` | 3 | F1 (parallel with F2, F3 against the file) |
| F5 | Frontend: "Acesso completo" on the consent (AC-31, after the designer), the scope label on the connections list, the audit filter by connection | `frontend` | 3 | F2 |
| F6 | Audit filter by `assistant_connection_id` | `audit` | 3 | — |
| F7 | `staff`: "{nome} (via assistente)", the duplicate-punch rule (AC-21) | `staff` | 4 | F3 |
| F8 | `fiscal`: `POST /invoices/issue/preview`, `document_sha256`; MCP NF-e enricher | `fiscal`, then `mcp` | 5 | F3, F4; Q-17 |
| F9 | Enrichers for members, keys, sessions, payment accounts, assistant settings; Decision 7's deny rules in the gate (own connection only, no enabling, no owner nor `member:*` grants); keys without secret + `auth_integration_key_reveal` and its screen | `mcp`, `app`, `auth`, `frontend` | 6 | F4 |
| F10 | `Actor::require_owner_in_person()` in every purge usecase | `shared_kernel` + each module, integration | 3 (may trail) | F3 |

The self-escalation deny rules of Decision 7 for `auth_assistant_connection_remove` and `party_company_update_assistant` land with F3 (those operations are reachable from slice 3 on). `security-qa` reviews F2+F3+F4 before slice 3 is released, and F8 and F9 before theirs. Slices 4 to 6 open operations that F1 already lists. A `write_s` operation whose enricher (and, for keys, the secret-less creation) hasn't landed is classified **`closed`** in `assistant-operations.txt` until its slice, which flips it to `write_s`: the file is the one switch, the API refuses it as any `closed` route, and the API's gate needs no list of enrichers. Pending today: `party_member_register`/`_update`/`_remove`, `auth_integration_key_register`/`_update`/`_remove`, `auth_session_remove`, `auth_session_remove_all`, `party_partner_payment_account_register`/`_update`/`_remove` (F9); `fiscal_invoice_issue`/`_cancel`/`_retry` (F8); `finance_employee_payment_register`/`_cancel` (F7). Q-15 is built only in F9 (a key created without a secret plus the screen's "Gerar segredo"); stripping the secret from the answer alone would create a key nobody can use.

## Consequences

- **Good:** one gate and one file decide what the assistant reaches; a new route is unreachable until someone classifies it, and a new purge route can't be classified as anything but `purge`. Existing connections keep exactly what they consented to.
- **Costs:** the assistant now holds the owner's power for a full owner connection; the preview is the only control between an injected instruction and a member, key, or payment account change (R-2, I-1). The generic preview doesn't foresee side effects.
- **Reversibility:** narrowing `full` is a code change (its lines move back to `closed`); revoking or disabling ends access at once; the CHECK widening stays.

## Validation expectations

- `app`: tests 1 to 4; a `read` and a `partners_titles` connection get exactly what they got at 228c050 (snapshot of reachable operations); a `full` owner connection runs an owner-only usecase and gets 403 on every `purge`; a `full` non-owner can't grant what they lack.
- `mcp`: test 5; previews for each enricher; the A5 filter still applies to `read` connections.
- `fiscal`: the preview takes no number and calls no `sign`/`transmit`; a changed document refuses the issue.
- `security-qa`: as in the slicing.

## Answers (2026-10-28)

| Question | Answer | By |
|---|---|---|
| Q-13 | "Somente consultar" stays, the default | Maestro, provisional |
| Q-14 | revokes only its own connection; never widens its scope nor enables the company's assistant | user |
| Q-15 | a key's secret only on the system's screen, never returned to the assistant | user |
| Q-16 | any business permission; never owner nor member management | user |
| Q-17 | NF-e cancel and CC-e through the preview once they exist (cancel exists; CC-e doesn't) | user |
| Q-18 | no lower limits for sensitive operations (A4) | Maestro, provisional |
| Q-A | a physical "Remover" is allowed, with "Este registro não poderá ser recuperado." in the preview; purges refused | user |
| Q-B | own-account operations stay on the screens (`closed`) | user |
| Q-C | the A1 certificate never; attachments and XML later through an upload link | user |
| Q-D | one sensitive item per confirmation (settlements batch with a total) | Maestro, provisional |
| Q-E | the assistant may disable the company's assistant with a preview, never enable it | user |
| Q-19 | no restore exists; the consent says a removal "fica registrado, mas não volta para as telas" | Maestro, provisional |

Pending: the QA [Security] read of this ADR; its findings come as a later delta.

## Alignment notes for the PO (spec a3fa296)

- AC-34: the usecase's side effects and refusals can't be shown before apply (no dry run); the preview shows fixed notes per operation and refusals come per item at apply.
- AC-31: "O que for removido pode ser recuperado" is false today; the text becomes "fica registrado, mas não volta para as telas" (Decision 9, Q-19).
- AC-36: the fiscal docs to link are [issuing](../../backend/crates/fiscal/docs/issuing.md#issuing-a-note-for-a-sale) and [invoices](../../backend/crates/fiscal/docs/invoices.md); new error `invoice_preview_changed` needs a message.
- AC-41: a revoked connection fails at authentication (reconnect), before the confirmation check.
- Out of scope additions: multipart routes and the binary downloads (Q-C), account-level routes (Q-B).

## Amendment 1 (2026-11-01): when the preview says "cannot be recovered"

**Operations:** procurement `undo_buy` and `undo_choice` (operation ids as classified in F1). **Status:** the code rule (a) is approved (code review, `build/mcp-full-followups` @ ca188c0); the PO decision (b) is accepted (PO Bússola), its texts are a PO proposal in `inbox/reports/bussola-mcp-undo-texts.md` until the Maestro relays them to the user. Not built for (b). **Refines:** Decision 3 (Q-A) and Decision 5 (fixed notes). No answer in the table above changes.

Q-A's line "Este registro não poderá ser recuperado." belongs to an operation that **removes data for good**. Decision 3 wrote it as "always" for a `physical` delete; two refinements narrow it to what is true:

1. **`fiscal_partner_tax_profile_update` warns only when the body removes the profile** (`profile_id: null`). Any other body (setting or changing the profile) shows the ordinary before → after, with no warning. The operation is classified by route, but whether it destroys data depends on the body, so the enricher decides from the body.
2. **`undo_buy` and `undo_choice` never carry the warning.** They delete nothing: the request stays and its status steps back (module rule "Nothing deleted", AC-8c, AC-12); both are redoable. Their preview replaces the closing sentence with a fixed note per operation (Decision 5's column-free table in `mcp`):

| Operation | Fixed note (pt-BR) |
|---|---|
| `undo_buy` | "O pedido não é apagado: a compra sai dele e o pedido volta a uma etapa anterior. Você pode marcar a compra de novo." |
| `undo_choice` | "O pedido não é apagado: a escolha da loja sai dele e o pedido volta a uma etapa anterior. Você pode escolher a loja de novo." |

The wording is the PO's (final text lives in the PO report, not here). What is lost by each (the approval on `undo_choice` from Approved; amount, date and buyer on `undo_buy`) is listed in the PO report; the note does not claim it is kept.

**Rule for the classification.** The warning is tied to the effect, not to the word "undo" or "remove": show it only for a `physical` delete (or a body that makes one, as in (1)); a reversible step-back carries a fixed note instead. A new operation that steps a record back without deleting follows the `undo_*` shape. Refusals stay at apply (AC-14): `undo_buy` with a recorded expense ("O pedido já tem despesa lançada. Desfaça a despesa antes.", AC-25), and wrong state (`purchase_request_not_bought`, `purchase_request_no_choice`), one per item.

**Consequences.** Two preview texts change; no route, scope, confirmation, or schema changes. The classification test (Decision 1) gains a case per rule: the warning appears for a null-profile body and not for a set-profile body; the two `undo_*` previews contain their note and not "não poderá ser recuperado". AC-34 gets one line (warning only for physical removals); the cancel's own note ("O pedido fica guardado, mas não pode mais ser comprado nem mudar.") is a separate PO question, not decided here.

**Open (optional refinement, not decided): naming the destination status in the preview.** Architect's answer to the PO: **yes, it is a plain read**, with two conditions. The destination comes from the same `before` the generic preview already fetches (`GET` of the request): `undo_buy` → Aprovado if the approval decision is `Approved`, else Em cotação if it has quotes, else Aguardando; `undo_choice` → Em cotação if it has quotes, else Aguardando (from Aprovado it also loses the approval). This is the rule in `PurchaseRequest::undo_buy`/`undo_choice` (`status_without_choice`). Conditions: (i) the preview is a snapshot, and apply can find another state (a quote added meanwhile), so the text must say "volta para …" from the preview time and the real result is the apply's answer; (ii) the rule is copied into `mcp`, so a test must pin it to the entity's tests, or the GET must expose the fields it needs (approval decision, quote count). If either is costly, keep the generic note above; a wrong status is worse than none.

## Amendment 2 (2026-11-03): NF-e issue, retry and cancel through the assistant (F8)

**Status:** accepted (Software Architect, 2026-11-03), not built · **Refines:** Decision 6 (and F8 of the slicing) · **Behavior spec:** AC-36, AC-14, AC-24 to AC-27, AC-42 · **User decisions:** 2026-10-28 "NF-e issuing allowed, always through the preview", Q-17 (cancel through the preview) · **Rules kept:** [issuing](../../backend/crates/fiscal/docs/issuing.md), [assistant confirmations](../../backend/crates/auth/docs/assistant-confirmations.md), [middleware](../../backend/app/docs/middleware.md) items 5, 9, 13.

**Why an amendment and not ADR 0012.** Decision 6 already chose the shape (a read-only preview route in `fiscal`, an optional hash on the issue, an enricher in `mcp`). Nothing changes in the boundaries, the scopes, the confirmation tables or the classification rule; this amendment pins the contract Decision 6 left open (what is hashed, the retry, the cancel's line, the checks, the time a SEFAZ call takes) so one developer can build F8.

### 1. Preview routes in `fiscal` (read-only)

| Route | operationId | Class | Permission | Body |
|---|---|---|---|---|
| `POST /invoices/issue/preview` | `fiscal_invoice_issue_preview` | `full_read` | owner or `invoice:create` | `{ sale_id, additional_info? }` (`deny_unknown_fields`, the issue's body without `document_sha256`) |
| `POST /invoices/{id}/retry/preview` | `fiscal_invoice_retry_preview` | `full_read` | owner or `invoice:create` | optional `{ additional_info? }`, empty body as on the retry |

`full_read`, not `read`: it only serves a write, and only a `full` company writes. A non-`GET` of a non-write class already passes the confirmation gate without a token (`assistant_confirmation.rs`: only `is_write` classes are claimed), counts as a call (60/min), never as a write. Timeout: 30 s (no SEFAZ call). The screens may use them later; nothing in the web changes now.

**Usecase `PreviewInvoiceUseCase`** (`application/usecases/invoice/preview.rs`), input `Issue { sale_id, additional_info }` or `Retry { id, additional_info }`. It runs, in the issue's (or the retry's) order and with the same codes, every check of steps 1 and 2: `ready_profile`, `priced_sale`, `already_invoiced`, `prepare`, `gateway.validate`; for the retry first `find_by_id` and `invoice_not_rejected`, with the stored number, series, environment and text, exactly as `RetryInvoiceUseCase`. It **never** calls `issued_number`, `register_issued`, `save`, `certificate` (no decryption), `sign`, `transmit`, `danfe`, nor writes audit. One change in the shared `prepare`: a `mode: Issue | Preview`; in `Preview` it skips `ensure_defaults` (which writes the system tax profiles) and a missing system profile answers `tax_rule_missing` (what the issue answers in that case, since no rule can point at a profile that doesn't exist yet), never 404.

**200 answer** (`InvoicePreviewBody`, `{ data }`):

```
data: {
  operation: "issue" | "retry",
  sale_id, invoice_id (retry; else null),
  environment: "homologation" | "production",
  series, expected_number,            // informative: the number is taken only at issue (retry: the note's own)
  buyer_name,                          // the real name; in homologation the document carries HOMOLOGATION_RECIPIENT
  tax_rule: { id, name },
  document: {                          // NfeDocument without `number` and `issued_at`
    environment, series, nature, destination,
    emitter:   { document, legal_name, trade_name, state_registration, tax_regime, address },
    recipient: { document, name, state_registration, registration_indicator, address },
    items: [{ product_code, description, ncm, unit, cfop, quantity_grams, unit_price, value, taxes }],
    transport: { mode, carrier: { document, name, state_registration, address } | null, plates },
    installments: [{ number, due_on, amount }],
    total, additional_info
  },
  notes: [ "A placa do caminhão ainda não vai na nota." (when the sale has a ticket), the rule note of the screen ],
  document_sha256                      // hex, see 2
}
```

Amounts in cents, quantities in grams, as the API everywhere. **A failing check is the issue's own error** (422 with its code and message, 404 `not_found`, 502 `gateway_error`), so the preview and the issue can't disagree on a rule; the preview stops at the first failing check, in the issue's order, as the screen does.

### 2. The fingerprint and the 409

- `document_sha256` = SHA-256 (hex) of the canonical JSON (keys sorted at every level, no spaces, the rule of `assistant-confirmations.md`) of `{ company_id, operation, sale_id, invoice_id, tax_rule_id, document }`, where `document` is the very object the preview answers (one serializer, `preview_document(&Prepared)`, used by the preview and by the issue). So it changes when anything that goes to SEFAZ changes: the sale (items, prices, installments, freight, buyer), the partner (name, document, IE, address), the tax rule chosen or its content (CFOP, taxes, nature, text), the product tax (NCM, unit), the fiscal profile (emitter data, series, regime) and the **environment** (the recipient's name and `environment` differ). It ignores the number and the emission time, which only the issue decides, and edits that change nothing in the note (a partner's phone). Content hash, not per-input `version`s: not every input has a version across `finance`, `party` and `fiscal`, and versions would refuse edits that don't touch the note.
- `POST /invoices/issue` and `POST /invoices/{id}/retry` gain an optional `document_sha256` (64 lowercase hex; anything else 422 `invalid`, `field: document_sha256`). When present, the usecase computes the fingerprint of the document it built, **after `validate` and before taking the number** (issue) or before `invoice.retry` (retry), and on a mismatch answers **409 `invoice_preview_changed`** (`UseCaseError::Conflict`), "A nota mudou depois da prévia. Gere uma nova prévia.", nothing numbered, saved or sent. A changed rule that makes a check fail answers that check's 422 instead (the check runs first). When absent, behavior is today's: the web and integration keys keep working unchanged.
- **Required for an assistant caller.** `app`'s class gate (`assistant_gate::check_write`, at registration and on the write, like Decision 7's rules) refuses a `fiscal_invoice_issue` or `fiscal_invoice_retry` item whose body has no valid `document_sha256`: 403 `forbidden`, "Gere a prévia da nota antes de emitir.". So a confirmation registered at the API without the MCP's enricher can't issue an unpreviewed note.
- The hash travels in the confirmed item's body, which `item_sha256` binds: the model can't change it after the preview without "O lote mudou depois da prévia.". The enricher always **overwrites** a `document_sha256` the model put in the body with the preview's.

### 3. Enrichers in `mcp` (`fiscal_invoice_issue`, `fiscal_invoice_retry`, `fiscal_invoice_cancel`)

Classes move from `closed` to `write_s` (with the preview lines added to `assistant-operations.txt`, the three ids leave `PENDING` in `src/tests/generic.rs` and enter `ENRICHED`; `fiscal_invoice_correct` stays pending). As every `write_s`: alone in their confirmation (Q-D), never batched. `Enriched` gains two fields: `body: Option<Value>` (replaces the item's body before it is hashed and registered) and `blocked: Option<Value>` (the preview answers without registering a confirmation).

**Issue and retry.** The enricher calls the preview route with the item's `sale_id`/`id` and `additional_info`, then:

- **200:** sets `body.document_sha256`; `detail` = the preview's `data` minus `document_sha256`; `lines`, in this order: "Empresa: {nome}" (already), "Emitir nota fiscal da venda para {buyer_name}" (retry: "Reenviar a nota {series}-{number} rejeitada"), the environment line ("Ambiente: produção. A nota tem valor fiscal." or the screen's "Ambiente de homologação: a nota é de teste e não tem valor fiscal."), one line per item ("{description}: {kg} kg a {R$/kg}, {valor}; CFOP {cfop}, NCM {ncm}"), "Total: {brl}", the installments ("Parcela 001: {brl} em {dd/mm/aaaa}"), the freight, "Regra fiscal: {name}", the additional information, the preview's `notes`, and **last** "Emitir envia a nota à SEFAZ" (retry: "Reenviar envia a nota à SEFAZ"). Taxes go in `detail` (their fields are Pending 1), not in lines.
- **422 `sale_has_outside_note` from the preview** (2026-12-31): asked again with `confirm_second_note: true`; the API's sentence is the line before the last, and the flag goes in the confirmed body. One the model sent is always dropped.
- **422 from the preview** (any other code): **no confirmation is registered**; the tool answers normally (not a tool error) `{ summary, items: [{ …, ready: false, check: { code, message, hint } }], apply: null }`, with the line "A nota não pode ser emitida agora: {message}" and the hint of the table below. The model reports it; it can't confirm anything.
- **404/502/other:** a tool error with the API's message, as any enricher read.

| Check code | Hint (pt-BR, PO to confirm) |
|---|---|
| `fiscal_profile_incomplete` | O perfil fiscal da empresa ou o certificado A1 precisa ser completado na tela Perfil fiscal (o certificado nunca passa pelo assistente). |
| `sale_not_priced` | Defina o preço da venda antes de emitir. |
| `sale_already_invoiced` | Consulte as notas desta venda. |
| `recipient_incomplete` | Complete o cadastro do cliente (pode ser feito pelo assistente, com prévia). |
| `product_without_ncm` | Informe a tributação do produto (NCM). |
| `tax_rule_missing` | Cadastre a regra fiscal para este tipo de cliente e destino. |
| `nfe_data_pending` | Os dados fiscais ainda dependem do contador; não há o que fazer pelo assistente. |
| `nfe_not_buildable`, `series_exhausted`, `invoice_not_rejected`, `invalid` | (the message alone) |

**Cancel.** No document is rebuilt. The enricher uses the generic `before` (`GET /invoices/{id}`): when `issue.status` is not `authorized`, `blocked` with the usecase's own message ("Só uma nota autorizada pela SEFAZ pode ser cancelada."); otherwise lines "Cancelar a nota {series}-{number} de {recipient_name}, {brl total}, emitida em {issued_on}", "Chave de acesso: {access_key}", the environment line, "Motivo: {reason}", and last **"O cancelamento é enviado à SEFAZ e não pode ser desfeito"**. The reason's 15-to-255 rule and the SEFAZ deadline stay the usecase's (`invalid`, `cancel_rejected` at apply). The generic `SOFT_REMOVED` line ("fica registrado, mas não volta para as telas") is **not** shown for `fiscal_invoice_cancel`: a canceled note stays on the screens (Amendment 1's rule, the line follows the effect); the `delete` column stays `soft` and `enrichers` gets the exception, with a test.

**Apply (`apply_confirmed`) for these three operations.**

- Time: the MCP's API client keeps 30 s for every call but these writes, which get a per-request timeout of **170 s** (under the API's 3 minutes for these routes, middleware item 5).
- Once and only once, by what exists: the confirmation item (`pending → running`, a repeat while running is 409 `confirmation_running`, after 2 minutes `confirmation_unconfirmed`, a finished one is replayed, never run again), then the usecase (`sale_already_invoiced` re-checked after the numbering `UPDATE`, the partial unique index on the sale's processing/authorized notes, the retry's status-compare save). An MCP timeout, a dropped connection or a 5xx leaves the item `running`, answered `unconfirmed`, and the SEFAZ task in the API goes on (`tokio::spawn`); a second preview of the same sale then fails at `sale_already_invoiced` or at the fingerprint. No new idempotency key is needed.
- On `done`, the MCP reads `GET /invoices/{data.id}` (the stored replay summary is only `{ data: { id } }`) and answers status, number and series, access key, environment and SEFAZ's last answer: `authorized` "Nota autorizada."; `processing` "Nota enviada. Aguardando a SEFAZ; o sistema confere a cada 5 minutos. Consulte a nota em instantes."; `rejected` "A SEFAZ rejeitou a nota: {code} · {message}. O número {number} continua reservado; corrija o que a SEFAZ apontou e use Reenviar nota fiscal rejeitada."; `denied` "A SEFAZ denegou a nota: {code} · {message}. Esta nota não pode ser enviada de novo. Fale com o seu contador." (texts from the issue dialog).
- On `unconfirmed`, for issue and retry the message adds: "A nota pode ter sido enviada. Consulte as notas da venda antes de gerar outra prévia." with the read to use (`fiscal_invoice_list`, `operation=sale`, `operation_id={sale_id}`).
- 409 `invoice_preview_changed` and any 422 are an ordinary `failed` item with the usecase's code and message.

### 4. Permissions, isolation, limits

Unchanged: issue and retry (and their previews) owner or `invoice:create`, cancel owner or `invoice:update`, checked by the usecases and by the registration gate (`app/src/fixtures/assistant-requirements.txt` gains `fiscal_invoice_issue invoice:create`, `fiscal_invoice_retry invoice:create`, `fiscal_invoice_cancel invoice:update`). Company: the `Actor`'s company from `X-Company-Id`, and the fingerprint includes `company_id`, so a preview of A never confirms in B (already refused by the token, AC-25). Limits A4 (Q-18): the preview is one call, the confirmed item one write, the follow-up read one call. "Always allow" changes nothing: the API refuses the write without a token, the token exists only after a preview, and the preview exists only when every check passed (I-1 stays the accepted risk).

### 5. Tests (the developer writes them) and the SEFAZ rule

**Rule: no test, manual check or demo ever talks to SEFAZ production.** Unit and API tests use `FakeNfeGateway` (and the app's test wiring of it); a manual run goes only to **homologação**, with a test company whose profile is in `homologation`, and the tester checks the preview's environment line before confirming. Any test that builds `FiscalCrateGateway` uses `NfeEnvironment::Homologation`.

- `fiscal` (unit, fakes): the preview answers the document and calls only `validate` (no `issued_number`, `register_issued`, `save`, `sign`, `transmit`, `danfe`, cipher `open`, audit); it writes no tax profile when the system ones are missing and answers `tax_rule_missing`; each check code in the issue's order (same code and message as the issue); the retry preview keeps the note's number, series, environment and text; the hash is stable for the same inputs and ignores number and emission time; it changes for each of: a sale item's quantity or price, an installment, the buyer's address, the tax rule's CFOP, the product's NCM, the profile's legal name, the environment; the issue with the preview's hash issues; with a changed hash 409 `invoice_preview_changed` and no number taken (`next_number` unchanged, no gateway call); without the hash, today's behavior (existing tests untouched); the retry with a stale hash is refused before `invoice.retry`.
- `fiscal` (HTTP/router): both preview routes need their permission before anything else (the existing "every invoice route needs its permission" test), `deny_unknown_fields`, an invalid `document_sha256` is 422 `invalid`.
- `app`: classification test for the four new/changed lines; the gate refuses an assistant `fiscal_invoice_issue`/`_retry` item without `document_sha256` at registration and at the write (a confirmation registered directly at the API); the preview routes need no token for a `full` company and are 403 for a `read` company; a session caller issues without the hash.
- `mcp`: issue preview with the SEFAZ line last and the environment line (both environments); a model-sent `document_sha256` is overwritten; a 422 preview registers no confirmation and answers `ready: false` with code, message and hint; cancel preview has its SEFAZ line, no `SOFT_REMOVED`, and is blocked for a non-authorized note; issue alone in its confirmation (refused with another item); apply uses the long timeout for these routes only; `done` reads the note and reports `processing`/`rejected`; a timeout answers `unconfirmed` with the sale-notes hint; a replayed confirm runs nothing twice (mock API sees one write); the `PENDING` test updated.

### 6. Consequences

- **Good:** the note sent is byte-for-byte the content the member saw (or nothing is sent); no dry run in the issue path, no new table, the web untouched.
- **Costs:** one extra full build of the document per issue (milliseconds, all local); a correct note can be refused by an edit made in the 10 minutes, which is the intent.
- **Known limit:** while Pending 1 (the accountant's tax data) is open, the real engine answers `nfe_data_pending` at the preview, so the assistant can issue nothing in a real environment until then; the feature is testable with the fake gateway now.

### Errata to Amendment 2 (2026-11-03, after the build at f01f263)

Accepted by the Software Architect on review of `413752d..f01f263`; the contract above otherwise stands as built.

1. **The issue skips the generic `before` read** (`enrichers::reads_before`): the generic preview would show the list at `/invoices` as the "before" of a creation. Retry and cancel keep theirs (the note).
2. **A blocked cancel has the shape of a blocked check:** `ready: false`, `check: { code: "invoice_not_authorized", message, hint: null }`, line "A nota não pode ser cancelada: …".
3. **The `unconfirmed` hint of a retry** points at `fiscal_invoice_get` of the note (its body has no `sale_id`); the issue's points at `fiscal_invoice_list` with `operation=sale`, `operation_id={sale_id}`.
4. **Two more result texts** (PO to confirm with the others): cancel `done` "Nota cancelada." or "A SEFAZ não cancelou a nota: {code} · {message}."; follow-up read failed "A nota foi enviada. Consulte a nota para ver a resposta da SEFAZ.".
5. **`notes`:** the plates note only when the sale has a ticket, the rule note always (as §1 says; recorded here because the order is fixed: plates first).
6. **The two preview routes are not MCP tools:** the read catalog stays GET-only; the POST `full_read` previews are reached only by the enrichers. `app`'s "class fits the method" test allows exactly these two POST `full_read` lines; any other POST read still fails it.
7. **Follow-ups, not part of the contract:** `frontend/src/lib/api/schema.ts` is not regenerated (additive change; the next frontend task regenerates it); `backend/mcp/CLAUDE.md` is over its size guideline (a later docs trim).

### Erratum 2 to Amendment 2 (2026-11-04): the member approves production notes on the screen; no switch to production

**User decisions (2026-11-04, from QA [Security] INFO-1 and INFO-3):** (1A) a **production** NF-e (issue, retry, cancel) always needs the member's own confirmation, "always allow" included; homologation keeps the current rule. (2A) the assistant never switches the fiscal environment to production. Also folded in: QA [Security] LOW-1, LOW-2, LOW-3, INFO-4 (retry line) and Code Review M-1, L-1 to L-3. This narrows I-1 (accepted 2026-10-27) for production notes.

**Problem.** The model holds the token, so with "always allow" no human acts between preview and write. A human step must happen **outside the model**: on a channel the model can't drive.

| Option | For | Against |
|---|---|---|
| **A. Approval on the system's screen** (link in the preview; apply waits for it) | The member's browser session is a channel the model can't use (an assistant token never reaches session routes, Decision 4); the screen shows the server-held summary; same pattern as the consent screen (`/conectar-assistente`) | One small page in the web |
| B. A code sent by WhatsApp/e-mail that the member types in Claude | No page | The code goes through the model and the AI provider; a message per note; a phishing-shaped flow ("me passe o código") |
| C. Production notes `closed` for the assistant (screen only) | No new code | Contradicts 1A (the user allowed it with confirmation) |

**Decided: A.** Contract:

1. **When approval is required: decided by the API, never by the MCP.** At registration of a `fiscal_invoice_issue`, `_retry` or `_cancel` item, `app`'s confirmation gate asks `fiscal` (a new public read, `fiscal::assistant_write_environment(company_id, operation_id, path_params) -> Option<NfeEnvironment>`: the profile's environment for an issue, the note's stored environment for retry and cancel). **Anything other than `Homologation` (production, unknown, no profile, no note) requires approval** (LOW-2 on the API side). Homologation: today's flow. The issue's fingerprint already binds the environment, so a profile moved to production after a homologation preview answers 409 at the write.
2. **Storage (`auth`, additive migration):** `auth.assistant_confirmations` gains `summary JSONB NULL`, `approval TEXT NULL CHECK (approval IN ('required','approved','refused'))`, `decided_at TIMESTAMPTZ NULL`. No other table.
3. **Summary in the hash (LOW-1, every write, not only NF-e).** The registration's items take an optional `summary` (the preview's lines for that item, text only, at most 40 lines, 8 KiB in all, else 422 `invalid`). When any item has one, `batch_sha256 = SHA-256(canonical({ "items": [item_sha256…], "summary": [[lines]…] }))`; without summaries, today's formula. The MCP puts the same `summary` in `apply` and computes the batch from it; a summary changed by the model gives `confirmation_changed`. `apply_confirmed` echoes the summary as its first content block, so Claude's approval prompt (when "always allow" is off) names the note. `item_sha256` and the write's header don't change.
4. **Registration answer** gains `approval: null` or `{ "required": true, "url": "{app_url}/assistente/aprovar?c={confirmation_id}" }` (`AssistantPolicy.app_url`, the base the consent link already uses). The MCP's preview then adds, after the SEFAZ line: "Nota em produção: o membro precisa aprovar na tela do sistema antes de confirmar. Abra: {url}" and returns `apply` as usual.
5. **Apply before approval:** `claim_confirmed_item` answers, before moving the item: `required` → 409 `confirmation_awaiting_approval`, "Aprove esta confirmação na tela do sistema antes de continuar: {url}" (the item stays `pending`, the token stays valid until `expires_at`); `refused` → 409 `confirmation_refused`, "Você recusou esta confirmação na tela do sistema. Nada foi enviado." (counts as used). `approved` → today's flow. The MCP maps `awaiting_approval` to item status `waiting` with the url (not `failed`, not stopping; the model applies again after the member says so) and `confirmation_refused` to a stopping refusal.
6. **Session routes (new, class `closed` for any assistant, refused for integration keys: a human `session` caller only):**
   - `GET /assistant/confirmations/{id}` (`auth_assistant_confirmation_get`): `{ data: { id, company_name, client_name, created_at, expires_at, state: "awaiting" | "approved" | "refused" | "expired" | "used", summary } }`.
   - `POST /assistant/confirmations/{id}/approve` and `/refuse` (`auth_assistant_confirmation_approve` / `_refuse`), no body, CSRF `Origin` check as every cookie write. Approve only from `required`, before `expires_at`; anything else 409 `confirmation_not_awaiting`, "Esta confirmação não espera mais aprovação." Approving does not run the write.
   - **Isolation (revised 2026-11-04, see below):** the session's user must be the confirmation's member **and still a member of the confirmation's company** (`party::find_membership`); otherwise 404 `not_found` (byte-identical body). No other member and no owner approves for someone else. These routes take only the `Caller`, not an `Actor`: `X-Company-Id` is ignored (as `/me` and `/permissions`), and the company comes from the confirmation.
7. **Expiry:** unchanged, 10 minutes from the preview for approval and apply together; after it, a new preview.
8. **Audit:** approve and refuse are `ActionPerformed` of the member (session), `assistant.confirmation.approve` / `.refuse`, entity `assistant_confirmation`, with the connection id and the operation label in `after` (no summary text: it may hold a CPF). The write keeps its "via assistente" record.
9. **Web: one page**, `/assistente/aprovar?c={id}` in `(app)` (login first, then back, as the consent page). Texts (PO/Designer may polish, keeping the facts):
   - Title "Aprovar pedido do assistente"; line "O assistente conectado ({client_name}) pediu para fazer isto em {company_name}:" then the summary lines as plain text (never HTML).
   - Warning "Esta nota é de produção: ela tem valor fiscal e vai para a SEFAZ. Confira o cliente, os itens e o total." (for NF-e items).
   - Buttons "Aprovar" and "Recusar"; after approve: "Aprovado. Volte à conversa e peça ao assistente para continuar."; after refuse: "Recusado. Nada foi enviado."; expired: "Este pedido expirou. Peça ao assistente uma nova prévia."; used or decided: "Este pedido já foi decidido."
   - No banner and no list: the link is the only entry.

**2A: no switch to production.** `app`'s gate (`check_write`, at registration and at the write, like Decision 7) refuses `fiscal_profile_set_environment` from an assistant unless `body.environment == "homologation"` exactly: 403 `forbidden`, "O assistente não muda o ambiente fiscal para produção. Faça na tela Perfil fiscal." The MCP's enricher refuses it early with the same text. `fiscal_profile_update` doesn't carry the environment (its own route), so nothing else changes.

**Other deltas (no decision needed):**
- LOW-2 (MCP): `environment_line` matches `"homologation"` and `"production"` explicitly; any other value blocks the preview (`ready: false`, code `environment_unknown`, "Não foi possível confirmar o ambiente da nota. Faça pela tela.").
- M-1: the assistant's write budget counts by the resolved `AssistantCall` class (`assistant_gate::is_write`), falling back to the method only when there is no `AssistantCall`; the previews (`full_read` POST) and the confirmation registration (`internal`) count as calls, not writes (AC-15: each **item** counts when written). This fixes the build to match §4, not the other way round.
- L-1: the retry's `unconfirmed` hint uses the `read` tool's `path` argument. L-2: cancel text when the follow-up read fails: "O cancelamento foi enviado. Consulte a nota para ver a resposta da SEFAZ." L-3: `confirmation_running` on an NF-e write answers `unconfirmed` with the "pode ter sido enviada" text and the check read.
- INFO-4: the retry's first line names the recipient: "Reenviar a nota {series}-{number} rejeitada, para {recipient_name} ({recipient_document})".
- LOW-3: `app` router tests mount a fake `NfeGateway` (a test-only `FiscalGateways::with_engines`), never `FiscalCrateGateway`.

**Tests added to §5:** production issue/retry/cancel registration answers `approval.required` with the url; homologation answers `approval: null`; unknown environment (no profile) requires approval; apply before approval is 409 `confirmation_awaiting_approval` and the item stays `pending`; after approve it runs once; after refuse 409 `confirmation_refused`; approve by another member, by the owner, in another company, with an integration key, or with an assistant token: 404/403; approve after expiry 409; CSRF without `Origin` 403; a changed `summary` in `apply` gives `confirmation_changed`; `apply_confirmed` echoes the summary first; `set_environment` to production refused at registration and at the write, to homologation allowed; a preview POST doesn't spend the write budget, a confirmed item does; the audit records of approve/refuse carry no summary.

**Revision (2026-11-04, from the web build 6c8fa23): which company the approval routes use.** The page lives in the app shell, which sends the active company's `X-Company-Id`; a link of another of the member's companies answered 404 with no clue. Options: (a) the link carries the company and the page switches the active company before reading; (b) the routes ignore the header and resolve the company from the confirmation. **Decided: (b).** The confirmation already names one member and one company, so the header adds nothing but a way to fail; (a) changes the member's active company as a side effect of opening a link and adds a parameter to keep in sync. Contract: the three routes take the `Caller` only (middleware item 9: routes without an `Actor` ignore the header); the usecases check the session's user is the confirmation's member and `party::find_membership(user, confirmation.company_id)` still finds him (a member removed since gets the 404); the approve and refuse audit records carry the **confirmation's** company. `GET` keeps `company_name`, and the page shows it ("Em {company_name}"); the page doesn't switch the active company. The link stays `?c={id}`. Test: a member with companies A and B, active company B, approves a confirmation of A; a member removed from A gets 404.

### Erratum 3 to Amendment 2 (2026-11-04, after the delta-1 build at d85f09f)

Accepted by the Software Architect on review of `5aeb19c..d85f09f`; erratum 2 otherwise stands as built.

1. **Summary limit per item**, 40 lines and 8 KiB each (not 8 KiB per batch): every write now carries a summary, and a 100-item batch must keep working. The registration body stays under the API's 1 MiB limit.
2. **The registered summary has no "Empresa: …" line**; it starts with the operation's label. The approval page shows `company_name` from the confirmation.
3. **Approve/refuse audit `after` is `{ connection_id, tool, items: <count> }`**: `auth` has no label table, and the count plus the connection identify the request without any summary text.
4. **2A text: the PO's (AC-36b)**, "O ambiente de produção só pode ser ativado na tela Perfil fiscal, pelo próprio usuário.", replaces the ADR's in the gate and in the MCP's early refusal. Product copy is the PO's; one text in the spec, the API and the MCP.
5. **Production lines:** the approval line with the link (every NF-e item in production) and AC-36a's "Em produção, a nota só é emitida com a sua confirmação." (issue and retry only).
6. *(Superseded 2026-12-24: a finished item always replays its stored answer, and the MCP reads the note again, as on the first apply.)* **A second apply of a finished single-item confirmation answers `confirmation_used`**, not a replay (AC-14: once every item has finished, the token is used). For an NF-e item the MCP adds the `check` read of the note to that answer, as for `unconfirmed`, so the model reports the result instead of starting over.
7. **A confirmation with no approval (homologation, any other write) has no page:** the three routes answer 404.
8. **Migration `20261104120000_add_assistant_confirmation_approval`: approved**, with one change to its down. Up: three nullable columns, no default, `lock_timeout` 5 s, inside sqlx's transaction; a metadata change plus a scan of a table that the clean-up keeps to about a day of rows, under an `ACCESS EXCLUSIVE` lock held only for that. No index needed: approval is read and decided by the primary key, and the claim already goes through the token hash's unique index. Down: before dropping the columns, it must end the confirmations still waiting (`UPDATE auth.assistant_confirmations SET expires_at = now() WHERE approval = 'required'`), so a rollback never turns a production note waiting for the member into one the token alone can apply. Production only rolls forward (production-data rule); the down is for development, and this keeps it safe there too. Being a migration not yet applied anywhere, the developer edits its down file in place (production-data rule: never edit one that may have run; this one hasn't left the branch).
