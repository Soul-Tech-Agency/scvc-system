# CI on the self-hosted runner

GitHub refuses every hosted job of this repository while the organisation's billing is blocked. The Linux jobs now run on the
user's self-hosted runner: a Docker container registered for this repository with the labels `self-hosted, docker`.
This file says what that runner must provide, what it changes for the jobs, and how to register it.

Read it when you change a workflow, the runner image, or the runner's configuration in Easypanel.

## 1. What changed in the workflows

- Every Linux job: `runs-on: ubuntu-24.04` became `runs-on: [self-hosted, docker]`.
- The three Windows jobs of `scale-app.yml` (`windows-build`, `windows-install-smoke`, `release`; see section 5) stay on `windows-2022`:
  a Linux container can't run them.
- `Free disk space` (`sudo rm -rf /usr/share/dotnet ...`) runs only when `runner.environment == 'github-hosted'`: those
  folders exist only on the hosted image, and the runner container may have no `sudo`.
- Every Linux `Install Rust` step installs `rustup` first when the runner has none (then the pinned toolchain as before).
  The license gate's Rust job installs a stable toolchain when the runner has no `cargo` (it only runs `cargo deny` and `cargo metadata`).
- `.github/scripts/start-postgres.sh` removes a leftover container of the same name before it starts Postgres: a hosted VM
  was new for every job, the self-hosted Docker daemon is not.

## 2. What the runner image must have

"Step" means a workflow step installs it at run time (nothing to do in the image). "Image" means the job fails without it.

| Need | Used by | Where it comes from |
|---|---|---|
| Linux x64, bash, git >= 2.18, curl, tar, gzip, zstd, ca-certificates | every job (`actions/checkout` with `fetch-depth: 0`, `actions/cache`) | **Image** |
| `gh` CLI | `dedupe` jobs of backend, frontend, tests-nightly; deploy; `publish-scale-release.sh` | **Image** |
| `jq` binary | `select-crates.sh` (backend `test`) | **Image** (`gh --jq` is built in, but the script calls `jq`) |
| Docker CLI + access to a Docker daemon | backend `test` and `migration-gate`, tests-nightly `backend-test` (`docker run`/`exec`), scale-app `linux-tests` (`services:` + `docker exec`) | **Image** (CLI) + **runner config** (mount `/var/run/docker.sock`) |
| C toolchain: `build-essential` (`cc`, `ld`), `pkg-config`, `libssl-dev` | every Rust build (Rust needs `cc` as linker); scale-app installs `libssl-dev pkg-config` with `sudo apt-get` | **Image** (`build-essential` is not installed by any step; the apt step needs root or `sudo`) |
| rustup + Rust toolchain (`RUST_TOOLCHAIN`, components `rustfmt`, `clippy`) | backend, tests-nightly, scale-app `linux-tests`, license gate | **Step** (bootstraps rustup when missing); baking rustup into the image saves a download per job |
| `sqlx-cli` | backend `migration-gate` | **Step** (`cargo install`, cached by `actions/cache`) |
| `cargo-deny` | license gate | **Step** (`taiki-e/install-action`) |
| PostgreSQL client `psql` (16) | `migration-gate.sh` runs `psql` on the runner (`pg_dump` runs inside the Postgres container) | **Image** (`postgresql-client-16`) |
| Node.js 22/24 | frontend, license gate, e2e, tests-nightly, scale-app | **Step** (`actions/setup-node`) |
| pnpm 10 | same | **Step** (`pnpm/action-setup`) |
| Playwright Chromium + its OS libraries | frontend smoke, e2e-nightly | **Step** `pnpm exec playwright install --with-deps chromium`; `--with-deps` runs `apt-get` and needs root (or passwordless `sudo`). Baking the deps into the image (`npx playwright install-deps chromium` at image build) avoids an apt run per job |
| Python 3 | scale-app `linux-tests` (`python3 -m unittest`), `publish` (`publish-scale-release.sh`) | **Image** |
| Tauri Linux libraries (webkit2gtk, etc.) | none: the Linux job excludes the Tauri package (`--exclude "$TAURI_PACKAGE"`) | not needed |
| Disk | Rust `target/` (several GB per workspace), `~/.cargo`, `~/.cache/ms-playwright`, Next.js `.next/cache`, Docker images (Postgres, SQL Server ~1.5 GB) | **Host**: keep 30+ GB free; prune old CI images on a schedule (only the CI ones) |

`myoung34/github-runner` (Ubuntu based, runs as root by default) ships git, curl, jq, sudo, the Docker CLI and build tools
in its current images; check `gh`, `python3`, `psql` and `build-essential` in the tag you use
(`docker run --rm --entrypoint bash <image> -c 'command -v gh python3 psql cc jq docker'`). If one is missing, build a small
image `FROM myoung34/github-runner:<pinned tag>` that adds `gh python3 postgresql-client-16 build-essential pkg-config libssl-dev`
and the Playwright Chromium deps.

