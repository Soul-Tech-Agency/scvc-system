# ADR 0010: Where the web reads the scale program's download

**Status:** accepted (2026-10-31, Maestro), not built · **Author:** Software Architect · **Backlog:** #62 (download slice) · **Inputs:** design spec `frontend/docs/design/screens/weighing/scale-program-download.md` (`build/scale-download-design` @ 2887a57, open points 1, 2, 4), product spec `docs/product/features/scale-app-download.md` (`build/scale-download-spec` @ 7a58900), `desktop/scale-app/docs/release.md` and ADR 0006 Decision 11 (`build/scale-app`), user decision 2026-10-28 in [decisions](../delivery/decisions.md) (bucket `scvc-downloads`, public prefix `scale-app/`, `downloads.<domain>` via EasyPanel)

## Context

The scales screen offers the Windows installer of the scale app with its version and SHA-256 (ADR 0006 Decision 11: downloaded from our domain over HTTPS, SHA-256 next to it). The host is public object storage behind EasyPanel. Today it serves `latest.json` (the Tauri updater manifest: `version`, `platforms.<key>.{url,signature}`) and, per version, the installer, its `.sig`, and `SHA256SUMS`. Three gaps:

1. The browser can read those files only if the host sends `Access-Control-Allow-Origin` for the web's origin; `release.md` sets no CORS, and the bucket's CORS sits on infrastructure the user configures by hand.
2. The web has no runtime configuration: `NEXT_PUBLIC_*` values are baked at `docker build` (`frontend/Dockerfile`), so an address there needs a rebuild per change and per environment.
3. The web would need the updater's platform key (known only after the first real release) and a `SHA256SUMS` parser, coupling a screen to the updater's file format.

## Options

| | A. Browser reads the host (CORS) | B. API reads the host (chosen) |
|---|---|---|
| Configuration | `NEXT_PUBLIC_…` at build + a CORS rule on the bucket/proxy per web origin | one optional API variable, set at run time |
| Validation of `url`/hash | in the browser | in the API, once, tested in Rust |
| Format coupling | web parses `latest.json` + `SHA256SUMS` | web reads one typed body from the OpenAPI client |
| "Not configured" | web knows it without a request | API answers it without touching the host |
| Cost | none on the server | one outbound GET per screen open (TanStack `staleTime` 5 min); the API already makes outbound calls (`s3_file_storage`) |

A also exposes nothing the API does not; B is chosen for one configuration point, no CORS step on the user's infrastructure, and server-side validation.

## Decision 1: a download manifest published by the release

The release job writes a third file, **`download.json`**, for people (the updater keeps `latest.json` unchanged):

```json
{
  "schema": 1,
  "version": "1.2.0",
  "file": "scvc-balanca_1.2.0_x64-setup.exe",
  "url": "https://downloads.<domain>/scale-app/1.2.0/scvc-balanca_1.2.0_x64-setup.exe",
  "sha256": "3b7c…e91f"
}
```

- `sha256` is the installer's lowercase hex, the same value as its `SHA256SUMS` line; `url` is `<SCALE_UPDATE_BASE_URL>/<version>/<file>`; `version` equals the tag.
- Layout: `scale-app/download.json` (`Cache-Control: no-cache`, as `latest.json`), and a copy in `scale-app/<version>/download.json` so the rollback "restore the previous `latest.json`" also restores this file.
- Publish order (`release.md` step 6): installer, `.sig`, `SHA256SUMS`, then `download.json`, then `latest.json` last. Step 5 adds: `download.json`'s `sha256` equals the `SHA256SUMS` line and the file, `version` equals the tag, `url` is under the base URL.
- This removes the need to know the updater's `platforms` key (design open point 4) on the web or the API.

## Decision 2: the API endpoint

**`GET /scale-program`** (weighing module; a top-level path so it never meets `/scales/{id}`).

- **Auth:** session only (`security(("session" = []))`); `actor.require("scale:read")`, the same gate as the scales list (the owner passes). The body has no company data; it is the same for every company.
- **Configuration:** optional `SCALE_APP_DOWNLOAD_BASE_URL` in `app/src/config.rs`, the same value as the release's `SCALE_UPDATE_BASE_URL` (e.g. `https://downloads.<domain>/scale-app`, no trailing slash). Absent or empty: not configured. Present but not `https://` (production) or with a query, fragment, or trailing slash: startup fails with "invalid environment variable", as the other URLs.
- **`200`** (one schema, `status` discriminates; the web picks the state, never parses the host):

