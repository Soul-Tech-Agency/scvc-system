# Fotos e vídeos de uma observação

**Not a route.** The components that choose, send, show, play, and remove the photos and videos of an observation. Used by `observation-form.md` (the last step), `observation.md` (the section "Fotos e vídeos"), `daily-report.md` (previews that open the viewer), and, as small previews, `task.md` and `routine-run.md`; `observations.md` shows only the count. · **Phone-first** (6.22) · **Users:** the employee on the phone who takes the photo; the manager who looks at it · **Permission:** sending needs to be the observation's author, an owner, or `observation:update`; viewing follows who can read the observation

Rules: `docs/product/features/file-storage.md` and `tasks-and-routines.md` (AC-20 to AC-24), `backend/crates/shared_kernel/docs/file-storage.md` (Types and limits, On the device, Sending, Viewing, Removal), `backend/crates/tasks/docs/attachments.md`. Patterns: `design-system.md` 6.17 (the multiple variant of `FileInput`) and 6.18 (viewing the photo or video of a record), 6.4, 6.5, 6.8, 7.11 (`FileSize`), 9; `screens/upload/upload-file-row.md` (the row of a file).

## Purpose

An observation is evidence: what was seen, with the photo. The employee takes the photo with the phone's camera, sees it queued, and sends it over the signal he has, without ever typing the observation twice. The manager sees small previews and opens one to see it whole or to play the video.

The decisions behind the screen: the observation is saved first and each file goes by itself, in parts (`../upload/chunked-upload.md`), so a file that was cut goes on alone, from where it stopped (file-storage AC-4, chunked-upload AC-21); a photo is reduced on the device before it goes (AC-1); a video goes without the place where it was filmed and is refused above 60 MB before it goes (AC-3); a file that is not sent yet lives only in the open tab (the draft of 6.20 never holds files).

## The multiple variant of `FileInput` (6.17)

6.17 has two variants of one control. The single one is for a file that stays in the browser until the form is submitted (no camera is requested on phones); the multiple one is for the photos and videos of this screen. 6.17 holds the rules; this table is what the screens below rely on, against the single variant.

| Single variant | Multiple variant (here) |
|---|---|
| one file, "Escolher arquivo" | `multiple`: several files in one go; the screen keeps the list |
| phones: the system picker, no camera | phones (`pointer: coarse`): three buttons, each a real `<input type="file">`: "Tirar foto" (`accept="image/*"`, `capture="environment"`), "Gravar vídeo" (`accept="video/*"`, `capture="environment"`), and "Escolher da galeria" (`accept="image/*,video/*"`, `multiple`). The camera opens through the file picker: **no in-page camera and no `getUserMedia`**, so `Permissions-Policy: camera=()` stays as it is |
| desktop: "Escolher arquivo" | desktop: one button, "Escolher arquivos" (`accept` the six types and HEIC, `multiple`); no `capture` |
| the name and size of one file | a list with a row per file: "Foto 1" / "Vídeo 1", the size, the state with its progress, and the photo |
| nothing uploads on choosing | the same in the form, where the observation does not exist yet; on the observation's page a chosen file goes at once |
| `accept`, `maxBytes`, required | adds `kinds`, `maxPhotos`, `maxVideos`, `existing` (how many of each are saved or in the list), and `messages` |

The three phone buttons are in one `fieldset` named "Adicionar fotos e vídeos". "Tirar foto" and "Gravar vídeo" sit side by side (each `flex-1`, `h-11`, `outline`, icons `Camera` and `Video`); "Escolher da galeria" is full width under them (`ghost`, `ImagePlus`). `capture` cannot be combined with `multiple`, which is why the gallery is a separate input.

## `MediaChooser` (choosing, and the list of what was chosen)

The same block in the form's last step and on the observation's page.

```
Fotos: 2 de 10 · Vídeos: 1 de 3

[ (camera) Tirar foto ] [ (video) Gravar vídeo ]
[        (imagem) Escolher da galeria          ]
Fotos até 10 MB. Vídeos até 60 MB, cerca de 30 segundos.

+------------------------------------------------+
| (relógio) Foto 1                               |
|           Foto · 1,8 MB                        |
|           Pronta                               |
|           [ foto ]                             |
| [              Remover da lista              ] |
+------------------------------------------------+
| (roda)    Foto 2                               |
|           Foto · 5,1 MB                        |
|           Preparando…                          |
+------------------------------------------------+
As fotos e os vídeos são enviados quando você registrar a observação.   (only in the form)
```

