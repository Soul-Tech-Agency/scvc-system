# ADR 0023: Attaching documents through the assistant (upload link, attach page, linking an existing document)

**Status:** proposed (2026-11-09). Not built.
**Deltas (2026-11-10, closeout as built and reviewed):** Decision 2: the 403 carries the per-kind `ForbiddenBecause` texts (built at 64df4b71; it carried the generic text until then), and `documents_count` is `null` for a title **or a settlement** under the Folha rule. Decision 5: the page lives in `features/finance/attach/`, and the post-upload re-read is a refetch of `GET /attach-targets` plus the `warnings` of each `POST /documents`. Decision 6: the confirmed body carries only the **new** links, and the last line counts N listed targets "({k} novas)" (design f4e9c84e). Release: `attachment_upload_link` ships with `GET /attach-targets` or after it. YAML: `label.number` of a contract is nullable.
**Spec:** [assistant-document-upload](../product/features/assistant-document-upload.md) @ 4b78cfdd, S1 (AC-1 to AC-13), S2 (AC-14) and S3 (user Q-5 (a), 2026-11-09, relayed by the Maestro; its ACs are still to be written by the PO).
**Design:** `frontend/docs/design/screens/finance/assistant-attach.md` and `system/assistant-texts.md` §15.2 (Moldura, `wt/design-assistant-upload`).
**Study:** `inbox/reports/prancheta-assistant-upload-feasibility.md`. S1 and S2 use option C1 and S3 uses option C2.
**Contract fragment:** [0023-assistant-document-upload.openapi.yaml](0023-assistant-document-upload.openapi.yaml).
**Amends:** [ADR 0016](0016-document-attachments.md) Decision 11. `finance_document_link` moves from `closed` to `write_s`, and the route `finance_attach_target_list` is new. **Reuses:** [ADR 0018](0018-invoice-import.md) Decision 11, the upload link behind the login. 0018 itself is unchanged. **Related:** [ADR 0001](0001-mcp-server.md), [ADR 0004](0004-mcp-full-access.md), [ADR 0005](0005-mcp-multi-company-connection.md).

**Assumes ADR 0016 S3 integrated.** At 4b78cfdd the document routes are not mounted in `app` (the integration is in progress in `build/be-documents-app-integration`). This contract assumes the routes and operationIds as built in `wt/be-attachments-s1`: `finance_document_create` (`POST /documents`), `finance_document_link` (`POST /documents/{id}/links`), `finance_document_duplicates`, `finance_document_xml_preview`, `finance_document_get`, `finance_title_documents` and `finance_settlement_documents`.

## Context

- The member wants to attach a document from the assistant, without going through the account, settlement or contract screens.
- The MCP connector has no file channel. Its arguments are JSON, the server is stateless and capped at 1 MiB, and the model does not hold a file's original bytes.
- The user decided on 2026-11-09 ("todas ★"):
  - **Q-1 (a).** The file goes outside the conversation, through a link to a page behind the login, on every client.
  - **Q-2 (a).** One confirmation for a batch: the page's "Anexar".
  - **Q-3 (a).** S1 and S2 attach new files only.
  - **Q-4 (a).** Three targets: account (title), settlement, and the signed copy of a purchase or sale contract.
  - **Q-5 (a)**, decided later. The assistant may **link an existing document** to more accounts or settlements, with a preview and a confirmation, marked "via assistente". It may not unlink.

Facts. The first three were checked at 4b78cfdd; the rest in the worktrees named.
- **Assistant classes** (`app/src/assistant_gate.rs`):
  - `internal` is admitted for every scope and is never a tool (`mcp/src/catalog.rs` drops `Purge | Closed | Internal`).
  - `full_read` GETs become read tools.
- **Company in the frontend:**
  - The active company lives in `localStorage` (`active_company_id`) and is shared across tabs.
  - The API client sets `X-Company-Id` only when the request has none (`lib/api/client.ts`), and `uploadWithProgress` takes `companyId` (`lib/api/upload.ts`). So a page can call another company without switching the active one.
- **`APP_URL`** is in `app` config. The MCP has no frontend URL variable.
- **Target checks** (`wt/be-attachments-s1`, `document/create.rs` `checked_targets`), in this order:
  1. the attach right per kind (`require_attach`: owner, `settlement:create`, or `title:update` for a title);
  2. the target is found;
  3. Folha for a payroll title (`require_payroll`, **403**);
  4. `settlement_reversed`;
  5. `offset_has_no_payment` (a payment proof on an offset settlement);
  6. `attachment_limit`.
