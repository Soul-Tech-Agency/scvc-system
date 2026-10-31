# Baixar o programa da balança

**Not a route.** An area of the scales list, `/balanca/balancas` (`scales.md`); nothing on the scale form in this slice. · **Layout:** App · **Users:** whoever sees the scales list (owner or `scale:read`); no permission of its own · **Company kind:** grain merchant only (the list is) · **Request:** user, 2026-10-31.

Rules: `docs/product/features/scale-app-download.md` (ACs 1 to 12, branch `build/scale-download-spec`), `desktop/scale-app/docs/release.md` (update host, approved 2026-10-28), `docs/adr/0006-scale-desktop-app.md` Decision 11 (the first installer comes from the host with its SHA-256 next to it). Patterns: `design-system.md` 6.5, 8, 9. The acceptance criteria are the Product Owner's; this spec names the one each part covers.

## Purpose

Let the person who sets up a scale download the Windows program that reads it and sends its tickets (the scale app, #62), and check that the file is the right one. Not in scope: the signature of the installer (Authenticode) and publishing a release.

## Where the area is

One `div role="group"` named "Programa da balança" (not a `Card`: it is a light block, `rounded-md border p-3`, `gap-3`), on the scales list **right under the intro paragraph and above the table**. The primary action of the page stays "Nova balança"; the download button is `outline`. Without the downloads address configured **the whole area does not exist** (AC-4): no button, no note, no space, and no request to the host. A member who cannot open the list never sees it, and a member with only `scale:read` does (AC-7). A farm company gets the screen's "not available" state and no download anywhere else (AC-8).

```
Desktop (>= 768 px)
+----------------------------------------------------------------------------+
| Versão 1.2.0 · Para Windows. Instale no computador da balança.             |
| SHA-256  3b7c…(64 caracteres)…e91f   [ Copiar ]  [ Baixar programa da balança ] |
+----------------------------------------------------------------------------+

Phone (360 px): everything in one column, in this order
[ Baixar programa da balança ]   (full width, 44 px, under the title and "Nova balança")
Versão 1.2.0
SHA-256
3b7c… (wraps in lines of 32/16 characters)
[ Copiar ]   (full width)
Para Windows. Instale no computador da balança.
```

- **No scale yet** (`Empty` "Nenhuma balança cadastrada"): the area is **below** the `Empty`, so it does not compete with "Cadastrar balança" (AC-10).
- **Order of the parts (all widths):** the button (`outline`, icon `Download`, text **"Baixar programa da balança"**), "Versão {x.y.z}", the SHA-256 with "Copiar", the note. On desktop the button sits at the right of the first row; on a phone it is first and full width (AC-9). The button is on the screen, never inside the row menu.

## The parts

- **Button:** `Button` `outline` as a link (`asChild` with `<a href download rel="noopener">`) to the installer's address. Accessible name "Baixar programa da balança, versão {x.y.z}, para Windows". The browser downloads; the app shows no message. The installer's file name carries the version (AC-11): it is the release pipeline's name (`<product>_<version>_x64-setup.exe`); the web does not rename it, and it sends no cookie, header, or parameter of the company or the user to the host (a plain link, `rel="noopener"`, no `fetch` of the file).
- **Version:** text "Versão {x.y.z}".
- **SHA-256:** label "SHA-256" and the 64 hex characters in `font-mono`, `break-all`, selectable text (never an image), `text-sm`; "Copiar" (`outline`, `sm`) says "Copiado" for 3 seconds and a polite status announces **"SHA-256 copiado."** (AC-3). Under it, `text-muted-foreground`: "Depois de baixar, confira se o SHA-256 do arquivo é este." and, in `font-mono`, `Get-FileHash .\{arquivo}` (PowerShell). The web checks nothing itself.
- **Note (AC-2):** `text-muted-foreground`, `Info` icon decorative: **"Para Windows. Instale no computador da balança."** Optional second sentence, **only while the installer has no Microsoft signature** and if the PO accepts it (the AC leaves it to the designer; the user accepted the warning): "O Windows pode avisar «O Windows protegeu o computador». Escolha «Mais informações» e «Executar assim mesmo» se o SHA-256 conferir." It leaves with the signature.

## Where the data comes from (abstract)

The area needs three values from a source that holds nothing of the company: **version**, **installer address**, **SHA-256 of that very installer** (AC-1, AC-3). The source is the Architect's decision (the browser reading the downloads host directly, or an endpoint of the API); the screen depends on one function, `useScaleProgram()`, that returns `{ version, url, sha256 }`, or loading, or unavailable. Rules the screen applies whatever the source:

- The three values come together: **no button and no SHA-256 unless all three are known** (never a link without its checksum, never a made-up version, AC-5; ADR 0006 Decision 11).
- The installer address must be `https` and on the downloads host; anything else is "unavailable".
- Read once each time the list is opened, with no cache kept past a reload (AC-12); the read never blocks the list (AC-6); no read at all without an address (AC-4).

## States and texts

| State | What the user sees |
|---|---|
| No address configured | nothing (AC-4) |
| Loading (AC-6) | the list shows as always; in the area, `Skeleton` lines in place of the button (44 px high, 14rem wide), the version, and the SHA-256; `aria-busy`; no disabled button |
| Ready | as drawn |
| Unavailable (host down, manifest missing or invalid, no SHA-256 line for that installer, no release yet, address outside the host) (AC-5) | no button, no version, no SHA-256; one muted line **"Download indisponível no momento. Tente de novo mais tarde."** and the `link` button **"Tentar de novo"** (reads again; disabled with `Spinner` while it reads). The list stays usable. One text for every cause: the person cannot act on the difference |
| Copied | "Copiado" for 3 seconds; polite status "SHA-256 copiado." |

The text of the unavailable state is the Product Owner's (AC-5); this spec adopts it and drops the earlier "Não foi possível ver a versão do programa" and the separate "Ainda não há programa publicado". Nothing to cancel and nothing to submit twice (a link, and a read disabled while it runs).

## Accessibility

- `role="group"` named "Programa da balança"; the state changes (loading to ready, unavailable) are announced by a polite `role="status"`, not `role="alert"` (it is not an error of the person's action).
- Reading order is the visual order (button, version, SHA-256 and "Copiar", hint, note). The version and the SHA-256 are text. "Copiar" is named "Copiar o SHA-256".
- Touch targets 44 px on a phone; at 320 px no horizontal scroll (`break-all` on the hash and the command); the `Info` icon is decorative and the note is words.
- Focus is never moved by the area; after "Tentar de novo" it stays on that button (or goes to "Baixar programa da balança" when the read succeeds, announced by the status).

## Acceptance criteria covered

AC-1 to AC-12 of `docs/product/features/scale-app-download.md`: AC-1/2/3 (button, version, SHA-256, copy, note), AC-4 (no address), AC-5 and AC-6 (unavailable, loading), AC-7 and AC-8 (permission, farm), AC-9 and AC-10 (360 px, empty state), AC-11 (no company data to the host, versioned file name), AC-12 (read on each open).

## Open points

1. **Source of the three values (Architect).** Browser reading the host needs CORS on `downloads.<domain>` (`release.md` does not say it); the alternative is an API endpoint. The screen does not change either way (`useScaleProgram()`).
2. **Name and delivery of the address in the web** (Architect); the user creates the bucket and the domain.
3. **The signature sentence** (the optional part of the note) is for the PO to accept or drop.
4. **File name with the version (AC-11)** depends on the release pipeline keeping the version in the installer's name.
5. **The edit page of a scale** has no download in this slice (the PO's out of scope); if wanted later, the same area is reused beside "Identificador da balança".
