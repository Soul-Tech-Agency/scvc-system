# Baixar o programa da balança

**Not a route.** A dialog opened by a button of the scales list, `/balanca/balancas` (`scales.md`); nothing on the scale form in this slice. · **Layout:** App · **Users:** whoever sees the scales list (owner or `scale:read`); no permission of its own · **Company kind:** grain merchant only (the list is) · **Request:** user, 2026-10-31.

Rules: `desktop/scale-app/docs/release.md` (update host, approved 2026-10-28), `docs/adr/0006-scale-desktop-app.md` Decision 11 (the first installer comes from the host with its SHA-256 next to it), and **`docs/adr/0010-scale-program-download.md`** (the web reads `GET /scale-program` of the API; no CORS, no variable in the web; branch `build/scale-download-contract`). Patterns: `design-system.md` 6.5, 8, 9. Acceptance criteria: `docs/product/features/scale-app-download.md` (AC-1 to AC-13, branch `build/scale-download-spec`); the PO accepted the dialog opened by a button on the screen, provided the button exists in the empty state and works at 360 px.

## Purpose

Let the person who sets up a scale download the Windows program that reads it and sends its tickets (the scale app, #62), and check that the file is the right one. Not in scope: the signature of the installer (Authenticode) and publishing a release.

## Where the button is

One shared piece (`ScaleProgramDownload`: a trigger button plus the dialog below), two places (AC-9, AC-10):

| Place | How | Why |
|---|---|---|
| **Scales list**, `PageHeader` actions | `outline` `Button`, icon `Download`, text **"Baixar programa da balança"**, left of "Nova balança" (the primary stays the only filled button) | The first place a person looks for "the program" |
| **Scales list, empty** (`Empty` "Nenhuma balança cadastrada") | the same `outline` button under "Cadastrar balança" | A company that starts here needs both |

No button in the row menu (it is not about one row), none on the scale form in this slice (the PO's out of scope; a later slice may add it beside "Identificador da balança"), and the button is never behind the row actions (AC-9). **When the API answers `not_configured` the button and the dialog do not exist** (see "Where the data comes from"): no disabled button, no empty space, no broken link. A member who cannot open the list never sees it (AC-7); a farm gets the screen's "not available" state and no download (AC-8).

On a phone (360 px) the header buttons stack full width under the title, "Nova balança" first, then "Baixar programa da balança" (44 px each).

## Visibility

The button follows the API's answer, not a setting of the web: `not_configured` hides it everywhere; any other answer (`available`, `not_published`, an error) shows it, so the person always has a way to see why there is nothing to download. While the first answer is pending the button is not drawn (no flash, no layout shift: the header actions keep their place for "Nova balança" alone); it appears when the answer is known.

## Dialog "Programa da balança"

`Dialog` (modal), `max-w-lg`; on 360 px it is full width with its own scroll and its actions stacked. The content is the answer the list already read; opening the dialog asks the API again (fresh answer, AC-12), showing the previous one meanwhile if there is one, else the loading state.

```
+--------------------------------------------------+
| Programa da balança                          (x) |
| Instala no computador da balança e envia os      |
| tickets dela para o sistema.                     |
|                                                  |
| Versão 1.2.0                                     |
|                                                  |
| SHA-256 do instalador                            |
| 3b7c…e91f (64 caracteres, font-mono)  [ Copiar ] |
| Depois de baixar, confira se o SHA-256 do        |
| arquivo é este. No PowerShell:                   |
|   Get-FileHash .\NOME-setup.exe                  |
|                                                  |
| (i) Só para Windows. Instale no computador       |
| onde roda o programa da balança. ...             |
|                                                  |
|                       [ Fechar ] [ Baixar ]      |
+--------------------------------------------------+
```

- **Title** "Programa da balança"; description "Instala no computador da balança e envia os tickets dela para o sistema."
- **Version:** "Versão {x.y.z}" (`version`), plain text.
- **SHA-256:** label "SHA-256 do instalador"; the 64 hex characters in `font-mono`, `break-all`, selectable text (never an image); button "Copiar" (`outline`, `sm`, says "Copiado" for 3 seconds; polite status "SHA-256 copiado."). On 360 px "Copiar" is full width under the value. Under it, `text-muted-foreground`: "Depois de baixar, confira se o SHA-256 do arquivo é este." and the command `Get-FileHash .\{arquivo}` in `font-mono` (the file name is the installer's). Nothing is checked by the web; the person does it.
- **Note (Windows):** `Alert` `info` (icon `Info`), no title: "Só para Windows 10 ou mais novo, de 64 bits. Instale no computador onde roda o programa da balança, não neste." Second sentence, **only while the installer has no Microsoft signature (remove it when signing is done):** "Como o instalador ainda não é assinado, o Windows pode mostrar o aviso «O Windows protegeu o computador». Escolha «Mais informações» e «Executar assim mesmo» se o SHA-256 conferir."
- **Actions:** "Fechar" (`outline`) and **"Baixar"** (primary, icon `Download`) as a link (`Button asChild` with `<a href download rel="noopener">`) to the installer's `url` read from the manifest. Its accessible name: "Baixar programa da balança, versão {x.y.z}, para Windows". The installer opens in the browser's own download; the dialog stays open, so the person can copy the SHA-256 after.
- The "Baixar" link is the API's `url` as given (`href`), never fetched by the web; the API has already checked that it is `https` and on the downloads host. The file name in the `Get-FileHash` hint is the API's `file`.

## Where the data comes from

ADR 0010: the web calls **`GET /scale-program`** (`weighing_scale_program_get`, generated client; session, `scale:read`; same body for every company; `Cache-Control: no-store`). TanStack Query, `staleTime` 5 minutes, one retry at most; the list's visibility decision uses the query on load, the dialog refetches on open and on "Tentar de novo". The web never calls the downloads host, so there is no CORS and no variable in the web.

| API answer | The screen |
|---|---|
| `200` `status: not_configured` | no button, no dialog, no note (AC-4); the API did not touch the host |
| `200` `status: not_published` | button shown; the dialog says "Ainda não há programa publicado" (AC-13) |
| `200` `status: available` (`version`, `file`, `url`, `sha256`) | the dialog shows the version, the SHA-256 with "Copiar", the note, and "Baixar" (link to `url`) |
| `502 gateway_error`, a network error, a timeout, or an answer that does not match the type | the dialog's error state with "Tentar de novo" (AC-5); no version, no SHA-256, no "Baixar" |
| `401` / `403` / `400 company_required` | as every screen of the app (session ended, no permission, no company); the button is not drawn | 

"Baixar" and the SHA-256 come together or not at all: the API only answers `available` with both (ADR 0010 Decision 2; ADR 0006 Decision 11). The list never waits for this read (AC-6): the table shows as always and the button appears when the answer arrives.


## States and texts

| State | What the user sees |
|---|---|
| `not_configured` | no button, no dialog (see above) |
| Loading (dialog opened before the answer, or reopening with nothing known) | the real title and description; "Versão" and "SHA-256" as `Skeleton` lines; no "Baixar" (a `Skeleton` button, 44 px); `aria-busy` on the body |
| Ready | as drawn |
| No release published yet (AC-13: `not_published`) | `Alert` `info`: title "Ainda não há programa publicado", text "Peça ao suporte para publicar a primeira versão." No "Baixar", no SHA-256; "Fechar" only. Not an error |
| Error reading the version (`502`, network, timeout) | `Alert` `destructive`, title "Não foi possível ver a versão do programa", text "Confira a internet e tente de novo. Se continuar, avise o suporte." and the button "Tentar de novo" (reads again; disabled while it reads). No "Baixar" and no SHA-256 |
| Copied | "Copiado" on the button for 3 seconds; polite status "SHA-256 copiado." |
| Download | nothing in the app: the browser downloads; no success message |

Failure recovery is "Tentar de novo" or closing; there is nothing to cancel and nothing to submit twice (a link, and a read that is disabled while it runs).

## Accessibility

- A modal `Dialog` (Radix): focus goes to the first focusable element (the "Copiar" button, or "Fechar" while loading), Esc closes, and focus returns to the button that opened it (the list's or the empty state's).
- Reading order: description, version, SHA-256 and "Copiar", the check hint, the note, the actions. The version and the SHA-256 are text, so a screen reader reads them; the 64 characters can be read in groups with `<span>`s of 8 characters separated by a visually hidden space (the copy keeps them whole).
- The state changes (loading to ready, error) are in a polite `role="status"`; the error `Alert` is `role="alert"`.
- The `Info` icon is decorative; the note is words. Touch targets 44 px on a phone; no horizontal scroll at 320 px (`break-all` on the hash and the command).

## Open points

1. **Data source: decided** (ADR 0010): the API endpoint above; no open point about CORS, the address, or the manifest key remains for the screen.
3. **The Windows warning sentence** is accepted by the PO and leaves when the installer is signed.
3b. **Dialog and AC-6/AC-9/AC-10.** The list never waits for the version; the button is on the screen once the answer is known, full width under the title on 360 px, and it exists in the empty state.
4. **Installer file name (AC-11)** is the release pipeline's (`download.json` of ADR 0010 Decision 1); it carries the version.
5. **Visibility (AC-7).** Whoever opens the list sees the button (Maestro's default). If the PO wants only `scale:update` or the owner, only the condition changes.
6. **A manual** for the technician (the steps after installing) is not specified.
