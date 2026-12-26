# Scale app: build, release, and update host (GitHub Releases)

**Owner:** DevOps (slice D4) · **Status:** skeleton; completed after D3 · **Decision:** [ADR 0006](../../../docs/adr/0006-scale-desktop-app.md) Decisions 11 and 12, [ADR 0010](../../../docs/adr/0010-scale-program-download.md) Decision 1 (`download.json`) and Amendments 1 (host: GitHub Releases) 2 (this repository, `GITHUB_TOKEN`) and 3 (publishing in an installers repository) · **Workflow:** `.github/workflows/scale-app.yml`

User decisions this follows: Tauri 2 with a Rust core; automatic daily signed updates from the GitHub Releases of this repository, `Soul-Tech-Agency/scvc-system`, public on purpose (decision 2026-12-11, replacing the binaries-only repository of 2026-10-31, which had replaced the bucket and `downloads.<domain>`); installer unsigned (no Authenticode) for now. Items marked **ASSUMPTION** wait for D1, D2, D3, or the scale computer's facts; nothing below was verified against a real workspace yet.

## What the workflow does

| Job | Runs on | When | What |
|---|---|---|---|
| `linux-tests` | `ubuntu-24.04` + SQL Server service container | every push/PR touching `desktop/scale-app/**`, `backend/openapi.json`, the workflow, or the release script | the release scripts' tests (`.github/scripts/test_*scale_release.py`), `cargo fmt --check`, `clippy -D warnings`, `cargo test` of every crate except the Tauri one, then the UI's lint/typecheck/test when `app/ui` has a `pnpm-lock.yaml` |
| `windows-build` | `windows-2022` | same | `cargo test --workspace`, then `cargo tauri build --bundles nsis` **without** the updater signature; uploads the unsigned installer and its SHA-256 (14 days) |
| `windows-install-smoke` | `windows-2022` (fresh runner) | after `windows-build` | installs the unsigned installer with `/S` per user, checks files, version, HKCU uninstall and `Run` entries, nothing machine-wide, the `--pending-count` / `--forget-credentials` exit codes, runs the app hidden for about 20 s (no outbound connection before setup), a second launch (one process), uninstalls with the app running, checks the data folder is kept and a reinstall finds it; the job summary names the QA-plan cases covered and not covered (`.github/scripts/windows-install-smoke.ps1`). `release` needs it |
| `release` | `windows-2022`, environment `scale-release` | tag `scale-app-vX.Y.Z` only | checks the tag equals `tauri.conf.json`'s version, builds with `createUpdaterArtifacts`, signs with the updater key, writes `SHA256SUMS`, `download.json`, and `latest.json` next to the installer and its `.sig` in `scale-app-vX.Y.Z/` and checks them (`.github/scripts/scale_release.py`, steps 4 and 5 below), uploads them as a CI artifact (90 days) |
| `publish-elsewhere` | `ubuntu-24.04`, environment `scale-release` | after `release`, tag only, and only when `SCALE_UPDATE_BASE_URL` names another repository; skipped today | publishes the five files as a GitHub Release of that repository, with `SCALE_INSTALLERS_TOKEN` (see "Publishing in an installers repository") |
| `publish` | `ubuntu-24.04`, environment `scale-release` | after `release` (and `publish-elsewhere`, when it runs), tag only; skipped when the version goes only to another repository | publishes the five files as a GitHub Release of this repository with the workflow's `GITHUB_TOKEN` (`permissions: contents: write` on this job only): draft release on the existing tag, upload (installer, `.sig`, `SHA256SUMS`, `download.json`, `latest.json` last), read-back check, then publish and mark latest (`.github/scripts/publish-scale-release.sh`, step 6 below) |

Until `desktop/scale-app/Cargo.toml` (and, for Windows, `app/src-tauri/tauri.conf.json`) exists, each job passes with a notice and does nothing, so the workflow can land before D1 and D3.

