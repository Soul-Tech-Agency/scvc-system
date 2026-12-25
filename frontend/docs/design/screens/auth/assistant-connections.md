# Assistentes conectados

**Route:** `/assistentes` · **Layout:** App · **Users:** every member (own connections); the owner also sees the company's · **Permission to open:** any member of the company; no permission in the matrix (a member always manages his own connections; the owner manages all)

Rules: `docs/adr/0001-mcp-server.md` (Decision 2: revocation; storage `auth.assistant_connections`), `docs/adr/0004-mcp-full-access.md` (Decision 2: scopes), `backend/docs/authorization.md`. Feature: `docs/product/features/mcp-assistant.md` (AC-1, AC-6, AC-7, US-6, AC-48, AC-50, AC-51), `docs/adr/0005-mcp-multi-company-connection.md` (Decisions 3 and 5: rows per company, the lists). Patterns: `design-system.md` 6.1, 6.5, 6.6, 6.8, 8, 9; `patterns-phone-first.md`.

## Purpose

Show the assistants connected, **with the companies of each one and what it may do in each**, when each was last used, and let the member revoke a whole connection or remove one company from it, or the owner take **his company** off any connection. The place to see that nothing is connected, and to cut access at once.

Sidebar: group **Companhia**, entry "Assistentes conectados", icon `Bot`, every member (add the row to `system/navigation.md` when the screen is built).


## Layout

The page has two views, as before (`ver=meus|companhia`, tabs for the owner only). They differ in what a connection shows, because a company never learns where else a member works (AC-50).

**"Meus" (the member's own connections), desktop.** Not filtered by the active company: a connection is the member's. Each connection is a block; the companies are rows inside it.

```
+------------------------------------------------------------------------------+
| Assistentes conectados                                                       |
| Assistentes de IA que trabalham com o seu acesso.                            |
|                                                                              |
| [ Meus ] [ Da companhia ]                                         (Tabs)    |
| +--------------------------------------------------------------------------+ |
| | Claude · conectado em 10/10/2026 · último uso hoje, 08:12  [Revogar tudo]| |
| |--------------------------------------------------------------------------| |
| | Empresa                   Pode                    Último uso             | |
| | Cerealista Boa Safra      Acesso completo         Hoje, 08:12  [Remover] | |
| | Fazenda Três Marias       Somente consultar       Ontem, 17:40 [Remover] | |
| | Armazém Norte             Sem acesso              —                      | |
| |   O assistente foi desligado nesta empresa                               | |
| +--------------------------------------------------------------------------+ |
+------------------------------------------------------------------------------+
```

**"Da companhia" (owner), desktop.** Only connections that include **his** company; what shows is that company's row. Other companies are only a count.

```
| Assistente  Membro      Pode (nesta empresa)  Outras empresas    Conectado em  Último uso      |
| Claude      Ana Souza   Acesso completo       e outras 2 empresas 10/10/2026   Hoje, 08:12 [Remover desta empresa] |
| Claude      Beto Lima   Somente consultar     —                  02/10/2026   Nunca usado [Remover desta empresa] |
```

Phone (360 px): each connection is a list item. "Meus": the first line is "Claude" and "Conectado em 10/10/2026 · Último uso: hoje, 08:12"; under it a nested list, one item per company with the name, the scope `Badge`, "Último uso" and `Remover` (`outline`, `sm`, 44 px), then `Revogar tudo` (`outline`, `sm`, 44 px) at the end of the item. A company with no access has the `Badge` "Sem acesso" and the cause line, no button. "Da companhia": "Claude" and the scope `Badge` on the first line, "Ana Souza", "e outras 2 empresas" (only when above zero), "Conectado em…" and "Último uso…" below, and `Remover desta empresa` at the end.

A member without the owner role has no tabs, and the page is his "Meus" view. The text under the title in the "Da companhia" view is "Assistentes conectados a esta companhia por membros." The member's name in "Meus" is not shown (it is his).

When the assistant is off for the **active** company, the page shows an `Alert` `info` above the list: "O assistente está desativado nesta companhia. Nenhuma conexão funciona nela." with, for the owner, a link "Ativar em Dados da companhia". The "Meus" list still shows the connection's other companies working, and this one "sem acesso" with "O assistente foi desligado nesta empresa".

## Components

`PageHeader`, `Tabs` (owner only), `Card` (or a bordered `div`) per connection in "Meus" with a nested `Table` (small, no pager: up to 50 rows) or a list on phones, `DataTable` (small list, `per_page=100`) for "Da companhia", `Badge` (`outline`), `Button`, `ConfirmDialog` (`simple`), `Empty`, `Alert`, `Skeleton`, `DateTime`, `RelativeTime` if it exists; otherwise `DateTime` with the date and time. No new component.

## Content

**"Meus": one block per connection**

| Part | Content | API field |
|---|---|---|
| Header | the client's name ("Claude"), "Conectado em {data}", "Último uso" (the latest of its rows' `last_used_at`; "Nunca usado" when none), and `Revogar tudo` | `client_name`, `created_at`, `last_used_at` |
| Empresa | the company's name, from the member's companies (`GET /companies`, matched by `company_id`). A company the member left (or that was removed) is not in that list: the name reads "Empresa que você não acessa mais" until the backend returns the name (open point) | `companies[].company_id` |
| Pode | `Badge` `outline` with the scope label of that company: `read` → "Somente consultar"; `partners_titles` → "Consultar e cadastrar parceiros e contas" (retired: no new connection gets it, existing rows keep it, PROVISÓRIA); `full` → "Acesso completo"; an unknown value as it comes. The badge has no warning color: the word is the information | `companies[].scope` |
| Último uso | as in the old table, per company ("Hoje, 08:12", "Ontem, 17:40", date and time, or "Nunca usado") | `companies[].last_used_at` |
| Sem acesso | for a row with `removed_at`: `Badge` `outline` "Sem acesso" in place of "Pode", no "Último uso", no button, and under the name the cause in `text-muted-foreground`, one line (AC-48): `membership_lost` → "Você saiu da empresa"; `company_disabled` → "O assistente foi desligado nesta empresa"; `owner` → "Removida pelo proprietário"; `member` → "Removida por você"; `company_removed` → "A empresa foi removida" (this last text is not in the PO's list; open point). An unknown reason shows no cause line | `companies[].removed_at`, `removed_reason` |

Order of connections: last used first, never-used last; inside a block, active companies first (last used first), then the ones "sem acesso" (most recent removal first). The "Sem acesso" rows stay as history while the connection exists; a connection with no active company is revoked and no longer listed.

**"Da companhia" (owner)** columns:

| Column | Content | Alignment | API field |
|---|---|---|---|
| Assistente | the client's name ("Claude") | left | `client_name` |
| Membro | the member's name; his own row says "Você" | left | from `GET /members`, matched by `user_id` |
| Pode nesta empresa | `Badge` `outline` with the scope label of **his company's row** (the same labels) | left | `scope` (of the owner's row) |
| Outras empresas | "e outras N empresas" ("e outra empresa" for 1), without names, ids or scopes; empty when 0 (MC-6, AC-50) | left | `other_companies` |
| Conectado em | `DateTime` (date) | right | `created_at` |
| Último uso | in his company: as above | right | `last_used_at` (of his row) |
| (Ações) | `Remover desta empresa` | right | — |

