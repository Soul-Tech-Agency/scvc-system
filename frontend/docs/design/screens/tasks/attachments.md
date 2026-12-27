# Fotos e vídeos de uma observação

**Not a route.** The components that choose, send, show, play, and remove the photos and videos of an observation. Used by `observation-form.md` (step 3), `observation.md` (the gallery and the sheet "Adicionar fotos e vídeos"), `daily-report.md` (previews), and, as counts and previews, `task.md` and `routine-run.md`. · **Phone-first** (6.22) · **Users:** the employee on the phone who takes the photo; the manager who looks at it · **Permission:** sending needs to be the observation's author, an owner, or `observation:update`; viewing follows who can read the observation

Rules: `docs/product/features/file-storage.md` and `tasks-and-routines.md` (AC-20 to AC-24), `backend/crates/shared_kernel/docs/file-storage.md` (Types and limits, On the device, Sending, Viewing, Removal), `backend/crates/tasks/docs/attachments.md`. Patterns: `design-system.md` 6.17 (the multiple variant of `FileInput`) and 6.18 (viewing the photo or video of a record), 6.4, 6.5, 6.8, 7.11 (`FileSize`), 9.

## Purpose

An observation is evidence: what was seen, with the photo. The employee takes the photo with the phone's camera, sees it queued, and sends it over the signal he has, without ever typing the observation twice. The manager sees small previews in the report and opens one to see it whole or to play the video.

The decisions behind the screen: the observation is saved first and each file goes in its own request, so a failed file is sent again alone (file-storage AC-4); a photo is reduced on the device before it goes (AC-1); a video goes as recorded and is refused above 60 MB before it goes (AC-3); a file that is not sent yet lives only in the open page (the draft of 6.20 never holds files).

## The multiple variant of `FileInput` (6.17)

6.17 has two variants of one control. The single one is for a file that stays in the browser until the form is submitted (no camera is requested on phones); the multiple one is for the photos and videos of this screen. 6.17 holds the rules; this table is what the screens below rely on, against the single variant.

| Single variant | Multiple variant (here) |
|---|---|
| one file, "Escolher arquivo" | `multiple`: several files in one go; the screen keeps the list |
| phones: the system picker, no camera | phones (`pointer: coarse`): three buttons, each a real `<input type="file">`: "Tirar foto" (`accept="image/*"`, `capture="environment"`), "Gravar vídeo" (`accept="video/*"`, `capture="environment"`), and "Escolher da galeria" (`accept="image/*,video/*"`, `multiple`). The camera opens through the file picker: **no in-page camera and no `getUserMedia`**, so `Permissions-Policy: camera=()` stays as it is |
| desktop: "Escolher arquivo" | desktop: one button, "Escolher arquivos" (`accept` the six types and HEIC, `multiple`); no `capture` |
| the name and size of one file | a list with a row per file: preview, "Foto 1" / "Vídeo 1", size, and a state with its progress (below) |
| nothing uploads on choosing | still true while the observation does not exist; after it is saved, the files go one by one, with progress |
| `accept`, `maxBytes`, required | adds `kinds`, `maxPhotos`, `maxVideos`, `maxVideoBytes`, and `existing` (how many of each the observation already has) |

The three phone buttons are in one `fieldset` named "Adicionar fotos e vídeos". "Tirar foto" and "Gravar vídeo" sit side by side (each `flex-1`, `h-11`, `outline`, icons `Camera` and `Video`); "Escolher da galeria" is full width under them (`ghost`, `ImagePlus`). `capture` cannot be combined with `multiple`, which is why the gallery is a separate input. How `capture` behaves differs between iOS Safari and Android Chrome (iOS may still offer the library); `frontend-dev` checks both on a real phone and keeps the three-button design if the camera opens in either.

## `AttachmentsField` (choosing and queueing)

The form field of step 3. It owns the list of files chosen on this page.