Only `publish` and `publish-elsewhere` write outside the CI run, only on a `scale-app-v*` tag, and only after a reviewer of the environment approved that job itself (each asks for its own approval after `release`). Nothing is published by a push to a branch or a pull request. Every other job keeps the workflow's `permissions: contents: read`.

**Latest rule.** Only the scale app's releases (`scale-app-vX.Y.Z`) may be marked "latest" in this repository, because the API and the updater read `<B>/latest/download/…`. Any other release in this repository must be created with `--latest=false` (and never be edited to latest); otherwise the scales screen answers `502` and the updater finds no `latest.json`.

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
| `SCALE_UPDATE_BASE_URL` | variable | environment `scale-release` | `https://github.com/Soul-Tech-Agency/scvc-system/releases` (no trailing slash). It is where the built app looks for updates **and** the repository that receives the version. The job derives the updater endpoint `<value>/latest/download/latest.json` and each asset URL `<value>/download/scale-app-vX.Y.Z/<file>`; it fails if unset, not `https://github.com/<owner>/<repo>/releases`, or ending in `/`. The API's `SCALE_APP_DOWNLOAD_BASE_URL` has the same value |
| `SCALE_RELEASE_ALSO_HERE` | variable | environment `scale-release` | optional; `true` also publishes the version in this repository when `SCALE_UPDATE_BASE_URL` names another one (the transition). Unset or `false`: only the repository of the address. Any other value fails the release |
| `SCALE_INSTALLERS_TOKEN` | secret | environment `scale-release` | only when `SCALE_UPDATE_BASE_URL` names another repository: a fine-grained token of that repository alone, **Contents: Read and write** |
| `SCALE_MSSQL_IMAGE` | variable | repository | optional SQL Server image for the Linux job |

No personal token publishes the release in this repository: `publish` uses the workflow's own `GITHUB_TOKEN`, with `contents: write` granted to that job only.

The public half of the key is not a secret. `tauri.conf.json` keeps the literal `SET_BY_RELEASE_PIPELINE` in `plugins.updater.pubkey` and `endpoints`; only the `release` job replaces both (`--config` with `SCALE_UPDATER_PUBKEY` and `<SCALE_UPDATE_BASE_URL>/latest/download/latest.json`) and fails if the placeholder is still in the settings or in the built `scvc-balanca.exe`, or if the built app does not hold that address. The installer of `windows-build` (CI artifact) keeps the placeholder on purpose: it never updates itself and ships a `NOT-FOR-INSTALLATION.txt`.

### Creating the updater key (once, by the user or the owner, on a trusted machine)

1. `cargo tauri signer generate -w scale-app-updater.key` and choose a password.
2. Put the private key file's contents and the password in the two environment secrets; give the public key to D3 for `tauri.conf.json`.
3. Store the private key and password in the team's password manager as a backup, then delete the local file. Never commit it, paste it in a chat, or add it to the repository's regular secrets.

**Rotation and loss.** The public key is baked into every installed app. Rotating requires publishing one update signed with the **old** key that carries the new public key; if the old key is lost, installed apps cannot be updated and must be reinstalled by hand (a visit or a remote session). So the backup is mandatory, and the key is never regenerated "to try".

## Releasing a version

