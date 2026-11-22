# Sessions and devices (sessões e dispositivos)

## Purpose, users, route

- **Purpose:** the user sees where their account is logged in and ends a session they don't recognize, or all of them.
- **Users:** every logged-in user.
- **Route:** `/conta/sessoes` (assumed, A2), from the user menu "Sessões e dispositivos" and from `/conta`. Account layout.
- **API:** `GET /auth/sessions?page&per_page` (active sessions only; items `id`, `created_at`, `expires_at`, `current`, `ip`, `user_agent`; never the token), `DELETE /auth/sessions/{id}`, `DELETE /auth/sessions/current`, `DELETE /auth/sessions` (all, the current one included; the cookie is cleared).
- The user menu items "Sair" (`DELETE /auth/sessions/current`) and "Sair de todos os dispositivos" (`DELETE /auth/sessions`) keep their design-system 3.4 behavior and use the same dialog as here.

## Layout

```
Sessões e dispositivos                   [Sair de todos os dispositivos]
Onde sua conta está conectada. Cada sessão vale por 30 dias.
+-----------------------------------------------------------------------+
| Dispositivo               Entrou em           Vale até         IP      [..]|
| Chrome no Windows [Este dispositivo]  21/11/2026 08:12  21/12/2026  200.1.2.3  |
| Safari no iPhone          19/11/2026 17:40    19/12/2026  187.4.5.6  [Encerrar]|
+-----------------------------------------------------------------------+
| 1-2 de 2                                                               |
```

- **Columns:** Dispositivo (browser and system read from `user_agent`; unknown becomes "Dispositivo desconhecido"; the first column also holds the badge "Este dispositivo", with an icon and text, shown when `current`), Entrou em (`created_at`, `dd/MM/yyyy HH:mm`), Vale até (`expires_at`, `dd/MM/yyyy`), IP (`ip`, or `–`; it is the user's own personal data), action.
- **Order:** the API's. The current session is pinned on top on the client within the loaded page only if the API does not do it.
- **Row action:** "Encerrar" (`ghost` button, visible, no hover dependence). On the current session the button reads "Sair".
- **`base`:** cards with device, badge, "Entrou em ...", "IP ...", and the button at the bottom of the card.
- **Reading the user agent:** a small parser maps the string to "{Navegador} no {Sistema}"; the raw string is available as `title` and in `sr-only`. Which library is for `frontend-dev` to choose (a new dependency needs its reason).

## Actions

| Action | What it does |
|---|---|
| Encerrar (another session) | `ConfirmDialog` level 1: "Encerrar a sessão em {dispositivo}?" "Esse dispositivo precisa entrar de novo com um código." / "Cancelar", "Encerrar". `DELETE /auth/sessions/{id}`. Toast "Sessão encerrada." and the list refetches. |
| Sair (current session) | `DELETE /auth/sessions/current`, then `/entrar`. The API clears the cookie. No confirmation (as the user menu "Sair"). |
| Sair de todos os dispositivos | `AlertDialog`: "Sair de todos os dispositivos?" "Todas as sessões terminam, inclusive esta. Você precisará entrar de novo com um código." / "Cancelar" (focus), "Sair de todos". `DELETE /auth/sessions`; then `/entrar`. |

## States

| State | Text |
|---|---|
| Loading | table skeleton, 3 rows |
| Empty | not possible (the current session exists); if the API answers 401 the user goes to `/entrar` |
| Error | `ErrorState` "Não foi possível carregar", "Tentar de novo" |
| 404 when ending a session already ended | toast with the API's message and a refetch |
| 429 | toast with the API message |
| Success | toasts above |

Error mapping: 401 goes to `/entrar` (7.2); 403 `forbidden` ("Somente usuários") cannot happen to a logged-in person; anything else, a toast with the API's message.

## Responsive and accessibility

- 360 px: cards; 768 px: table with IP hidden; 1024 px: full table.
- "Este dispositivo" is a text badge, not color. Buttons name the row: `aria-label="Encerrar sessão em Safari no iPhone"`.
- After ending a row, focus moves to the table heading (the row vanished) and the toast announces it.

## Acceptance criteria covered

No feature spec. Follows `crates/auth/CLAUDE.md` (Session usecases): list active sessions, end one, end current (logout), end all. Contact change AC-5 (other sessions end) explains why the list can shrink on its own: the page refetches when the window gets focus.

## Questions

None new. A "last used" time is not in the API; the screen shows only when the session started and when it expires.
