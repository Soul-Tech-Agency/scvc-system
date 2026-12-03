# Download the scale program from the scales screen

**Status:** ready (slice 1) · **Owner:** Product Owner (this document) · **Modules:** frontend `weighing` (the scales screen); the scale-app release (what the download host serves) · **Company kinds:** `GrainMerchant` (as the screen) · **Backlog:** #62 (the desktop scale app); the backlog line is added later by the Maestro · Rules: [Scales screen](../../../frontend/docs/design/screens/weighing/scales.md), [Scale form](../../../frontend/docs/design/screens/weighing/scale-form.md), [Update host](../../../desktop/scale-app/docs/release.md) (worktree `wt/scale-app`), [ADR 0006, Decision 11](../../../docs/adr/0006-scale-desktop-app.md) (worktree `wt/scale-app`)

## Problem

The scale program (Windows desktop app, #62) is installed on the computer next to the scale. Today nobody tells the owner where to get it. The first installer must come from our own public release repository, over HTTPS, with its SHA-256 next to it (ADR 0006, Decision 11), and the user asked (2026-10-31) for a button on the scales screen to download it.

## Decisions

| Topic | Decision | Source |
|---|---|---|
| Where the file is hosted | a public GitHub repository of releases (`LvDias/scvc-balanca-releases`): per version, the installer, `SHA256SUMS`, and the manifests (`latest.json`, `download.json`) | confirmed (user, 2026-10-31; replaces the bucket and domain of 2026-10-28), ADR 0010 Amendment 1 |
| First installer | downloaded from our host with the SHA-256 beside it | confirmed (ADR 0006, Decision 11) |
| Signing (Authenticode) and publishing a release | out of scope here; publishing needs the user's go | confirmed (user) |
| Who sees the button | whoever already sees the scales screen (owner or `scale:read`) | decided by the user 2026-11-27, Phase 0 review, P-096 (was a Maestro default) |
| What it shows | the version and the SHA-256, and a note that it is for Windows, on the scale's computer | decided by the user 2026-11-27, Phase 0 review, P-096 |
| No download address configured | no button and no link; nothing broken on the screen | decided by the user 2026-11-27, Phase 0 review, P-096 |

## User stories

- As the owner, I want to download the scale program from the scales screen, so that I install it on the scale's computer without asking anyone for a link.
- As the person installing, I want to see the version and the SHA-256, so that I check the file I got is the one we published.

## Acceptance criteria

Texts in pt-BR; the exact layout and wording are the Product Designer's.

- **AC-1** Given the download address is configured and the latest version can be read, when a user who sees the scales screen opens it, then a button "Baixar programa da balança" is on the screen with the version ("Versão X.Y.Z") and the SHA-256 of that installer, and the button downloads that version's installer (`.exe`) from the release host.
- **AC-2** Given the button is shown, then a note says it is a Windows program for the scale's computer, not the one in use ("Só para Windows 10 ou mais novo, de 64 bits. Instale no computador onde roda o programa da balança, não neste."). While the installer has no Microsoft signature, the note adds: "Como o instalador ainda não é assinado, o Windows pode mostrar o aviso «O Windows protegeu o computador». Escolha «Mais informações» e «Executar assim mesmo» se o SHA-256 conferir." The sentence leaves when the installer is signed.
- **AC-3** Given the SHA-256 is shown, then it is the one published in `SHA256SUMS` for that very installer, can be copied (feedback "SHA-256 copiado."), and is readable on a phone without breaking the page width.
- **AC-4** Given the download address is not configured in the web, then there is no button, no link, no note, and no request to the download host; the rest of the screen is unchanged.
- **AC-5** Given the address is configured but the version cannot be read (host unreachable, `latest.json` invalid, `SHA256SUMS` missing or without a line for that installer, or an installer address outside the configured one), then there is no download button and no SHA-256 (never a link without its checksum, never a made-up version); an error shows the single text: title "Não foi possível ver a versão do programa", text "Confira a internet e tente de novo. Se continuar, avise o suporte.", and the action "Tentar de novo"; the scales list still works.
- **AC-13** Given the address is configured and no release was published yet (`latest.json` does not exist, 404), then there is no download button and no SHA-256, and the screen says it is not an error: title "Ainda não há programa publicado", text "Peça ao suporte para publicar a primeira versão."
- **AC-6** Given the version is being read, then the screen does not wait for it: the scales list shows as today, and the download area shows a placeholder until the result (a slow host never blocks the list).
- **AC-7** Given a user who cannot open the scales screen (no owner role and no `scale:read`), then nothing changes: the screen answers as today (no permission) and shows no download. Given a user with only `scale:read`, then they see and use the button (the program is not company data).
- **AC-8** Given a farm company (the screen is not available), then there is no download anywhere else; the screen's "not available" state is unchanged.
- **AC-9** Given a screen of 360 px, then the button is full width under the title, with the version, the SHA-256, and the note under it; there is no horizontal scroll, and the button is reachable without opening the row actions.
- **AC-10** Given the screen has no scale yet (empty state), then the download is still offered (the program is installed before the first scale sends a ticket), without competing with "Cadastrar balança".
- **AC-11** Given the download starts, then the file name carries the version, and no data of the company or the user is sent to the host (the download is public and the same for every company).
- **AC-12** Given the download host publishes a new version, then the next time the screen is opened it shows that version (no stale version kept past one reload).

## Out of scope

- Authenticode signing and the SmartScreen warning (ADR 0006: unsigned; the user accepted the warning). The SmartScreen sentence in AC-2 is decided (2026-10-31, PO proposal) and is removed when signing is done.
- Creating the public release repository and the publishing token (the user), and publishing a release (needs the user's go).
- Download counts, older versions on the screen, other platforms, and the app's own update (the app updates itself).
- The scale form (`scale-form.md`): no download there in this slice. If the Product Designer finds it useful beside the "Identificador copiado" step of the automation, it is a later slice.

## Open questions

None that depend on the user. The defaults above are the Maestro's proposals and stay "proposal" until the user says otherwise.

## Notes for the team

- Architecture: ADR 0010 (accepted) — the web reads `GET /scale-program`, not the host. Mapping: AC-4 = answer `not_configured` (the host is not called); AC-5 = 502 or a network error; AC-13 = `not_published`; AC-7 = 403 without `scale:read`; AC-11 holds because the API sends no company data to the host.

- Product Designer: place the area on `scales.md` (and the empty state, AC-10), 360 px included. Required texts are above.
- Software Architect / frontend: the web needs a way to know the version and the SHA-256 without anything company-specific (AC-4, AC-5, AC-11, AC-12). Whether the browser reads the host directly (cross-origin permission on the host) or another way is a technical decision. `latest.json` today has the version and the updater signature; the SHA-256 is in `SHA256SUMS`: the team decides how both reach the screen. Any change this needs in what the release publishes belongs to the scale-app release owner.
- QA: AC-4 and AC-5 are the cases most likely to be missed (no address; host down); AC-7 per permission.
- Dependencies: the screen exists (`scales.md`); a real download needs the public release repository and a published release (the user), but the slice can be built and tested without them (AC-4, AC-5).