## 3. Docker: networking, leftovers, concurrency

These are the differences that break jobs on a self-hosted Docker runner even when every tool is installed.

- **`127.0.0.1` is not the host.** `start-postgres.sh` publishes Postgres on `127.0.0.1:5432`/`5433` and the scale-app
  `services:` publish SQL Server on `1433`. Through the mounted socket those ports open on the **host's** loopback; the job's
  steps run inside the runner container, whose `127.0.0.1` is its own. Postgres and SQL Server are then unreachable.
  Fix: run the runner container with **host networking** (`network_mode: host`). Then the host's ports 5432, 5433 and 1433
  must be free; on the production host check first that no production database publishes them.
- **Leftovers.** A hosted VM was thrown away after each job; here containers, `~/.cargo`, `~/.cache`, and `_work/` survive.
  `start-postgres.sh` now removes its own leftover container by name. Nothing removes `scvc-ci-test`/`scvc-ci-gate` at
  the end of a job, so they stay running (idle) until the next job; `services:` containers are removed by the runner.
- **One job at a time per runner.** A runner runs one job; the matrices (8 Vitest shards, 8 Playwright shards, each
  building Next.js) and the parallel backend jobs queue behind each other. More throughput needs more runner containers
  (unique names). With several runners on one host, the fixed container names and ports of `start-postgres.sh` clash:
  keep **one** runner until those are made unique per job.
- **Shared daemon.** The socket gives the job root on the host's Docker: it can see and stop every container on that
  host, including production ones. Running CI on the production server also competes with production for CPU, RAM and
  disk. Prefer a separate host; if it must be the production host, limit the runner container (CPU and memory) and never
  run untrusted code on it.

## 4. Secrets and pull requests

