# Uma câmera (Ao vivo, Configuração)

**Routes:** `/cameras/{id}` (the tab "Ao vivo", the default) and `/cameras/{id}/configuracao` (the tab "Configuração", specified in `camera-form.md`) · **Layout:** App · **Users:** the owner (often on the phone), members with `camera:watch` (the grain merchant's office watching the farm) · **Permission to open:** owner, `camera:read`, or `camera:watch` (Assistir includes Ver, Q163); the player needs `camera:watch` · **Slice:** #85 slice 1, decisions taken 2026-11-30; **texts provisional until the user approves them** (`camera-messages.md`)

Rules: `docs/product/features/live-cameras.md` (US-4, US-5; AC-5, AC-7 to AC-12, AC-15, AC-16, AC-53, AC-56; B1, B3, B6, B13, Q6, Q-P2), `backend/crates/monitoring/docs/stream-events.md` (Derived status, `last_rejection`), `docs/media-access.md` (Codecs, the texts), `docs/cameras.md` (Removal). Patterns: `design-system.md` 3.5, 6.5, 6.6, 6.7, 6.9, 8, 9.

## Purpose

Watch one camera live, and understand at once why it is not showing anything: offline, sending the wrong codec, using an old key, or with its microphone on. The player is `LivePlayer` (`live-player.md`); this page holds it, the camera's status, and the notices.

## Layout

Desktop (1280 px):

```
+------------------------------------------------------------------------------+
| Câmeras / Portaria                                                           |
| Portaria                                       [ (wifi) Online ]             |
| Entrada da fazenda · Online desde 06:12                                      |
|  Ao vivo   Configuração                                       (SectionNav)   |
|  ‾‾‾‾‾‾‾                                                                     |
| +--------------------------------------------------------+  Transmissão      |
| |                                                        |  Status           |
| |                                                        |  Online desde     |
| |                  (video 16:9, muted)                   |  30/11/2026 06:12 |
| |                                                        |                   |
| | [Ao vivo]                         [Sem áudio] [⛶]      |  Codec que chega  |
| +--------------------------------------------------------+  H.264            |
|                                                             Áudio            |
| [!] Microfone ligado: o áudio é descartado; desligue o      Microfone ligado |
|     microfone na câmera.                     (Alert warning)                 |
+------------------------------------------------------------------------------+
```

- The player column is `min-w-0 flex-1`, its box `aspect-video`, `max-h-[70dvh]`, `bg-black`, `rounded-lg`; the "Transmissão" column is `w-64` from 1024 px; below 1024 px it moves under the player.
- The notices (`Alert`s) go under the player, at most three, in the order: the refused publish, the microphone, the "no watch permission" note.

Phone (360 px):

```
+----------------------------------+
| ‹ Câmeras                        |
| Portaria                         |
| (wifi) Online · desde 06:12      |
| Entrada da fazenda               |
|  Ao vivo   Configuração          |
| +------------------------------+ |
| |   (video 16:9, full width)   | |
| | [Ao vivo]   [Sem áudio] [⛶]  | |
| +------------------------------+ |
| [!] Microfone ligado: ...        |
|                                  |
| Transmissão                      |
| Status: Online desde 06:12       |
| Codec que chega: H.264           |
| Áudio: Microfone ligado          |
+----------------------------------+
```

- The player spans the full width (`-mx-4` to the screen's edges, no radius), so the image is as large as the phone allows; turning the phone sideways with the player in full screen fills the screen (`live-player.md`, Full screen).
- The breadcrumb is the phone's back link "‹ Câmeras" (3.5).

## The page header

- `PageHeader` with the `Breadcrumb` "Câmeras / {nome}", the title = `name`, the description = `location` (omitted when `null`) followed by the status line of `cameras.md`, and the `CameraStatus` badge beside the title (on a phone, under it).
- `SectionNav` named "Páginas da câmera": "Ao vivo" (`/cameras/{id}`, icon `Video`) and "Configuração" (`/cameras/{id}/configuracao`, icon `Settings`). Both are shown to everyone who opens the page; what each holds depends on the permissions (below and `camera-form.md`). **No "Gravações" tab in slice 1** (Q166, decided 2026-11-30): it arrives with slice 2.

## The tab "Ao vivo"

**With `camera:watch`:** `LivePlayer` for the camera, which starts by itself when the page opens (`live-player.md`).

**Without `camera:watch`** (a member with `camera:read` only): no player and no token request. In the player's box, centered on `bg-muted`: icon `EyeOff`, "Você pode ver o status desta câmera, mas não pode assistir.", and "Peça a um dono da companhia para liberar «Assistir às câmeras ao vivo»." (the label of the permission, 6.10).

**The column "Transmissão"** (`dl` of `LabeledValue`s), for everyone who opens the page:

| Label | Value | Source |
|---|---|---|
| Status | "Online desde {dd/MM/yyyy} às {HH:mm}" · "Offline desde {dd/MM/yyyy} às {HH:mm}" · "Nunca conectou" (`since` `null`) | `status.state`, `status.since` |
| Codec que chega | "H.264" (`H264`), "H.265" (`H265`), any other value as it comes; "—" with the hidden text "nenhum ainda" when `null`. Offline, the codec of the last connection, with "(última conexão)" after it | `status.codec` |
| Áudio | "Microfone ligado" when `audio_detected`; else "Sem áudio" | `audio_detected` |

The camera's IP is never shown (AC-56, Q-P12); the API does not send it.

**The notices** (each an `Alert`, `role="status"`):

| When | Variant, icon | Title | Text |
|---|---|---|---|
| `last_rejection.reason = codec_not_supported` | `warning`, `TriangleAlert` | "Envio recusado em {dd/MM} às {HH:mm}" | "A câmera está enviando {codec}. Configure o fluxo extra em H.264." ({codec} as in the table above; AC-5, B13) |
| `last_rejection.reason = invalid_credential` | `warning`, `KeyRound` | "Envio recusado em {dd/MM} às {HH:mm}" | "A câmera tentou enviar imagens com uma chave errada. Confira se a URL colada na câmera é a mais nova. Se você não tem mais a URL, gere uma nova chave." With the owner or `camera:update`, the `Alert` has the button "Gerar nova chave" (`outline`, `sm`), the dialog of `camera-form.md` |
| `last_rejection` with any other reason | `warning`, `TriangleAlert` | "Envio recusado em {dd/MM} às {HH:mm}" | "A câmera tentou enviar imagens e o envio foi recusado." |
| `audio_detected = true` | `warning`, `Mic` | none | "Microfone ligado: o áudio é descartado; desligue o microfone na câmera." (Q6, AC-53) |

- `last_rejection` is the latest refusal after the latest start (`docs/stream-events.md`), so a notice goes away by itself when the camera connects well again. `camera_removed` never shows here: a removed camera's page is a 404.
- The codec text says H.264 only, whatever `MEDIA_H265_ENABLED` is: H.264 is always accepted, so the instruction is always right, and the screen does not need to know the setting (`docs/media-access.md` has a second variant "em H.264 ou H.265", not used; Q171, decided 2026-11-30).

## Keeping the status fresh

`GET /cameras/{id}` every **10 seconds** while the page is visible, and on window focus, as the grid does (`cameras.md`). The same query feeds the header, the column, the notices, and the player's offline logic (`live-player.md`), so the page makes one status read, never one per region. A change of `status.state` is announced in a polite live region: "A câmera ficou online." / "A câmera ficou offline." (once per change, not on the first read).

## Removing a camera (AC-16)

From the tab "Configuração" ("Remover câmera") and the grid's "Mais ações". `RemoveCameraDialog`, a `simple` `ConfirmDialog` (6.5):

- Title: "Remover a câmera {nome}?"
- Body: "Ela sai da lista e para de enviar imagens na hora. A URL colada nela deixa de funcionar. Esta ação não pode ser desfeita."
- Buttons: "Cancelar" and "Remover" (`destructive`); pending "Removendo…".
- Call: `DELETE /cameras/{id}` (`monitoring_camera_remove`) → 200 `{ data }` with `deleted_at`.
- **Success:** toast "Câmera removida.", the list is invalidated, the camera's queries are removed from the cache; from the camera's page, go to `/cameras`.
- **Errors (the dialog stays open):** 404 `not_found` (already removed): the dialog closes, info toast "Essa câmera já tinha sido removida.", go to `/cameras` (6.8 info toast); 409 `conflict`: `Alert` destructive inside the dialog with the API's message and "Atualizar"; 403: toast.
- Nothing is said about recordings in slice 1 (there are none yet; B15 keeps them until their retention in slice 2, and the text is revisited then).

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | loads the camera; every 10 s again | `GET /cameras/{id}` (`monitoring_camera_get`) → 200 `{ data: CameraData }` |
| Watch | `LivePlayer` | `POST /cameras/{id}/viewer-tokens` `{ "action": "read" }` (`monitoring_camera_issue_viewer_token`), then the media server (`live-player.md`) |
| Gerar nova chave (in the notice, or the tab "Configuração") | `camera-form.md` | `POST /cameras/{id}/rotate-key` |
| Remover câmera | above | `DELETE /cameras/{id}` |

## States and texts

| State | What the user sees |
|---|---|
| Loading | the real breadcrumb "Câmeras"; skeletons of the title, the badge, the `SectionNav`, the 16:9 box (`Skeleton` `aspect-video`), and three `LabeledValue`s |
| **404 `not_found` on the first read** | the page reads `GET /cameras?per_page=1` once to tell the two cases apart: that read answers 200 → **Not found** (6.7): icon `SearchX`, "Registro não encontrado", "Ele pode ter sido removido. Volte para a lista e tente de novo.", button "Voltar para câmeras"; that read answers 404 too → `CamerasUnavailableState` (`cameras.md`) |
| 404 on a later read (removed while open) | the player stops (`live-player.md`), the page turns into the Not found state above, with a polite announcement "Esta câmera foi removida." |
| 403 `forbidden` | `ForbiddenState` |
| Error loading | `Alert` destructive with the API's message and "Tentar de novo" in place of the page's content; the header keeps the breadcrumb |
| Background read failing | the last data stays; the column's Status gains the line "Atualizado às {HH:mm}" and, after 3 failures in a row, the `Alert` warning "Não foi possível atualizar o status. Tentando de novo…" above the notices; the player is not stopped by it (the video does not depend on the API once connected) |
| Kind not served | `NotAvailableState` without calling the API |

## Responsive

- 360 px: the layout above; the player full width at 16:9; the column under the notices; the `SectionNav` items share the width at 44 px; the notice's "Gerar nova chave" full width at 44 px.
- 768 px: the player at the content's width, the column under it in two columns of `LabeledValue`s.
- 1024 px and up: the column beside the player.

## Accessibility

- One `h1` (the camera's name); "Transmissão" is an `h2` (visually `text-sm font-medium`); the player region is named in `live-player.md`.
- The status change announcement is polite and said once; the background reads say nothing.
- The notices are `role="status"` (they are present on load, not the result of an action); none is conveyed by color or icon alone.
- The not-found state after a removal moves the focus to its heading (`focus-page-heading`).

## Acceptance criteria covered

US-4, US-5, AC-5 (which codec arrives; the codec refusal text on the detail), AC-7, AC-8 (status, "Offline há"), AC-9 and AC-10 (through `LivePlayer`), AC-12 (another company's camera is a 404: Not found), AC-15 and AC-53 (no audio; the microphone notice), AC-16 (removal), AC-56 (no IP), B1 (by permission), B13.

## Open points

- Q166 and Q171: decided 2026-11-30 as designed.
- A camera that is online with a stale `last_rejection` of `invalid_credential` (someone with an old URL trying while the real camera streams) keeps the notice until the next start; the text fits both readings ("a câmera tentou…"), so it is kept as is.