```
Fotos e vídeos (opcional)
Fotos: 2 de 10 · Vídeos: 1 de 3

[ (camera) Tirar foto ] [ (video) Gravar vídeo ]
[        (imagem) Escolher da galeria          ]

+------------------------------------------------+
| [img] Foto 1                                [x]|
|       1,8 MB · Pronta                          |
|------------------------------------------------|
| [img] Foto 2                                [x]|
|       Preparando…                              |
|------------------------------------------------|
| [ ▶ ] Vídeo 1                               [x]|
|       12,4 MB · Pronto                         |
+------------------------------------------------+
As fotos e os vídeos são enviados quando você registrar a observação.
```

- **Counter** (a polite status when it changes): "Fotos: {n} de 10 · Vídeos: {m} de 3". The numbers count the files in the list plus `existing`.
- **At a limit** the button of that kind is `disabled` and a visible line under the group says why: "Esta observação já tem 10 fotos." · "Esta observação já tem 3 vídeos." (the API's words). Choosing more at once than fits keeps the first ones that fit and shows an `Alert` (info) "Só cabem 10 fotos por observação. As primeiras foram adicionadas."
- **Names:** the device's file name is never shown nor sent (the camera's names mean nothing): "Foto 1", "Foto 2", "Vídeo 1", counted in the order chosen.
- **Remove from the list** (`ghost` icon `X`, named "Remover a foto 1 da lista"): immediate, no confirmation (nothing was sent). It frees the slot.
- **Before the observation is saved** the list says only what is ready ("Pronta", "Pronto"). The line under the list tells when they go: "As fotos e os vídeos são enviados quando você registrar a observação."
- **Required:** never. Step 3 is optional (its title is "Fotos e vídeos (opcional)").
- **Not in the draft:** the field is `sensitive` with `file: true`; a restored draft says "Por segurança, não guardamos os arquivos. Escolha de novo." (6.20).

### The state of a file

Every state has an icon and words; color is never the only signal. The progress bar is decoration (`aria-hidden`); the percentage is written beside it.

| State | Row shows | Controls |
|---|---|---|
| Preparando (a photo is being reduced) | `Spinner`, "Preparando…" | none; the photo is out of the count of sendable files until ready |
| Pronta / Pronto (queued) | preview, size ("1,8 MB"), "Pronta" | "Remover da lista" |
| Aguardando (queued after the observation was saved, waiting its turn; at most 2 are sent at once) | `Clock`, "Aguardando" | none |
| Enviando | `Progress` and "Enviando… 42%" | none (a file being sent is not cancelled) |
| Enviada / Enviado | `CheckCircle2`, "Enviada" | none |
| Não enviada | `AlertCircle` in `text-destructive`, "Não enviada. {message}" | `Reenviar` (`outline`, `sm`, 44 px on phones) and "Remover da lista" |
| Recusada (refused on the device) | `AlertCircle`, the device's message (table below) | "Remover da lista"; the file is not kept |

### Checks on the device (the API stays the authority)

| Rule | Message |
|---|---|
| Not a photo (JPG, PNG, WEBP; a HEIC becomes JPEG) or a video (MP4, MOV, WEBM) | "Envie uma foto (JPG, PNG ou WEBP) ou um vídeo (MP4, MOV ou WEBM)." |
| Empty file | "O arquivo está vazio." |
| A photo that cannot be decoded (a damaged file, HEIC included) | "Não foi possível ler esta foto. Envie em JPG, PNG ou WEBP." |
| The HEIC converter could not be downloaded (60 s): "Não enviado.", with "Tentar de novo" | "A internet está fraca e a foto não foi preparada. Tente de novo. Se não der, recarregue a página." |
| A photo still above 10 MB after the reduction | "A foto passa de 10 MB." |
| A video above 60 MB | "O vídeo passa de 60 MB. Grave um vídeo mais curto." |
| More than 10 photos or 3 videos | "Esta observação já tem 10 fotos." · "Esta observação já tem 3 vídeos." |

