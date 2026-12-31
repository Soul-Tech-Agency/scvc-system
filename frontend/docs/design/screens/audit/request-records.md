# Registro de requisições

**Route:** `/auditoria/requisicoes` · **Layout:** App · **Users:** the owner and the manager who need to know who opened or sent what, including people and programs that only looked; read-only for everyone · **Permission to open:** owner or `request_record:read`

Rules: `backend/crates/audit/CLAUDE.md` (RequestRecord, Records are never edited or deleted, Anonymization, Usecases: get / list), `backend/app/docs/middleware.md` (RequestHandled). Patterns: `design-system.md` 6.1, 6.2 (period), 6.6, 7.4 (seconds), 8, 9.

## Purpose

Answer "who opened this, and when", including reads. Every request that reaches the system is a row: a person looking at a list, a program sending a ticket, a try that was refused. For what changed in the data, the sister screen is `change-records.md`.

A request record is a technical line (a method, a route, a result), so this screen translates what it can into words and keeps the rest as it came. It is the page for the rare investigation; the clerk never needs it.

Not here: requests with no active company (sign-up, login, a person's own profile) are for the platform's admins (audit "Pending"); the API does not return them. Request bodies, cookies, codes, and keys are never recorded, and the value of a search or of a document is recorded as "anonimizado".

## Layout

```
+------------------------------------------------------------------------------+
| Registro de requisições                                                      |
| 3.812 registros                                                              |
| Tudo o que foi aberto ou enviado ao sistema, por pessoas e por programas.    |
| Consultar esta página também fica registrado.                                |
|                                                                              |
| [ Período: Hoje v ] [ Quem fez: Todos v ] [ Tipo: Todos v ]                  |
| [ Resultado: Todos v ] [ Assistente: Todos v ]  [ Rota: ______ ]  Limpar filtros             |
| +--------------------------------------------------------------------------+ |
| | O que foi pedido      Quem fez         Resultado        Duração   Quando | |
| |--------------------------------------------------------------------------| |
| | Consulta              Ana Souza        [Concluída 200]    42 ms           | |
| | /partners                                                14/10/2026 14:31:02 | |
| | Remoção               Lauro Tavares (Você) [Recusada 403] 8 ms           | |
| | /partners/{id}                                           14/10/2026 14:29:40 | |
| +--------------------------------------------------------------------------+ |
| 1–20 de 3.812      Linhas por página [20 v]       < Anterior 1 2 3 Próxima > |
+------------------------------------------------------------------------------+
```

Phone (360 px): the period and "Quem fez" inline, the other four in the "Filtros" sheet; each row is a list item: the method in words as a link, the route below it, "Quem fez" and the date in `text-muted-foreground`, the result badge at the end.

## Components

`PageHeader`, `FilterBar` (`PeriodFilter`, comboboxes, `Select`, `Input`), `DataTable` with `mobileRow` and the pager, `Badge` (`StatusBadge`, outline "Você"), `DateTime` (with seconds), `Empty`, `Alert`, `Skeleton`, `Button`, `RequirePermission`.

## Filters

The default view is today, newest first (`occurred_at DESC, id DESC`), 20 per page. Today is the default here, and 7 days in the changes list, because every read is a row, so a week of requests is thousands of rows.

| Control | Label | Options | URL | API parameter |
|---|---|---|---|---|
| Período | "Período: Hoje" | the presets of 6.2; default Hoje | `periodo`, `de`, `ate` | `from`, `to` (ISO 8601 with offset, both optional, both included; 6.2) |
| Quem fez | "Quem fez: Todos" | as in `change-records.md` | `quem` | `actor_id` |
| Tipo | "Tipo: Todos" | Todos; Consulta (`GET`); Envio (`POST`); Alteração (`PATCH`); Substituição (`PUT`, a whole thing stored over the old one, as a dashboard or the lines of a salary); Remoção (`DELETE`) | `metodo` (the HTTP verb) | `method` |
| Resultado | "Resultado: Todos" | Todos; the common results, each as "{palavra} ({código})": Concluída (200), Criada (201), Aceita (202), Concluída sem retorno (204, as some removals answer), Pedido inválido (400), Sem login (401), Sem permissão (403), Não encontrada (404), Conflito (409), Dados recusados (422), Muitas tentativas (429), Erro interno (500), Serviço externo (502), Sistema ocupado (503). Searchable ("Buscar resultado"; its small texts, "Nada encontrado." and "12 opções", are the ones of `change-records.md`) | `resultado` (the code) | `status` |
| Assistente | "Assistente: Todos" | Todos; the assistant connections the viewer can see, each as "{membro} · {assistente}" with the hint "conectado em {data}" . Searchable ("Buscar assistente"; small texts as in `change-records.md`). Source: `GET /assistant-connections?view=company` for the owner, `view=own` for anyone else, `per_page=100` (`auth_assistant_connection_list`); the member's name comes from `GET /members` matched by `user_id`, as in `assistant-connections.md`. A viewer who is not the owner sees only his own connections | `assistente` (the connection's id) | `assistant_connection_id` (uuid, optional; `openapi.json`) |
| Rota | label "Rota"; placeholder "Ex.: /partners/{id}" | free text, 300 ms debounce | `rota` | `route` |