| `status` | Fields | When |
|---|---|---|
| `not_configured` | none | no base URL; the host is not called |
| `not_published` | none | the host answers `404` for `download.json` |
| `available` | `version`, `file`, `url`, `sha256` | the manifest is read and valid |

```json
{ "status": "available", "version": "1.2.0", "file": "scvc-balanca_1.2.0_x64-setup.exe",
  "url": "https://downloads.example.com/scale-app/1.2.0/scvc-balanca_1.2.0_x64-setup.exe",
  "sha256": "2d711642b726b04401627ca9fbac32f5c8530fb1903cc4db02258717921a4881" }
```

- **Errors:** `401 unauthenticated`; `403 forbidden` (no `scale:read`); `400 company_required` (no active company, as the list); **`502 gateway_error`** (`UseCaseError::Gateway { service: "scale_program_host" }`) for: network error or timeout, any status other than `200`/`404`, a redirect, a body over 16 KiB, invalid JSON, `schema` ≠ 1, `version` not `X.Y.Z`, `sha256` not 64 hex, `file` not ending in `-setup.exe` or not the last segment of `url`, or `url` that is not `https` on the base URL's host with a path under the base path + `/`. The reason is logged, never returned.
- **Outbound call:** reqwest client without redirects, connect timeout 3 s, total 5 s, no credentials or company headers. No server cache: the web's TanStack Query (`staleTime` 5 minutes, one retry at most) bounds the calls; add one only with evidence.
- **Response cache:** `Cache-Control: no-store` (AC-12: a new version shows on the next open).
- **Idempotency:** a read; no state.

## Decision 3: layers

- `weighing::application`: port `ScaleProgramSource` (`async fn latest() -> Result<ScaleProgramState, …>`) and usecase `GetScaleProgramUseCase` (permission, then the port). Validation of the manifest lives in the usecase or an enterprise value type, so it is tested without HTTP.
- `app/src/gateways/`: the reqwest implementation (pattern of `s3_file_storage.rs`), wired in `app` from the config; a fake returns `NotConfigured` when the variable is absent.
- `weighing::infra::http`: handler, utoipa path `weighing_scale_program_get`, regenerated `backend/openapi.json`; the web uses the generated type.

## Decision 4: the web

- No new web variable (design open point 2 closed): the web calls `GET /scale-program`; `not_configured` hides the button, helper, and dialog (AC-4); `not_published` is the design's "Ainda não há programa publicado"; `502` or a network error is the error state with "Tentar de novo" (AC-5); `available` fills version, SHA-256, and the "Baixar" link (`href` = `url`, never fetched by the web).
- When it is called (on the screen's load to decide visibility, or on the dialog's open) is the frontend's choice: `not_configured` costs no host call, so calling on load is safe for AC-4. The design (read on open) and the product spec (AC-1/AC-6, version on the screen) differ on where the version shows; that is for the Product Designer and Product Owner, and this contract serves both.

## Consequences

- One configuration for the user: `SCALE_APP_DOWNLOAD_BASE_URL` in the API's EasyPanel service; no CORS rule on the bucket.
- The release job and `release.md` change (DevOps, `build/scale-app`): write and check `download.json`, publish order, rollback copy. Until a release exists the endpoint answers `not_published` (or `not_configured`).
- A failure of the downloads host never affects the scales list (separate request) and is reported as `502` without details.
- Trust is unchanged from ADR 0006 Decision 11: the hash comes from the same host as the installer, so it detects a corrupt or wrong file, not a compromised host; updates stay protected by the updater signature, and Authenticode remains future work.

## Validation expected

- Usecase tests: each `status`, `403` without `scale:read`, every rejection rule of Decision 2 (`url` on another host, `http`, `..` or a sibling path, short hash, bad version, wrong `schema`).
- Gateway test against a local HTTP fixture: `200`, `404`, `500`, redirect, oversize, timeout.
- Config tests: absent, empty, `http` in production, trailing slash.
- Frontend: the four states with MSW; no request to the downloads host from the browser.
- Release: a dry run shows `download.json` consistent with `SHA256SUMS` (step 5).