- **`POST /documents`** takes `links` with 1 to 50 targets in one request. It creates one document linked to all of them, and audits one `create` plus one `link` per extra target.
- **The link route** (`LinkDocumentUseCase`):
  - It requires `require_manage` (owner or `settlement:create`), a **visible** document, and Folha if the document is restricted.
  - It runs the same `checked_targets` with the document's type.
  - A target that is already linked is **left as is** (200), so a replay is harmless.
  - It writes one `finance.document.link` per new link.
- **Contract attachments** (`crates/finance/docs/contract-attachments.md`):
  - `POST /contracts/{id}/attachments` takes one file per request.
  - It needs the owner or `contract:update`, and a contract that is not removed (open or closed).
  - There is a limit of 10, and the same bytes twice answer 200 with the existing attachment.

## Decision 1: one new ADR

The work crosses ADR 0016 (the documents and their assistant classes), ADR 0018 (the link pattern), the MCP (a new tool and an enricher) and the frontend (a new page). Patching both ADRs would scatter the contract, so it is one new ADR. ADR 0016 Decision 11 gets a one-line pointer to this ADR. ADR 0018 is unchanged.

## Decision 2: the link carries the targets, not an id the assistant creates (Moldura point 1)

```
{APP_URL}/anexar?empresa={company_id}&alvo={conta|baixa|contrato}&ids={id}[,{id}…][&tipo={doc_type}]
```

| Param | Value | Rules |
|---|---|---|
| `empresa` | company UUID | required |
| `alvo` | `conta` (title) · `baixa` (settlement) · `contrato` (purchase/sale contract) | required. One kind per link (AC-3) |
| `ids` | UUIDs, lowercase, hyphenated, separated by `,` | 1 to 50; exactly 1 for `contrato`. The page drops duplicates and keeps the order |
| `tipo` | an API `doc_type`: `nota_fiscal`, `boleto`, `cupom`, `contrato`, `pedido`, `comprovante`, `recibo` or `outro` | optional, and never on `contrato`. The page ignores it when it is not one of the route's `types` |

- **The page** ignores unknown parameters. Anything missing or malformed, or more than 50 ids, shows a new page state: "Link incompleto. Peça um novo link ao assistente." (wording for Moldura).
- **Length:** at most about 1.95 KB with 50 ids, under the usual 2 KB link limits.

**Why not an id** like `/fiscal/importar/{id}`?
- The import needs server state: a batch with staged files, an analysis and a later confirm.
- Here nothing is staged, and AC-1 says creating the link "stores nothing and changes nothing". An id would add a table, a TTL, a creator-only check, a purge order and an assistant write, with no gain.
- The link carries no secret:
  - Target ids are not credentials.
  - Every check runs again when the page opens (Decision 3) and again on each upload (Decision 5).
  - A forwarded link shows nothing without the member's login and rights (AC-5).
  - An old link shows the targets' current state: not found, reversed, or full.
- Cost: the ids are visible in the URL, and the link never expires. Both are acceptable for the reasons above.

**Who builds it.** The API builds it, as ADR 0018 does with `upload_url`, because the API has `APP_URL`. The route of Decision 3 returns `attach_url` when every target is `ok`. The MCP then needs no new configuration, and the format lives in one place: a format test in `finance`, and the page's parser test against the same examples.

## Decision 3: one read of all targets, a new route (Moldura point 2)

No existing route answers up to 50 targets with the count, the reversal and the attach right. A new read-only route serves the page, the link tool and the S3 enricher.

**`GET /attach-targets?target={title|settlement|contract}&ids={id,…}&type={doc_type}`**
- operationId `finance_attach_target_list`, in `finance` (`infra/http/attach_targets.rs`, usecase `ListAttachTargets`).
- It reads the existing `DocumentRepository::targets` for titles and settlements and the contract repository for contracts.
- One query per kind, `company_id = $1 AND id = ANY($2)`, with no lock.