Order: last used first, never-used last.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open | "Meus" asks `view=own`; "Da companhia" asks `view=company` | `GET /assistant-connections?view=own\|company&per_page=100` (`auth_assistant_connection_list`) → "Meus": `{ data: [{ id, client_name, user_id, scope?, created_at, last_used_at, revoked_at, companies: [{ row_id, company_id, scope, added_at, last_used_at, removed_at, removed_reason }] }], meta }`; "Da companhia": each item with only `row_id`, `scope`, `last_used_at` of the owner's row and `other_companies` (a count) |
| Revogar tudo | `ConfirmDialog` `simple`, then the revocation of the connection; the block leaves the list; toast "Assistente revogado." | `DELETE /assistant-connections/{id}` (for the connection's member: the whole connection) |
| Remover (a company, "Meus") | `ConfirmDialog` `simple`, then the removal of that row; the row becomes "Sem acesso · Removida por você" (the list is read again); toast "Empresa removida do assistente." If it was the last active company, the connection ends: the block leaves and the toast is "Assistente revogado." | `DELETE /assistant-connections/{id}/companies/{row_id}` (`auth_assistant_connection_company_remove`) |
| Remover desta empresa (owner) | `ConfirmDialog` `simple`; the row leaves the list; toast "Assistente removido desta empresa." | `DELETE /assistant-connections/{id}/companies/{row_id}` with the row id of his company; for a connection of one company only, the same result as the old `DELETE /{id}` |

**Revogar tudo confirmation (`simple`):** title "Revogar o assistente?"; text "O {assistente} perde o acesso a {n} empresas na hora: {nomes}. O que já foi feito não é desfeito. Para voltar, é preciso conectar de novo no Claude." (one company: "O {assistente} perde o acesso à {empresa} na hora…"; only active companies are named). Buttons "Cancelar" and "Revogar" (`destructive`). Focus on `Cancelar`.

**Remover (a company) confirmation (`simple`):** title "Remover {empresa} deste assistente?"; text "O assistente perde o acesso a {empresa} na hora e continua nas outras empresas. O que já foi feito não é desfeito. Para incluí-la de novo, é preciso conectar o assistente outra vez no Claude." When it is the last active company: text "Esta é a última empresa deste assistente: a conexão termina. O que já foi feito não é desfeito." and the button "Revogar". Buttons "Cancelar" and "Remover" (`destructive`).

**Remover desta empresa confirmation (owner, `simple`):** title "Remover o assistente de {nome} desta empresa?"; text "O assistente perde o acesso à {companhia} na hora. O que já foi feito não é desfeito. Para voltar, o membro precisa conectar o assistente de novo no Claude." The text says nothing about other companies, even when `other_companies` is above zero (AC-50). Buttons "Cancelar" and "Remover" (`destructive`).

## States and texts

| State | What the person sees |
|---|---|
| Loading | 3 skeleton blocks (or rows) under the real title |
| Empty (own view) | `Empty` icon `Bot`, title "Nenhum assistente conectado", text "Para conectar, abra o Claude, adicione o Marco e escolha as companhias." no "Conectar" button, because the connection starts in Claude. With the assistant on and an address from the API, `ConnectorAddress` (`system/app-shell.md` 3.3) shows under the text |
| Empty (company view) | "Nenhum membro conectou um assistente nesta companhia." |
| Assistant off for the active company | the `Alert` of the layout; the lists show what exists |
| Error | `Alert` `destructive` with the API's message and "Tentar de novo" |
| Revoking or removing | the dialog's button "Revogando…" / "Removendo…" and both buttons disabled |
| Success | toast as in Actions; the list is read again; focus moves to the next block's (or row's) button, or to the list heading when it was the last one |
| 404 `not_found` on remove or revoke | already gone (revoked elsewhere, the member left, the row removed): list read again and an **info toast** "Esse assistente já tinha sido revogado." (company: "Essa empresa já tinha sido removida.") |
| 403 `forbidden` | the dialog stays open with the API's message |
| 429 `too_many_requests` | toast with the API's message |
| A cause the screen does not know | the `Badge` "Sem acesso" without the cause line |
| No permission | not applicable (every member opens it) |

