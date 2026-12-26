# Construtor: the header's logo (three choices, the picker of logos already sent)

Part of `builder.md` (the "Cabeçalho" block of `builder-properties.md`). Rules: `docs/product/features/printable-forms.md` AC-8, AC-39, AC-46 (the file rules), AC-47 (a change of the company logo never touches an issued form), D-23, D-28, D-32, D-35; ADR 0035 D2, D10, D14; routes `GET`/`POST /printable-forms/logos`, `GET /printable-forms/logos/{id}`, `GET /company/logo`.

## Purpose

Let the member choose what the header prints on the left, in the fewest steps: the company logo by default (nothing to do), a logo only for this template (send it once, pick it again later), or none.

## Layout in the properties pane

```
Logotipo
 (•) Logotipo da companhia
     [thumb]  O logotipo que a companhia cadastrou. Se ela mudar o
              logotipo, as próximas fichas saem com o novo.
 ( ) Logotipo próprio do modelo
 ( ) Sem logotipo
     A ficha sai sem logotipo.
```

With "Logotipo próprio do modelo" chosen:

```
 (•) Logotipo próprio do modelo
     +---------+   logo-fazenda.png  (480 × 160)
     | [thumb] |   [ Trocar logotipo ]   [ Escolher entre os já enviados ]
     +---------+
     Este logotipo faz parte da versão: se você trocar, vale para a próxima versão que publicar.
```

