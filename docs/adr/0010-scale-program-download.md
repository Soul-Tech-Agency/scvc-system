# ADR 0010: Where the web reads the scale program's download

**Status:** accepted (2026-10-31, Maestro); amended 2026-10-31 (Amendment 1: GitHub Releases host, user decision); amended 2026-12-11 (Amendment 2: releases of this repository with `GITHUB_TOKEN`, user decision); amended 2026-12-26 (Amendment 3: the target repository follows the variable, off until it is set), not built · **Author:** Software Architect · **Backlog:** #62 (download slice) · **Inputs:** design spec `frontend/docs/design/screens/weighing/scale-program-download.md` (`build/scale-download-design` @ 2887a57, open points 1, 2, 4), product spec `docs/product/features/scale-app-download.md` (`build/scale-download-spec` @ 7a58900), `desktop/scale-app/docs/release.md` and ADR 0006 Decision 11 (`build/scale-app`), user decision 2026-10-28 in [decisions](../delivery/decisions.md) (bucket `scvc-downloads`, public prefix `scale-app/`, `downloads.<domain>` via EasyPanel)

## Context

The scales screen offers the Windows installer of the scale app with its version and SHA-256 (ADR 0006 Decision 11: downloaded from our domain over HTTPS, SHA-256 next to it). The host was public object storage behind EasyPanel; since Amendment 1 it is the public repository `LvDias/scvc-balanca-releases` (GitHub Releases), and since Amendment 2 the GitHub Releases of this repository, `Soul-Tech-Agency/scvc-system`. The release produces `latest.json` (the Tauri updater manifest: `version`, `platforms.<key>.{url,signature}`) and, per version, the installer, its `.sig`, and `SHA256SUMS`. Three gaps:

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
  "url": "https://github.com/LvDias/scvc-balanca-releases/releases/download/scale-app-v1.2.0/scvc-balanca_1.2.0_x64-setup.exe",
  "sha256": "3b7c…e91f"
}
```

- `sha256` is the installer's lowercase hex, the same value as its `SHA256SUMS` line; `url` is `<SCALE_UPDATE_BASE_URL>/download/scale-app-v<version>/<file>` (Amendment 1); `version` equals the tag.
- Layout and publish order: **superseded by Amendment 1** (an asset of each GitHub release; the release is published as a draft and made public last).
- Checks before publishing: Step 5 adds: `download.json`'s `sha256` equals the `SHA256SUMS` line and the file, `version` equals the tag, `url` is under the base URL.
- This removes the need to know the updater's `platforms` key (design open point 4) on the web or the API.

## Decision 2: the API endpoint

**`GET /scale-program`** (weighing module; a top-level path so it never meets `/scales/{id}`).

- **Auth:** session only (`security(("session" = []))`); `actor.require("scale:read")`, the same gate as the scales list (the owner passes). The body has no company data; it is the same for every company.
- **Configuration:** optional `SCALE_APP_DOWNLOAD_BASE_URL` in `app/src/config.rs`, the same value as the release's `SCALE_UPDATE_BASE_URL` (Amendment 1: `https://github.com/LvDias/scvc-balanca-releases/releases`, no trailing slash). Absent or empty: not configured. Present but not `https://` (production) or with a query, fragment, or trailing slash: startup fails with "invalid environment variable", as the other URLs.
- **`200`** (one schema, `status` discriminates; the web picks the state, never parses the host):

| `status` | Fields | When |
|---|---|---|
| `not_configured` | none | no base URL; the host is not called |
| `not_published` | none | the host answers `404` for `download.json` (Amendment 1: no published release yet) |
| `available` | `version`, `file`, `url`, `sha256` | the manifest is read and valid |

```json
{ "status": "available", "version": "1.2.0", "file": "scvc-balanca_1.2.0_x64-setup.exe",
  "url": "https://github.com/LvDias/scvc-balanca-releases/releases/download/scale-app-v1.2.0/scvc-balanca_1.2.0_x64-setup.exe",
  "sha256": "2d711642b726b04401627ca9fbac32f5c8530fb1903cc4db02258717921a4881" }
```