**Checks, in order:**
1. **401** without a session or an assistant token.
2. **422 `invalid`** on `target`, `ids` (empty, malformed, over 50, more than 1 for `contract`) or `type` (unknown, or given for `contract`).
3. **403 `forbidden`** when the caller lacks the attach right **for the kind**, before any target is looked up, so ids cannot be probed. It uses the screens' texts:
   - "Você não tem permissão para anexar arquivos nesta conta." for a title (owner, `settlement:create` or `title:update`);
   - "…nesta baixa." for a settlement (owner or `settlement:create`);
   - "…neste contrato." for a contract (owner or `contract:update`).

   **As built (2026-11-10, build/be-attach-targets-forbidden @ 64df4b71):** the 403 uses `UseCaseError::ForbiddenBecause` with the per-kind texts above: "Você não tem permissão para anexar arquivos nesta conta." / "… nesta baixa." / "… neste contrato.". The body is identical for existing, missing and foreign ids, so it reveals nothing. The status, the code and the check order are unchanged, and the page and the tool show the API's message as is. (Replaces the earlier note that the generic `Forbidden` text was used pending ADR 0022 Delta 4.)
4. **200**, with a **state per target**:

| `state` | When | Fields |
|---|---|---|
| `not_found` | Missing, removed, of another company. **Also a payroll title, or a settlement of one, when the caller lacks Folha.** That case is silent (AC-4, AC-51). It deliberately differs from `POST /documents`, which answers 403 there, a branch the page never reaches | only `id` and `state`; `label`, `documents_count` and `partner_ids` are `null` or empty |
| `reversed` | Settlement reversed | full, and `message` = the API's `settlement_reversed` text |
| `full` | 10 live documents (title or settlement) or 10 attachments not removed (contract) | full, and `message` = the existing `attachment_limit` text as built: "Este destino já tem 10 documentos. Desvincule um antes de anexar outro." for a title or settlement; "Este contrato já tem 10 arquivos. Remova um antes de enviar outro." for a contract |
| `ok` | otherwise | full |

**Fields of a target:**
- `id` and `state`.
- `offset` (settlement: `kind = offset`).
- `documents_count`: live links, or attachments not removed. It is `null` for a **title or a settlement** whose documents include a Folha-restricted one when the caller lacks Folha, mirroring `documents_count` (ADR 0016 Decision 9). The `full` state still shows, as `attachment_limit` would on the upload.
- `limit` = 10.
- `partner_ids`, for the MCP's employee rule:
  - title: its partner;
  - settlement: its title's partner;
  - contract: `partner_id` plus every `buyers[].partner_id`.
- `label`, the words of the page and §15.2:
  - title: `{ kind: payable|receivable, description, partner_name }`;
  - settlement: `{ net, settled_on, installment_number, title_id, title_kind, title_description, partner_name }`;
  - contract: `{ kind: purchase|sale, number, status, partner_name }`, where `number` is `null` when the contract has none.
  - `partner_name` is `null` without a partner ("Sem favorecido").

**Fields of the answer:**
- `target`.
- `targets` in the order of `ids` after duplicates are dropped.
- `types`: the `doc_type`s every `ok` target accepts. For titles: `nota_fiscal`, `boleto`, `cupom`, `contrato`, `pedido`, `outro`. For settlements: `comprovante`, `recibo`, `outro`, minus `comprovante` and `recibo` when any target is `offset`. For a contract, `[]`.
- `attach_url` when every target is `ok`, otherwise `null`. `tipo` goes in only when `type` is one of `types`.

**Classes:**
- Assistant class `internal`: admitted by the gate, never a tool. The MCP calls it only from the link tool and the S3 enricher, on `full` companies.
- A read-scope token could call it, but no tool reaches it. It is a read of what the member already sees on the screens.
- No audit record, as for every GET.
- Rate limits are the API's usual ones for a session GET and for an `internal` assistant call.

## Decision 4: the MCP tool `attachment_upload_link` (S1, S2)

It is a dedicated tool, like `whoami` and `list_companies`. It is not an API operation, so it has no `assistant-operations.txt` line. Its title is "Criar link para anexar documento", and its description is §15.2's guidance.
- **Catalog:** offered only when the connection holds at least one company consented `full`, the same rule as `preview_write`. Tests: absent on a read-only connection, present on a `full` one, and refused for a `read` company inside a mixed connection.

**Input:**
```json
{ "company_id": "uuid (required)", "target": "title | settlement | contract", "ids": ["uuid", "… 1 to 50; exactly 1 for contract"], "suggested_type": "doc_type (optional; not for contract)" }
```