- Each choice is a bordered `label` row of a `RadioGroup` ("one option shown as a large card", 5.1), 56 px high or more, with the hint under the name. The chosen row has the border and a `Check`, not color alone.
- **"Logotipo da companhia" row:** the thumbnail is the company logo from `GET /company/logo` (fetched through the API client, shown from a `blob:` URL; 64 × 40 px box, `object-contain`, on white). Without a logo the row says, in `text-muted-foreground` with `ImageOff`, "A companhia não tem logotipo." and the same `Alert` `info` as on the page appears under the group: "A companhia não tem logotipo. Cadastre-o nas configurações da companhia." with the link "Abrir os dados da companhia" (owner or `company:update`; the others read "Peça a um dono da companhia."). Nothing is blocked: a ficha without a logo prints and publishes (AC-39).
- **"Logotipo próprio do modelo" row:** the first time (nothing chosen yet) it shows two buttons, **"Enviar logotipo"** (opens the system file chooser at once; the common case) and "Escolher entre os já enviados" (opens the picker). With a logo chosen it shows its thumbnail, its size in pixels, "Trocar logotipo" (the file chooser) and "Escolher entre os já enviados". The thumbnail comes from `GET /printable-forms/logos/{id}` as a `blob:` URL.
- **Choosing the radio "Logotipo próprio" without a logo** leaves the block "Incompleto" ("Escolha ou envie o logotipo do modelo.", warning, saved, refused at publish) and opens nothing by itself: a dialog that opens on a radio click is a surprise for the keyboard.
- **"Sem logotipo":** nothing else. Offered also when the company has a logo (D-28).
- The page (the preview) updates as the choice changes (about 400 ms). A copy of the template ("Copiar modelo") keeps the choice and, with an own logo, the same logo (AC-39, AC-5).
- Under the group, always, a short line. **On a ficha:** "O logotipo sempre cabe numa caixa fixa, sem mudar o tamanho da página." (AC-39, so nobody expects a big logo to push the page.) **On a document:** "O logotipo sai com no máximo 45 × 18 mm, sem perder a proporção." (new, proposed, for the user's approval).
- **On a document** (`designed-editor.md`) the logo takes only its own width, and the title starts right after it. Without a logo ("Sem logotipo", or the company has none) the title starts at the left margin and the page shows no empty space or placeholder. The header is on the first page only. A ficha keeps the fixed header height and the empty space (ADR 0035 D3). The document rule is the coordinator's decision of 2026-12-26, awaiting the user's word (AC-8).

## Sending a logo from the header ("Enviar logotipo" and "Trocar logotipo")

```mermaid
flowchart TD
  A[Enviar logotipo] --> B[Escolher o arquivo]
  B --> C{Confere no aparelho: tipo, tamanho, dimensões}
  C -->|não| D[Mensagem no campo; o arquivo é descartado]
  C -->|sim| E[POST /printable-forms/logos]
  E -->|201| F[O cabeçalho aponta para o novo logotipo; prévia; toast Logotipo enviado.]
  E -->|422 limite de 50| G[Alert: A companhia já enviou o máximo...; abre a lista dos já enviados]
  E -->|422 arquivo| D
  E -->|429| H[Muitas tentativas. Tente novamente mais tarde.]
```

- The control is the single `FileInput` of 6.17 as `ImageFileField`: `accept` `image/png,image/jpeg`, 1 MB, 4096 × 4096 px. The local checks use the AC-46 messages and are only a courtesy (the API is the authority, by the file's content): "Envie uma imagem PNG ou JPEG." · "A imagem deve ter no máximo 1 MB." · "A imagem deve ter no máximo 4096 × 4096 pixels." · "O arquivo está vazio." · the API's "Não foi possível ler esta imagem.". A refused file is not kept.
- **Sending is immediate** (the file goes right after the choice: the member already sees the result in the preview and the logo can be swapped at will; no "Salvar" step). The button shows `Spinner` + "Enviando…"; success is the toast "Logotipo enviado." and the header block points to the new logo (`logo: { source: template, logo_id }`, then the autosave).
- **The logo is part of the version and is never deleted** (D-35). A logo sent and not used still counts for the company's life (cap 50). The helper under "Enviar logotipo" says so: "O logotipo fica guardado para os próximos modelos. Não dá para excluir um logotipo enviado." (new; from D-35.)
- **At the cap** (the 51st): `POST` answers 422 on `file` "A companhia já enviou o máximo de 50 logotipos de modelos. Use um dos logotipos já enviados."; the screen shows it as an `Alert` `destructive` in the pane and offers "Escolher entre os já enviados". The number 50 is from the API's message (`TemplateLimits.template_logos`); when the picker has the total, "Enviar logotipo" is disabled **before** the 51st try, with the same sentence as visible text.
- **429** (20 logos per hour per user, company and template together) and the upload limiter's `busy`: "Muitas tentativas. Tente novamente mais tarde." and "O sistema está ocupado. Tente de novo em instantes."

## "Escolher entre os já enviados" (the picker; `Dialog`)

```
+--------------------------------------------------------------+
| Logotipos já enviados                                        |
| Escolha um logotipo para este modelo.        12 de 50 usados |
| [ Enviar um logotipo novo ]                                  |
| +--------+ +--------+ +--------+ +--------+                  |
| | [img]  | | [img]  | | [img]  | | [img]  |                  |
| | 480×160| | 300×300| | ...    | |        |                  |
| | 26/11  | | 20/11  | |        | |        |                  |
| +--------+ +--------+ +--------+ +--------+                  |
|  < Anterior   Página 1 de 1   Próxima >                      |
|                                  [ Cancelar ] [ Usar este ]  |
+--------------------------------------------------------------+
```

- A `Dialog` (a `Sheet` bottom on phones, 6.4). Title "Logotipos já enviados"; description "Escolha um logotipo para este modelo."; at its right, the count "{n} de 50 usados" (the 50 from `template_logos`, `tabular-nums`).
- **List:** `GET /printable-forms/logos?page=` — newest first, 50 per page, only the company's. Each logo is a **radio card** (`RadioGroup`, the card is a `label`): the thumbnail (a `blob:` URL from `GET /printable-forms/logos/{id}`, fetched when it scrolls into view, 6.18), under it "{largura} × {altura} px" and "Enviado em {dd/mm/aaaa}". The one the header uses now is chosen and marked "Em uso neste modelo" (text + `Check`). Thumbnails are 120 × 72 px (140 × 84 on phones, two per row at 360 px) on white with a `border`, because a transparent PNG with white lines needs to be seen on white and on a dark theme; the same box shows the whole image (`object-contain`).
- **Footer:** "Cancelar" (`outline`) and **"Usar este logotipo"** (`default`; disabled until a different logo is chosen). Choosing and confirming closes the dialog, points the header to it, and focus goes to the header's "Trocar logotipo" button. A double click on a card does the same as "Usar este logotipo" (an accelerator).
- **"Enviar um logotipo novo"** inside the dialog is the `ImageFileField` button; the success **selects the new logo and closes the dialog** (the member's goal is done), with the toast "Logotipo enviado."
- **Alt text of a thumbnail:** "Logotipo enviado em {data}, {largura} por {altura} pixels" (the system never sees what the picture shows, and file names are not kept; this is the best honest description; the visible text is the same).
- **States:** loading `Skeleton` of 8 cards; **empty** `Empty` (icon `Image`, title "Nenhum logotipo enviado", text "Os logotipos que você enviar para os modelos aparecem aqui.", the "Enviar um logotipo novo" button); error `Alert` `destructive` with "Tentar de novo"; a thumbnail that fails shows a box with `ImageOff` and the same size text. **Pagination** (`Anterior` / "Página 1 de 2" / `Próxima`) only when the total passes 50.
- **Unknown or another company's logo** (a stale id): the API's 422 on the header, "Logotipo não encontrado. Envie o logotipo de novo.", shows as the error of the "Logotipo" group and the preview shows `Empty` "A prévia espera o logotipo" (`builder.md`); the member picks another or changes the choice, and the page comes back.

## When the company logo changes

The preview of a template on "Logotipo da companhia" shows whatever the company logo is **now** (AC-47, D-32): a change in the company settings reaches the builder's preview, the fill preview, the blank print, and the next issue, with no new version; an issued form never changes. The builder says nothing about it unless asked: one line under "Logotipo da companhia", "Se a companhia trocar o logotipo, as próximas fichas saem com o novo; as já emitidas não mudam." (part of the hint above).

## Components

`RadioGroup` (cards), `Button`, `Dialog` (a `Sheet` on phones), `ImageFileField` (shared), `Alert`, `Empty`, `Skeleton`, `Pagination`, `Badge`/text "Em uso neste modelo", `Spinner`, `Tooltip` (desktop only). Thumbnails: an `<img>` from a `blob:` URL (CSP `img-src blob:`); never an `<svg>` and never the file's own name.

## Actions and calls

| Action | Call |
|---|---|
| Show the company logo's thumbnail | `GET /company/logo` (`party_company_logo_get`), 404 = none |
| Enviar / Trocar logotipo | `POST /printable-forms/logos` (multipart, `printable_forms_logo_upload`) → `{ id, width_px, height_px }` |
| Open the picker | `GET /printable-forms/logos?page=` (`printable_forms_logo_list`) |
| Thumbnail | `GET /printable-forms/logos/{id}` (`printable_forms_logo_get`) |
| Use this logo | edits the header: `logo: { source: "template", logo_id }`, then the autosave |

## Accessibility

- The three choices are one `RadioGroup` named "Logotipo do cabeçalho"; each row's name is its title and its hint is the description.
- The picker is a `RadioGroup` named "Logotipos já enviados"; each card's name is "Enviado em {data}, {largura} por {altura} pixels" and "Em uso neste modelo" is part of the description of the chosen card.
- "Enviar logotipo": the visible button is the label of the real `<input type="file">`; the result is announced politely ("Logotipo enviado."); the errors are tied to the field by `aria-describedby` and are text.
- Focus: after sending, to the header's thumbnail row heading; after the picker closes, to "Trocar logotipo"; after Cancelar, to the button that opened it.
- The company's missing logo is text and an icon, not only an empty box.

## Acceptance criteria covered

AC-8 (the header; without a logo, the empty space on a ficha and none on a document), AC-39 (the three choices, the hint, the picker, the cap of 50, the logo not found, the fixed box of a ficha, the maximum size on a document), AC-46 (the file messages, as `ImageFileField`), AC-47 and D-32 (the one line on what a change reaches), D-35 (no delete, the picker).
