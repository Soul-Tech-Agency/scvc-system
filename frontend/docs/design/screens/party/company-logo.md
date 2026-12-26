# Logotipo da companhia (a section of Dados da companhia)

**Route:** `/companhia` (anchor `#logotipo`) · **Layout:** App, Settings template (3.5), a section of `screens/party/company-settings.md` · **Users:** every member sees it; the owner or a member with `company:update` sends, changes, and removes it · **Permission to open:** any member of the company · **Company kinds:** `farm` and `grain_merchant` · **Phone:** yes (360 px)

Rules: `docs/product/features/printable-forms.md` AC-7, AC-39, AC-46, AC-47, D-23, D-27, D-32; ADR 0035 D10, D14 (routes `GET`, `PUT`, `DELETE /company/logo`; `logo` on `GET /company`). Patterns: `design-system.md` 3.5, 6.3, 6.5, 6.8, 6.17 (single `FileInput`), 8, 10; the shared rules of `screens/printable_forms/index.md`.

> **Built (2026-12-26), before the designed documents are turned on.** Nothing prints the logo yet, so the section says so and doesn't promise otherwise: "O logotipo ainda não sai nos documentos. Ele fica guardado e passa a sair quando os novos modelos de documentos forem ligados." When `format: 2` is turned on (V-11 of ADR 0035), that line gives way to the lines about what a change reaches: "Sai no cabeçalho das fichas que usam o logotipo da companhia. As fichas já emitidas não mudam." with a logo, "As fichas que usam o logotipo da companhia saem sem logotipo." without one, and in the removal's dialog "As fichas que usam o logotipo da companhia passam a sair sem logotipo. As fichas já emitidas não mudam."

## Purpose

Set the company's logo **once**; every form whose header says "Logotipo da companhia" prints it. Three jobs on one section, each its own button: **send or replace**, **remove**, and **read what it does**. A change reaches the previews, the next issues, and the blank print; an issued form never changes (AC-47).

## Where it sits

In `/companhia`, **right after "Dados"** and before "Fazendas vinculadas" / "Cerealistas vinculadas" (`company-links.md`): the identity of the company stays together. An `h2` "Logotipo da companhia" with `id="logotipo"`; the link from the builder (`/companhia#logotipo`) scrolls to it and moves focus to that heading (`tabindex="-1"`). The section is `max-w-2xl` like the page, and separated by `Separator`.

## Layout

With a logo, member allowed:

```
Logotipo da companhia
  O logotipo ainda não sai nos documentos. Ele fica guardado e passa a
  sair quando os novos modelos de documentos forem ligados.
  +--------------------------------+
  |                                |
  |        [ the logo ]            |   480 × 160 px · atualizado em 26/11/2026
  |                                |
  +--------------------------------+
  [ Trocar logotipo ]   [ Remover logotipo ]
  PNG ou JPG, até 1 MB e 4096 × 4096 pixels. Os dados escondidos da imagem
  (como local e data da foto) são removidos ao salvar.
```

Without a logo:

```
Logotipo da companhia
  O logotipo ainda não sai nos documentos. Ele fica guardado e passa a
  sair quando os novos modelos de documentos forem ligados.
  +--------------------------------+
  |   (ImageOff)  Nenhum logotipo  |
  +--------------------------------+
  [ Enviar logotipo ]
  PNG ou JPG, até 1 MB e 4096 × 4096 pixels. ...
```

After choosing a file, **before saving**:

```
  +--------------------------------+
  |     [ the chosen image ]       |   logo-nova.png · 62 KB · 600 × 200 px
  +--------------------------------+
  Novo logotipo (ainda não salvo)
  [ Salvar logotipo ]   [ Cancelar ]
```