- **Counter** (a polite status when it changes): "Fotos: {n} de 10 · Vídeos: {m} de 3": the saved ones plus the ones in the list. A refused file does not count.
- **At a limit** the button of that kind is `disabled` and a visible line under the group says why: "Esta observação já tem 10 fotos." · "Esta observação já tem 3 vídeos." (the API's words). Choosing more at once than fits keeps the first ones that fit and shows an `Alert` (info) "Só cabem 10 fotos por observação. As primeiras foram adicionadas." · "Só cabem 3 vídeos por observação. Os primeiros foram adicionados."
- **Names:** the device's file name is never shown nor sent (the camera's names mean nothing): "Foto 1", "Foto 2", "Vídeo 1", counted after the ones the observation has; a file that is neither is "Arquivo 1". A number is not used twice while the list has it.
- **"Remover da lista"**: immediate, no confirmation. It frees the slot, and what the server had of the file is canceled there.
- **Required:** never. The step's title is "Fotos e vídeos (opcional)".
- **Not in the draft:** the field is `sensitive` with `file: true`; a restored draft says "Por segurança, não guardamos os arquivos. Escolha de novo." (6.20).

### The state of a file

The row is the app's `UploadFileRow`. Every state has an icon and words; color is never the only signal. The progress bar is decoration (`aria-hidden`); the percentage is written beside it.