- Secrets reach jobs on a self-hosted runner of a private repository the same way as on a hosted one. That is fine here.
- Never allow workflows from **fork** pull requests on this runner (Settings > Actions > General > "Fork pull request
  workflows" off). Only `scale-app.yml` triggers on `pull_request`; with a fork PR it would run foreign code on a host with
  the Docker socket.
- Use a **non-ephemeral** runner only for this one private repository; don't register it for the organisation.

## 5. Windows jobs of `scale-app.yml`

`windows-build` (unsigned NSIS installer), `windows-install-smoke` (installs and runs it) and `release` (signed tag build with the updater package) need
Windows (`windows-2022`: MSVC, NSIS, Tauri bundler). They stay on hosted Windows and will not start while billing is blocked.

| Option | Cost | Result |
|---|---|---|
| A. Keep `windows-2022` | none | Linux checks run; Windows jobs fail to start, so the scale-app workflow shows failed until billing is fixed |
| B. Windows self-hosted runner (a Windows VM or PC with the runner, label `windows`) | a Windows machine, VS Build Tools, NSIS, Node, Rust | everything runs; that machine holds the release signing material: treat it as a release machine |
| C. Cross-compile on Linux (`cargo-xwin` + NSIS on Linux) | large: Tauri's Windows bundling and the updater signing are only supported on Windows; the release must be byte-checked against the current pipeline | risky for releases; acceptable at most for an unsigned smoke build |
| D. Gate with `if:` (for example `if: vars.WINDOWS_RUNNER_AVAILABLE == 'true'`) | small workflow change | the workflow stays green with the Windows jobs skipped; the release path is silently off until the variable is set |

Recommendation: **A now, B if a scale-app release is needed before billing is fixed.** D hides that releases can't be
built; C changes how the shipped installer is produced.

## 6. Why a runner stops at the registration banner

The container prints the `Self-hosted runner registration` banner when `config.sh` starts. What comes next tells the cause.
Check with `docker logs --tail 200 <container>` (never paste a token).

| Lines after the banner | Cause |
|---|---|
| `# Authentication` then `Http response code: NotFound from 'POST https://api.github.com/actions/runner-registration'` (404) | the registration token is invalid: older than 1 hour, already used by an earlier start (container restarted with a fixed `RUNNER_TOKEN`), made for another repository/org, or literally `null` because the image failed to create one from the PAT (see the next row) |
| An API error from the image's token step before `config.sh` (`Bad credentials`, `Resource not accessible by personal access token`, `... forbids access via a fine-grained personal access token`, `Not Found`), or the 404 above with `ACCESS_TOKEN` set | the PAT can't create registration tokens: expired, missing **Administration: read and write** on this repository (fine-grained) or `repo` (classic), not approved by the organisation (orgs can require approval for fine-grained PATs, or forbid them), or the PAT's resource owner is the user, not `Soul-Tech-Agency` |
| 404 with `RUNNER_SCOPE=org` / `ORG_NAME` set, or a `REPO_URL` that is the org URL | scope mismatch: an org-level registration needs an org token (`admin:org`, or fine-grained "Self-hosted runners: read and write" on the org); a repository token only registers on `https://github.com/Soul-Tech-Agency/scvc-system` |
| `A runner exists with the same name ...` (and no `--replace`) | an old runner with this name is still registered (offline): remove it in Settings > Actions > Runners, or start with `--replace` / a unique name |
| `Cannot configure the runner because it is already configured` | the container kept `.runner`/`.credentials` from an earlier start (volume) while a new token is used: remove those files, or let the image reuse its saved configuration |
| Nothing for 1–2 minutes, then `The HTTP request timed out`, `Name or service not known (api.github.com:443)`, `Connection refused`, `The SSL connection could not be established` | the container can't reach `api.github.com`/`github.com`/`*.actions.githubusercontent.com` on 443 (DNS, firewall, proxy; set `https_proxy`/`no_proxy` if there is one) |
| Nothing at all after the banner, forever | `config.sh` is waiting on a prompt: started without `--unattended` and a value is missing (URL, token or name) |
| `√ Runner successfully added`, `√ Settings Saved.`, `Listening for Jobs`, and later the runner disappears | it registered as **ephemeral** (`EPHEMERAL=true` / `--ephemeral`): it removes itself after one job; on restart it needs a new token |
| `√ Runner successfully added` but jobs stay "Waiting for a runner" | labels: the workflows ask for `self-hosted` **and** `docker`; `docker` is a custom label and must be in `LABELS` |

To test the PAT without showing it, on the server where the secret lives:

```sh
curl -s -o /dev/null -w '%{http_code}\n' -X POST \
  -H "Authorization: Bearer $ACCESS_TOKEN" -H "Accept: application/vnd.github+json" \
  https://api.github.com/repos/Soul-Tech-Agency/scvc-system/actions/runners/registration-token
```

`201` = the PAT works; `401` = invalid or expired; `403` = missing permission or blocked by the org's PAT policy;
`404` = the PAT can't see this repository (fine-grained PAT not scoped to it, or wrong owner).

If the jobs still don't start once the runner is listed and idle, read the job's annotation: if GitHub refuses the job for
billing even on a self-hosted runner, the block is on Actions as a whole and only the billing fix helps.

## 7. Proposed runner configuration

Register at **repository** level, with a registration token created at every start from a PAT, so restarts never reuse
an expired or used token.

**PAT**: fine-grained, resource owner `Soul-Tech-Agency`, repository access "Only select repositories" → `scvc-system`,
permission **Administration: read and write** (nothing else). If the organisation requires approval of fine-grained PATs,
an org owner approves it. Classic alternative: scope `repo`. Set an expiry and a reminder to rotate it.

**Easypanel app** (image `myoung34/github-runner:<pinned tag>`, or the derived image of section 2):

| Variable | Value |
|---|---|
| `ACCESS_TOKEN` | the PAT, stored as an Easypanel environment secret (never in the repository or in the image) |
| `RUNNER_SCOPE` | `repo` |
| `REPO_URL` | `https://github.com/Soul-Tech-Agency/scvc-system` |
| `LABELS` | `self-hosted,docker` |
| `RUNNER_NAME_PREFIX` + `RANDOM_RUNNER_SUFFIX=true` (or a fixed `RUNNER_NAME`) | unique name per container |
| `RUNNER_WORKDIR` | `/tmp/runner/work` (mount the same host path at the same path, so `container:` jobs and bind mounts resolve) |
| `EPHEMERAL` | unset (`false`) |
| `DISABLE_AUTO_UPDATE` | unset: the runner must keep itself up to date or GitHub stops sending it jobs |
| no `RUNNER_TOKEN` | the image creates the registration token from `ACCESS_TOKEN` at each start |

Mounts: `/var/run/docker.sock:/var/run/docker.sock` and `/tmp/runner:/tmp/runner`. Network: **host** (section 3).
Restart policy: `unless-stopped`. Resources: limit CPU and memory if it shares the host with production.
On stop, the image removes the runner from GitHub (`config.sh remove` with a removal token from the same PAT); a killed
container leaves an offline entry, which `--replace`/a unique name makes harmless.

**Without the image** (any Ubuntu image with the runner unpacked in `/actions-runner`), the entrypoint is:

```sh
#!/usr/bin/env bash
set -euo pipefail
api=https://api.github.com/repos/Soul-Tech-Agency/scvc-system/actions/runners
token() { curl -fsS -X POST -H "Authorization: Bearer $ACCESS_TOKEN" -H "Accept: application/vnd.github+json" "$api/$1" | jq -r .token; }
cd /actions-runner
./config.sh --unattended --replace --url https://github.com/Soul-Tech-Agency/scvc-system \
  --token "$(token registration-token)" --name "${RUNNER_NAME:-scvc-$(hostname)}" --labels docker --work _work
cleanup() { ./config.sh remove --token "$(token remove-token)" || true; }
trap 'cleanup; exit 0' TERM INT
./run.sh & wait $!
```

`curl -f` makes a bad PAT stop the container with the HTTP error instead of passing `null` to `config.sh`.
