# Scale app: build, release, and update host

**Owner:** DevOps (slice D4) · **Status:** skeleton; completed after D3 · **Decision:** [ADR 0006](../../../docs/adr/0006-scale-desktop-app.md) Decisions 11 and 12, [ADR 0010](../../../docs/adr/0010-scale-program-download.md) Decision 1 (`download.json`) · **Workflow:** `.github/workflows/scale-app.yml`

User decisions this follows: Tauri 2 with a Rust core; automatic daily signed updates from our own host; installer unsigned (no Authenticode) for now. Items marked **ASSUMPTION** wait for D1, D2, D3, or the scale computer's facts; nothing below was verified against a real workspace yet.

## What the workflow does

| Job | Runs on | When | What |
|---|---|---|---|
| `linux-tests` | `ubuntu-24.04` + SQL Server service container | every push/PR touching `desktop/scale-app/**`, `backend/openapi.json`, the workflow, or the release script | the release script's tests (`.github/scripts/test_scale_release.py`), `cargo fmt --check`, `clippy -D warnings`, `cargo test` of every crate except the Tauri one, then the UI's lint/typecheck/test when `app/ui` has a `pnpm-lock.yaml` |
| `windows-build` | `windows-2022` | same | `cargo test --workspace`, then `cargo tauri build --bundles nsis` **without** the updater signature; uploads the unsigned installer and its SHA-256 (14 days) |
| `windows-install-smoke` | `windows-2022` (fresh runner) | after `windows-build` | installs the unsigned installer with `/S` per user, checks files, version, HKCU uninstall and `Run` entries, nothing machine-wide, the `--pending-count` / `--forget-credentials` exit codes, runs the app hidden for about 20 s (no outbound connection before setup), a second launch (one process), uninstalls with the app running, checks the data folder is kept and a reinstall finds it; the job summary names the QA-plan cases covered and not covered (`.github/scripts/windows-install-smoke.ps1`). `release` needs it |
| `release` | `windows-2022`, environment `scale-release` | tag `scale-app-vX.Y.Z` only | checks the tag equals `tauri.conf.json`'s version, builds with `createUpdaterArtifacts`, signs with the updater key, writes `SHA256SUMS`, `download.json`, and `latest.json` laid out as the host serves them and checks them (`.github/scripts/scale_release.py`, steps 4 and 5 below), uploads them (90 days) |

Until `desktop/scale-app/Cargo.toml` (and, for Windows, `app/src-tauri/tauri.conf.json`) exists, each job passes with a notice and does nothing, so the workflow can land before D1 and D3.

No job publishes anything. Publishing to the update host is a manual, reviewed step until the host is approved (see below).

## Pins and assumptions

| Item | Value | Note |
|---|---|---|
| Rust | `1.94.0` | the backend's `rust-version`; **ASSUMPTION** D1 aligns the scale workspace (`rust-toolchain.toml` or `rust-version`) |
| Tauri CLI | `2.12.4` (`cargo install --locked`) | latest stable 2.x when written; bump with the Tauri crates D3 pins |
| Node / pnpm | Node 24; pnpm from the UI's `packageManager` field | Node matches `frontend/Dockerfile`; **ASSUMPTION** the UI lives in `app/ui` with a committed `pnpm-lock.yaml` |
| Actions | full-SHA pins with the tag in a comment | `actions/checkout`, `upload-artifact`, `Swatinem/rust-cache`, `pnpm/action-setup`, `actions/setup-node`; the repository's update bot (when one exists) bumps them |
| Tauri package name | `scale-app` (`TAURI_PACKAGE`) | **ASSUMPTION**: the `src-tauri` crate, excluded from the Linux job (WebKit/GTK not installed); D3 confirms the name |
| SQL Server image | `mcr.microsoft.com/mssql/server:2022-latest`, overridable with the repository variable `SCALE_MSSQL_IMAGE` | **ASSUMPTION**: the scale's SQL Server version is not known yet (facts item 2); set the variable to the closest tag and pin it by digest once chosen |
| Test database access for D2 | `SCALE_TEST_MSSQL_HOST`, `_PORT`, `_USER`, `_PASSWORD` | **ASSUMPTION**: names proposed here for D2's Docker tests to read; the password is a throwaway for a container that lives only for the job |
| Tauri build paths | `desktop/scale-app/app/src-tauri`, installer in `target/release/bundle/nsis/*-setup.exe` | from the ADR layout; D3 confirms |