- The box is `h-32` (`h-24` on phones), `w-full max-w-sm`, white background and a `border`, `object-contain`: a logo with transparency or white lines must be seen on white in both themes, since the paper is white. No shadow.
- **"Enviar logotipo"** / **"Trocar logotipo"** is a real `<input type="file" accept="image/png,image/jpeg">` with the `outline` button as its face. **Choosing a file only shows it** (a `blob:` URL of the local file in the box, read by the browser, never uploaded yet) with the local checks; the member then confirms with "Salvar logotipo". The two steps are there because the logo is on every form from then on: seeing it in the box, on white, before saving is cheap. "Cancelar" drops the chosen file and shows the saved logo again.
- **"Remover logotipo"** (`outline`, not `destructive`: the destructive button is for the company's removal and purge) opens a `simple` `ConfirmDialog`: title "Remover o logotipo da companhia?", body "A imagem é apagada. Para voltar a ter um logotipo, envie a imagem de novo.", buttons "Cancelar" and "Remover logotipo" (pending "Removendo…"). On success the toast "Logotipo removido." and the section shows the empty state.
- The line of help is always visible (not a tooltip), because the member needs the limits **before** choosing.

## Components

`PageHeader` (the page's), a section with `h2`, the file input, `Progress`, `Button` (`default` "Salvar logotipo"; `outline` for "Enviar", "Trocar", "Remover", "Cancelar"), `ConfirmDialog` (`simple`), `Alert`, `Skeleton`, `Spinner`.

## Fields

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Logotipo | one file, PNG or JPEG | none | yes, to save | the current logo (read-only until a file is chosen) | "Envie a imagem em PNG ou JPG." · "O logotipo deve ter no máximo 1 MB." · "A imagem deve ter no máximo 4096 × 4096 pixels." · "O arquivo está vazio." · "Não foi possível ler esta imagem." (the API's, when a file claims to be PNG or JPEG and cannot be read) · "A imagem continua acima de 1 MB depois de reduzida. Envie uma imagem mais simples." (the API's) | `file` (multipart of `PUT /company/logo`) |

The local checks (extension and type, size, then the pixels read from the image, then empty) are a courtesy that spares the round trip; **the API checks by the file's content** and its message wins on a refusal. A refused file is not kept. Choosing another file replaces the chosen one.

## Actions and calls

| Action | What it does | Call |
|---|---|---|
| Open | the `logo` of the company comes with the company | `GET /company` (`party_company_get`): `logo: { media_type, width_px, height_px, updated_at } \| null` |
| Show the logo | fetches the image through the API client (the route needs the session and `X-Company-Id`) and shows it from a `blob:` URL; revoked on unmount; the `ETag` (the sha256) lets the browser cache it | `GET /company/logo` (`party_company_logo_get`; 404 = none) |
| Salvar logotipo | sends the file ("Enviando… {n}%" and a `Progress`, then "Salvando…" while the server works); on success the section shows the new logo, toast "Logotipo salvo.", the company's queries are invalidated | `PUT /company/logo` (multipart, `party_company_logo_set`) → 200 `CompanyLogo` |
| Remover logotipo | the confirmation above | `DELETE /company/logo` (`party_company_logo_remove`) → 204 |

The API's 403 (the permission was taken away meanwhile) shows a toast with its message, and the page reloads the member's permissions (as the rename does, `company-settings.md`). The upload limiter answers 503 `busy` ("Muitos arquivos sendo enviados agora. Tente novamente em instantes.") and the 20-per-hour budget 429 "Muitas tentativas. Tente novamente mais tarde." (apart from the images of the templates): both show in an `Alert` between the chosen image and the buttons (on a phone, the bottom bar would cover it below them), and the chosen file is kept so the member can try again.

**A lost answer.** When the connection drops, or the server fails without saying whether it saved, the page reads the company again. A logo other than the one from before the sending is shown, with an `Alert` `info`: "A resposta do envio se perdeu, mas há um logotipo novo salvo. Confira se é a imagem que você enviou." The same logo as before keeps the chosen file and shows the error, and sending again is safe. A removal whose answer was lost, or that finds no logo, ends as "Logotipo removido.".

The company's other writes answer without `logo`, so they never replace the one the page holds. A company answered without the field (an older server) has no section.

## States and texts

| State | What the user sees |
|---|---|
| Loading | the section's `Skeleton` (the box and two lines) under the page's loaded title |
| With a logo | as the first layout |
| Without a logo | as the second layout: "Nenhum logotipo" |
| File chosen | the third layout |
| Local error | `FieldError` under the control with the message; the saved logo stays shown |
| Saving | "Enviando… {n}%", then "Salvando…", with the progress bar; the controls disabled |
| API 422 | the API's message under the control (`invalid`, `field: file`) |
| 429 or 503 | the `Alert` above |
| Saved | the toast "Logotipo salvo."; the section shows the new logo |
| Removed | the toast "Logotipo removido." |
| Answer lost, and a new logo is there | the `Alert` `info` above |
| Image cannot be loaded (`GET` fails) | the box shows `ImageOff` and "Não foi possível mostrar o logotipo." with "Tentar de novo"; the buttons stay |
| Without `company:update` and not an owner | the logo (or "Nenhum logotipo") shown, **no buttons and no help about the file**; the page's `Alert` `info` "Você pode ver estes dados, mas não pode alterá-los." already covers it; the first line stays |

The member who has only `printable_form_template:manage` sees the read-only version: **the logo is changed by the owner or `company:update`, not by the builder** (D-27). The builder's "A companhia não tem logotipo. Cadastre-o nas configurações da companhia." links here for who may; the others read "Peça a um dono da companhia." (`builder-header-logo.md`).

## Responsive

360 px: one column, the box `h-24` full width, the buttons full width (`h-11`), "Salvar logotipo" first and "Cancelar" under it. The file chooser is the system's (no camera is requested, 6.17). The help lines wrap; none is cut.

## Accessibility

- `h2` "Logotipo da companhia"; the image is named "Logotipo da companhia, {largura} por {altura} pixels"; without a logo the text "Nenhum logotipo" is in the page (not only an icon).
- The visible button is the label of the real file input and takes the focus ring; the choice is announced politely ("Arquivo escolhido: logo-nova.png, 62 KB." — the local name is shown on this screen because the member needs to recognise what they just chose; it is not sent as the stored name); the errors are tied by `aria-describedby`.
- Buttons named by the action and the object: "Enviar logotipo", "Trocar logotipo", "Salvar logotipo", "Remover logotipo" (6.5: "Remover" is the system's word).
- Choosing a file moves the focus to "Salvar logotipo"; saving, cancelling, or a refused file brings it back to "Enviar logotipo" or "Trocar logotipo"; a failure that keeps the file brings it back to "Salvar logotipo".
- The `ConfirmDialog` starts focus on "Cancelar"; after it closes, focus goes to "Enviar logotipo" (the only control left).
- The link `/companhia#logotipo` moves focus to the section's heading and the page scrolls so that the heading is not under a sticky bar (`scroll-margin`).
- The help about metadata is text (LGPD, AC-46: the member is told what is removed); it is not hidden in a tooltip.

## Acceptance criteria covered

AC-7 (who: the owner or `company:update`; every member sees it; `printable_form_template:manage` alone does not change it), AC-39 (what "Logotipo da companhia" means for the forms), AC-46 (the file rules and messages, the metadata, "Nenhum logotipo", the three actions, the history of the change by the API), AC-47 and D-32 (the line "As fichas já emitidas não mudam." and what a change reaches).
