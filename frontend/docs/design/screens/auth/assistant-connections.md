# Assistentes conectados

**Route:** `/assistentes` · **Layout:** App · **Users:** every member (own connections); the owner also sees the company's · **Permission to open:** any member of the company; no permission in the matrix (a member always manages his own connections; the owner manages all)

Rules: `docs/adr/0001-mcp-server.md` (Decision 2: revocation; storage `auth.assistant_connections`), `docs/adr/0004-mcp-full-access.md` (Decision 2: scopes), `backend/docs/authorization.md`. Feature: `docs/product/features/mcp-assistant.md` (AC-1, AC-6, AC-7, US-6). Patterns: `design-system.md` 6.1, 6.5, 6.6, 6.8, 8, 9; `patterns-phone-first.md`.

## Purpose

Show which assistants are connected to the **active company**, when each was last used, and let the member revoke his own, or the owner revoke any. The place to see that nothing is connected, and to cut access at once.

Sidebar: group **Companhia**, entry "Assistentes conectados", icon `Bot`, every member (add the row to `system/navigation.md` when the screen is built).

## Layout

Owner, desktop:

```
+------------------------------------------------------------------------------+
| Assistentes conectados                                                       |
| Assistentes de IA que trabalham nesta companhia com o acesso de um membro.   |
|                                                                              |
| [ Meus ] [ Da companhia ]                                         (Tabs)    |
| +--------------------------------------------------------------------------+ |
| | Assistente  Membro      Pode            Conectado em  Último uso         | |
| |--------------------------------------------------------------------------| |
| | Claude      Ana Souza   Somente consultar 10/10/2026  Hoje, 08:12 [Revogar]|
| | Claude      Beto Lima   Somente consultar 02/10/2026  Nunca usado  [Revogar]|
| +--------------------------------------------------------------------------+ |
+------------------------------------------------------------------------------+
```

A member without the owner role has no tabs and no "Membro" column: the list is his own. Phone (360 px): each connection is a list item: "Claude" and the scope badge ("Somente consultar", "Consultar e cadastrar parceiros e contas" or "Acesso completo") on the first line, "Ana Souza" (owner view), "Conectado em 10/10/2026" and "Último uso: hoje, 08:12" below in `text-muted-foreground`, and `Revogar` (`outline`, `sm`, 44 px) at the end of the item.

When the assistant is off for the company, the page shows an `Alert` `info` above the list: "O assistente está desativado nesta companhia. Nenhuma conexão funciona." with, for the owner, a link "Ativar em Dados da companhia".

## Components

`PageHeader`, `Tabs` (two views of one page, URL parameter `ver=meus|companhia`, owner only; default `meus`), `DataTable` (small list, `per_page=100`), `Badge` (`outline`), `Button`, `ConfirmDialog` (`simple`), `Empty`, `Alert`, `Skeleton`, `DateTime`, `RelativeTime` if it exists; otherwise `DateTime` with the date and time.

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Assistente | the client's name ("Claude") | left | `client_name` |
| Membro | the member's name; owner's "Da companhia" view only; the member's own row says "Você" | left | `user_name` (or the name from `GET /members`; see Open points) |
| Pode | `Badge` `outline` with the scope's label, the same as on the consent: `read` → "Somente consultar"; `partners_titles` → "Consultar e cadastrar parceiros e contas" (**retired**: no new connection gets it, but the existing ones keep it and are shown with this label, PROVISÓRIA, decisions 2026-10-27); `full` → "Acesso completo"; an unknown value shows as it comes. The badge of "Acesso completo" is `Badge` `outline` like the others, with no warning color: the word is the information | left | `scope` |
| Conectado em | `DateTime` (date) | right | `created_at` |
| Último uso | "Hoje, 08:12", "Ontem, 17:40", or the date and time; "Nunca usado" in `text-muted-foreground` when there is none | right | `last_used_at` |
| (Ações) | `Revogar` | right | — |

Order: last used first, never-used last. Revoked connections are not listed (like integration keys).

## Actions

| Action | What it does | Call |
|---|---|---|
| Open | loads the connections of the active company; the owner's "Da companhia" tab asks for all, the other view for his own | `GET /assistant-connections?view=own\|company&per_page=100` (`auth_assistant_connection_list`) → `{ data: [{ id, client_name, user_id, scope, created_at, last_used_at, revoked_at }], meta }` (no `user_name` in `openapi.json`: the owner's list matches `user_id` with `GET /members`) |
| Revogar | `ConfirmDialog` `simple`, then the revocation; the row leaves the list; toast "Assistente revogado." | `DELETE /assistant-connections/{id}` |