Contract tests read `backend/openapi.json` from the checked-out repository, so the workflow checks out the whole repo and also triggers on that file. The integration test against a real API (the backend's docker compose: create, repeat, edit, back to the first version, `ticket_in_stock`) is **not** in the workflow yet: it needs D1's client and D3's wiring, and is added as an `integration` job after D3.

## Secrets and variables

Nothing secret is committed. The release job runs only in the GitHub environment `scale-release`, which the repository admin creates with **required reviewers** and a deployment-branch rule that allows `scale-app-v*` tags. Pull-request jobs have no secrets (`permissions: contents: read`, no `pull_request_target`).

| Name | Kind | Where | Purpose |
|---|---|---|---|
| `TAURI_SIGNING_PRIVATE_KEY` | secret | environment `scale-release` | the updater's private key (minisign, produced by `cargo tauri signer generate`) |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | secret | environment `scale-release` | the key's password (empty only if the key was generated without one; not recommended) |
| `SCALE_UPDATER_PUBKEY` | variable | environment `scale-release` | the updater's public key (contents of the `.pub` file; not a secret); the release injects it into the app with `--config`, replacing the `SET_BY_RELEASE_PIPELINE` placeholder of `tauri.conf.json` |
| `SCALE_UPDATE_BASE_URL` | variable | environment `scale-release` | HTTPS folder the installer is served from, no trailing slash (e.g. `https://downloads.<domain>/scale-app`); the release fails if unset or not `https://` |
| `SCALE_MSSQL_IMAGE` | variable | repository | optional SQL Server image for the Linux job |

The public half of the key is not a secret. `tauri.conf.json` keeps the literal `SET_BY_RELEASE_PIPELINE` in `plugins.updater.pubkey` and `endpoints`; only the `release` job replaces both (`--config` with `SCALE_UPDATER_PUBKEY` and `<SCALE_UPDATE_BASE_URL>/latest.json`) and fails if the placeholder is still in the settings or in the built `scvc-balanca.exe`. The installer of `windows-build` (CI artifact) keeps the placeholder on purpose: it never updates itself and ships a `NOT-FOR-INSTALLATION.txt`.

### Creating the updater key (once, by the user or the owner, on a trusted machine)

1. `cargo tauri signer generate -w scale-app-updater.key` and choose a password.
2. Put the private key file's contents and the password in the two environment secrets; give the public key to D3 for `tauri.conf.json`.
3. Store the private key and password in the team's password manager as a backup, then delete the local file. Never commit it, paste it in a chat, or add it to the repository's regular secrets.

**Rotation and loss.** The public key is baked into every installed app. Rotating requires publishing one update signed with the **old** key that carries the new public key; if the old key is lost, installed apps cannot be updated and must be reinstalled by hand (a visit or a remote session). So the backup is mandatory, and the key is never regenerated "to try".

## Releasing a version

1. D3's owner bumps the version in `tauri.conf.json` (and the crate versions) in a PR; CI is green.
2. After merge, tag the merge commit: `git tag scale-app-vX.Y.Z && git push origin scale-app-vX.Y.Z` (push needs the user's authorization, as for any push).
3. The `release` job waits for the environment's reviewer, then builds. It stops if the tag and `tauri.conf.json` disagree or the key or base URL is missing.
4. Download the `scale-app-release-X.Y.Z` artifact. It mirrors the host:
   - `scale-app/X.Y.Z/`: `*-setup.exe`, `*-setup.exe.sig`, `SHA256SUMS`, `download.json`, `latest.json` (the version folder; its two manifests are the rollback copies);
   - `scale-app/`: `download.json` and `latest.json` of this release (the current ones).
5. Before publishing, check the files. The job already ran this; run it again on the downloaded artifact (any machine with Python 3): `python .github/scripts/scale_release.py check --dist <artifact folder> --version X.Y.Z --base-url <SCALE_UPDATE_BASE_URL>`. It must print `ok`. It checks:
   - `SHA256SUMS` has one line, for the installer, equal to the file's SHA-256;
   - `download.json` is `{schema: 1, version, file, url, sha256}` and nothing else: `sha256` equals the `SHA256SUMS` line and the file (lowercase hex), `version` equals the tag, `file` ends in `-setup.exe`, `url` is `<base URL>/X.Y.Z/<file>` (`https`, under the base URL);
   - `latest.json` has the tag's `version`, the same `url`, and a non-empty `signature` equal to the `.sig` file's contents;
   - `scale-app/download.json` and `scale-app/latest.json` equal the copies in the version folder.
6. Publish to the update host (below) in this order, so no reader sees a manifest whose files are not there yet:
   1. the version folder's installer, then its `.sig`, then `SHA256SUMS`;
   2. the version folder's `download.json` and `latest.json` (the rollback copies; nothing reads them yet);
   3. `scale-app/download.json` (read by the API's `GET /scale-program`, ADR 0010), with `Cache-Control: no-cache`;
   4. `scale-app/latest.json` **last** (read by the installed apps), with `Cache-Control: no-cache`.
7. QA [Desktop Applications] installs N-1 and confirms it updates to N, and that a tampered package is refused (ADR 0006 Decision 12, desktop QA).

The first installer for a new computer is the `*-setup.exe` of the latest release, downloaded from the host with its SHA-256 shown next to it (ADR Decision 11).

## Update host: approved proposal (Q-3)

The ADR asks for signed packages served over HTTPS from our infrastructure. The repository is private, so GitHub Releases cannot serve an unauthenticated app, and serving files from the API couples the scale's updates to the API's deploys.

**Proposed:** reuse the S3-compatible object storage the stack already runs (`deploy/docker-compose.yml`: RustFS in the stack, or the external bucket named by `S3_ENDPOINT`/`S3_BUCKET`), with:

- a **dedicated bucket**, `scvc-downloads`, separate from the API's file bucket; only the prefix `scale-app/` is public-read, nothing else is listable;
- a domain `downloads.<domain>` routed to it by EasyPanel's proxy (HTTPS, as the other domains), so `SCALE_UPDATE_BASE_URL=https://downloads.<domain>/scale-app`;
- layout: `scale-app/latest.json` (the updater endpoint) and `scale-app/download.json` (the download manifest the API reads for the scales screen, ADR 0010), both `Cache-Control: no-cache`; `scale-app/<version>/<installer>`, `<installer>.sig`, `SHA256SUMS`, and copies of that version's `download.json` and `latest.json`; the last 5 versions kept so a rollback is a two-file change;
- a **write-only credential** limited to that bucket, stored as an environment secret of `scale-release` once publishing is automated (the host is not GitHub, so OIDC does not apply); until then the owner uploads with their own credentials after step 5.

The updater verifies the Tauri signature against the baked-in public key, so a compromised host or bucket can withhold updates but cannot push a malicious one; the host's secrets therefore carry less risk than the signing key. Automating step 6 (an `upload` job that runs after `release`, in the same environment, in the order of step 6, `latest.json` last) is added once the user approves this host.

Alternatives rejected: GitHub Releases (private repo); the API's host (coupling); a separate VPS (new infrastructure to run).

## Passo a passo para o dono (pt-BR)

Decidido pelo usuário: o host de atualização acima foi aprovado; o usuário cria o bucket, o domínio e o environment, e guarda o backup da chave. Faça nesta ordem. Nada daqui vai para o repositório.

### 1. Bucket

1. No storage S3 da stack (RustFS ou o bucket externo do `S3_ENDPOINT`), crie um bucket novo chamado `scvc-downloads`, separado do bucket de arquivos da API.
2. Deixe o bucket privado e libere **leitura pública só do prefixo** `scale-app/` (política de leitura anônima de `scale-app/*`). Nada mais pode ser público nem listável.
3. Crie uma credencial própria (chave de acesso e segredo) com permissão de **só gravar** nesse bucket. Guarde no gerenciador de senhas. Ela só será usada quando a publicação for automatizada; por enquanto o envio é manual.

### 2. Domínio

1. No DNS, crie `downloads.<domínio>` apontando para o servidor do EasyPanel.
2. No EasyPanel, crie o domínio `downloads.<domínio>` com HTTPS, encaminhando para o bucket `scvc-downloads`.
3. Confira no navegador: `https://downloads.<domínio>/scale-app/` não deve listar arquivos, e um arquivo de teste dentro de `scale-app/` deve abrir.

### 3. Chave de assinatura das atualizações (no seu computador)

1. Instale a ferramenta, se ainda não tiver: `cargo install tauri-cli --version 2.12.4 --locked`.
2. Gere a chave: `cargo tauri signer generate -w scale-app-updater.key`. Escolha uma senha forte quando pedir.
3. Serão criados `scale-app-updater.key` (privada) e `scale-app-updater.key.pub` (pública). Envie o **conteúdo** da `.pub` ao Maestro, para ir no `tauri.conf.json`.
4. **Backup, antes de qualquer outra coisa:** guarde o arquivo da chave privada e a senha no gerenciador de senhas e, de preferência, uma segunda cópia offline (pendrive guardado). Se a chave se perder, os computadores já instalados não recebem mais atualizações e precisam ser reinstalados à mão.
5. Depois de cadastrar a chave no GitHub (passo 4), apague `scale-app-updater.key` do computador. Nunca coloque a chave no repositório, em conversa ou e-mail.

### 4. Environment `scale-release` no GitHub

1. No repositório: **Settings → Environments → New environment** e o nome `scale-release`.
2. Marque **Required reviewers** e escolha quem aprova cada release (pelo menos você).
3. Em **Deployment branches and tags**, escolha **Selected branches and tags** e adicione a regra de tag `scale-app-v*`.
4. Em **Environment secrets**, crie:
   - `TAURI_SIGNING_PRIVATE_KEY`: o conteúdo inteiro do arquivo `scale-app-updater.key`.
   - `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`: a senha escolhida no passo 3.
5. Em **Environment variables**, crie `SCALE_UPDATER_PUBKEY` com o conteúdo do arquivo `scale-app-updater.key.pub` e `SCALE_UPDATE_BASE_URL` com o valor `https://downloads.<domínio>/scale-app` (sem barra no final).

### 5. Endereço do programa da balança na API (EasyPanel)

A tela de balanças do sistema mostra o botão de baixar o programa da balança, com a versão e o SHA-256. Quem lê o arquivo `download.json` no host de downloads é a API, então só a API precisa saber o endereço (ADR 0010).

1. No EasyPanel, abra o serviço da **API** (não o do frontend) e vá em **Environment**.
2. Acrescente `SCALE_APP_DOWNLOAD_BASE_URL` com **o mesmo valor** de `SCALE_UPDATE_BASE_URL` do passo 4: `https://downloads.<domínio>/scale-app`, com `https://` e sem barra no final.
3. Salve e faça o deploy da API. Se o valor não começar com `https://` ou terminar em barra, a API não sobe e o log diz "invalid environment variable". Corrija o valor e faça o deploy de novo.
4. Sem a variável, o botão de download não aparece na tela de balanças. Com a variável e antes da primeira release publicada, a tela diz que ainda não há programa publicado.
5. Não crie regra de CORS no bucket: o navegador não lê o host de downloads, só abre o link do instalador.

### 6. Conferência

- Avise o Maestro quando os passos 1 a 5 estiverem prontos. A primeira release de teste é uma tag `scale-app-vX.Y.Z` depois que o app (D3) existir; o job espera sua aprovação no environment antes de usar a chave.
- A publicação dos arquivos no bucket é manual até a etapa de upload automático ser adicionada (veja "Releasing a version", passo 6).

## Rollback and recovery

- **Bad release (app still starts):** publish a new higher version with the fix; the app only moves forward. Quick brake: restore the previous version's `download.json` and then its `latest.json` (both kept in its version folder) to `scale-app/`, so computers that have not updated yet stay on the old version and the scales screen offers the old installer again. Computers already on the bad version need the fixed higher version.
- **Bad release (app does not start):** the installer is per-user and unsigned; reinstall the previous `*-setup.exe` by hand over it. Because the local queue is in `%LOCALAPPDATA%\SCVC\Balanca\balanca.db`, a reinstall keeps it.
- **Lost key:** see Rotation and loss above.
- The CI run, tag, and artifact name record the source commit and artifact identity of every release; keep `SHA256SUMS` with the published files.
- **A wrong `download.json`:** an invalid one makes the API answer `502`, and the scales screen shows its error state with "Tentar de novo"; one published before its installer offers a link that fails. Installed apps are not affected (they read `latest.json`). Upload the missing file or restore the previous version's `download.json`.

## Open questions

1. Resolved by the user: the update host above is approved; the user creates the bucket, the domain, and the environment `scale-release` with its two secrets, and keeps the updater key backup (steps in "Passo a passo para o dono").
2. Resolved: see 1.
3. D3: confirm the `src-tauri` package name, the config path, and the `app/ui` layout the workflow assumes.
4. D2/D0: the SQL Server version to use in CI (facts item 2) and the environment variable names for the test database.
5. A repository update bot for the SHA-pinned actions and the Tauri CLI version: none exists in the repo today (`.github/` is new); asking whether to add Dependabot or Renovate config.
6. Authenticode (Q-13) changes the `windows-build` and `release` jobs (a signing step and its secrets) before a second customer installs the app.