**Checks, in order.** The first failure answers a tool error in pt-BR, with no link.
1. **Shape.** `target` known; `ids` 1 to 50, UUIDs, duplicates dropped, exactly 1 for a contract; `suggested_type` a known `doc_type` and absent for a contract. No API call.
2. **Company pick, in the house order** (`mcp/CLAUDE.md`, Companies): the argument, then membership in the introspected list, then the refusal of a write on a `read` row (the same text as `preview_write`), then the company budget, then the name.
3. **Employees.** `GET /assistant/employees`; any failure refuses (fail closed, as for reads).
4. **`GET /attach-targets`** with `X-Company-Id`, and `type` set to `suggested_type`. A 403 or 422 gives the API's `message`, as is.
5. **Each target in order:**
   - `not_found`, **or any `partner_ids` that is an employee (A5)**: "Não encontrei essa conta, baixa ou contrato nesta empresa." The employee case is deliberately the same text, with no hint.
   - `reversed` or `full`: the target's `message`.
   - One failing target refuses the whole link, because a link is one request (as on the page).
6. **The suggestion.** A `suggested_type` the route did not keep (an `offset` target, or the wrong kind) is dropped silently. The page asks for the type.

**Output.** Two content blocks, as every tool: first "Empresa: {nome}", then the JSON:
```json
{ "company": { "id", "name" }, "url": "<attach_url>", "target": "settlement",
  "targets": [ { "id", "text": "Baixa de R$ 50.000,00 de 03/10/2026 · parcela 2 · Venda soja RK · RK" } ],
  "suggested_type": "comprovante" | null,
  "message": "<§15.2 text: 'Abra o link…' + link + Empresa + Onde fica + Tipo sugerido; several targets and S2 per §15.2>" }
```
- The MCP formats the texts: `brl`, dd/mm/aaaa, and "Sem favorecido".
- Every free text (descriptions, names, numbers) goes through `clean`: control and bidi characters dropped, cut at 120 characters, as in `import_confirm.rs`. It then goes through the token-shape guard and `privacy::apply`.

**Limits, logs and audit:**
- One call counts in the 60 per minute, per member and per company (AC-12). It is **not** a write: it is outside the 300 items per hour, registers no confirmation, and needs no `preview_write`.
- Logs: tool, connection, status, duration and `X-Request-Id`. Never the ids, the URL or the arguments.
- It writes nothing, so it has no audit record (AC-11).
- **Tests:** shape, company order, A5 by a target's partner and by a contract buyer, payroll without Folha answered as not found, reversed, full, a dropped suggestion, the catalog per scope, and that no `preview_write` or confirmation is registered.

## Decision 5: what the page calls (Moldura point 3: one `POST /documents` per file, with every target)

`/anexar` is a frontend route behind the login, in the Bare layout, in `features/finance/attach/` (ratified 2026-11-10; the first text said `features/finance/assistant-attach/`). **Every call carries `X-Company-Id: {empresa}` explicitly**: through the client's explicit header and `uploadWithProgress({ companyId })`. The page **never writes `active_company_id`** (AC-5).

| Step | Call |
|---|---|
| No session | `/entrar?retorno={URL}` (existing) |
| Company | The memberships the shell already holds. `empresa` not among them: "Este link não é para você", **with no call to that company**. The API still refuses a foreign `X-Company-Id` on its own |
| Open | `GET /attach-targets?target&ids&type` gives the labels, counts, states and types. A 403 shows `ForbiddenState`; any `not_found`, the not-found state; `reversed` or `full`, the design's states; `offset`, only the types returned |
| Choose files | As `AttachDocumentDialog`: `GET /documents/duplicates?sha256=…` per file, and `POST /documents/xml-preview` for an XML |
| **Anexar (accounts and settlements)** | **One `POST /documents` per file, with `links` = every target of the link** (1 to 50) and an `Idempotency-Key` per file, reused by "Tentar de novo". At most 2 at a time. `confirm_duplicate=true` only after "Anexar mesmo assim" |
| **Anexar (contract, S2)** | One `POST /contracts/{id}/attachments` per file (no key: the same bytes answer 200) |
| After the files | **A refetch of `GET /attach-targets`** for the counts and states, plus the **`warnings` of each `POST /documents` answer** (divergence, duplicates) for the indicators. No `GET /titles/{id}/documents` or `/settlements/{id}/documents` read. For a contract, the same refetch; the contract's `signed` mark follows from its count (accepted by CR, 2026-11-10) |

**Why one request and not upload + links:**
- `POST /documents` already takes 1 to 50 targets.
- It checks the right on each target, locks the title rows in id order, rechecks the limit and the reversal under lock, and writes the document and all its links in **one transaction**.
- A failure leaves nothing half-linked, and a retry with the same key replays exactly.
- Upload + `POST /documents/{id}/links` would be two calls, could stop half-linked, and would need `settlement:create` for the second call (a `title:update` member could upload but not link). The page **never** calls `POST /documents/{id}/links` (AC-8).

