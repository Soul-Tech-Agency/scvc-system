# The live player (`LivePlayer`)

**Where:** the tab "Ao vivo" of a camera's page (`camera.md`), only with `camera:watch` · **Component:** `LivePlayer`, local to `features/monitoring` · **Slice:** #85 slice 1, decisions taken 2026-11-30; **texts provisional until the user approves them** (`camera-messages.md`)

Rules: `docs/product/features/live-cameras.md` (US-4, US-5; AC-8 to AC-12, AC-15; A3, A7, A10, Q2, Q3, Q6), `backend/crates/monitoring/docs/media-access.md` (Viewer token and the live session, Codecs), ADR 0033 D2 (WebRTC, the 5-second fallback, Caddy routes), D5 (the token, `expireAt`), D7 (no audio). Patterns: `design-system.md` 6.6, 6.8, 9, 10.

## Purpose

Play the camera live, muted, with under 2 s of delay (AC-9), and never leave the person in front of an endless spinner (US-5): every wait has a word, every failure says what to do, and a camera that comes back comes back by itself.

## How the video arrives (A7, AC-10)

1. The browser asks the API for a **viewer token**: `POST /cameras/{id}/viewer-tokens` `{ "action": "read" }` (`monitoring_camera_issue_viewer_token`) → 200 `{ data: { token, expires_at, session_seconds, whep_url, hls_url, status } }`, `no-store`. The API checks the session, the active company, and `camera:watch`, and records the view's start before answering (AC-11, Q3). The token is valid **60 s**: it is only needed to open the connection.
2. If `data.status.state` is `offline`, the player goes to **Offline** without contacting the media server (AC-8; `docs/media-access.md`: a token is issued for an offline camera too).
3. Otherwise, **WebRTC (WHEP)** first: an `RTCPeerConnection` (native, no library; A3) with one `recvonly` video transceiver and **no audio transceiver**; `POST {whep_url}` with the SDP offer (`Content-Type: application/sdp`, `Authorization: Bearer {token}`) → 201 with the SDP answer and a `Location` (the session's URL).
4. **Fallback to HLS** (AC-9; ADR D2, CR-15) when the WHEP request fails, or ICE is not `connected` **5 s** after the answer: close the peer connection (and `DELETE` its session URL), then play `hls_url` with `hls.js`, sending the token as `Authorization: Bearer` in `xhrSetup`; on Safari without MSE, the native player with `?vt={token}` appended to `hls_url` (ADR D8.4). The HLS playlist and segments carry the media server's own session, so segment fetches never reach the API (A10).
5. **The session lasts 15 minutes** (`session_seconds`, Q2): the media server ends it at `expireAt`. The player renews it before then (Renewal, below).
6. Leaving the page, changing the active company, or signing out stops the video: the peer connection is closed and its session URL deleted (`DELETE {Location}` with the token's header, best effort), or `hls.js` is destroyed.

**Each viewer token is an audit record** (one request record per token; AC-11, B5). So the player asks a token only to connect or reconnect, **never to poll**: whether an offline camera came back is read from `GET /cameras/{id}`, which the page already reads every 10 s (`camera.md`).

**Configuration.** The media origin is `NEXT_PUBLIC_MEDIA_URL` (ADR D15: a build argument; it is public and holds no secret). The CSP adds it to `connect-src` (WHEP, `hls.js`) and `media-src` (Safari's native HLS), plus `blob:` in `media-src` for `hls.js`. If `whep_url` or `hls_url` is not on that origin, or the variable is empty, the player does not try to connect and shows the error "Servidor de vídeo não configurado" (below). This is the frontend's side of QA [Security] INFO-1. (`frontend/CLAUDE.md` says `NEXT_PUBLIC_API_URL` is the only public variable; adding the second one is S1-F's change, ADR D15 and D16.)

## Layout

```
+------------------------------------------------------------+
| [● Ao vivo]                                                 |   top left: the state badge
|                                                            |
|                                                            |
|                      (video, object-contain)               |
|                                                            |
|                                                            |
|                                   [🔇 Sem áudio]  [ ⛶ ]    |   bottom right: controls
+------------------------------------------------------------+
```

- A `figure`-like container (`relative aspect-video bg-black overflow-hidden`), the `video` element `muted`, `playsinline`, `autoplay`, `object-contain`, **without** the `controls` attribute (the browser's controls would offer a volume and a timeline, neither of which exists here).
- **The state badge** (top left, 8 px from the edges, on a scrim `bg-black/60` so it reads on any image): "Ao vivo" (`success`, `Radio`) over WebRTC; "Ao vivo · modo compatível" (`info`, `Radio`) over HLS, with the line "A imagem pode chegar alguns segundos atrasada." under the player (outside the video, `text-sm text-muted-foreground`). No pulsing dot under `prefers-reduced-motion`; otherwise a slow 2-second opacity pulse on the icon only.
- **Controls** (bottom right, on the same scrim, always visible: no hover-only control, 6.22 rule 8):
  - "Sem áudio": a static label (not a button) with `VolumeX`: the video has no sound and there is no unmute (AC-15, Q6). Its text says why the person hears nothing.
  - "Tela cheia" / "Sair da tela cheia": `ghost` icon button `Maximize2` / `Minimize2`, 44 × 44 on touch screens, 36 × 36 otherwise.
- **Overlays** (centered over the box, for every state other than Live): an icon (32 px), a title (`text-base font-semibold`, white), a text (`text-sm`, white at 80%), and at most one button (`secondary`, the shared height). Below 640 px the overlay stays above the controls, and the box grows when the text needs more than 16:9.

## States

```mermaid
stateDiagram-v2
    [*] --> Pedindo: open the tab
    Pedindo --> Offline: token, status offline
    Pedindo --> Conectando: token, status online
    Pedindo --> Erro: 403, 500, network
    Conectando --> AoVivo: WHEP connected
    Conectando --> AoVivoHLS: WHEP failed or ICE not connected 5 s after the answer
    Conectando --> Erro: WHEP and HLS failed
    AoVivo --> Renovando: 60 s before the session ends
    AoVivoHLS --> Renovando: 60 s before the session ends
    Renovando --> AoVivo: new connection playing
    Renovando --> SessaoEncerrada: renewal failed
    AoVivo --> Caiu: video stopped, camera still online
    AoVivoHLS --> Caiu: video stopped, camera still online
    AoVivo --> Offline: status read says offline
    AoVivoHLS --> Offline: status read says offline
    Caiu --> Pedindo: retry 2 s, 5 s, 15 s
    Caiu --> Erro: 3 retries failed
    Offline --> Pedindo: status read says online
    AoVivo --> Pausado: tab hidden for 60 s
    Pausado --> Pedindo: tab visible again
    SessaoEncerrada --> Pedindo: Reconectar
    Erro --> Pedindo: Reconectar
```

| State | When | Overlay: icon · title · text · button | Announced (polite live region, unless marked) |
|---|---|---|---|
| **Pedindo / Conectando** | asking the token; WHEP or HLS opening | `Spinner` · "Conectando à câmera…" · none · none | "Conectando à câmera." |
| **Tentando o modo compatível** | the 5-second WHEP timeout passed, HLS starting | `Spinner` · "Conectando à câmera…" · "A conexão direta não abriu. Tentando um modo compatível." · none | none (the next state says it) |
| **Ao vivo** | first frame over WebRTC | none; the badge "Ao vivo" | "Vídeo ao vivo." |
| **Ao vivo · modo compatível** | first frame over HLS | none; the badge and the delay line | "Vídeo ao vivo, em modo compatível, com alguns segundos de atraso." |
| **Renovando** | 60 s before `session_seconds` from the session's start | none: the current image keeps playing while a new token and connection open; the new one replaces it at its first frame | none |
| **Caiu** (interrupted) | the peer connection goes `disconnected` or `failed`, or `hls.js` reports a fatal network error, while the latest status read still says online | `Spinner` over the last frame (dimmed to 40%) · "A conexão caiu. Reconectando…" · none · none. Retries at 2 s, 5 s, and 15 s, each with a new token | "A conexão caiu. Reconectando." (once) |
| **Offline** (AC-8, US-5) | the token's `status` or the page's status read says offline | `WifiOff` · "Câmera offline" · "Câmera offline. A imagem volta sozinha quando a câmera reconectar." and, under it, "Offline há {duração}" (`cameras.md`), or "Ainda não conectou." when `since` is `null` · none | "A câmera está offline." |
| Offline → back | the page's status read says online | goes to Pedindo by itself; no click | "A câmera voltou. Conectando." |
| **Pausado** (Q167, decided 2026-11-30) | the tab or app has been hidden for 60 s (`visibilitychange`); the video is stopped to save the media server's traffic | `Pause` · "Vídeo pausado" · "O vídeo pausa quando você sai da tela." · none (it resumes by itself) | none (nobody is looking) |
| Pausado → back | the tab is visible again | Pedindo by itself | "Conectando à câmera." |
| **Sessão encerrada** | the renewal failed and the session reached its end, or the media server refused the connection (WHEP 401 or 403) after one automatic retry with a new token | `Clock` · "A sessão de vídeo terminou" · "Toque em Reconectar para continuar assistindo." (desktop: "Clique em Reconectar …") · "Reconectar" | "A sessão de vídeo terminou." |
| **Erro: sem permissão** | the token request answers 403 `forbidden` (the permission was taken away) | `Lock` · "Você não pode mais assistir esta câmera" · "Peça a um dono da companhia para liberar o acesso." · none; the member's permissions are read again (8) | assertive (`role="alert"`) |
| **Erro: câmera removida** | the token request answers 404 `not_found` | the page turns into Not found (`camera.md`) | as `camera.md` |
| **Erro: não foi possível abrir** | the token request answers 500 (the view start could not be recorded, AC-11) or another error | `TriangleAlert` · "Não foi possível abrir o vídeo" · the API's message · "Reconectar" | assertive |
| **Erro: sem conexão** | the token request gets no response | `WifiOff` · "Sem conexão com o servidor" · "Confira a internet e tente de novo." · "Reconectar" | assertive |
| **Erro: servidor de vídeo** | WHEP and HLS both fail with the camera online (the media server is down, a deploy, or UDP and HLS blocked); also after the 3 retries of Caiu | `ServerCrash` · "Não foi possível conectar ao servidor de vídeo" · "Tente de novo em instantes. Se continuar, avise quem cuida do sistema." · "Reconectar" | assertive |
| **Erro: servidor de vídeo não configurado** | `NEXT_PUBLIC_MEDIA_URL` empty, or the URLs of the token on another origin (Configuration, above) | `VideoOff` · "Servidor de vídeo não configurado" · "Avise quem cuida do sistema." · none | assertive |
| **Erro: navegador** | no `RTCPeerConnection` and no HLS support (neither MSE nor native) | `MonitorX` · "Este navegador não mostra o vídeo" · "Use o Chrome, o Edge ou o Safari atualizados." · none | assertive |
| **Erro: codec** | the browser cannot decode the stream (a `video` decode error, or no frame within 10 s of a connected WebRTC with `status.codec` = `H265`) | `MonitorX` · "Este navegador não mostra o vídeo desta câmera" · "A câmera envia {codec}, que este navegador não abre. Use o Chrome, o Edge ou o Safari atualizados, ou configure o fluxo extra da câmera em H.264." · "Reconectar" | assertive |

- "Reconectar" always asks a new token (a new view start in the audit, which is what it is).
- A 401 `unauthenticated` on the token goes to `/entrar` as everywhere (9); a 400 `company_required` opens the picker.
- Timers (the 5-second fallback, the 60-second hide, the renewal, the retries) are cleared on every state change, so two connections never play at once except the brief overlap of Renovando.

## Full screen

- "Tela cheia" calls `requestFullscreen()` on the player's container (so the badge and the controls stay); Esc or the button leaves it. On iPhone Safari, which has no element full screen, it calls `webkitEnterFullscreen()` on the `video` (the system's player: the badge is not shown there, and the video stays muted).
- On a phone, entering full screen asks `screen.orientation.lock('landscape')` where the browser allows it (Android Chrome); a refusal is ignored. Leaving unlocks.
- Full screen does not change the state machine; an overlay (Offline, Caiu) shows in full screen too.

## Keyboard and screen reader

- The container is a `region` named "Vídeo ao vivo da câmera {nome}". The `video` is `aria-hidden="true"`: its content cannot be described, and the region's state text (the badge, the overlay) is the text alternative.
- Tab order: "Tela cheia", then the overlay's button when there is one. No single-key shortcuts (2.1.4).
- One visually hidden live region (`aria-live="polite"`) for the announcements of the table; errors use a separate `role="alert"`. The same message is never announced twice in a row.
- The overlay's button takes the focus only when the person pressed "Reconectar" before (focus stays on it after it changes state); a state that comes by itself never moves the focus.
- Contrast: white text on the `bg-black/60` scrim (above 7:1); the badges keep their tokens.

## Acceptance criteria covered

AC-8 (the offline message instead of a spinner; back by itself), AC-9 (WebRTC first, HLS fallback after the ADR's 5 s, full screen), AC-10 (the token from the API, the video straight from the media server, the 15-minute session renewed by the player, HLS with the signed token), AC-11 (a token only to watch, so each view start is one record), AC-12 (the token belongs to the camera and the company; a 404 is the page's not found), AC-15 (no audio, no unmute), Q2, Q6.

## Open points

- The renewal's 60-second margin and the 5-second fallback are the frontend's constants (ADR D2 gives the 5 s); the field test (D15 item 6) checks the 15-minute cut over WHEP and HLS.
- Latency (< 2 s) is a property of the stack, checked in the deploy checklist (D15 item 6), not shown to the person.