**Revogar confirmation (`simple`):** title "Revogar o assistente de {nome}?" (own connection: "Revogar o assistente?"); text "O {assistente} perde o acesso à {companhia} na hora. Para voltar, é preciso conectar de novo no Claude." Buttons "Cancelar" and "Revogar" (`destructive`). Focus starts on `Cancelar`. On the owner's view of another member's connection the text adds "O assistente de {nome} para de funcionar."

## States and texts

| State | What the person sees |
|---|---|
| Loading | 3 skeleton rows under the real title |
| Empty (own view) | `Empty` icon `Bot`, title "Nenhum assistente conectado", text "Para conectar, abra o Claude, adicione o Marco e escolha esta companhia." (the how-to-connect link or address is a question below); no button in the app, because the connection starts in Claude |
| Empty (company view) | "Nenhum membro conectou um assistente nesta companhia." |
| Assistant off for the company | the `Alert` of the layout; the list below still shows what exists (they are already revoked by the owner's disabling, so it is empty); `Empty` text becomes "Nenhum assistente conectado." |
| Error | `Alert` `destructive` with the API's message and "Tentar de novo" |
| Revoking | the dialog's button "Revogando…" and both buttons disabled |
| Success | toast "Assistente revogado." and the row leaves; focus moves to the next row's `Revogar`, or to the list heading when it was the last one |
| 404 `not_found` on Revogar | the connection was already gone (revoked elsewhere, or the member left): list read again and an **info toast** "Esse assistente já tinha sido revogado." |
| 403 `forbidden` | the dialog stays open with the API's message |
| 429 `too_many_requests` | toast with the API's message |
| No permission | not applicable (every member opens it) |

## Responsive

360 px as above; the `Tabs` list fills the width, two equal tabs at 44 px.

## Accessibility

- `h1` "Assistentes conectados" (`<title>` "Assistentes conectados · {APP_NAME}"); table `caption` "Assistentes conectados à companhia" (own view: "Seus assistentes conectados").
- The `Revogar` accessible name is "Revogar o assistente de {nome}" (own: "Revogar o assistente {assistente}, conectado em {data}"): the visible word comes first, so voice control works, and two rows of the same assistant differ by name or date.
- "Nunca usado" is text; relative dates ("Hoje, 08:12") carry the full date in `title` and in hidden text for screen readers.
- The "Pode" column is a `Badge` with text; nothing depends on color. Tabs follow the `Tabs` keyboard pattern (arrows), and the selected tab is in the URL.
- After a revocation the live region (the toast) announces "Assistente revogado."; focus is managed as above, never lost to the page body.

## Acceptance criteria covered

AC-1 (the connection shows the member, the date, the company, and what it may do), AC-6 (member's revocation), AC-7 (owner sees and revokes every connection), US-6.

## Open points

- **Last use.** The ADR's `auth.assistant_connections` keeps "last refresh", not the last call. For "Último uso" the backend needs `last_used_at`: recommendation, update it on each authenticated call (at most once a minute per connection) and show it. Without it the column would show the last token refresh (up to 1 hour late); say so in the column if that is the choice.
- **Member's name.** `user_name` on the connection avoids another call to `party`; if the API will not embed it, the owner's list reads `GET /members` and matches `user_id` (members the owner can read).
- **Other companies.** The page lists only the active company's connections; a member connected in two companies switches the company to see the other. Recommendation: keep it (a connection is per company); add a row to the company switcher later if it hurts.
- **Connecting from the app.** Connecting starts in Claude, so there is no "Conectar" button. Recommendation: the empty state tells the steps in one sentence; the address of the MCP server (`MCP_PUBLIC_URL`) shows in a `font-mono` line with a copy button once S10 gives it; until then the line is omitted.
- **Widening a connection.** A connection never changes its scope (AC-32): to go from "Somente consultar" or "Consultar e cadastrar parceiros e contas" to "Acesso completo", the member connects again in Claude and consents again. The page has no "Ampliar" button; the `Revogar` dialog does not mention it. For `partners_titles` connections, a `text-muted-foreground` line under the badge is **not** added (no new element); say if the PO wants a hint "Para dar acesso completo, conecte de novo no Claude."
- **Audit link.** Each connection could link to the audit lists filtered by it (`assistant_connection_id`, see `audit/change-records.md`). It is not specified here: the owner reaches it through the filter "Assistente" on the audit screens (AC-40: "o dono encontra, por conexão, o que o assistente fez"). Say if a row action "Ver o que fez" is wanted.
