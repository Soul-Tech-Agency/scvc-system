# Request records (registros de requisição)

## Purpose, users, route

- **Purpose:** every request that reached the API for the active company, reads included: who, from where (IP, browser), what route, the answer, and how long it took. For investigating access ("who looked at the finance report?", "what did the scale integration send at 3 a.m.?") and failures.
- **Users:** the owner, and members with `request_record:read`. Desktop; more technical than change records, used rarely.
- **Route:** `/auditoria/requisicoes` (assumed, A2), detail in a `Sheet` (`?registro=<id>`). Menu: Auditoria > Registros de requisição, owner or `request_record:read`. Both company kinds.
- **API:** `GET /request-records?page&per_page&from&to&actor_id&route&method&status`, `GET /request-records/{id}`.
- `RequestRecordData`: `id`, `request_id`, `company_id`, `actor_kind`, `actor_id`, `method`, `route` (template, e.g. `/partners/{id}`, or the raw path when no route matched), `params` (route params and query; `search` and `document` already `[anonymized]`), `status`, `duration_ms`, `ip` (nullable), `user_agent` (nullable), `occurred_at`, `anonymized` (bool; no anonymization date is returned or shown).

## Labels

- **Quem:** as in `change-records.md` (same component `ActorName`).
- **O que** (`method` + `route` → description): a static table `lib/audit-routes.ts`, generated from `openapi.json` paths, with a pt-BR description per route and method, written as a verb + object: `GET /partners` "Consultou parceiros", `GET /partners/{id}` "Abriu um parceiro", `POST /partners` "Cadastrou um parceiro", `PATCH` "Alterou...", `DELETE` "Excluiu...", `POST .../purge` "Apagou definitivamente...", `POST /movements/{id}/reverse` "Estornou um movimento", `GET /stock-balances` "Consultou saldos", `GET /change-records` "Consultou registros de alteração". A route not in the table (or a raw path) shows "{MÉTODO} {rota}" in monospace. A unit test fails when an `openapi.json` path has no description.
- **Resultado** (`status`): a `StatusBadge` by class, plus the number in the detail:

| Status | Label | Variant | Icon |
|---|---|---|---|
| 200–299 | Concluída | success | `CheckCircle2` |
| 401, 403 | Acesso negado | warning | `ShieldAlert` |
| 404 | Não encontrado | muted | `SearchX` |
| 409, 422, other 4xx | Recusada | warning | `CircleSlash` |
| 5xx | Erro no servidor | destructive | `XCircle` |

This screen shows HTTP status numbers in the detail and in the filter: it is the one technical screen of the app, for owners investigating access; the exception to 7.4 rule 4 is deliberate.

## Layout

```
Registros de requisição
Cada acesso à empresa, inclusive consultas. Consultar esta tela também fica registrado.
+----------------------------------------------------------------------------+
| [Quem v] [O que v] [Método v] [Resultado v] [De 21/11] [Até 21/11] [Limpar] |
| Filtro: Hoje (x)                                                           |
+----------------------------------------------------------------------------+
| Quando              Quem             O que                        Resultado         Tempo   [..]|
| 21/11/2026 14:07:31 Maria Souza      Alterou um parceiro          [Concluída]       84 ms       |
| 21/11/2026 14:07:02 Maria Souza      Consultou parceiros          [Concluída]       31 ms       |
| 21/11/2026 03:00:12 Chave Balança 1  Enviou um ticket             [Recusada]        12 ms       |
+----------------------------------------------------------------------------+
| 1-20 de 5.402                     [20 v] por página       [<] 1 2 3 ... [>]  |
+----------------------------------------------------------------------------+
```

- **Columns:** Quando (with seconds; link to the detail), Quem, O que, Resultado, Tempo (`duration_ms` as "84 ms", or "1,2 s" from 1000 ms; `.num`), row action "Ver detalhes".
- IP and browser are **not** columns (personal data, shown in the detail only).
- **Order:** the API's (`occurred_at` desc).
- **Filters** (URL, names as the API):
  - `actor_id`: "Quem", same component as change records.
  - `route`: "O que" `Combobox` of the route descriptions (searchable: "parce" finds the partner routes); sends the template (`/partners/{id}`). Raw paths can't be chosen.
  - `method`: `Select` "Todos", "Consultas (GET)", "Cadastros e ações (POST)", "Alterações (PATCH)", "Exclusões (DELETE)".
  - `status`: "Resultado" `Select` "Todos" plus the common statuses with labels ("200 Concluída", "201 Concluída", "403 Acesso negado", "404 Não encontrado", "409 Recusada", "422 Recusada", "500 Erro no servidor"); the API filters one exact status, so class filters ("any 4xx") are not offered (Q29).
  - Period: as in change records. **Default: Hoje** (this list grows fastest; board question 19).
- **`base`:** cards: when, who, what, result badge.

## Detail (`Sheet` right, 480 px; full width on `base`)

```
Alterou um parceiro                      [Concluída] 200
21/11/2026 14:07:31 · Maria Souza · 84 ms

Requisição      PATCH /partners/{id}
Parâmetros      id: 0193f2...a1     (key: value list; [anonymized] shown as "Dado anonimizado")
Endereço IP     189.40.12.7
Navegador       Chrome 131 no Windows   (parsed; full user agent in a Tooltip and copy)
Código          0193f3...0c (copy)
Requisição nº   0193f3...77 (copy)

[Ver alterações desta requisição]
```

- "Ver alterações desta requisição": link to `/auditoria/alteracoes?request_id={request_id}` (period cleared), only with owner or `change_record:read`; for `GET` requests it is not shown (reads change nothing).
- `ip` or `user_agent` null (anonymized, or an integration): "–" and, when `anonymized` is true, the badge "Anonimizado".
- Browser parsing is display-only (a small parser in `lib/`, no new dependency; unknown agents show "Outro navegador" with the raw text in the tooltip).

## States

| State | Text |
|---|---|
| Loading | table skeleton, 8 rows |
| Empty today | `Empty` icon `Activity`, "Nenhum acesso hoje", "Escolha outro período para ver acessos anteriores.", "Ver últimos 7 dias" |
| Empty, filtered | "Nada encontrado" / "Nenhum resultado para os filtros escolhidos." / "Limpar filtros" |
| Error | `ErrorState`, "Tentar de novo" |
| No permission | "Você não tem acesso a esta tela" |
| Detail not found | inside the `Sheet`: "Não encontramos este registro." and "Fechar" |

## Responsive and accessibility

- 360 px: cards; filters in the bottom sheet; detail full screen.
- Table caption "Registros de requisição de {De} a {Até}". Result badges are icon + text; the status number is next to the label in the detail, not alone.
- IP and user agent copy buttons have `aria-label` "Copiar endereço IP" / "Copiar navegador".

## Acceptance criteria covered

No feature spec. Follows `crates/audit/CLAUDE.md`: only the active company's records (records without a company are not exposed, Pending 1); every request, reads included; `search` and `document` values already anonymized; IP and user agent are personal data, shown only in the detail.

## Questions

Q27 (actor names), Q28 (request record by `request_id`), Q29 (status class filter), board questions 17 and 19.
