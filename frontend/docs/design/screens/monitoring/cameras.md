# Câmeras (the grid)

**Route:** `/cameras` · **Layout:** App · **Users:** the owner of a farm or a cerealista (registers the cameras, watches them, often on the phone), the members given camera permissions (watch from the office) · **Permission to open:** owner, `camera:read`, or `camera:watch` (Assistir includes Ver, Q163); the actions need `camera:create`, `camera:update`, `camera:delete`, `camera:watch` · **Company kinds:** `farm` and `grain_merchant` · **Slice:** #85 slice 1 (S1-F), decisions Q161 to Q172 taken 2026-11-30; **texts provisional until the user approves them** (`camera-messages.md`)

Rules: `docs/product/features/live-cameras.md` (US-1 to US-5; AC-1, AC-7, AC-8, AC-12, AC-13, AC-16, AC-56), `backend/crates/monitoring/CLAUDE.md`, `backend/crates/monitoring/docs/cameras.md`, `docs/stream-events.md`, `docs/media-access.md`; the contract is `backend/openapi.json` (tag `monitoring`); ADR 0033. Patterns: `design-system.md` 6.1, 6.5, 6.6, 6.7, 6.9, 8, 9.

The feature has these documents:

| Document | What it covers |
|---|---|
| `cameras.md` (this one) | the grid, the status of a camera in words, the feature gate and the "not configured" state |
| `camera.md` | a camera's page: the tab "Ao vivo" (the player and the details of the stream) and the tab "Configuração"; removing a camera |
| `camera-form.md` | registering and editing; the dialog with the URL shown once (`PublishUrlDialog`); generating a new key |
| `live-player.md` | `LivePlayer`: the viewer token, WebRTC (WHEP) then HLS, the 15-minute session, every state of the player |
| `camera-messages.md` | every error code and where it goes, the texts waiting for the user's OK, the open questions |

## Purpose

See every camera of the active company at a glance, Online or Offline, and open one to watch it live. The grid does **not** play video: each tile is the camera's name, place, and status, so opening the page costs no video and no audit record. Watching starts only on the camera's page (`camera.md`).

A person who watches another company's camera (the grain merchant's office watching the farm) does it as a member of that company, switching the active company (B3). Nothing here mixes companies.

## The feature gate (who sees the entry)

The cameras are behind the flag `FEATURE_CAMERAS` (off in production until the user approves the feature, decision of 2026-11-27 (3)) and, with the flag on, behind the `MEDIA_*` settings (`backend/app/CLAUDE.md`).

1. **Flag off.** `GET /permissions` lists no `camera:*` code. The sidebar row "Câmeras" is drawn only when the catalog lists `camera:read` (navigation 4, the gate `catalog`), so nobody, owners included, sees the entry; `/cameras` by address shows the unknown-route page (6.7, "Página não encontrada") without calling `/cameras`, and the permissions matrix has no "Câmeras" row (6.10 draws only listed codes).
2. **Flag on, `MEDIA_*` not set (QA [Security] INFO-1).** The catalog lists the camera permissions, but no camera route is mounted: `GET /cameras` answers 404 `not_found` for a company whose kind the module serves. The page shows **the "not configured" state** below, never "Registro não encontrado" and never the empty grid. The entry stays in the sidebar, and the camera permissions stay visible and grantable in the matrix with the badge "Ainda não ligadas" (6.10; Q164, decided 2026-11-30: the catalog is not coupled to the media server's configuration, and granting early is harmless because every camera screen shows this state).
3. **Both on.** The grid as below.

**"Not configured" state** (`CamerasUnavailableState`, local to `features/monitoring`, the look of 6.7): icon `VideoOff`, title "As câmeras ainda não estão ligadas", text "O servidor de vídeo deste sistema ainda não foi configurado. Avise quem cuida do sistema.", button "Voltar ao início". The same state is shown by every camera route on a 404 that means "not configured" (`camera.md`, `camera-form.md` say how each tells it apart).

## Layout

Desktop (1280 px):

```
+--------------------------------------------------------------------------------------+
| Câmeras  3                                                     [ + Cadastrar câmera ] |
| O status de cada câmera atualiza sozinho.                                            |
|                                                                                      |
| +-------------------------+ +-------------------------+ +-------------------------+  |
| | Portaria                | | Silo 2                  | | Pátio de caminhões      |  |
| | Entrada da fazenda      | | Ao lado do secador      | | —                       |  |
| |                         | |                         | |                         |  |
| | (wifi) Online           | | (wifi-off) Offline      | | (wifi-off) Offline      |  |
| | Online desde 06:12      | | Offline há 25 min       | | Ainda não conectou.     |  |
| |                         | |                         | |                         |  |
| | ! Microfone ligado      | | ! Envio recusado: H.265 | |                         |  |
| |                         | |                         | |                         |  |
| | [ (play) Assistir ] [⋯] | | [ (play) Assistir ] [⋯] | | [ (play) Assistir ] [⋯] |  |
| +-------------------------+ +-------------------------+ +-------------------------+  |
+--------------------------------------------------------------------------------------+
```

Phone (360 px): one tile per row, full width; the primary button under the title, full width (`h-11`).

```
+----------------------------------+
| Câmeras  3                       |
| O status de cada câmera atualiza |
| sozinho.                         |
| [ + Cadastrar câmera           ] |
|                                  |
| +------------------------------+ |
| | Portaria                [⋯]  | |
| | Entrada da fazenda           | |
| | (wifi) Online                | |
| | Online desde 06:12           | |
| | ! Microfone ligado           | |
| | [ (play) Assistir          ] | |
| +------------------------------+ |
| +------------------------------+ |
| | Silo 2                  [⋯]  | |
| ...                              |
+----------------------------------+
```

- The grid is a `ul` of tiles: `grid gap-4`, 1 column below 640 px, 2 from 640 px, 3 from 1024 px, 4 from 1536 px. A tile is one bordered block (`rounded-lg border p-4`), never a `Card` inside a `Card`; its height follows its content and the tiles of a row align at the top.
- **Order:** the API's (`created_at DESC, id DESC`). Offline cameras are not moved to the top (Q169, decided 2026-11-30).
- **Small list:** `per_page=100`, the page size of a company's cameras (the disk sizes about two cameras in slice 2, the spec's Disk sizing). With `meta.total` above 100 the pagination footer of 6.1 shows under the grid (`page` in the URL with nuqs).

