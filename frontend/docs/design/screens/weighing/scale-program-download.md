# Baixar o programa da balança

**Not a route.** A dialog opened from `/balanca/balancas` (the list, `scales.md`) and from the edit page of a scale (`/balanca/balancas/{id}`, `scale-form.md`). · **Layout:** App · **Users:** whoever sees the scales list (owner or `scale:read`); no permission of its own · **Company kind:** grain merchant only (the list is) · **Request:** user, 2026-10-31.

Rules: `desktop/scale-app/docs/release.md` (update host, approved 2026-10-28), `docs/adr/0006-scale-desktop-app.md` Decision 11 (the first installer comes from the host with its SHA-256 next to it). Patterns: `design-system.md` 6.5, 8, 9. The acceptance criteria are the Product Owner's (written in parallel); this spec names none.

## Purpose

Let the person who sets up a scale download the Windows program that reads it and sends its tickets (the scale app, #62), and check that the file is the right one. Not in scope: the signature of the installer (Authenticode) and publishing a release.

## Where the button is

One shared piece (`ScaleProgramDownload`: a trigger button plus the dialog below), three places:

| Place | How | Why |
|---|---|---|
| **Scales list**, `PageHeader` actions | `outline` `Button`, icon `Download`, text **"Baixar programa da balança"**, left of "Nova balança" (the primary stays the only filled button) | The first place a person looks for "the program" |
| **Scales list, empty** (`Empty` "Nenhuma balança cadastrada") | the same `outline` button under "Cadastrar balança" | A company that starts here needs both |
| **Edit page of a scale**, section "Para a automação da balança" | after the identifier and the key link, a third line: `outline` `sm` button "Baixar programa da balança" with the helper "Instale no computador da balança. O programa pede este identificador e a chave de integração." | The technician has the identifier and the key on this page and needs the program next. Not shown on "Nova balança" (the section is edit-only) |

No button in the row menu (it is not about one row) and none on a phone's sticky bar. **Without the download address configured the button, the helper, and the dialog do not exist**: no disabled button, no empty space, no broken link. A member who cannot open the list never sees it.

On a phone (360 px) the header buttons stack full width under the title, "Nova balança" first, then "Baixar programa da balança" (44 px each).

## The address

The web needs the public address of the downloads host (`https://downloads.<domain>/scale-app`, `release.md`; the bucket and the domain are created by the user). It is a configuration of the web, not a value typed by a person: absent, empty, or not `https://` means "no address" (above). The name of the variable and the CORS rule of the host are open points below.

## Dialog "Programa da balança"

`Dialog` (modal), `max-w-lg`; on 360 px it is full width with its own scroll and its actions stacked. Opening it reads the version (not before: the list does not call the host on every visit).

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
- **Version:** "Versão {x.y.z}" (from `latest.json`, `version`), plain text.
- **SHA-256:** label "SHA-256 do instalador"; the 64 hex characters in `font-mono`, `break-all`, selectable text (never an image); button "Copiar" (`outline`, `sm`, says "Copiado" for 3 seconds; polite status "SHA-256 copiado."). On 360 px "Copiar" is full width under the value. Under it, `text-muted-foreground`: "Depois de baixar, confira se o SHA-256 do arquivo é este." and the command `Get-FileHash .\{arquivo}` in `font-mono` (the file name is the installer's). Nothing is checked by the web; the person does it.
- **Note (Windows):** `Alert` `info` (icon `Info`), no title: "Só para Windows 10 ou mais novo, de 64 bits. Instale no computador onde roda o programa da balança, não neste." Second sentence, **only while the installer has no Microsoft signature (remove it when signing is done):** "Como o instalador ainda não é assinado, o Windows pode mostrar o aviso «O Windows protegeu o computador». Escolha «Mais informações» e «Executar assim mesmo» se o SHA-256 conferir."
- **Actions:** "Fechar" (`outline`) and **"Baixar"** (primary, icon `Download`) as a link (`Button asChild` with `<a href download rel="noopener">`) to the installer's `url` read from the manifest. Its accessible name: "Baixar programa da balança, versão {x.y.z}, para Windows". The installer opens in the browser's own download; the dialog stays open, so the person can copy the SHA-256 after.
- The link is shown only if the `url` of the manifest is `https` and starts with the configured address; any other value is treated as a read error. The file is never fetched by the web.

## Where the data comes from

| Data | Source | Used for |
|---|---|---|
| Version and installer `url` | `{address}/latest.json` (the updater manifest: `version`, `platforms.<windows>.url`) | the version line and the "Baixar" link |
| SHA-256 | `{address}/{version}/SHA256SUMS`, the line of the installer's file name | the SHA-256 line |

Both are read with the browser (`fetch`, no credentials, cache off: `latest.json` is served `no-cache`), once per open with a short cache (TanStack Query, `staleTime` 5 minutes, no retry loop). "Baixar" is enabled only when **both** were read: an installer without the hash next to it is not offered (ADR 0006 Decision 11).

## States and texts

| State | What the user sees |
|---|---|
| No address configured | no button, no dialog (see above) |
| Loading | the real title and description; "Versão" and "SHA-256" as `Skeleton` lines; "Baixar" disabled with `Spinner`; `aria-busy` on the body |
| Ready | as drawn |
| No release published yet (`latest.json` answers 404) | `Alert` `info`: title "Ainda não há programa publicado", text "Peça ao suporte para publicar a primeira versão." No "Baixar"; "Fechar" only. Not an error |
| Error reading the version (network, other status, invalid file, `url` outside the address, hash line not found) | `Alert` `destructive`, title "Não foi possível ver a versão do programa", text "Confira a internet e tente de novo. Se continuar, avise o suporte." and the button "Tentar de novo" (reads again; disabled while it reads). No "Baixar" and no SHA-256 |
| Copied | "Copiado" on the button for 3 seconds; polite status "SHA-256 copiado." |
| Download | nothing in the app: the browser downloads; no success message |

Failure recovery is "Tentar de novo" or closing; there is nothing to cancel and nothing to submit twice (a link, and a read that is disabled while it runs).

## Accessibility

- A modal `Dialog` (Radix): focus goes to the first focusable element (the "Copiar" button, or "Fechar" while loading), Esc closes, and focus returns to the button that opened it (the list's, the empty state's, or the edit page's).
- Reading order: description, version, SHA-256 and "Copiar", the check hint, the note, the actions. The version and the SHA-256 are text, so a screen reader reads them; the 64 characters can be read in groups with `<span>`s of 8 characters separated by a visually hidden space (the copy keeps them whole).
- The state changes (loading to ready, error) are in a polite `role="status"`; the error `Alert` is `role="alert"`.
- The `Info` icon is decorative; the note is words. Touch targets 44 px on a phone; no horizontal scroll at 320 px (`break-all` on the hash and the command).

## Open points

1. **CORS of the host (Architect/DevOps).** The browser can read `latest.json` and `SHA256SUMS` from `downloads.<domain>` only if the host answers with `Access-Control-Allow-Origin` for the web's address. `release.md` does not say it. If the host will not, the alternative is a small endpoint of the API that reads both files and answers `{ version, url, sha256 }`; this spec then reads that instead and changes nothing else.
2. **Name and delivery of the address.** The name of the web variable (build time or run time) is the Architect's; the user creates the bucket and domain and sets it.
3. **The Windows warning sentence** depends on the installer being unsigned (`release.md`); it leaves with the signature. The PO decides whether the text belongs in the product.
4. **Installer file name and manifest key** (`platforms.<windows>`) are the release pipeline's; the dev reads the key from a real `latest.json` of the first release.
5. **Visibility.** Whoever opens the list sees the button (Maestro's default). If the PO wants only `scale:update` or the owner, only the condition changes.
6. **A manual** for the technician (the steps after installing) is not specified; the helper on the edit page names what the program asks for.
