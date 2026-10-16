# Minhas sessões

**Route:** `/perfil/sessoes` · **Layout:** App (or Bare when there is no active company) · **Users:** every logged-in person · **Permission:** none (the person's own sessions)

Rules: `backend/crates/auth/docs/login-and-sessions.md` (Session entity, Session usecases: list, remove, remove_all), `backend/crates/auth/docs/codes-and-security.md` (Security rules). Patterns: `design-system.md` 3.5, 6.1, 6.5, 6.9, 9.

## Purpose

Show where the person is logged in and let them end any of those sessions, or all of them. A session is a browser or a phone that entered with a code; it lasts 30 days and is never extended.

Second page of the "Minha conta" area (see `profile.md`).

## Layout

```
+------------------------------------------------------------------------------+
| Minhas sessões                          [ Sair de todos os dispositivos ]    |
| Perfil | Sessões                                           (SectionNav)      |
|                                                                              |
| Aparelhos e navegadores em que você entrou. Encerre os que você não          |
| reconhece. Cada sessão vale por 30 dias.                                     |
|                                                                              |
| +--------------------------------------------------------------------------+ |
| | Dispositivo                 Endereço de IP   Entrou em        Expira em  | |
| |--------------------------------------------------------------------------| |
| | Chrome em Windows [Este dispositivo]  177.12.0.1  10/10/2026 08:12  09/11/2026 | [Sair] |
| | Safari em iPhone            189.40.2.9      02/10/2026 17:40  01/11/2026 | [Encerrar] |
| +--------------------------------------------------------------------------+ |
+------------------------------------------------------------------------------+
```

Phone (360 px): each session is a list item: the device name with the `info` badge "Este dispositivo", the IP and the two dates below in `text-muted-foreground`, and the action button (`outline`, `sm`, 44 px high) at the end.

## Components

`PageHeader`, `SectionNav`, `DataTable` (small list: `per_page=100`), `Badge` (`info`, icon `MonitorSmartphone` or `Info`), `Button`, `ConfirmDialog` (`simple`), `Alert`, `Skeleton`, `DateTime`.

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Dispositivo | a friendly name from the user agent ("Chrome em Windows", "Safari em iPhone"); when it cannot be read, "Dispositivo desconhecido" with the raw text in a `title`; the badge "Este dispositivo" on the current one | left | `user_agent` |
| Endereço de IP | the IP, or "—" | left, `tabular-nums` | `ip` |
| Entrou em | `DateTime` | right | `created_at` |
| Expira em | `DateTime` | right | `expires_at` |
| (Ações) | "Encerrar" on other sessions; "Sair" on the current one | right | — |

The token and its hash never come to the screen. The order is the API's (newest first).

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the list | loads the sessions | `GET /auth/sessions?per_page=100` (`auth_session_list`): `{ data: [{ id, ip, user_agent, created_at, expires_at, ended_at, current }], meta }`; only sessions not ended and not expired, newest first, so `ended_at` is always `null` here |
| Encerrar (another session) | ends it at once, without a dialog (the person can enter again with a code); the row leaves the list; toast "Sessão encerrada." | `DELETE /auth/sessions/{id}` (`auth_session_remove`) → 200 with the session |
| Sair (the current session) | the same as "Sair" in the user menu: ends it, clears the cache and `active_company_id`, goes to `/entrar`. A 401 or a 404 `not_found` ("the session is no longer active") means it was already over and is handled as done | `DELETE /auth/sessions/current` (`auth_session_remove_current`) → 200; the API clears the cookie |
| Sair de todos os dispositivos | opens a `simple` `ConfirmDialog`: title "Sair de todos os dispositivos?"; text "Você será desconectado aqui e em todos os outros aparelhos. Para entrar de novo, vai precisar de um código novo."; buttons "Cancelar" and "Sair de todos". On success clears the cache and `active_company_id` and goes to `/entrar` | `DELETE /auth/sessions` (`auth_session_remove_all`) → 200 with the list of sessions it ended, the current one included; the API clears the cookie |

## States and texts

| State | What the user sees |
|---|---|
| Loading | 3 skeleton rows under the real title |
| Loaded | as in the layout |
| Only the current session | the single row, plus the hint under the table: "Você só está conectado neste aparelho." |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| Ending one | the row's button "Encerrando…" and disabled |
| 404 `not_found` when ending another session | the session was already over (it expired, or another device ended it): the list is read again and an **info toast** (6.8: nothing failed; what the person wanted already holds) says "Essa sessão já tinha terminado." |
| 429 `too_many_requests` | toast with the API's message ("Muitas tentativas. Aguarde um minuto.") |
| Ending all | the dialog's button "Saindo…" |
| Empty | cannot happen (the current session exists); if the list comes empty the page shows the error state |
| No permission | not applicable |

## Responsive

360 px as above. The "Sair de todos os dispositivos" button goes under the title, full width, as an `outline` button.

## Accessibility

- `h1` "Minhas sessões" (the `<title>` is "Minhas sessões · {APP_NAME}"); the `SectionNav` has `aria-label` "Minha conta".
- Table `caption` "Suas sessões ativas"; the actions column header is the hidden text "Ações".
- **Button names (WCAG 2.5.3, label in name; Q64).** The button of the current session is visibly "Sair" and its accessible name is "Sair": it has no `aria-label` that replaces the word, because "Encerrar a sessão de Chrome em Windows" does not contain "Sair" and a voice-control user who says "clicar em Sair" would reach nothing. The device is already named by the row and by the badge "Este dispositivo", so "Sair" is not ambiguous. The buttons of the other sessions are visibly "Encerrar" and their accessible name is "Encerrar a sessão de {dispositivo}" (the visible word is its first word, so the name contains it). Two other sessions of the same browser and system get the same name; the row's date is not added to the name, because the buttons sit in different rows and the table gives the context.
- The current session is marked by the badge (a word) and also by being the one whose action is "Sair".
- Dates are real text, not images; the user agent's raw text is available through the `title`.

## Acceptance criteria covered

None (no feature spec). Derived: the list shows only sessions not ended and not expired; a session lasts 30 days; ending all sessions ends the current one too.

## Open points

- Q4 is answered by the API (`design-system.md`, 14.1): `current` marks the row of the request, and the four routes above exist. The screen has no open point on them.
- The response has no device name: `user_agent` is the browser's raw text (at most 500 characters, or `null`). Reading it into a friendly name is a small helper in `lib/`; without a library, it only has to recognize the common browsers and systems. `ip` and `user_agent` are personal data the person sees about their own sessions only.
- A confirmed change of e-mail or celular ends every other session (`contact-change.md`), so the list then shows one row.