## The tile

Top to bottom:

1. **Name**, `text-base font-semibold`, a link to `/cameras/{id}` (`camera.md`), up to 2 lines then truncated with the full name in `title`. On a phone the "Mais ações" button sits at the top right of the tile.
2. **Location** (`location`), `text-sm text-muted-foreground`, one line truncated; "—" with the hidden text "local não informado" when `null`.
3. **Status:** `StatusBadge` (6.9, Cameras) and, under it, the status line (`text-sm`, `tabular-nums`), in the words of "The status in words" below.
4. **Notices**, at most two, each a line with a 16 px icon and text in `text-sm` (`warning` color for the icon, `foreground` text), in this order: the last refused publish (`last_rejection`, short form) and the microphone (`audio_detected`). The full texts are on the camera's page; here the short forms:
   - `last_rejection.reason = codec_not_supported`: `TriangleAlert` "Envio recusado: {codec}" ("Envio recusado: H.265");
   - `last_rejection.reason = invalid_credential`: `KeyRound` "Envio recusado: chave errada";
   - any other reason: `TriangleAlert` "Envio recusado";
   - `audio_detected = true`: `Mic` "Microfone ligado".
5. **Actions** (a row at the bottom):
   - "Assistir" (`outline`, icon `Play`, `flex-1`, `h-11` on phones, `h-9` from 768 px): only with `camera:watch`; goes to `/cameras/{id}`. Offered for an offline camera too: the player says it is offline (AC-8). Its accessible name is "Assistir {nome}".
   - "Mais ações" (`ghost` icon button `EllipsisVertical`, 44 × 44 on phones; accessible name "Mais ações da câmera {nome}"), drawn only when at least one item is visible:

     | Item | Visible when | What it does |
     |---|---|---|
     | Configuração (or "Ver configuração" without `camera:update`) | always | goes to `/cameras/{id}/configuracao` |
     | Gerar nova chave | owner or `camera:update` | the confirmation of `camera-form.md` (Generating a new key), then `PublishUrlDialog` |
     | Remover câmera | owner or `camera:delete` | the confirmation of `camera.md` (Removing a camera) |

A member with `camera:read` but not `camera:watch` sees the tiles without "Assistir"; a member with `camera:watch` sees the grid, since Assistir includes Ver (Q163) (section 8: hide what the member can never do).

## The status in words

The status is derived by the API (`status { state, since, codec }`), never computed by the screen beyond the elapsed time.

| `status.state` | `status.since` | Badge | Status line |
|---|---|---|---|
| `online` | a time | **Online** (`success`, `Wifi`) | "Online desde {HH:mm}" when `since` is today (Brasília), else "Online desde {dd/MM} às {HH:mm}" |
| `offline` | a time | **Offline** (`destructive`, `WifiOff`) | "Offline há {duração}" (AC-8) |
| `offline` | `null` (never connected) | **Offline** (`destructive`, `WifiOff`) | "Ainda não conectou." |
| anything else (a value the screen does not know) | | **Status desconhecido** (`outline` neutral, `CircleHelp`) | none |

**{duração}** (the elapsed time from `since` to now, rounded down; shared helper `formatElapsed` in `lib/`, beside the other formatters):

| Elapsed | Text |
|---|---|
| under 1 minute | "menos de 1 min" |
| 1 to 59 minutes | "{m} min" ("25 min") |
| 1 hour to under 24 hours | "{h} h" or "{h} h {m} min" ("2 h", "2 h 5 min") |
| 24 hours or more | "1 dia" / "{d} dias" |

- The elapsed time is re-rendered every 30 seconds (not every second, accessibility 10), from the device's clock against `since`; a negative difference (the device's clock behind the server's) shows "menos de 1 min".
- The camera's page also shows the exact time ("desde 29/11/2026 às 22:10", `camera.md`), so the relative text never stands alone where the time matters.