## Decision 6: S3, the assistant links an existing document (C2, Q-5 (a))

**Operation.** `finance_document_link` (`POST /documents/{id}/links`, body `{ links: [ { target: "title"|"settlement", id } ] }`, 1 to 50). The Maestro's note called it `finance_document_link_create`; the operationId as built is `finance_document_link`.
- **`closed` → `write_s`**, with the label "Ligar documento a mais contas ou baixas" (final wording by the Designer).
- `finance_document_unlink` and every other document operation stay `closed`.

**Permissions.** As on the screen: owner or `settlement:create`, plus Folha for a restricted document or a payroll target. The API enforces them. The catalog narrows by `settlement:create`, the operation's `requires`.

**One item per confirmation.** It is a `write_s` item. One document per confirmation, with up to 50 targets in that item. The settlements batch exception does not apply.

**The enricher** (`mcp/src/enrichers.rs`, `finance_document_link`), on `preview_write`:
1. **The document.** `GET /documents/{id}`, through `privacy::apply`. A 404 (missing, purged, invisible, or restricted without Folha) blocks the preview: `ready: false`, `check: { code: "not_found", message: "Não encontrei esse documento nesta empresa." }`, `apply: null`, nothing registered.
2. **The targets.** `GET /attach-targets` once per kind in `links` (at most 2 calls). It blocks the same way when:
   - a target is `not_found`, or an employee's (A5, same text as Decision 4);
   - a target is `reversed` or `full` (its `message`);
   - the type does not fit the kind (`comprovante` and `recibo` go only to settlements; `nota_fiscal`, `boleto`, `cupom`, `contrato` and `pedido` only to titles; `outro` to both). Wording for the Designer: "Um {tipo} só pode ficar em baixas." / "…em contas.";
   - a `comprovante` or `recibo` would go to an `offset` settlement (the API's `offset_has_no_payment` text);
   - every target is already linked: "O documento já está em todas essas contas/baixas."

   A 403 from the route gives the API's message.
3. **The lines**, under the item limits:
   - "Empresa: {nome}";
   - "Documento: {Tipo} · {file_name} · {original_name} · {data}", plus the amount when its fields carry one;
   - one line per target, with the page's text;
   - targets already linked marked "(já ligado; fica como está)";
   - the last line, in Moldura's text (design f4e9c84e, `assistant-texts.md` §15.2): **"O mesmo arquivo fica ligado a {N} {baixas|contas|contas e baixas} ({k} novas); nada é copiado."**
     - **N** counts every target the preview lists that the document will be on after the confirmation, the ones already linked included. Links the document has elsewhere, not named in the request, are not counted.
     - **k** counts the new links. With none already linked, the parentheses are left out.
     - "contas e baixas" appears only for "Outro" linked to both kinds.
     - Singular forms: "a 1 baixa", "(1 nova)".
4. **The confirmed body carries only the new links** (approved in code review). The enricher drops the targets already linked from `links` before the confirmation is registered. They stay in the preview's lines, as "(já ligado; fica como está)" and in N, but not in the body that `apply` sends. When nothing new is left, the preview is blocked (step 2, "O documento já está em todas essas contas/baixas.").
5. **Version.** None is bound: the route has no token. The batch hash binds the document id and the **new** `links`. A change in between (unlinked, purged, reversed, full) fails at apply with the API's error, as `failed`.

**Apply** (`apply_confirmed`):
- The item is sent with `Assistant-Confirmation`, as for every write.
- 403, 404 and 422 give `failed` with the API's message. A network failure or 5xx gives `unconfirmed`.
- Sending it again is safe, because a target that is already linked is left as is (200). This covers a link made by someone else between the preview and the apply.

**Concurrency.** `checked_targets` runs again in the usecase, and the repository's `link` rechecks the limit and the reversal under the title rows' locks taken **in ascending id order**, as `POST /documents` does. **To verify in E1 (Bigorna):** that `DocumentRepository::link` takes those locks in that order, with a test of two concurrent links to the same targets.

**Audit.** The existing `finance.document.link`, one per new link, carries the assistant mark (`assistant_connection_id`, from the actor as on every assistant write, AC-40 "via assistente"). Subjects and `read_permission` are unchanged (payroll gives `payroll:read`). **Test:** a link through the assistant writes the mark, and a link through the screen does not.

**Storage.** S3 moves no bytes. It depends only on the document routes being mounted, not on the upload incident.

**ACs.** S3 has no ACs in the spec yet ("Criteria after the answer"). The PO writes them from Q-5 (a) and this Decision.

## Decision 7: company isolation

- **The tool.** Only companies of the introspected list consented `full`. Every API call carries that company's `X-Company-Id`, and the route filters by `company_id`.
- **The page.** The link's company is explicit on every call. The API checks membership and the company kind (finance) as on every route. Another company's target is `not_found`.
- **The URL.** It holds the company id but no secret. Without that member's login and rights it shows nothing.
- **Tests.** QA [Security] covers:
  - a link of company A opened with the active company B;
  - a link opened by another member without rights;
  - a link without a session;
  - ids of another company in `ids`;
  - a `read` company inside a mixed connection.

## Decision 8: audit

| What | Record |
|---|---|
| The link tool (S1, S2) | none (it writes nothing). MCP logs only (AC-11) |
| `GET /attach-targets` | none (a GET) |
| A page upload (accounts, settlements) | the existing `finance.document.create`, plus `finance.document.link` per extra target, **by the member, with no assistant mark** (the member uploads on the page, AC-11) |
| A page upload (contract) | the existing `finance.contract_attachment.create` |
| An S3 link | `finance.document.link` per new link, **with the assistant mark** |

## Contract changes (shared files, in order)

| # | Change | Owner | Notes |
|---|---|---|---|
| 0 | The ADR 0016 routes mounted in `app` | Torno (`build/be-documents-app-integration`) | prerequisite |
| 1 | `GET /attach-targets` (`finance_attach_target_list`), its usecase and tests; `openapi.json` regenerated; `assistant-operations.txt` lines: `finance_attach_target_list internal - -` and `finance_document_link write_s - Ligar documento a mais contas ou baixas` | backend (finance + app) | one PR; the classification tests force both lines |
| 2 | Tool `attachment_upload_link`; enricher `finance_document_link`; tests | MCP dev | after 1 (or against the fragment until the regen) |
| 3 | Page `/anexar` with MSW from the fragment's examples | frontend (Vitral) | in parallel with 1–2 |
| 4 | Texts: the incomplete-link state; S3's block and preview lines | Designer (Moldura) | before 3 closes |
| 5 | S3 ACs | PO (Bússola) | before 2's S3 part closes |

**Release.**
- **S1 and S2** ship after the upload incident is closed (AC-13), and with 0 to 3 done.
- **S3** ships when 0, 1, 2 and 5 are done, independent of the incident.
- The API and the MCP are redeployed together.
- **`attachment_upload_link` ships together with `GET /attach-targets` or after it, never before.** The tool calls the route; without it, every link would fail. The API carrying the route and the MCP carrying the tool go in the **same deploy**. The `finance_document_link` enricher (S3) depends on the same route and follows the same rule.

## Validation expectations

- **finance:**
  - the route's checks in order;
  - 403 before any lookup;
  - payroll without Folha answers `not_found`;
  - the `documents_count` null rule;
  - `types` with an offset settlement;
  - `attach_url` only when every target is `ok`, and its format;
  - the order of the targets.
- **app:** the classification tests (`every_operation_of_the_spec_has_exactly_one_line…`, `the_catalog_equals_the_file_for_each_scope`).
- **mcp:** Decisions 4 and 6, including:
  - A5 by a contract buyer;
  - the "no confirmation registered" check for the link tool;
  - one item per confirmation for S3;
  - an `unconfirmed` resend.
- **frontend:** the URL parser (shared examples), the explicit company header, `active_company_id` untouched, one `POST /documents` per file with every link, the same key on retry, and the states.
- **QA [Security]:** Decision 7.
- **E2E:** the AC-1 example (one PIX, 5 settlements) and S2.

## Consequences

- No file passes through the chat or the MCP.
- The screen's upload rules stay in one implementation.
- The cost is one read route, one tool, one enricher and one page.
- The link is "one tap", not "zero screen", for new files (the user accepted this in Q-1 (a)). S3 is screen-free.
- A future file channel in MCP (the study's option A) would be a new decision. Nothing here blocks it.

## Open

- The Designer's wording: the incomplete-link state and the type-mismatch texts. The S3 last line and N/k are settled by design f4e9c84e (Decision 6, step 3).
- An `offset` settlement on the page: only "Outro" is offered. Moldura adds the hint.
- E1 verifies the lock order of `DocumentRepository::link` (Decision 6).