| State | Row shows | Controls |
|---|---|---|
| Preparing (a photo being reduced, a video being read) | `Spinner`, "Preparando…" | none |
| Ready (only in the form) | `Clock`, "Pronta" / "Pronto" | "Remover da lista" |
| Waiting its turn (on the observation's page) | `Clock`, "Aguardando" | "Remover da lista" ("Cancelar envio" when part of it is on the server) |
| Waiting for room (an interrupted video of this page holds it) | `Clock`, "Aguardando os envios anteriores terminarem" | the same |
| Too many files in a short time | `Clock`, "Muitos arquivos enviados em pouco tempo. O envio continua sozinho assim que for possível." | the same |
| Checking | `Spinner`, "Conferindo o arquivo…" | "Cancelar envio" |
| Sending | `Progress`, "Enviando… 42%", "25,2 de 60,0 MB" and, for a file of more than one part, "Pode ser continuado até 27/11 às 14:30."; then "Anexando…" until the answer | "Cancelar envio" (not while "Anexando…"; it asks first when two parts or more are stored) |
| A part failed, or the server is busy | `Spinner`, "Tentando de novo (1 de 3)…" | "Cancelar envio" |
| No internet | `WifiOff`, "Sem internet. O envio continua quando a conexão voltar." | "Cancelar envio" |
| Sent | the row leaves and the file is in the gallery. One toast when the list has nothing more to send: "Foto enviada." / "Vídeo enviado." for one file, "3 arquivos enviados." for more | none |
| The observation already had it (the same bytes) | the row leaves, nothing is added. One toast (info) at the end: "Esta foto já estava na observação." / "Este vídeo já estava na observação.", "2 arquivos já estavam na observação." for more | none |
| Interrupted | `TriangleAlert`, "Envio interrompido em 42%." and until when the rest may go ("Envio interrompido. Toque em Tentar de novo." when nothing was stored) | "Tentar de novo", "Cancelar envio" |
| Canceling | `Spinner`, "Cancelando…"; the next file starts when it ends | none |
| Not sent | `CircleAlert`, "Não enviado. {message}" | "Tentar de novo" ("Enviar de novo" when it starts from zero), "Remover da lista" |
| Refused, by the device or by the API | `CircleAlert`, the message | "Remover da lista" |

### Checks on the device (the API stays the authority)

| Rule | Message |
|---|---|
| Not a photo (JPG, PNG, WEBP; a HEIC becomes JPEG) or a video (MP4, MOV, WEBM) | "Este arquivo não é uma foto nem um vídeo válido. Envie uma foto (JPG, PNG ou WEBP) ou um vídeo (MP4, MOV ou WEBM)." |
| Empty file | "O arquivo está vazio." |
| A photo that cannot be decoded (a damaged file, HEIC included) | "Não foi possível ler esta foto. Envie em JPG, PNG ou WEBP." |
| An MP4 or MOV that cannot be read | "Não foi possível ler este vídeo. Escolha de novo ou grave outro." |
| The HEIC converter could not be downloaded (60 s): "Não enviado.", with "Tentar de novo" | "A internet está fraca e a foto não foi preparada. Tente de novo. Se não der, recarregue a página." |
| A photo still above 10 MB after the reduction | "A foto passa de 10 MB." |
| A video above 60 MB | "O vídeo passa de 60 MB. Grave um vídeo mais curto." |

The type is decided by the file's real type (`File.type`, then its extension when the browser leaves it empty; `.heic` and `.heif` are photos whatever the type); the API reads the first bytes and has the last word (file-storage AC-2).

### The reduction of a photo (on the device)

Before a photo is ready: decode it respecting the camera's orientation, scale it so the long side is at most 2,048 px (a smaller photo is kept at its size), and encode it as JPEG. Re-encoding drops the GPS position and the phone's model (decision 7). A PNG with transparency gets a white background. A HEIC the browser cannot decode goes through the HEIC converter, downloaded only then (#119). One photo at a time, so a phone with a modest memory does not decode ten 12 MP photos at once. The reduced file is what is shown, sized, and sent.

A video goes without the place where it was filmed (`withoutPlace`, `lib/video-place.ts`). Its size is read and the 60 MB limit is checked at once.

## Sending

The observation is saved first (`POST /observations`, in `observation-form.md`). Without files the form goes back to where it came from. With files it goes to the observation's page, already at "Fotos e vídeos", and the sending starts there by itself: the observation exists, and its page is where a file that did not go is sent again. There is no panel over the form.

| Rule | Detail |
|---|---|
| In parts | every photo and every video, whatever its size (`../upload/chunked-upload.md`; `lib/api/chunked-upload.ts`): `POST /uploads` with the purpose `tasks_observation_attachment` and the observation, the parts of 1 MiB, then `POST /observations/{id}/attachments` with `upload_id` and `file_name` (a neutral name). The size and the SHA-256 are those of the file that leaves the device: the photo already reduced, the video already without the place. 201 answers the attachment; 200, the one the observation already had |
| One at a time | in the order chosen: a person never has two files of an observation on the way. On a weak signal one at a time finishes more of them. A refused or interrupted file does not stop the next |
| A cut | the parts are tried again and go on by themselves when the connection is back, as in every upload in parts; after that, "Tentar de novo", the connection coming back, or the person coming back to the tab sends only what is missing (not while the question "Cancelar o envio?" is open) |
| No answer to the last step ("Anexando…"), or the upload expired there | the file may be saved, so the screen **reads the observation at once**: a new file of the same kind and size is the one sent, and nothing goes twice. If it isn't there, "Envio interrompido em 100%." with "Tentar de novo", which reads the observation again before attaching; if that reading fails too, nothing is sent |
| A file that will never go (refused, or no permission) | what the server had of it is canceled, so it holds no room |
| 100 MB of a person's uploads at once, in every company | a file that doesn't fit beside an interrupted one of this page waits for it. When the server has no room (429 `upload_budget`): "Não enviado." with its message, and the notice "Stopped uploads" below |
| Too many files in a short time (429 `too_many_requests`: 120 in 10 minutes, 200 in an hour) | the whole list waits, and the screen asks again by itself every minute until the server accepts. No file leaves the list. The browser can't read the answer's `Retry-After`, and a refused try doesn't count in the limits |
| Time | the phone's screen stays on while a file goes |
| Leaving the page | while a file waits, goes, or was not sent, every way out asks: "Sair sem terminar o envio?", "As fotos e os vídeos que ainda não foram enviados serão perdidos. A observação continua registrada.", "Voltar" and "Sair desta tela"; closing the tab shows the browser's own question. With a video partly sent the text says until when it can go on: "Vídeo 1 fica guardado até 27/11 às 14:30. Para continuar, abra esta tela de novo e escolha o mesmo arquivo.", and, with others in the list, "Os outros arquivos que ainda não foram enviados serão perdidos. A observação continua registrada." Leaving stops the sending and cancels nothing on the server. Refused files alone do not ask. On a phone, "Mantenha esta tela aberta até terminar." shows under the list |
| Leaving the form | with files chosen it asks first (`observation-form.md`, "States and texts") |
| Who left the form before the answer | the observation is saved and the files wait in the tab: an error toast that stays, "As fotos e os vídeos da observação ainda não foram enviados. Abra a observação para enviar.", with "Abrir observação" |
| The files stay in memory | from the form to the observation's page they live in the tab (`lib/files-to-send.ts`): reloading or closing it, "Sair", or the end of the session loses them |

**Errors of one file** (they never touch the others, nor the observation):

| Answer | The row says | Notes |
|---|---|---|
| network failure, the connection dropped midway, a 5xx, 503 `timeout` | "Envio interrompido em 42%.", or "Envio interrompido. Toque em Tentar de novo." when nothing was stored | see "A cut" and "No answer" above |
| 422 `invalid` on `file` or `size_bytes`, 422 `attachment_limit`, 403 `forbidden`, 404 `not_found` | the API's message | only "Remover da lista" (it would be refused again); a 403 also reads the person's permissions again |
| 410 `upload_expired`, 422 `upload_corrupt`, 404 on `upload_id`, 409 `conflict` | "Não enviado." and the words of `chunked-upload.md` | "Enviar de novo" (from zero) |
| 429 `upload_budget`, 503 `busy` after the retries, any other | "Não enviado." and the API's message | "Tentar de novo" |
| 429 `too_many_requests` | see "Too many files" above | goes on by itself |

### Stopped uploads (`StoppedUploads`)

A video left in the middle, in another observation or in another screen, holds the person's 100 MB for up to 24 hours. When a file is refused for lack of room, the screen reads the person's own uploads in the company (`GET /uploads`) and shows an `Alert` (warning) under the list, without the ones of this page and the ones being attached:

- **Canceling them is enough:** "1 envio que não terminou ocupa 60,0 MB dos seus 100 MB." / "2 envios que não terminaram ocupam 100,0 MB dos seus 100 MB." and the button "Cancelar o envio parado" / "Cancelar os envios parados". It asks first (`ConfirmDialog`): "Cancelar os envios parados?", "O que já foi enviado deles será descartado e os arquivos não serão anexados. Se algum estiver sendo enviado agora em outra aba ou em outro aparelho, também para.", "Voltar" and "Cancelar os envios". Each is canceled (`DELETE /uploads/{id}`, which frees the room at once), the focus goes to the section's title, and the refused files go by themselves.
- **Nothing is listed, here or in another company:** "Não há envio parado para cancelar. O espaço volta em alguns minutos." (an expired upload that waits for the cleanup).
- **It wouldn't be enough** (the rest is in another company, or is of this page): no notice; the API's message on the row says what to do.
- The API doesn't say of which record an upload is, so the notice can't either.

## `ObservationFiles` (the section of the observation's page)

The files of the observation in the order they were sent, the lines of the removed ones, and, for who may send, `MediaChooser` right under them.

```
+------------------------------------------------+
| Fotos e vídeos (3)                             |
| [ img ]      [ img ]      [ ▶ ]                |
| Ana          Ana          Ana · 12,4 MB        |
| 08:32  [⋯]   08:33  [⋯]   08:35  [⋯]           |
|                                                |
| (ImageOff) Foto removida por Ana em 17/10/2026.|
|                                                |
| Fotos: 2 de 10 · Vídeos: 1 de 3                |
| [ Tirar foto ] [ Gravar vídeo ]                |
| [       Escolher da galeria      ]             |
| Fotos até 10 MB. Vídeos até 60 MB, …           |
+------------------------------------------------+
```

- **A thumbnail** is a `button` (96 px on a computer, a 3-column grid on phones) with the photo's 320 px preview (`GET /observations/{id}/attachments/{attachment_id}/preview`) or, for a video, a neutral square with the `Play` icon. Its name: "Abrir foto 2 de 3" · "Abrir vídeo 1 de 1".
- **The preview is a blob.** The route needs the session and `X-Company-Id`, which `<img src>` cannot send: the component fetches it through the API client and shows a `blob:` URL, only when it scrolls into view (`IntersectionObserver`); the browser keeps each for a day. While it loads, a muted square; if it fails, `ImageOff`, "Não foi possível carregar" and the link "Tentar de novo".
- **Under each thumbnail**, two `text-xs` lines: who sent it (and a video's size), then the time and a menu (44 px on phones) named "Ações da foto 2" / "Ações do vídeo 1": "Abrir", and, for who may remove it (the person who sent it, an owner, or `observation:update`), after a `Separator`, "Remover foto" / "Remover vídeo" in `text-destructive`.
- **A removed file** is a line under the thumbnails: `ImageOff` (or `VideoOff`) and "Foto removida por Ana em 17/10/2026." / "Vídeo removido por Ana em 17/10/2026." ("(não é mais membro)" after a name that left).
- **Adding** is on the page itself: no button that opens a sheet. This is also the way to attach a photo that was taken without signal: the observation is recorded later with its own date (the "Foi em outro dia?" field, `observation-form.md`), then the photo is added here.
- **Count in the heading:** the files not removed ("Fotos e vídeos (3)").
- **Empty:** "Nenhuma foto ou vídeo." (muted), and the chooser for who may send.

**Small previews** (an observation in the history of a task and in the list of a routine's run): under "Fotos e vídeos (n)", up to 4 squares of 56 px that lead to the observation. They are out of the tab order and hidden from the screen reader, because "Ver", right below, goes to the same place.

**In the day's report** (`daily-report.md`): a list "Fotos e vídeos" under each observation with every file not removed, as squares of 72 px. They are the same buttons of the section above (`PreviewButton`: the name "Abrir foto 2 de 3", the failed preview with "Tentar de novo") and open the same viewer, without the lines under them and without the menu.

## `MediaViewer` (opening a photo or a video)

The app's shared viewer (`components/shared/media-viewer.tsx`; an item with no `kind` is a photo): a `Dialog` (6.4), full screen below 640 px (`h-dvh`, no rounded corners), `sm:max-w-3xl` above. It opens from a thumbnail and walks through the observation's files not removed.

```
+----------------------------------------------------+
| 2 de 3 · Foto                                 [x]  |
| Ana Souza · 17/10/2026 às 08:33                    |
|                                                    |
| [ <  ]        (the photo, object-contain)    [ > ] |
+----------------------------------------------------+
```

- **The title** counts photos and videos together, as the arrows walk through them: "2 de 3 · Foto", "3 de 3 · Vídeo". When every file is of the same kind it reads "Foto 2 de 3".
- **A photo:** shows the 320 px preview at once, stretched and softened, while the whole photo downloads (`GET .../attachments/{attachment_id}`, a blob); then the whole photo replaces it. "Carregando a foto…" sits over the preview meanwhile. If the download fails: "Não foi possível carregar a foto.", the API's message and "Tentar de novo".
- **A video** is not downloaded on opening: it shows the `Play` icon, "O vídeo é baixado inteiro antes de tocar. Se puder, use o Wi-Fi." and the button "Tocar vídeo (12,4 MB)". The route cannot be played straight by `<video src>` (the session), so the video is **downloaded whole as a blob**, up to 60 MB: the button gives place to a `Progress` with "Baixando o vídeo… 40%" and then to a native `<video controls playsInline>`, which starts because the person asked for it; nothing else in these screens plays by itself. The video takes the focus the button left, unless the person moved it meanwhile, and is named like the viewer's title ("3 de 3 · Vídeo"). If the download fails: "Não foi possível baixar o vídeo.", the message and "Tentar de novo".
- **A video the browser cannot play** (an iPhone's HEVC on a computer, a `.mov` that Chrome refuses): "Este navegador não consegue tocar este vídeo." and the button **"Baixar vídeo (12,4 MB)"**, which saves the blob with the name from `Content-Disposition` (`2026-10-17-1.mov`). (file-storage AC-10, tasks AC-22)
- **"Baixar vídeo" is also offered under a video that plays** (`outline`), so a manager can keep it.
- **Previous and next:** `ghost` icon buttons "Foto anterior" / "Próxima foto" ("Vídeo anterior" / "Próximo vídeo" when the neighbor is a video), `ArrowLeft` and `ArrowRight` keys (inside the video's own controls they are the video's), disabled at the ends: the button that had the focus gives it to the dialog, and the keys go on working. A video that is playing stops when the person moves.
- **Close:** the `X` ("Fechar"), `Esc`; focus returns to the thumbnail that opened it. The `blob:` URLs are revoked on close.
- **Removal is not here.** The viewer is a dialog and a dialog never opens another (6.4); "Remover" is in the thumbnail's menu.
- **Text alternative:** a photo's `alt` is "Foto {n} de {total} da observação de {data}, {setor}{, ponto}". The observation's own text, on the same page, is the description of what the photo shows, and the alternative of a video, which has no captions (noted for the accessibility review).

## Removing a photo or a video

`ConfirmDialog` `simple`, opened from the thumbnail's menu. Title "Remover esta foto?" / "Remover este vídeo?". Text "O arquivo é apagado de vez e não há como recuperá-lo. A observação continua." Buttons "Cancelar" and "Remover". Pending "Removendo…". Success: toast "Foto removida." / "Vídeo removido.", the thumbnail gives place to the line of the removed one, and the focus goes to the section's title. Call: `DELETE /observations/{id}/attachments/{attachment_id}` (`tasks_attachment_remove`). An error is a toast and the dialog stays open; 404 (somebody removed it first) counts as removed.

## States and texts

| State | What the user sees |
|---|---|
| Nothing chosen (new observation) | the counter "Fotos: 0 de 10 · Vídeos: 0 de 3", the buttons and the limits; no list |
| A file refused on the device | its row with the message and "Remover da lista" |
| Sending | the rows with progress; each file goes to the gallery as it arrives, and one toast at the end says how many (a toast per file piled up over the photos) |
| Some not sent | their rows keep "Tentar de novo"; the page asks before leaving |
| Gallery loading | each photo's muted square; the page's own skeleton while the observation is read (`observation.md`) |
| Gallery error (the observation could not be read) | the page's `Alert` (`observation.md`) |
| No permission to send | the chooser is not drawn |
| No permission to view | the observation's own 403 state |

## Responsive

- 320 and 360 px: the three buttons as above; the row's buttons full width; the viewer full screen; the gallery is a 3-column grid; every control 44 px.
- From 768 px: one button "Escolher arquivos" (with a mouse); the gallery is a row of 96 px thumbnails that wraps; the viewer is `sm:max-w-3xl`.

## Accessibility

- Each of the three buttons is the visible label of a real `<input type="file">` kept in the tab order and visually hidden (6.17); the group is a `fieldset` with a legend. The choice is announced politely ("3 arquivos adicionados.").
- The rows speak only when a file is interrupted, not sent or refused, never at every percent (`UploadAnnouncer`); the wait after too many files is said once; the files that arrive are told by the toast at the end.
- The row's buttons have the file in their names: "Tentar de novo o envio de Foto 2", "Enviar Foto 2 de novo", "Cancelar envio de Foto 2", "Remover da lista: Foto 2".
- The viewer is a labelled `dialog`; arrow keys move between files; focus is trapped and returns to the thumbnail; the video's native controls are keyboard operable.
- A failed preview is text, not an empty box.
- Targets: 44 px on phones for the buttons, the row's buttons, the thumbnail's menu, and the viewer's arrows.

## Acceptance criteria covered

- chunked-upload **AC-21** (each file in parts, on its own, the photo reduced before), and AC-8 to AC-12, AC-16 and AC-17 on this screen.
- tasks-and-routines **AC-20** (each file by itself, progress, "Tentar de novo", the observation and the other files stay), **AC-21** (the limit messages), **AC-22** (previews, whole photo, play or "Baixar vídeo"), **AC-23** (removal and the removed line).
- file-storage **AC-1** (the device sends a reduced JPEG), **AC-2** (the type message), **AC-3** (the device refuses the video above 60 MB and the photo above 10 MB), **AC-4** (cut connection, "Tentar de novo"), **AC-5** (403 and 404 are not drawn as files), **AC-6** (the removed line; the audit holds no content), **AC-9** (the page loads previews only, kept for a day), **AC-10** ("Baixar vídeo"), **AC-11** (503 `busy`).
- AC-24 (the export's folders) and AC-7, AC-8, AC-12 have no screen.

## Open points

- **The `capture` behavior** on the phones the team uses must be tried (iOS Safari may still offer the library; Android Chrome opens the camera); the design keeps three buttons unless the camera does not open.
- **A video of up to 60 MB downloaded whole to play** can be slow over weak 4G; the line about the Wi-Fi says so. A poster or a preview for videos does not exist (the API makes no preview for a video). If the manager asks for video frames, it is a backend change.