1. D3's owner bumps the version in `tauri.conf.json` (and the crate versions) in a PR; CI is green.
2. After merge, tag the merge commit: `git tag scale-app-vX.Y.Z && git push origin scale-app-vX.Y.Z` (push needs the user's authorization, as for any push).
3. The `release` job waits for the environment's reviewer, then builds. It stops if the tag and `tauri.conf.json` disagree or the key or the base URL is missing or malformed (the write permission is used only by `publish`). After `release` finishes, the `publish` job asks for its own approval of the environment `scale-release`, and the reviewer approves it again.

   **Reviewer checklist, before approving either job:** confirm that the tag's commit is on `main` (`git fetch origin && git merge-base --is-ancestor scale-app-vX.Y.Z origin/main && echo on-main`, or the commit page on GitHub shows `main`). If it is not, reject the run.
4. The `scale-app-release-X.Y.Z` artifact (90 days) holds one folder, `scale-app-vX.Y.Z/`: `*-setup.exe`, `*-setup.exe.sig`, `SHA256SUMS`, `download.json`, `latest.json`. These are exactly the assets of the GitHub release. NSIS names the installer after `productName` (`SCVC Balança_X.Y.Z_x64-setup.exe`, with a space and a `ç`); `write` copies it, and its `.sig`, to the fixed ASCII name `scvc-balanca_X.Y.Z_x64-setup.exe`, because GitHub rewrites such names and the read-back would fail. The `.sig` signs the content, not the name, so it stays valid; `download.json`, `latest.json`, and `SHA256SUMS` use the new name. The check requires `^[A-Za-z0-9._-]+-setup\.exe$`.
5. The job checks the files before publishing and `publish` checks them again; to check the artifact by hand (any machine with Python 3): `python .github/scripts/scale_release.py check --dist <artifact folder> --version X.Y.Z --base-url https://github.com/Soul-Tech-Agency/scvc-system/releases`. It must print `ok`. It checks:
   - the folder holds exactly those five files;
   - `SHA256SUMS` has one line, for the installer, equal to the file's SHA-256;
   - `download.json` is `{schema: 1, version, file, url, sha256}` and nothing else: `sha256` equals the `SHA256SUMS` line and the file (lowercase hex), `version` equals the tag, `file` ends in `-setup.exe`, `url` is `<base URL>/download/scale-app-vX.Y.Z/<file>` (by tag, never `latest`);
   - `latest.json` has the tag's `version`, the same `url`, and a non-empty `signature` equal to the `.sig` file's contents.
6. `publish` (`.github/scripts/publish-scale-release.sh`, `GH_TOKEN` = the workflow's `GITHUB_TOKEN`, `--repo` = this repository), in this order:
   1. stops if any release for the tag (even a draft) already exists: assets are never replaced, a fix is a higher version (a draft left by a failed run is deleted by hand, never by the job). The tag itself exists already: it started the run;
   2. creates the release as a **draft** on that existing tag (`--verify-tag`, no `--target`, `--latest=false`); if the job lacks `contents: write`, it fails here with that message;
   3. uploads the installer, then its `.sig`, `SHA256SUMS`, `download.json`, and `latest.json` **last**;
   4. downloads the draft's assets with the token, compares them byte by byte with the build's files, and runs the check above on them;
   5. only then `gh release edit scale-app-vX.Y.Z --draft=false --latest`: nothing is visible before this, so no reader sees a manifest without its installer;
   6. without the token, reads `<base>/latest/download/download.json` and checks its `version` (retries for about a minute). A mismatch fails the job; the release stays published and the owner investigates.
   The releases are never marked prerelease, so `latest` resolves to them (see the latest rule above). Required: the repository's release immutability setting is on (Settings → General → Releases), so a published release's assets cannot change even with a write token.
7. QA [Desktop Applications] installs N-1 and confirms it updates to N, and that a tampered package is refused (ADR 0006 Decision 12, desktop QA).

The first installer for a new computer is the `*-setup.exe` of the latest release, downloaded from the host with its SHA-256 shown next to it (ADR Decision 11).

## Update host: GitHub Releases of this repository (ADR 0010 Amendments 1 and 2)

User decision 2026-12-11: the host is the GitHub Releases of this repository, `Soul-Tech-Agency/scvc-system`, which is public on purpose (code, history, and docs visible is intentional). It replaces the separate binaries-only repository and the personal token of 2026-10-31, both retired (ADR 0010 Amendment 2); no release was ever published there.

| What | URL (`<B>` = `https://github.com/Soul-Tech-Agency/scvc-system/releases`) |
|---|---|
| a version's assets | `<B>/download/scale-app-vX.Y.Z/<file>` (immutable per tag) |
| `download.json`, read by the API | `<B>/latest/download/download.json` |
| `latest.json`, the updater endpoint (`plugins.updater.endpoints`) | `<B>/latest/download/latest.json` |
| `url` in `download.json` and in `latest.json` | `<B>/download/scale-app-vX.Y.Z/<installer>` (by tag, so the file always matches its hash and signature) |

- The release's tag is the tag that started the run, `scale-app-vX.Y.Z`. GitHub decides the cache headers; the CDN serves only the per-tag files.
- GitHub answers an asset with a `302` to its CDN. The updater (reqwest's default policy) and the browser follow it; the API follows it under the host allowlist of the ADR. Step 7 above (N-1 updates to N) is the check against GitHub.
- Whoever can write releases in this repository can publish an installer that a person downloads for a first install; updates stay protected by the updater signature (a compromised repository can withhold updates but cannot push one). The workflow's write token exists only in the `publish` job, which runs only after a reviewer of the environment approved that job, and expires with the job; there is no personal token to renew.

## Publishing in an installers repository (ADR 0010 Amendment 3)

The versions can go to another public repository that holds only installers. Nothing changes while `SCALE_UPDATE_BASE_URL` keeps this repository's address.

| `SCALE_UPDATE_BASE_URL` | `SCALE_RELEASE_ALSO_HERE` | The built app looks for updates at | Published in |
|---|---|---|---|
| this repository (today) | any | this repository | this repository |
| the installers repository | `true` (the transition) | the installers repository | the installers repository, then this one |
| the installers repository | unset or `false` (after it) | the installers repository | the installers repository |

**The transition is one version, T, published in both.** The address is baked into each installed app, so a computer changes address only by installing a version that carries the new one. An app at T-1 reads this repository, finds T, installs it, and from then on reads the installers repository, where T is the latest too (same version, nothing to install). The next version goes only there.

- One build, one signature: both releases hold the same installer, `.sig`, and `SHA256SUMS`, byte for byte. Only the addresses inside `download.json` and `latest.json` differ, each naming its own repository, because the API refuses a `url` outside its base address. The updater key (`TAURI_SIGNING_PRIVATE_KEY`, `SCALE_UPDATER_PUBKEY`) does not change.
- `publish-elsewhere` runs first: when this repository offers T, the address it leads to already answers. If it fails, nothing is published here.
- If `publish` fails after it, use **Re-run failed jobs**: only `publish` runs again. "Re-run all jobs" would stop, because the installers repository already has the release.
- T stays "latest" in this repository, for a computer that was off during the transition: it installs T when it is turned on, then the current version. Do not remove T or make it unreadable while any computer is below T; such a computer would then need a reinstall by hand.
- In the installers repository the release creates the tag on the default branch, so it needs one commit (a `README.md`). The job stops before any draft if the repository is not public, or already has the tag or a release for it. The latest rule and release immutability apply there too. Never rename or delete that repository: its address is baked into the installed apps.
- Rollback marks N-1 as latest in the repository the computers read: during the transition, in both. A computer already at T reads only the installers repository, so N-1 there must exist: for T itself the way back is a higher version.
- **`SCALE_INSTALLERS_TOKEN`, least rights:** fine-grained personal access token; resource owner = the owner of the installers repository; **Only select repositories** = that one; **Contents: Read and write** (Metadata: Read-only comes with it) and nothing else; with an expiry. It cannot write in this repository, and it is given only to the last step of `publish-elsewhere`. When it is missing or expired, `publish-elsewhere` stops before any draft and nothing is published here either: set or renew it and use **Re-run failed jobs**. Before it is created, `scale-release` must have required reviewers and accept only `scale-app-v*` tags, and creating those tags must be restricted: without them, whoever can push a branch can use it.
- **The API's `SCALE_APP_DOWNLOAD_BASE_URL`** changes to the new address only **after** T is published there; before that the scales screen says that no program is published. Until it changes, the screen keeps offering T from this repository.

**By hand, no job checks it:** the `release` and Windows jobs run only when a release is made, so before relying on the transition: (1) the `release` job reached the end, with its check of the address in the built app; (2) a computer at T-1 updates to T by itself, its settings and queue kept; (3) the first version after T, published only in the installers repository, reaches that computer; (4) the scales screen downloads the installer after the API's address changes, and its SHA-256 matches.

## Passo a passo para o dono (pt-BR)

Decidido pelo usuário em 2026-12-11: o programa e os arquivos de atualização ficam nas Releases deste repositório, `Soul-Tech-Agency/scvc-system` (público de propósito). Não há bucket, domínio, DNS nem token pessoal. ✅ = já feito pelo usuário.

### 1. ✅ Chave de assinatura das atualizações (feito)

A chave foi gerada, e a chave privada e a senha foram cadastradas no environment (passo 3). **Confirme apenas o backup:** o arquivo da chave privada e a senha no gerenciador de senhas e, de preferência, uma segunda cópia offline. Se a chave se perder, os computadores já instalados não recebem mais atualizações e precisam ser reinstalados à mão. Depois do backup, apague `scale-app-updater.key` do computador. Nunca coloque a chave no repositório, em conversa ou e-mail.

### 2. Releases neste repositório `Soul-Tech-Agency/scvc-system`

1. ✅ O repositório é público.
2. **Obrigatório:** em **Settings → General → Releases**, ligue a **imutabilidade de releases** (release immutability), para que os arquivos de uma release publicada não possam mudar. Faça isso antes da primeira release.
3. Recomendado: em **Settings → Rules → Rulesets**, crie um ruleset de tag para `scale-app-v*`: só administradores podem criar essas tags (bypass só para admins, com **Restrict creations**), e **Restrict updates** e **Restrict deletions** ligados.
4. Não crie releases do programa da balança à mão: o job cria o rascunho e publica.
5. Só as releases do programa da balança (`scale-app-vX.Y.Z`) podem ser marcadas como "Latest". Qualquer outra release neste repositório é criada com `--latest=false` (na tela: desmarque **Set as the latest release**).

### 3. Permissão do job de publicação (sem token pessoal)

1. O job `publish` usa o `GITHUB_TOKEN` do próprio workflow, com `contents: write` só nele. Em **Settings → Actions → General → Workflow permissions**, qualquer opção serve: o workflow pede a permissão que precisa. Se uma regra da organização impedir, o job falha dizendo que falta `contents: write`.
2. **Falta:** o token pessoal e o repositório separado de antes foram aposentados (ADR 0010 Amendment 2). Apague o secret `SCALE_RELEASES_TOKEN` do environment `scale-release` e revogue o token pessoal no GitHub (**Settings → Developer settings → Personal access tokens**).

### 4. ✅ Environment `scale-release` no GitHub (feito)

O environment foi criado com os secrets `TAURI_SIGNING_PRIVATE_KEY` e `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` e as variáveis `SCALE_UPDATER_PUBKEY` e `SCALE_UPDATE_BASE_URL`. **Confira só:**

1. **Required reviewers** marcado (pelo menos você), que aprova cada release. Cada release pede duas aprovações: uma para o job `release` e, depois que ele termina, outra para o job `publish`. Antes de aprovar qualquer uma, confira que o commit da tag está na `main` (veja "Reviewer checklist" em "Releasing a version"); se não estiver, rejeite.
2. Com mais de um revisor, marque também **Prevent self-review**, para que quem disparou a release não a aprove sozinho.
3. Em **Deployment branches and tags**, **Selected branches and tags** com a regra de tag `scale-app-v*`.
4. **Falta:** trocar o valor de `SCALE_UPDATE_BASE_URL` para `https://github.com/Soul-Tech-Agency/scvc-system/releases`, sem barra no final. Com outro valor, o job de release falha logo no começo, dizendo o motivo.

### 5. Endereço do programa da balança na API (EasyPanel)

A tela de balanças do sistema mostra o botão de baixar o programa da balança, com a versão e o SHA-256. Quem lê o `download.json` no GitHub é a API, então só a API precisa saber o endereço (ADR 0010). **Falta fazer:**

1. No EasyPanel, abra o serviço da **API** (não o do frontend) e vá em **Environment**.
2. Acrescente `SCALE_APP_DOWNLOAD_BASE_URL` com **o mesmo valor** de `SCALE_UPDATE_BASE_URL`: `https://github.com/Soul-Tech-Agency/scvc-system/releases`, com `https://` e sem barra no final.
3. Salve e faça o deploy da API (depois de a versão da API com este endereço estar no ar). Se o valor não começar com `https://` ou terminar em barra, a API não sobe e o log diz "invalid environment variable". Corrija o valor e faça o deploy de novo.
4. Sem a variável, o botão de download não aparece na tela de balanças. Com a variável e antes da primeira release publicada, a tela diz que ainda não há programa publicado.
5. Não há CORS para configurar: o navegador não lê o GitHub, só abre o link do instalador.

### 6. Conferência

- Avise o Maestro quando os passos 3, 4 e 5 estiverem prontos. A primeira release de teste é uma tag `scale-app-vX.Y.Z` depois que o app (D3) existir; o job `release` espera sua aprovação no environment antes de usar a chave, o job `publish` pede uma segunda aprovação depois dele, e então publica sozinho nas Releases deste repositório (não há envio manual).
- Depois da primeira release, abra `https://github.com/Soul-Tech-Agency/scvc-system/releases/latest/download/download.json` no navegador: deve mostrar a versão e o SHA-256 do instalador.

### 7. Quando for usar um repositório só de instaladores

Nada disto é necessário enquanto os endereços continuarem como estão. `<dono>/<repositório>` é o repositório novo; T é a versão da transição, maior que a publicada hoje.

0. **Antes de criar o token**, confira neste repositório:
   - **Settings → Environments → `scale-release`**: **Required reviewers** marcado, com pelo menos uma pessoa;
   - no mesmo lugar, **Deployment branches and tags** em **Selected branches and tags**, só com a regra de tag `scale-app-v*`;
   - **Settings → Rules → Rulesets**: um ruleset de tag ativo para `scale-app-v*`, com **Restrict creations**, **Restrict updates** e **Restrict deletions**, e bypass só para administradores.
1. **Crie o repositório**, público, com um `README.md` (precisa ter um primeiro commit). Não coloque código nele. Depois da versão T, **nunca mude o nome dele nem o apague**: o endereço fica dentro dos programas instalados.
2. No repositório novo, em **Settings → General → Releases**, ligue a **imutabilidade de releases** antes da versão T.
3. **Crie o token** em **Settings → Developer settings → Personal access tokens → Fine-grained tokens**: em **Resource owner**, o dono do repositório novo; em **Repository access**, **Only select repositories** e só ele; em **Permissions**, **Contents: Read and write** e mais nada; com data de validade. Se o dono for uma organização, ela pode precisar aprovar o token.
4. Neste repositório, em **Settings → Environments → `scale-release`**:
   - secret `SCALE_INSTALLERS_TOKEN`: o token;
   - variável `SCALE_UPDATE_BASE_URL`: `https://github.com/<dono>/<repositório>/releases`, sem barra no final;
   - variável `SCALE_RELEASE_ALSO_HERE`: `true`.
   - **Não mexa** em `TAURI_SIGNING_PRIVATE_KEY`, na senha nem em `SCALE_UPDATER_PUBKEY`.
5. **Publique a versão T** como sempre (versão nova na `main` e tag `scale-app-vT`). São três aprovações: `release`, `publish-elsewhere` e `publish`.
6. **Confira** no navegador, sem estar logado, que os dois endereços mostram a versão T: `https://github.com/<dono>/<repositório>/releases/latest/download/download.json` e `https://github.com/Soul-Tech-Agency/scvc-system/releases/latest/download/download.json`.
7. **Na API (EasyPanel):** troque `SCALE_APP_DOWNLOAD_BASE_URL` para o mesmo valor novo e faça o deploy. Depois, baixe o programa pela tela de balanças.
8. **Espere todos os computadores das balanças chegarem à versão T** e confira a versão em cada um. Não apague a versão T deste repositório.
9. **Encerre a transição:** apague a variável `SCALE_RELEASE_ALSO_HERE`. As próximas versões saem só no repositório novo e pedem duas aprovações. Na primeira delas, confira que um computador atualizou sozinho.

Para desistir antes do passo 5, volte `SCALE_UPDATE_BASE_URL` ao valor de hoje e apague `SCALE_RELEASE_ALSO_HERE` e o secret.

## Rollback and recovery

- **Bad release (app still starts):** publish a new higher version with the fix; the app only moves forward. Quick brake: mark the previous release as latest, `gh release edit scale-app-vN-1 --repo Soul-Tech-Agency/scvc-system --latest`; the API (scales screen) and the updater see N-1 again, so computers that have not updated yet stay on the old version. Never delete or edit a published release's assets. Computers already on the bad version stay on it (no downgrade); they need the fixed higher version.
- **Bad release (app does not start):** the installer is per-user and unsigned; reinstall the previous `*-setup.exe` by hand over it. Because the local queue is in `%LOCALAPPDATA%\SCVC\Balanca\balanca.db`, a reinstall keeps it.
- **Lost key:** see Rotation and loss above.
- **Failed `publish` / draft stuck:** before step 5 nothing is visible to readers, but a **draft** release `scale-app-vX.Y.Z` may remain in this repository, and it blocks the next run (step 1 refuses a tag that already has a release). The job never deletes it. To clear it:
  1. Open `https://github.com/Soul-Tech-Agency/scvc-system/releases` (drafts show only to people with write access, marked "Draft"); read the failed run's log for the cause.
  2. Delete the draft (**Delete** on its page) and **keep the tag** `scale-app-vX.Y.Z`: it is the source tag of the run. Never delete a release that is not a draft.
  3. Fix the cause (usual ones: the job lacks `contents: write`; `SCALE_INSTALLERS_TOKEN` expired; an asset name GitHub rewrote), then **Re-run** the `publish` job of the same workflow run (the artifact lives 90 days), or tag a higher version if the build itself was wrong.
  After step 5, a failure in step 6 leaves the release published: check `latest/download/download.json` and, if wrong, mark the previous release as latest (above).
- The CI run, tag, and artifact name record the source commit and artifact identity of every release; keep `SHA256SUMS` with the published files.
- **A wrong `download.json`:** an invalid one makes the API answer `502`, and the scales screen shows its error state with "Tentar de novo". Installed apps are not affected (they read `latest.json`). Publish a higher version, or mark the previous release as latest.

## Open questions

1. Resolved by the user (2026-10-31): the host is the public GitHub repository; the environment `scale-release` and its secrets and variables exist. Changed by the user (2026-12-11): the host is the GitHub Releases of this repository (ADR 0010 Amendment 2). Pending, by the user: the new value of `SCALE_UPDATE_BASE_URL`, deleting the retired personal token's secret, the API variable `SCALE_APP_DOWNLOAD_BASE_URL`, and the updater key backup (steps in "Passo a passo para o dono").
2. Resolved: see 1.
3. D3: confirm the `src-tauri` package name, the config path, and the `app/ui` layout the workflow assumes.
4. D2/D0: the SQL Server version to use in CI (facts item 2) and the environment variable names for the test database.
5. A repository update bot for the SHA-pinned actions and the Tauri CLI version: none exists in the repo today (`.github/` is new); asking whether to add Dependabot or Renovate config.
6. Authenticode (Q-13) changes the `windows-build` and `release` jobs (a signing step and its secrets) before a second customer installs the app.