The type is decided by the file's real type (`File.type`, then its extension when the browser leaves it empty; `.heic` and `.heif` are photos whatever the type); the API reads the first bytes and has the last word (file-storage AC-2).

### The reduction of a photo (on the device)

Before a photo is queued as "Pronta": decode it respecting the camera's orientation, scale it so the long side is at most 2,048 px (a smaller photo is kept at its size), and encode it as JPEG. Re-encoding drops the GPS position and the phone's model (decision 7). A PNG with transparency gets a white background. A HEIC the browser cannot decode goes through the HEIC converter, downloaded only then (#119). One photo at a time, so a phone with a modest memory does not decode ten 12 MP photos at once. The quality is frontend-dev's to tune so that a 12 MP photo stays well under 10 MB. The reduced file is what is shown, sized, and sent.

A video is not touched. Its size is read and the 60 MB limit is checked at once.

## Sending

The observation is saved first (`POST /observations`, in `observation-form.md`). If the list has files, the screen then sends them; if not, it goes on.

| Rule | Detail |
|---|---|
| One file per request | `POST /observations/{id}/attachments`, `multipart/form-data`, the one part `file`; 201 answers the attachment (`tasks_attachment_upload`) |
| Progress | `fetch` cannot report an upload's progress: `lib/api/` gets a small upload helper over `XMLHttpRequest` (with `withCredentials` and the `X-Company-Id` header) that reports `loaded / total`. It still turns an error body into an `ApiError`. Until it exists, the row shows "Enviando…" without a percentage |
| At most 2 at once | the API refuses a third from the same person (503 `busy`). The queue sends the files in the order chosen, 2 at a time, and starts the next when one ends |
| A 503 `busy` | the file goes back to "Aguardando" and is tried again by itself after 5 seconds, up to 3 times; then "Não enviada. Muitos arquivos sendo enviados agora. Tente novamente em instantes." (the API's message) with "Reenviar" |
| Time | an upload may take up to 10 minutes (the API's limit); the helper has no shorter timeout |
| Leaving the page | while a file is "Enviando" or "Aguardando" the browser's own warning shows on closing the tab, and the buttons that leave the screen are disabled with the line "Aguarde o envio terminar." |
| The files stay in memory | the page keeps the `File` objects and the preview URLs until the end; `URL.revokeObjectURL` runs when a row leaves or the page is left |

**Errors of one file** (they never touch the others, nor the observation):

| Answer | The row says | Notes |
|---|---|---|
| network failure, or the connection dropped midway | "Não enviada. Sem conexão com o servidor. Confira a internet e tente de novo." | nothing of it is stored; "Reenviar" sends it again from the start (file-storage AC-4) |
| 422 `invalid` on `file` | the API's message ("O vídeo passa de 60 MB. Grave um vídeo mais curto.", "A foto passa de 10 MB.", "Não foi possível ler esta foto. Envie em JPG, PNG ou WEBP.", the type message) | "Reenviar" is not offered (it would fail again): only "Remover da lista" |
| 422 `attachment_limit` | "Esta observação já tem 10 fotos." · "Esta observação já tem 3 vídeos." | only "Remover da lista" |
| 403 `forbidden` | "Você não pode enviar arquivos para esta observação." (the API's message when it sends one) | only "Remover da lista" |
| 404 `not_found` | "Esta observação não existe mais." | only "Remover da lista" |
| 503 `busy` after the retries | the API's message | "Reenviar" |
| any other | the API's message | "Reenviar" |

## `AttachmentGallery` (the saved files)

Shows the files of an observation in the order they were sent, removed ones included, so the page says what happened. It is used by the observation page, the report, and (as a row of previews) by the observation items of the task and run pages.

```
+------------------------------------------------+
| Fotos e vídeos (4)      [ + Adicionar fotos e vídeos ] |
| [ img ]   [ img ]   [ ▶ vídeo ]                |
| Ana       Ana       Ana · 12,4 MB              |
| 08:32 [..]  08:33 [..]  08:35 [..]             |
|                                                |
| (ImageOff) Foto removida por Ana em 17/10/2026.|
+------------------------------------------------+
```

- **A thumbnail** is a `button` (the whole picture is the target; 96 px on desktop, a 3-column grid on phones) showing the photo's 320 px preview (`GET /observations/{id}/attachments/{attachment_id}/preview`) or, for a video, a neutral tile with the `Play` icon and the size ("12,4 MB"). Its name: "Abrir foto 2 de 3" · "Abrir vídeo 1 de 1".
- **The preview is a blob.** The route needs the session and `X-Company-Id`, which `<img src>` cannot send: the component fetches the preview through the API client and shows a `blob:` URL. It fetches **only previews that scrolled into view** (`IntersectionObserver`), so a report with 30 photos loads 30 small images at most, and the browser keeps each for a day (`Cache-Control: private, max-age=86400`). The CSP must allow `img-src blob:` (see "Code for the integration task" below). While it loads, a `Skeleton` square; if it fails, a tile with `ImageOff` and "Não foi possível carregar" with a `link` button "Tentar de novo".
- **Under each thumbnail** one `text-xs` line: who sent it and the time ("Ana · 08:32"), and a `ghost` icon button `MoreHorizontal` (44 px on phones) named "Ações da foto 2" / "Ações do vídeo 1". The menu has "Abrir", and, for who may remove it (the person who sent it, an owner, or `observation:update`), after a `Separator`, "Remover foto" / "Remover vídeo" in `text-destructive`.
- **A removed file** is a line, not a tile: `ImageOff` (or `VideoOff`) and "Foto removida por Ana em 17/10/2026." / "Vídeo removido por Ana em 17/10/2026." (`removed_by`, `removed_at`; "(não é mais membro)" after a name that left). It keeps its place in the order.
- **"Adicionar fotos e vídeos"** (`outline`; only for the observation's author, an owner, or `observation:update`, and only while a limit is not reached for both kinds) opens the sheet below.
- **Count in the heading:** the files not removed ("Fotos e vídeos (4)").
- **Empty:** the section shows "Nenhuma foto ou vídeo." (muted) and the add button for who may.

## `MediaViewer` (opening a photo or a video)

A `Dialog` (6.4), full screen below 640 px (`h-dvh`, no rounded corners), `sm:max-w-3xl` above. It opens from a thumbnail and walks through the observation's files not removed.

```
+----------------------------------------------------+
| Foto 2 de 3 · 17/10/2026                      [x]  |
|                                                    |
|   [ <  ]        (the photo, object-contain)  [ > ] |
|                                                    |
| Ana Souza · 08:33                                  |
| Oficina · telhado                                  |
+----------------------------------------------------+
```

- **A photo:** shows the 320 px preview at once (already in memory), stretched and softened, while the whole photo downloads (`GET .../attachments/{attachment_id}`, a blob); then the whole photo replaces it. A `Spinner` and "Carregando a foto…" sit over the preview while it loads. If the download fails: `Alert` (destructive) "Não foi possível carregar a foto." and "Tentar de novo".
- **A video:** opens on a tile with the `Play` icon, the size, and the button "Tocar vídeo". The route cannot be played straight by `<video src>` (the session), so the video is **downloaded whole as a blob** before it plays, up to 60 MB: the button becomes a `Progress` with "Baixando o vídeo… 40%" and, once it is whole, a native `<video controls playsInline>` plays it from a `blob:` URL (CSP `media-src blob:`). It starts playing when the download ends because the person asked for it with "Tocar vídeo"; nothing else in these screens plays by itself, and the native controls (pause, volume, full screen) are always there. A line above the button on phones: "O vídeo é baixado inteiro antes de tocar. Se puder, use o Wi-Fi."
- **A video the browser cannot play** (an iPhone's HEVC on a computer, a `.mov` that Chrome refuses): the `error` event of `<video>`, or a type the browser says it cannot play, replaces the player with the line "Este navegador não consegue tocar este vídeo." and the button **"Baixar vídeo"** (`default`, `Download`), which saves the blob with the name from `Content-Disposition` (`17-10-2026-1.mov` form: the API sends `<date>-<n>.<ext>`). This is also the whole-file download of 6.18. The button says its size ("Baixar vídeo (12,4 MB)"). (file-storage AC-10, tasks AC-22)
- **"Baixar vídeo" is also offered under a video that plays** (`outline`), so a manager can keep it.
- **Previous and next:** `ghost` icon buttons "Foto anterior" / "Próxima foto" ("Vídeo anterior" / "Próximo vídeo" when the neighbor is a video; "Arquivo anterior" / "Próximo arquivo" is the fallback name), `ArrowLeft` and `ArrowRight` keys, disabled at the ends. A video that is playing stops when the person moves.
- **Close:** the `X` ("Fechar"), `Esc`; focus returns to the thumbnail that opened it. The `blob:` URLs of the whole photo and video are revoked on close.
- **Removal is not here.** The viewer is a dialog and a dialog never opens another (6.4); "Remover" is in the thumbnail's menu.
- **Text alternative:** a photo's `alt` is "Foto {n} de {total} da observação de {data}, {setor}{, ponto}". The observation's own text, shown in the same page, is the description of what the photo shows. A user-recorded video has no captions; the observation's text is its alternative (noted for the accessibility review).

## `AddAttachmentsSheet` (adding to a saved observation)

A `Sheet` (side `bottom` below 768 px, side `right` above) named "Adicionar fotos e vídeos", opened from the gallery. It holds the same `AttachmentsField` with `existing` set, and the button "Enviar" (`default`, sticky at the bottom of the sheet; pending "Enviando…"), which starts the queue. It stays open until every file ends; failed rows keep "Reenviar". When all are sent the sheet closes, the gallery reads the observation again, and a toast says "Fotos e vídeos enviados." (singular "Arquivo enviado." for one).

Leaving it: with an empty list, the `X`, `Esc`, and a tap outside close it. With files in the list (chosen, sending, or failed) the `X`, `Esc`, and the tap outside do nothing, and the footer has two buttons: "Cancelar" (`outline`; it clears the list and closes, and it is disabled while a file is "Enviando") and "Enviar". The sheet never opens a confirmation (a layer over a layer): the two buttons are the way out, so a half-chosen set does not vanish by a stray tap.

This is also the way to attach a photo that was taken without signal: the observation is recorded later with its own date (the "Foi em outro dia?" field, `observation-form.md`), then the photo is added from the gallery.

## Removing a photo or a video

`ConfirmDialog` `simple`, opened from the thumbnail's menu. Title "Remover esta foto?" / "Remover este vídeo?". Text "O arquivo é apagado de vez e não há como recuperá-lo. A observação continua." Buttons "Cancelar" and "Remover". Pending "Removendo…". Success: toast "Foto removida." / "Vídeo removido."; the tile becomes the line "Foto removida por Ana em 17/10/2026." (read from the observation again). Call: `DELETE /observations/{id}/attachments/{attachment_id}` (`tasks_attachment_remove`). A failure leaves it as it was and a retry finishes it (the API says so): any error is a toast and the dialog stays open; 404 (already removed) closes the dialog and reads the observation again. 403: toast "Você não tem permissão para esta ação." (the API's message).

## States and texts

| State | What the user sees |
|---|---|
| Nothing chosen (new observation) | the buttons, the counter "Fotos: 0 de 10 · Vídeos: 0 de 3", no list |
| A file refused on the device | the row "Recusada" with the message and "Remover da lista" |
| Sending | the rows with progress; a polite status "{n} de {total} arquivos enviados." at each file that ends |
| Everything sent | polite status "Todos os arquivos foram enviados."; the screen goes on |
| Some failed | `Alert` (warning) "{n} arquivo(s) não foram enviados. Reenvie ou continue sem eles." above the list; the rows keep "Reenviar" |
| Gallery loading | square `Skeleton`s, as many as the observation's attachments |
| Gallery error (the observation could not be read) | the page's `Alert` (observation.md) |
| No permission to send | the add button is not drawn |
| No permission to view | the observation's own 403 state |
| Browser has no camera input (desktop) | the one button "Escolher arquivos" |

## Responsive

- 360 px: the three buttons as above; the list rows 64 px high with a 56 px preview; the `Sheet` and the viewer are full width, the viewer full height; the gallery is a 3-column grid; every control 44 px.
- From 768 px: one button "Escolher arquivos"; the list is a vertical list with 56 px previews; the gallery is a row of 96 px tiles that wraps; the viewer is `sm:max-w-3xl`.

## Accessibility

- Each of the three buttons is the visible label of a real `<input type="file">` kept in the tab order and visually hidden (6.17); the group is a `fieldset` with a legend. The choice is announced politely ("3 arquivos adicionados." / "Foto 1 adicionada.").
- A row reads "Foto 2, 1,8 MB, enviando, 42 por cento" only when it changes state, never at every percent: a polite status says "Foto 2 enviada." / "Foto 2 não enviada." and the summary "2 de 3 arquivos enviados.".
- "Reenviar" and "Remover da lista" have the file in their names: "Reenviar a foto 2", "Remover a foto 2 da lista".
- The viewer is a labelled `dialog`; arrow keys move between files; focus is trapped and returns to the thumbnail; the video's native controls are keyboard operable.
- Previews have the contextual `alt` above; a failed preview is text, not an empty box.
- Targets: 44 px on phones for the buttons, the row's remove, "Reenviar", the thumbnail menu, and the viewer's arrows. Reduced motion: no animation on the progress bar's fill beyond width changes.

## Acceptance criteria covered

- tasks-and-routines **AC-20** (each file in its own request, progress, "Reenviar", the observation and the other files stay), **AC-21** (the limit messages), **AC-22** (previews, whole photo, play or "Baixar vídeo"), **AC-23** (removal and the removed line).
- file-storage **AC-1** (the device sends a reduced JPEG), **AC-2** (the type message), **AC-3** (the device refuses the video above 60 MB and the photo above 10 MB), **AC-4** (cut connection, "Reenviar"), **AC-5** (403 and 404 are not drawn as files), **AC-6** (the removed line; the audit holds no content), **AC-9** (the page loads previews only, kept for a day), **AC-10** ("Baixar vídeo"), **AC-11** (503 `busy`, queue of 2).
- AC-24 (the export's folders) and AC-7, AC-8, AC-12 have no screen.

## Open points

- **The `capture` behavior** on the phones the team uses must be tried (iOS Safari and Android Chrome); the design keeps three buttons unless the camera does not open.
- **A video of up to 60 MB downloaded whole to play** can be slow over weak 4G; the line "Use o Wi-Fi" says so. A poster or a preview for videos does not exist (the API makes no preview for a video); the tile is a neutral square. If the manager asks for video frames, it is a backend change.
- **Progress needs the `XMLHttpRequest` helper** in `lib/api/` (a shared change; the list is below).

## Code for the integration task (for `frontend-dev`)

Not design-system text; listed so nothing is forgotten (also noted in `docs/product/features/file-storage.md`, "Shared changes", item 4):

1. `next.config` CSP: `media-src 'self' blob:` and `img-src 'self' blob: data:` (previews and whole photos are `blob:` URLs). `Permissions-Policy: camera=()` is **not** changed.
2. `src/lib/api/`: `uploadWithProgress(path, file, { onProgress, signal })` over `XMLHttpRequest` (`withCredentials`, `X-Company-Id`), turning an error body into an `ApiError`. `fetch` has no upload progress.
3. `src/lib/`: `reducePhoto(file)` (decode with the orientation, scale to at most 2,048 px on the long side, JPEG, white background for transparency; one at a time) and `isPlayableVideo(type)`.
4. `components/shared/file-input.tsx`: the multiple variant of 6.17.
