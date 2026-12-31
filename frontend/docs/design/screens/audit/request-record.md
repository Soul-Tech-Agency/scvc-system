# Uma requisição

**Route:** `/auditoria/requisicoes/{id}` · **Layout:** App · **Users:** the owner and the manager looking into one request · **Permission to open:** owner or `request_record:read`

Rules: `backend/crates/audit/CLAUDE.md` (RequestRecord, Anonymization, Usecases: get), `backend/app/docs/middleware.md` (RequestHandled). Patterns: `design-system.md` 3.5 (Detail), 6.7, 7.4, 8, 9. The list that leads here is `request-records.md`.

## Purpose

Show one request completely: what was asked, by whom, with which parameters, what the answer was, how long it took, and from where. And lead to the changes that request made, if any.

## Layout

```
+------------------------------------------------------------------------------+
| Registro de requisições / Consulta                                           |
|                                                                              |
| Consulta de /partners                                                        |
| [Concluída 200]                                                              |
|                                                                              |
| O pedido                                                                     |
|   Quando        14/10/2026 14:31:02                                          |
|   Quem fez      Ana Souza                                                    |
|   Tipo          Consulta (GET)                                               |
|   Rota          /partners                                                    |
|   Parâmetros    Página: 2 · Linhas por página: 20 · Busca: não guardado      |
|                                                                              |
| O resultado                                                                  |
|   Resultado     Concluída (200)                                              |
|   Duração       42 ms                                                        |
|                                                                              |
| De onde veio                                                                 |
|   Endereço de IP   177.12.0.1                                                |
|   Dispositivo      Chrome em Windows                                         |
|                                                                              |
| Relacionado                                                                  |
|   Ver as alterações feitas por esta requisição                               |
+------------------------------------------------------------------------------+
```

`max-w-3xl`, the "Detail" template; no primary button. Phone (360 px): the pairs stack.

## Components

`PageHeader` with `Breadcrumb`, `StatusBadge`, `LabeledValue` (`dl`), `DateTime` (with seconds), `Button` (`link`), `Alert`, `Skeleton`, `RequirePermission`.

## Content

| Label | Content | API field |
|---|---|---|
| Quando | `DateTime` with seconds | `occurred_at` |
| Quem fez | as in the list (`actor_name`) | `actor_kind`, `actor_id`, `actor_name` |
| Assistente | only when `assistant_connection_id` is not null: "via assistente · {assistente} de {membro}" when the connection is among the viewer's active ones (`GET /assistant-connections`), otherwise "via assistente · conexão encerrada ou de outro membro". Link "Ver tudo desta conexão" to `/auditoria/requisicoes?assistente={id}` | `assistant_connection_id` |
| Tipo | the type in words and the verb in parentheses ("Consulta (GET)", "Envio (POST)", "Alteração (PATCH)", "Substituição (PUT)", "Remoção (DELETE)"; another verb as it came) | `method` |
| Rota | the route as stored (the template, or the raw path when no route matched, then with the note "Nenhuma rota do sistema corresponde a este caminho.") | `route` |
| Parâmetros | one "{nome}: {valor}" pair per key of `params`, joined by " · ", in words when the key is known: `page` "Página", `per_page` "Linhas por página", `search` "Busca", `document` "Documento", `type` "Tipo", `id` "Registro"; another key as it came. A value that is `[anonymized]` reads "não guardado" (the system does not keep what was searched or the document typed). No parameters: "—" | `params` |
| Resultado | the text "{palavra} ({código})" only ("Concluída (200)", "Recusada (403)", "Dados recusados (422)"; the words of the "Resultado" filter in `request-records.md`, and for a code without its own word "Concluída", "Recusada", or "Com erro" by class, else "Código {código}"). The badge is not repeated in the row: it sits right under the `h1`, in the line the lists use for the count, with the list's look ("Concluída 200", "Recusada 403", "Com erro 500", "Código 302") | `status` |
| Duração | "42 ms" | `duration_ms` |
| Endereço de IP | the IP, or "—"; "Anonimizado" with `EyeOff` when `anonymized_at` is set | `ip` |
| Dispositivo | a friendly name from the user agent (the helper of `sessions.md`: "Chrome em Windows"), the raw text in `title`; "Dispositivo desconhecido" when it can not be read; "Anonimizado" when `anonymized_at` is set | `user_agent` |

"Relacionado":

| Link | Where | Shown when |
|---|---|---|
| Ver as alterações feitas por esta requisição | `/auditoria/alteracoes?requisicao={request_id}&periodo=personalizado&de={7 days before}&ate={7 days after}`, counted from the request's day in Brasília time | the viewer is an owner or has `change_record:read`, and the method is not `GET` (a read changes nothing) |

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | loads the record | `GET /request-records/{id}` (`audit_request_record_get`) → `{ data }` with `params`, `ip`, and `user_agent` besides the list's fields (`ip` and `user_agent` are `null` once anonymized); 404 `not_found` when the record is not the company's |
| The link | navigates | none |

## States and texts

| State | What the user sees |
|---|---|
| Loading | the breadcrumb and the title area, then skeleton pairs |
| Loaded | as in the layout |
| Not found | `Not found` state (6.7): "Registro não encontrado", button "Voltar para o registro de requisições" |
| Error loading | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |

## Responsive

360 px: the pairs stack, the parameters wrap one per line.

## Accessibility

- `h1` "{Tipo em palavras} de {rota}" (the `<title>` is the same plus " · {APP_NAME}"); the sections are `h2`; the pairs are `dl`.
- The badge is a word and a number with an icon. The personal values that were anonymized are text, not blank.

## Acceptance criteria covered

None (no feature spec). Derived: a request record holds the method, the route template, the parameters (with `search` and `document` as `[anonymized]`), the status, the duration, the IP, and the user agent; the last two can be anonymized; the request can be traced to its changes through `request_id`.

## Open points

- `GET /request-records/{id}` is confirmed in `openapi.json`.
- The change list is filtered by `request_id`, which is a field of the record (not the record's own `id`, which is the event's id). Both the list item and the detail carry `request_id` (`RequestRecordSummaryData`, `RequestRecordData`), so the link needs no extra call. `params` is typed as a plain object.