- **Errors:** `401 unauthenticated`; `403 forbidden` (no `scale:read`); `400 company_required` (no active company, as the list); **`502 gateway_error`** (`UseCaseError::Gateway { service: "scale_program_host" }`) for: network error or timeout, any status other than `200`/`404`, a redirect outside the rule of Amendment 1, a body over 16 KiB, invalid JSON, `schema` ≠ 1, `version` not `X.Y.Z`, `sha256` not 64 hex, `file` not ending in `-setup.exe` or not the last segment of `url`, or `url` that is not `https` on the base URL's host with a path under the base path + `/download/scale-app-v<version>/` (Amendment 1). The reason is logged, never returned.
- **Outbound call:** reqwest client with the redirect rule of Amendment 1 (was: without redirects), connect timeout 3 s, total 5 s, no credentials or company headers. No server cache: the web's TanStack Query (`staleTime` 5 minutes, one retry at most) bounds the calls; add one only with evidence.
- **Response cache:** `Cache-Control: no-store` (AC-12: a new version shows on the next open).
- **Idempotency:** a read; no state.

## Decision 3: layers

- `weighing::application`: port `ScaleProgramSource` (`async fn latest() -> Result<ScaleProgramState, …>`) and usecase `GetScaleProgramUseCase` (permission, then the port). Validation of the manifest lives in the usecase or an enterprise value type, so it is tested without HTTP.
- `app/src/gateways/`: the reqwest implementation (pattern of `s3_file_storage.rs`), wired in `app` from the config; a fake returns `NotConfigured` when the variable is absent.
- `weighing::infra::http`: handler, utoipa path `weighing_scale_program_get`, regenerated `backend/openapi.json`; the web uses the generated type.

## Decision 4: the web

- No new web variable (design open point 2 closed): the web calls `GET /scale-program`; `not_configured` hides the button, helper, and dialog (AC-4); `not_published` is the design's "Ainda não há programa publicado"; `502` or a network error is the error state with "Tentar de novo" (AC-5); `available` fills version, SHA-256, and the "Baixar" link (`href` = `url`, never fetched by the web).
- When it is called (on the screen's load to decide visibility, or on the dialog's open) is the frontend's choice: `not_configured` costs no host call, so calling on load is safe for AC-4. The design (read on open) and the product spec (AC-1/AC-6, version on the screen) differ on where the version shows; that is for the Product Designer and Product Owner, and this contract serves both.

## Amendment 1 (2026-10-31): the host is GitHub Releases

**Context.** User decision 2026-10-31 ([decisions](../delivery/decisions.md)): the installer and the update files live in the **public, binaries-only** repository `LvDias/scvc-balanca-releases`; the code stays in the private repository. The bucket `scvc-downloads` and `downloads.<domain>` are rejected. GitHub answers a release asset with `302` to a CDN host, and `releases/latest/download/…` first redirects to the tag's URL, so the API must follow redirects, under rules.

### A1.1 URLs

Base (`<B>`): `https://github.com/LvDias/scvc-balanca-releases/releases`.

| What | URL |
|---|---|
| A version's assets (installer, `.sig`, `SHA256SUMS`, `download.json`, `latest.json`) | `<B>/download/scale-app-vX.Y.Z/<file>` (immutable per tag) |
| `download.json` read by the API | `<B>/latest/download/download.json` |
| `latest.json` read by the updater (`plugins.updater.endpoints`) | `<B>/latest/download/latest.json` |
| `url` inside `download.json` and inside `latest.json`'s platform entry | `<B>/download/scale-app-vX.Y.Z/<installer>` (by tag, never `latest`, so the file always matches its hash and signature) |