A change in a filter goes back to page 1. The route is compared as the API stores it, the whole template (`/partners/{id}`), trimmed, up to 200 characters, with no partial match (`openapi.json`), so the helper under the field says: "Use o caminho como aparece na lista." `metodo` is the verb in any case. Only one result code can be chosen at a time (the API takes one `status`, an integer from 100 to 599; a range such as "todos os erros" is not offered, see the open points).
## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| O que foi pedido | the type in words as a link to `/auditoria/requisicoes/{id}` ("Consulta", "Envio", "Alteração", "Substituição", "Remoção"; another verb as it came), and below it, in `text-muted-foreground`, the route | left | `method`, `route` |
| Quem fez | as in `change-records.md`: `actor_name`, "Você", "Chave de integração" without a name, "Conta removida"; "Sem login" for `anonymous` (not expected in a company's records) | left | `actor_kind`, `actor_id`, `actor_name` |
| Resultado | `StatusBadge` "{palavra} {código}": 2xx "Concluída" (`success`, `CheckCircle2`), 4xx "Recusada" (`warning`, `TriangleAlert`), 5xx "Com erro" (`destructive`, `XCircle`), another code "Código {código}" (neutral, `Info`) | left | `status` |
| Duração | "42 ms" | right, `tabular-nums` | `duration_ms` |
| Quando | `DateTime` with seconds | right, `tabular-nums` | `occurred_at` |

**"via assistente".** When `assistant_connection_id` is not null, the "Quem fez" cell adds, after the name (and the "Você" badge), a `Badge` `outline` with the `Bot` icon (decorative) and the text "via assistente"; the accessible name reads "{actor_name} (via assistente)" (AC-9, AC-40). Text, never only icon or color. The member stays the actor: name, "Você" and the filter do not change. API field: `assistant_connection_id` (`RequestRecordSummaryData`).

The row never shows an id, an IP, or the user agent: those are in the detail. The order is the API's.

## Row actions

None in a menu: the first column is the link.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the list; change filters or page | changes the URL, then the query | `GET /request-records?page=&per_page=&from=&to=&actor_id=&route=&method=&status=&assistant_connection_id=` (`audit_request_record_list`) → `{ data, meta }`, newest first, each item without the IP, the user agent, and the parameters. Errors: 422 `invalid` on `to` before `from`, or on a filter; 400 `bad_request` for a time without its offset; 403 without `request_record:read` |
| Limpar filtros | clears every filter but the period, which goes back to Hoje; page 1 | same list call |
| Open a record | goes to its detail | none |

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header and the filter bar; 8 skeleton rows (5 list items on a phone) |
| Loading, again | rows at `opacity-60`, `aria-busy` |
| Empty (default period only) | `Empty` with icon `Activity`, title "Nenhuma requisição neste período", text "Quando alguém abrir ou enviar algo no sistema, o registro aparece aqui. Escolha um período maior para ver mais.", button "Mudar o período" |
| Empty, filtered | `Empty` with icon `SearchX`, title "Nada encontrado", text "Nenhum registro corresponde ao período e aos filtros escolhidos. Confira o período ou limpe os filtros.", button "Limpar filtros" |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| Loaded | the rows; the count under the title |

## Responsive

360 px as above. From 768 px all five columns show; between 768 and 1023 px "Duração" is hidden (it is in the detail).

## Accessibility

- Table `caption` "Registros de requisições"; the first column is the link, "Duração" and "Quando" are right-aligned numeric columns.
- The result is a word and a number in a badge with an icon, never color alone.
- The result count is announced politely after a filter changes; filter controls are labelled by their visible names.

## Acceptance criteria covered

None (no feature spec). Derived from the audit and app docs: owner or `request_record:read` can list; only the company's records; the filters are a period, `actor_id`, `route`, `method`, and `status`; the value of `search` and `document` is recorded as `[anonymized]`; reading the audit is itself recorded.

## Open points

- The route, the parameters, and the fields are confirmed in `openapi.json` (`RequestRecordSummaryData`). `route` is an exact match of the whole template, as the helper assumed.
- `status` takes one code (an integer from 100 to 599), not a class (`4xx`, `5xx`). With a class, "Resultado" would gain "Todas as recusas" and "Todos os erros", the filters a manager actually wants; worth asking the backend (Q67 in `design-system.md`, 14.2).
- Names of people (Q18) and the optional period (Q22) were answered by the API (`design-system.md`, 14.1).

## Open points (assistant filter)

- Same as in `change-records.md`: the filter options are the active connections only; a revoked connection is reached by the link "Ver tudo desta conexão" in a record's detail, and the closed control then reads "Assistente: Conexão encerrada".
- Same one-company rule as in `change-records.md`: the list and the filter show only this company's requests; the connection's other companies are never named.