## Keeping the status fresh (AC-7, AC-8)

- `GET /cameras` is read again every **10 seconds** while the page is visible (TanStack Query `refetchInterval: 10_000`, `refetchIntervalInBackground: false`), and on window focus. AC-7 and AC-8 promise Online within 10 s and Offline within 30 s; a 10-second read keeps the screen within those.
- A read again never shows a skeleton nor dims the grid (6.6 "Loading, again" does not apply to this background read): the tiles update in place. A failed background read keeps the last tiles and shows, above the grid, an `Alert` `warning` "Não foi possível atualizar o status. Tentando de novo…" that goes away on the next good read; after 3 failed reads in a row it becomes the error state's `Alert` (destructive) with "Tentar de novo", the tiles still shown under it with their last status and the line "Atualizado às {HH:mm}" under the page description.
- No live region announces status changes on the grid (several cameras changing would be noise); the camera's page announces its own (`camera.md`).

## Components

`PageHeader`, `StatusBadge`, `Button`, `DropdownMenu`, `Alert`, `Empty`, `Skeleton`, `ConfirmDialog` (`simple`), `ForbiddenState`, `NotAvailableState`, `RequirePermission`, `useCan`; local to `features/monitoring`: `CameraTile`, `CameraStatus` (the badge and the line, shared by the grid and the camera's page), `CamerasUnavailableState`, `PublishUrlDialog` and `RotateKeyDialog` (`camera-form.md`), `RemoveCameraDialog` (`camera.md`).

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | loads the cameras; reads again every 10 s | `GET /cameras?page={page}&per_page=100` (`monitoring_camera_list`) → 200 `{ data: [CameraData], meta }`; never a secret nor an IP (AC-6, AC-56) |
| Cadastrar câmera (owner or `camera:create`) | goes to `/cameras/nova` (`camera-form.md`) | none |
| Assistir (`camera:watch`) | goes to `/cameras/{id}` | none here; the page asks the viewer token (`live-player.md`) |
| Gerar nova chave, Remover câmera | as the row of the table above | `camera-form.md`, `camera.md` |

## States and texts

| State | What the user sees |
|---|---|
| Loading (first) | the real title; 3 skeleton tiles (the shape of a tile: two text lines, a badge, a button) on desktop, 2 on a phone |
| Empty (the company has no camera) | `Empty` with icon `Cctv`, title "Nenhuma câmera cadastrada", text "Cadastre uma câmera para ver a imagem dela ao vivo aqui. O sistema mostra a URL para colar no painel da câmera.", button "Cadastrar câmera" (only with `camera:create`); without it the text is "Nenhuma câmera foi cadastrada nesta companhia ainda." |
| Error loading | `Alert` destructive with the API's message (or the network text, 9) and "Tentar de novo" |
| Background read failing | above (Keeping the status fresh) |
| Not configured (404 `not_found` on a kind the module serves) | `CamerasUnavailableState` (above) |
| Company kind not served (any kind other than `farm` and `grain_merchant`) | `NotAvailableState` (6.7), without calling the API |
| No permission (403 `forbidden`) | `ForbiddenState` |
| 400 `company_required` | the company picker (9) |
| Success (after an action of the menu) | the toasts of `camera-form.md` and `camera.md` |

## Responsive

- 360 px: one column of tiles; the page's primary button under the description, full width at 44 px; "Assistir" full width at 44 px; "Mais ações" 44 × 44 at the tile's top right; nothing is hover-only.
- 768 px and up: 2 to 4 tiles per row as above; the primary button in the `PageHeader`.
- The text sizes follow 2.2; the status line is `text-sm` on desktop and `text-base` on phones (read outdoors).

## Accessibility

- The grid is a `ul` with `aria-label` "Câmeras da companhia"; each tile is an `li` whose name is an `h2` (`text-base`) containing the link, so a screen-reader user can jump between cameras by heading.
- The badge and the status line are one text for a screen reader: "Online, desde 06:12" / "Offline há 25 minutos" (the hidden text spells "minutos", "horas", "dias" in full instead of "min", "h"). Color is never the only signal: each badge has its icon and word (6.9).
- The notices are text, not icons alone; their icons are `aria-hidden`.
- "Assistir" and "Mais ações" carry the camera's name in their accessible names (above), so a list of buttons read out of context still says which camera.
- The 10-second reads never move the focus nor re-create the tiles (stable `key` by `id`), so a keyboard user's position is kept.

## Acceptance criteria covered

US-4 (the grid with Online / Offline), AC-7 and AC-8 on the grid (within 10 s and 30 s, "Offline há {X} min"), AC-12 (only the active company's cameras; another company's is a 404), AC-13 (both kinds), AC-16 (a removed camera leaves the grid), AC-56 (no IP shown), AC-6 (no secret on the grid), B1 (actions by permission), B3 (another company's camera only by switching the company).

## Open points

- The "not configured" case is told apart only by a 404 on a served kind (Q164 kept it so, decided 2026-11-30).
- No thumbnails or snapshots: there is no snapshot route in slice 1, and a still from the video would need one (and is personal data, AC-50's future kind).