## Responsive

360 px as above; the `Tabs` list fills the width, two equal tabs at 44 px. A connection with many companies lists them all (up to 50) in the page, never inside a scroll box.

## Accessibility

- `h1` "Assistentes conectados" (`<title>` "Assistentes conectados · {APP_NAME}"). Each "Meus" block is a `section` named by "{Assistente}, conectado em {data}"; its companies are a table with `caption` "Empresas de {assistente}, conectado em {data}", or a list on phones. "Da companhia": `caption` "Assistentes conectados à companhia".
- The accessible names put the visible word first: `Revogar tudo` is "Revogar tudo: assistente {assistente}, conectado em {data}"; `Remover` is "Remover {empresa} do assistente {assistente}, conectado em {data}"; the owner's button is "Remover o assistente de {nome} desta empresa".
- "Sem acesso" and its cause are text in the row (the cause is tied to the name by `aria-describedby`); "Nunca usado" is text; relative dates carry the full date in `title` and hidden text. Nothing depends on color.
- Tabs follow the `Tabs` keyboard pattern; the selected tab is in the URL. After a revocation or removal the live region (the toast) announces it; focus is managed as above, never lost to the page body.

## Acceptance criteria covered

AC-1 (the connection shows the member, the date, each company, and what it may do), AC-6 (member's revocation), AC-7 (owner sees and revokes every connection of his company), AC-43 (companies in the connection), AC-45 (scope per company), AC-48 ("sem acesso" and its cause for the member), AC-50 (the owner sees his company's scope and "e outras N empresas" and removes only his company), AC-51 (the member removes one company or the whole connection), US-6.

## Open points

- **Last use.** `last_used_at` is per company row now (ADR 0005 Decision 2 item 8, at most once a minute); the connection's "Último uso" is the latest of its rows.
- **Company names for rows without access.** The member's screen names companies from `GET /companies`, which does not list a company he left or that was removed. Recommendation to backend: return `company_name` in each `companies[]` item (a snapshot is enough for a "sem acesso" row; AC-55 asks for the live name only in previews and answers). Until then the row reads "Empresa que você não acessa mais".
- **Cause for a company that was removed.** The PO fixed three causes (AC-48). `company_removed` has none; proposed "A empresa foi removida". `member` shows "Removida por você" (own removal), also not in AC-48. PO to confirm or change.
- **"Meus" is not filtered by the active company.** `view=own` returns the member's connections whichever company is active (ADR 0005 Decision 5); backend to confirm.
- **Member's name.** The owner's list reads `GET /members` and matches `user_id`; the API gives no `user_name`.
- **Connecting from the app.** Connecting starts in Claude, so there is no "Conectar" button; the empty state tells the steps in one sentence. The address of the MCP server comes in `connector_url` of `GET /assistant-connections` (2026-12-24) and shows under it.
- **Widening a connection.** A connection never changes its scope or companies (AC-32, AC-49): to add a company or go to "Acesso completo", the member connects again in Claude and consents again. No "Ampliar" button. Say if the PO wants a hint "Para incluir outra empresa, conecte de novo no Claude." under the companies.
- **Audit link.** The audit lists filter by connection (`audit/change-records.md`); a row action "Ver o que fez" is not specified here.