- The public tag equals the private tag, `scale-app-vX.Y.Z`. Each release is **not** a prerelease, so `latest` resolves to it.
- "Latest" is the release GitHub marks as latest; `download.json` and `latest.json` of that release are what the API and the updater see.
- No `Cache-Control` of ours: GitHub decides it. AC-12 holds because `latest/download` is resolved per request; the CDN serves only per-tag (immutable) files.

### A1.2 Redirect rule of the API's gateway

`reqwest::redirect::Policy::custom`, applied to every hop:
- **at most 3 redirects** (`latest` → tag URL → CDN uses 2); a 4th is an error;
- each target is **`https`**, default port, host in the allowlist **`github.com`, `release-assets.githubusercontent.com`, `objects.githubusercontent.com`** (exact match, no wildcard); anything else stops the chain: `502 gateway_error`, with the refused host in the log;
- the first request goes to the base URL's host only (`github.com`); no credentials, cookies, or company headers on any hop;
- limits kept: connect 3 s, **total 5 s for the whole chain** (reqwest's per-request `timeout` covers the redirects), body at most 16 KiB on the final answer;
- status of the **final** answer: `200` → validate; `404` → `not_published`; anything else → `502`.
- The allowlist is a constant in the gateway, not configuration. If GitHub moves its CDN host, the endpoint answers `502` and logs the host; the fix is a one-line change with its test.
- The browser's "Baixar" link and the updater follow GitHub's redirects themselves; the API never fetches the installer.

Tests add: `latest` → tag → CDN chain `200`; 4 redirects; redirect to `http`; redirect to a host outside the list; redirect to a port; final `404` after a redirect (→ `not_published`); timeout across hops.

### A1.3 Variables

- **API** `SCALE_APP_DOWNLOAD_BASE_URL=https://github.com/LvDias/scvc-balanca-releases/releases` (no trailing slash). The gateway reads `<value>/latest/download/download.json`; the validation of `url` (Decision 2) uses `<value>/download/scale-app-v<version>/`.
- **Release** (`scale-release` environment variable) `SCALE_UPDATE_BASE_URL`: the **same value**. The job derives the updater endpoint `<value>/latest/download/latest.json` (replacing `SET_BY_RELEASE_PIPELINE` with it) and each asset URL `<value>/download/scale-app-vX.Y.Z/<file>`; it fails if the value is unset, not `https://github.com/`, or ends in `/`.

### A1.4 Publishing

A `publish` job in the private repository's workflow, after `release`, same environment `scale-release` (its required reviewers already approved the run), tag `scale-app-v*` only:

- Secret **`SCALE_RELEASES_TOKEN`** (environment `scale-release`): fine-grained personal access token, resource owner `LvDias`, **only** the repository `LvDias/scvc-balanca-releases`, permission **Contents: Read and write** (Metadata: read is implied), with an expiry; the user creates it and renews it before it expires (an expired token fails the job clearly, nothing is half-published). Never in repository secrets.
- Steps (`gh` with `GH_TOKEN=${{ secrets.SCALE_RELEASES_TOKEN }}`, `--repo LvDias/scvc-balanca-releases`):
  1. stop if the tag `scale-app-vX.Y.Z` already exists in the public repository (assets are never replaced; a fix is a higher version, ADR 0006 Decision 11);
  2. create the release as a **draft** with that tag (target: the public repository's default branch; the empty repository needs one first commit, a `README.md` saying it holds binaries only, made once by DevOps or the user);
  3. upload, in this order: installer, `.sig`, `SHA256SUMS`, `download.json`, `latest.json` (kept last, as before);
  4. download the draft's assets with the token and check them against the build's files (`SHA256SUMS`, `download.json` rules of Decision 1, `latest.json`'s `signature` equals the `.sig`);
  5. **publish**: `gh release edit scale-app-vX.Y.Z --draft=false --latest`. Only this step makes anything visible, so no reader ever sees a manifest without its installer;
  6. without the token, fetch `<B>/latest/download/download.json` and check its `version`; a mismatch fails the job (the release stays published; the owner investigates).
- **Rollback** (replaces "restore the previous `latest.json`"): mark release N−1 as latest (`gh release edit scale-app-vN-1 --latest`); the API and the updater see N−1 again. Never delete or edit a published release's assets. Computers already on N stay on N (no downgrade); the fix is N+1.
- Recommended: turn on the repository's release immutability setting if available, so a published release's assets cannot change even with the token.

### A1.5 Consequences

- Trust: the token can publish a release that a person downloads for a first install (updates stay protected by the updater signature). It lives only in an environment with required reviewers, is limited to one repository, and expires. Same risk as the bucket's write credential it replaces.
- The updater must follow GitHub's redirects to the CDN (Tauri's updater uses reqwest's default policy, which does); release.md step 7 (N−1 updates to N) is the check, now against GitHub.
- Changes: DevOps (`release.md`, the workflow's `release` endpoint value and the new `publish` job, the README commit, the token instructions for the user); Backend (the gateway's redirect rule and tests, the `url` prefix check). The web, the endpoint's contract and its `status` values do not change.
- ADR 0006 Decision 11 says "downloaded only from our domain"; by the user's decision the domain is now our public GitHub repository (HTTPS, SHA-256 next to the file). The text of ADR 0006 (on `build/scale-app`) is updated by its owner when that branch lands.
- Unauthenticated `github.com` downloads have no API rate limit of ours to manage at this volume (one API read per screen open, `staleTime` 5 min); revisit only with evidence.

## Amendment 2 (2026-12-11): releases of this repository, with `GITHUB_TOKEN`

**Context.** User decision 2026-12-11 ([decisions](../delivery/decisions.md)): the first publish failed with HTTP 403 because the personal token lacked write access to `LvDias/scvc-balanca-releases`. The code repository `Soul-Tech-Agency/scvc-system` is now public on purpose (code, history, and docs visible is intentional), so a separate binaries-only repository is unnecessary. Rejected: keeping the separate repository and renewing the personal token. No release was ever published in the old repository, so no installed client depends on its URL.

**Supersedes** in Amendment 1: the base URL of A1.1 and A1.3, the "public tag equals the private tag" line of A1.1, and the token, target repository, and steps 1–2 of A1.4. A1.2 (redirect rule), the rest of A1.4, and A1.5 stand; the web, the endpoint's contract, and the Tauri updater do not change, only the host.

### A2.1 Base URL

`<B>` = `https://github.com/Soul-Tech-Agency/scvc-system/releases`, the value of both `SCALE_UPDATE_BASE_URL` (environment `scale-release`) and the API's `SCALE_APP_DOWNLOAD_BASE_URL`. The URL table of A1.1 holds with this `<B>`. The backend needs no change: it reads `<B>/latest/download/download.json` and checks `url` against the configured base, and the redirect allowlist of A1.2 is already GitHub's.

### A2.2 Publishing

- The `publish` job uses the workflow's built-in **`GITHUB_TOKEN`** (`GH_TOKEN: ${{ github.token }}`) with **`permissions: contents: write` on that job only**; the workflow's default stays `contents: read`. It keeps the environment `scale-release`, so after `release` finishes it asks for its own approval, and the reviewer approves it again; before approving either job, the reviewer confirms that the tag's commit is on `main`. The secret `SCALE_RELEASES_TOKEN` and the repository `LvDias/scvc-balanca-releases` are retired; no personal token is used.
- Steps (replacing A1.4 steps 1–2; steps 3–6 unchanged):
  1. stop if `SCALE_UPDATE_BASE_URL` names a repository other than the one running the workflow;
  2. stop if a release (even a draft) for `scale-app-vX.Y.Z` already exists (assets are never replaced; a fix is a higher version). The tag itself exists already, since it started the run, so it is no longer a reason to stop;
  3. create the **draft** release on the existing tag (`--verify-tag`, no `--target`, `--latest=false`); if the job lacks `contents: write`, the job fails here with a message saying so.
- A draft left by a failed run is deleted by hand; the tag is kept.

### A2.3 Latest rule

The API and the updater read `<B>/latest/download/…`, so **only the scale app's releases (`scale-app-vX.Y.Z`) may be marked "latest" in this repository**. Any other release in this repository must be created with `--latest=false` and never edited to latest; otherwise the scales screen answers `502` and installed apps find no `latest.json`. No other workflow creates a release today.

### A2.4 Consequences

- Trust: whoever can write releases in this repository can publish an installer used for a first install (updates stay protected by the updater signature). The write token exists only inside the `publish` job, after the reviewers' approval, and expires with the job; no long-lived credential to renew or leak.
- Required: release immutability on in this repository (Settings → General → Releases) before the first release. Recommended: a tag ruleset for `scale-app-v*` (creation limited to admins, update and deletion blocked) and "Prevent self-review" on environment `scale-release` when it has more than one reviewer.
- The user changes `SCALE_UPDATE_BASE_URL` (and later the API's `SCALE_APP_DOWNLOAD_BASE_URL`) to `<B>` and deletes the secret `SCALE_RELEASES_TOKEN`.

## Amendment 3 (2026-12-26): the target repository follows the variable

**Changes** step 1 of A2.2, which refused an address of another repository. Everything else of Amendment 2 stands, and holds unchanged while `SCALE_UPDATE_BASE_URL` names this repository.

- **A3.1 Target.** The version is published in the repository of `SCALE_UPDATE_BASE_URL`, the address baked into the app. Another repository is written by the job `publish-elsewhere` with the environment secret `SCALE_INSTALLERS_TOKEN` (fine-grained, that repository only, Contents: Read and write); this one, still by `publish` with `GITHUB_TOKEN`. That repository must be public and hold a first commit, and its release creates the tag.
- **A3.2 Transition.** With `SCALE_RELEASE_ALSO_HERE=true`, one version is published in both: the same installer and signature, each repository's `download.json` and `latest.json` naming its own address. The other repository goes first. Installed apps get it here and look there from then on. Rejected: `latest.json` here pointing at the other repository's file (the API refuses a `url` outside its base) and two endpoints in the app (the app would keep reading this repository).
- **A3.3 API.** No code change. `SCALE_APP_DOWNLOAD_BASE_URL` changes after the transition version is published in the other repository.
- **A3.4 Consequences.** The updater key does not change. A long-lived token exists again, limited to installers and to one environment with reviewers. The transition version stays published here while any computer is below it. Steps: `desktop/scale-app/docs/release.md`, "Publishing in an installers repository".

## Consequences

- One configuration for the user: `SCALE_APP_DOWNLOAD_BASE_URL` in the API's EasyPanel service; no CORS rule on any host.
- The release job and `release.md` change (DevOps, `build/scale-app`): write and check `download.json`, then publish as in Amendment 1. Until a release exists the endpoint answers `not_published` (or `not_configured`).
- A failure of the downloads host never affects the scales list (separate request) and is reported as `502` without details.
- Trust is unchanged from ADR 0006 Decision 11: the hash comes from the same host as the installer, so it detects a corrupt or wrong file, not a compromised host; updates stay protected by the updater signature, and Authenticode remains future work.

## Validation expected

- Usecase tests: each `status`, `403` without `scale:read`, every rejection rule of Decision 2 (`url` on another host, `http`, `..` or a sibling path, short hash, bad version, wrong `schema`).
- Gateway test against a local HTTP fixture: `200`, `404`, `500`, redirect, oversize, timeout.
- Config tests: absent, empty, `http` in production, trailing slash.
- Frontend: the four states with MSW; no request to the downloads host from the browser.
- Release: a dry run shows `download.json` consistent with `SHA256SUMS` (step 5).
