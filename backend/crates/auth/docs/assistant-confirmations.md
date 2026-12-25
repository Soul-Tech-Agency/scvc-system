# Assistant confirmations (preview and confirmation token)

Every write by the AI assistant is two calls: a preview, which writes nothing in the modules and registers the exact batch here, and the write, which the API runs only for an item of a registered batch (decision A3; [mcp-assistant](../../../../docs/product/features/mcp-assistant.md) AC-13, AC-14, AC-24 to AC-27; [ADR 0001](../../../../docs/adr/0001-mcp-server.md), Decision 4). The confirmations live in `auth` (not in `app` as the ADR first sketched); `app`'s middleware calls this module's public functions.

## AssistantConfirmation

| Field | Type | Rule |
|---|---|---|
| token | `scc_` + 256 random bits | shown once to the caller; stored only as SHA-256 |
| batch_sha256 | hex | SHA-256 of the canonical JSON array of the items' `item_sha256`, in order; when any item has a `summary`, SHA-256 of the canonical `{ "items": [item_sha256…], "summary": [[lines]…] }` (an item without one counts as `[]`) |
| owner | member, company, connection | of the assistant caller that registered it |
| tool | text, at most 64 | the MCP tool that previewed it |
| items | 1 to 100 | each: `index` (from 0), `item_sha256`, state |
| expires_at | 10 minutes after creation | for the approval and the writes together |
| summary | per item, optional text lines | at most 40 lines and 8 KiB per item, and required (non-empty) on every item of a confirmation that needs approval (else 422 `invalid`, `field: summary`); what the preview showed, bound by `batch_sha256` (ADR 0004, Amendment 2, erratum 2, LOW-1) |
| approval | `required`, `approved`, `refused`, or none | `required` when `app`'s gate says the batch needs the member's approval on the screen (a production NF-e); `decided_at` when approved or refused |

- An item is one API write: `method` (POST, PUT, PATCH, or DELETE), `path` (with its query, as sent), and the JSON `body` (`null` when empty). `item_sha256` is the SHA-256 of the canonical JSON of `{ "method", "path", "body" }`, the method in upper case. Canonical JSON: object keys sorted at every level, no spaces, arrays in order, scalars as `serde_json` writes them (RFC 8785 for the integers and strings these bodies use).
- Item states: `pending` → `running` (one conditional `UPDATE ... WHERE state = 'pending'`) → `done` (2xx, with its status and answer) or `failed` (4xx, with its status and answer). A 5xx leaves the item `running`. The stored answer is only a summary, never the route's whole answer (LGPD): `{ "data": { "id" } }` when the answer has `data.id`, and `{ "error": { "code", "message" } }` when it has an `error`; nothing else.
- An item is any write method (`POST`, `PUT`, `PATCH`, `DELETE`); a read is 422 `invalid`. Which operations a connection may register, and the deny rules on their bodies, are `app`'s class gate on `backend/assistant-operations.txt` (see items 10 and 14 in `backend/app/docs/middleware.md`; ADR 0004, Decision 1), which runs before this usecase; `auth` no longer keeps its own list.
- Only an assistant caller registers a confirmation (any other caller: 404 `not_found`). An item outside the connection's scope, or one whose operation needs a permission (or the owner) the caller's `Actor` lacks, is refused by `app`'s gate with 403 `forbidden`, nothing registered (the requirement comes from the operation's 403 in the spec, and only its unconditional part is checked: a write with another way in, like the sender removing an attachment or the responsible recording on a task, and a permission needed only for some bodies, like `time_punch:update` with a `user_id` on an employee, are left to the usecase; see item 14 in `backend/app/docs/middleware.md` and `backend/app/src/fixtures/assistant-requirements.txt`); the write itself still checks the member's permissions in its usecase. A registration body `app`'s gate can't read (not JSON, no `items`, an item without a text `method` and `path`) is 403 `forbidden`. More than 100 items: 429 `too_many_requests`, "Muitas solicitações do assistente. Tente novamente em instantes.", nothing registered (checked by `app`'s gate first, and again here). No item, a read item, or no tool: 422 `invalid`.

## The check on a write

The assistant sends each item with `Assistant-Confirmation: <token>; item=<index>; batch=<batch_sha256>`. `auth::claim_confirmed_item(pool, actor, header, method, path_and_query, body)` answers, in this order:

| Case | Answer |
|---|---|
| no header, or not `scc_...; item=<n>; batch=<hex>` | 403 `forbidden` |
| unknown token (never issued, or deleted by the clean-up), or another member, company, or connection | `ConfirmedItem::Unknown`, which `app` answers 404 `confirmation_unknown`, "Registro não encontrado.", the same body for every cause |
| item `done` or `failed` | `ConfirmedItem::Replay`: its stored status and the answer's summary, without running again, expired or not and also after every item finished; it doesn't extend `expires_at` |
| item `running` for less than 2 minutes (a concurrent repeat), expired or not | 409 `confirmation_running`, "Este item ainda está sendo gravado. Aguarde e confira na tela." |
| item `running` for 2 minutes or more (interrupted by a failure), expired or not | 409 `confirmation_unconfirmed`, "Não confirmado; confira na tela."; never retried with that token |
| expired, the item `pending` | 409 `confirmation_expired`, "A confirmação expirou. Gere uma nova prévia." |
| refused by the member on the screen | 409 `confirmation_refused`, "Você recusou esta confirmação na tela do sistema. Nada foi enviado." (the token is spent) |
| every item `done` or `failed`, and the request is none of them | 409 `confirmation_used`, "Esta confirmação já foi usada." |
| `batch` differs from the stored one, unknown index, or the request hashes to another `item_sha256` | 409 `confirmation_changed`, "O lote mudou depois da prévia. Gere uma nova prévia."; when an item of the batch is already `done`, "O lote mudou depois da prévia e parte dele já foi gravada. Confira o que foi gravado e gere uma nova prévia só do que falta." (an item `running` or `failed` doesn't count: nothing says it was saved) |
| approval `required` (not yet approved) | `ConfirmedItem::AwaitingApproval`, which `app` answers 409 `confirmation_awaiting_approval`, "Aprove esta confirmação na tela do sistema antes de continuar: {app_url}/assistente/aprovar?c={id}", with the link also in `error.url`; the item stays `pending` and the token stays valid until `expires_at` |
| item `pending` | `ConfirmedItem::Run`: moved to `running`; the route runs as usual |

"Item" in the table is the request's item: same `batch`, known index, same `item_sha256`. A request that is none of the items never answers `confirmation_expired`: refused, used, or changed, expired or not. Before this table, `app` checks the scope, the payroll rules and the member's permission for the operation (403 `forbidden`), so a member who lost the permission gets no stored answer, except on the operations whose requirement the gate leaves to the usecase (listed as such in `backend/app/src/fixtures/assistant-requirements.txt`): on those the stored summary is still answered to the confirmation's owner, and nothing runs again.

`auth::holds_confirmation(pool, actor, header)` says whether the header names a confirmation that exists and is the caller's, expired or not; `app`'s rate limit uses it to count a confirmed write only in the hourly budget (item 13 in `backend/app/docs/middleware.md`).

After the route answers, `auth::finish_confirmed_item(pool, actor, run, status, body)` stores the answer. Since the batch hash travels with every item, a batch changed in anything is refused at its first item, before any write.

## Approval on the screen (production NF-e)

`app`'s gate marks a registration `required` when an item is `fiscal_invoice_issue`, `_retry` or `_cancel` whose environment (`fiscal::assistant_write_environment`: the profile's for an issue, the note's for retry and cancel) is anything but homologation, unknown included; the route then answers `approval: { "required": true, "url": "{app_url}/assistente/aprovar?c={id}" }` (`AssistantSettings.app_url`), else `approval: null`. The member decides on the screen with session-only routes (class `closed` for the assistant; an integration key or an assistant token is 403):

| Route | What |
|---|---|
| `GET /assistant/confirmations/{id}` | `{ data: { id, company_name, client_name, created_at, expires_at, state, summary } }`, `state` one of `awaiting`, `approved`, `refused`, `expired`, `used` |
| `POST /assistant/confirmations/{id}/approve` | from `awaiting` only: `{ data: { id, state: "approved" } }`; it runs nothing |
| `POST /assistant/confirmations/{id}/refuse` | from `awaiting` only: `{ data: { id, state: "refused" } }` |

- The company is the confirmation's, never `X-Company-Id` (the routes take only the `Caller`): the session's user must be the confirmation's member and still a member of its company; anything else, a confirmation without an approval, or an unknown id is 404 `not_found` with the same body.
- Approving or refusing anything not `awaiting` (decided, used, expired) is 409 `confirmation_not_awaiting`, "Esta confirmação não espera mais aprovação."; the decision is one conditional `UPDATE ... WHERE approval = 'required' AND expires_at > now`, so two decisions at once record one.
- The POSTs need an allowed `Origin`, as every cookie write.
- Audit: `assistant.confirmation.approve` / `.refuse`, entity `assistant_confirmation`, by the member in the confirmation's company, `after` `{ connection_id, tool, items }`; never the summary (it may hold a CPF).

## Table

| Table | What |
|---|---|
| `auth.assistant_confirmations` | one row per preview: token hash (unique), batch hash, member, company, connection, tool, item count, created, expires, and (`20261104120000`, additive) `summary` JSONB, `approval`, `decided_at`; its down first expires every confirmation awaiting approval or refused, so a rollback never leaves a production note the token alone can apply |
| `auth.assistant_confirmation_items` | primary key `(confirmation_id, index)`: `item_sha256`, `state`, `started_at`, `status`, `response` (JSONB), `finished_at` |

Rows expired over 24 hours ago are deleted by the assistant's clean-up job, with the tokens.

The down migration of `20261027130000_create_assistant_confirmations` drops these two tables but keeps the scope `CHECK`s of `auth.assistant_codes` and `auth.assistant_connections` widened to `read` and `partners_titles` (decided by the user 2026-11-27, Phase 0 review, P-022): narrowing them back would fail once a `partners_titles` row exists. The migration `20261028120000_widen_assistant_scope_to_full` widens them again to `read`, `partners_titles` and `full`; its down changes nothing, for the same reason.
