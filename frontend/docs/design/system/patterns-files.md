# Patterns: sending and downloading files (sections 6.17 and 6.18)

### 6.17 Choosing a file to send (`FileInput`)

Two variants of one control. The **single** variant chooses one file that stays in the browser until the form is submitted (the certificate, `screens/fiscal/certificate-dialog.md`; the XML and PDF of a received note, `screens/fiscal/invoice-attach-form.md`); nothing uploads on choosing. The **multiple** variant chooses photos and videos for a record that already exists or is about to be saved (the observations of `tasks`, `screens/tasks/attachments.md`); the screen keeps the list, shows each file's state and progress, and sends each file in its own request.

**Single variant:**

```
XML da nota (opcional)
[ Escolher arquivo ]  Nenhum arquivo escolhido
Arquivo (after choosing):  [ Trocar arquivo ]  nf-4821.xml  (310 KB)  [x]
```

- **Control:** a real `<input type="file">` (kept in the tab order, visually hidden) with an `outline` `Button` as its visible face, "Escolher arquivo" and, once there is a file, "Trocar arquivo"; to its right the name (truncated, full name in `title`), the size (`FileSize`, 7.11), and a `ghost` icon button `X` named "Remover o arquivo". Always inside a `Field` with its label, helper, and error. There is no drop zone in this variant: the button is the one way, so the keyboard, the phone, and the screen reader have the same path. The only drop zone is the **batch variant** below.
- **Props:** `accept` (extensions and types), `maxBytes`, and whether it is required. The screen's spec gives the three.
- **Checks before sending** (the API stays the authority): the extension and type, then the size, then an empty file. Messages, with the spec's own wording for the kind of file: "Use o arquivo {XML/PDF/do certificado}, com final {.xml/.pdf/.pfx}." · "O arquivo passa de {1 MB}. Escolha um menor." · "O arquivo está vazio." A refused file is not kept. Choosing a new file replaces the old one.
- **Phones:** the button is full width at 44 px and opens the system picker; no camera is requested.
- **Accessibility:** the visible button is the native input's label and takes the focus ring; the choice is announced politely ("Arquivo escolhido: nf-4821.xml, 310 KB"); the error is tied with `aria-describedby`.
- **Sending:** a form with files is submitted as `multipart/form-data`, with the submit button's pending label; a file is never read into the page's memory beyond what the browser needs.

**Multiple variant** (photos and videos):

- **Props:** `multiple`, `kinds` (`photo`, `video`), `maxPhotos`, `maxVideos`, `existing` (how many of each are saved or in the screen's list), `messages`, and `onFiles(files)`. The component only **chooses** and hands the `File`s up; the screen owns the list, the reduction, the queue, and the sending (`screens/tasks/attachments.md`).
- **On a phone** (`pointer: coarse`): three buttons in a `fieldset` named "Adicionar fotos e vídeos", each a real `<input type="file">` with a visible button as its label: "Tirar foto" (`accept="image/*"`, `capture="environment"`), "Gravar vídeo" (`accept="video/*"`, `capture="environment"`), side by side at 44 px (`outline`, icons `Camera` and `Video`), and "Escolher da galeria" (`accept="image/*,video/*"`, `multiple`), full width under them (`ghost`, `ImagePlus`). The camera opens through the file picker: **the page never opens the camera itself** (no `getUserMedia`, no in-page preview), so `Permissions-Policy: camera=()` stays. The permission and the interface of the camera are the phone's.
- **On a computer:** one button "Escolher arquivos" (`accept` the six types and HEIC, `multiple`); no `capture`.
- **At a limit** the button of that kind is disabled and a visible line says why ("Esta observação já tem 10 fotos."). Choosing more than fits keeps the first ones that fit and says so in an `Alert` (info).
- **A file's name is never shown or sent**: the camera's names mean nothing. The list says "Foto 1", "Vídeo 1", and the size.
- **Checks on the device** (the API stays the authority), with the wording of the API: "Este arquivo não é uma foto nem um vídeo válido. Envie uma foto (JPG, PNG ou WEBP) ou um vídeo (MP4, MOV ou WEBM)." · "O arquivo está vazio." · "A foto passa de 10 MB." · "O vídeo passa de 60 MB. Grave um vídeo mais curto." · "Não foi possível ler esta foto. Envie em JPG, PNG ou WEBP." · "Não foi possível ler este vídeo. Escolha de novo ou grave outro." A refused file is shown as a refused row and is not kept.
- **Photos are reduced on the device** before they are queued: the long side at most 2,048 px, as JPEG, with the orientation applied, a HEIC included (#119); the re-encoding drops the GPS position and the phone's model. A video goes without the place where it was filmed. The helpers are `reducePhoto` (`lib/media.ts`), `withoutPlace` (`lib/video-place.ts`), and `uploadWithProgress` (`lib/api/upload.ts`).
- **Accessibility:** each button is the label of its input, with the focus ring; the choice is announced politely ("3 arquivos adicionados."); every row has a remove button named with the file ("Remover da lista: Foto 2"); progress is written in words and a polite status says when a file ends, never at every percent.
- **Not kept in a draft:** the files of a step form are never written to `sessionStorage` (6.20).

**Documents variant** (PDF or photo of a record, up to 10 files, 20 MB each): the multiple variant with `accept` PDF and photos, no video, and the device's file name never shown ("PDF 1", "Foto 1"). First use: the signed contract, `screens/finance/contract-signed-copies.md`. **Exception (2026-11-05):** `screens/finance/document-attachments.md` shows the file's own name ("nf-4821.xml", "boleto-energia.pdf") because for fiscal documents the name carries meaning; it also accepts HEIC and the NF-e XML, as a single file per document (the single variant) with a preview of the XML.

**Batch variant** (many files from a folder, each with its own result; first use: `screens/fiscal/import.md`). A drop zone is allowed only here, and only as a shortcut to the button:

- **The button stays the path:** a real `<input type="file" multiple>` in the tab order, with an `outline` `Button` as its label. The zone is a plain `div` with no role and no focus stop.
- **Drag over:** the text changes ("Solte para enviar") and the border and fill use the `primary` and `accent` tokens, 3:1 against the background; no transition under `prefers-reduced-motion`. The page calls `preventDefault` on `dragover` and `drop`, so a missed drop never navigates away. A dropped folder is refused with a message.
- **Coarse pointer:** no drop text; the zone is the button (full width at 44 px below 640 px) and the limits line.
- **Files:** each is checked on the device, gets its own row with its own state, and goes in its own request with its own `Idempotency-Key`; one file's failure never stops the others. The file name is shown, because here it is how the member recognises the file (truncated, with the full name in the accessible name). Files are never written to a draft (6.20).
- **Announced:** "{n} arquivos adicionados." once per choice, never per file or per percent.

### 6.18 Downloading and viewing a file

Three cases. The first two are a button (or a link styled as one) that says what it downloads and, when it is large, its size: "Baixar XML", "Baixar DANFE (PDF)", "Baixar PDF", "Baixar .zip".

- **A company file** (a note's XML or PDF, `GET /invoices/{id}/xml`): the route needs the session and `X-Company-Id`, which a plain link cannot send. The button calls the API client, shows `Spinner` and "Baixando…", saves the blob with the name from `Content-Disposition` (fallback "nota-{chave de acesso}.xml"), and says "Arquivo baixado." in a polite status. An error is a toast with the API's message. These files are small (an XML up to 1 MB, a PDF up to 5 MB).
- **A user's file with no company** (the company export, `GET /company-exports/{id}/download`): large, and it needs only the session cookie. It is a plain `<a href>` to the API styled as a `Button` with `Download`: the browser downloads it without loading it into memory, and `Content-Disposition: attachment` keeps the page where it is. The page cannot show the API's message if it answers 404; it refreshes its list on focus and draws the link only for a file that still exists.
- **A photo or video of a record** (`GET /observations/{id}/attachments/{attachment_id}` and `/preview`): like a company file, the route needs the session and `X-Company-Id`, so the component fetches it through the API client and shows or saves a `blob:` URL. A **preview** (320 px, a photo only) is fetched when its tile scrolls into view. A **whole photo** is fetched when the viewer opens, with the preview shown meanwhile. A **video** is fetched whole, only when the person taps "Tocar vídeo (12,4 MB)", with a progress bar ("Baixando o vídeo… 40%"), and then played from the `blob:` URL; it is held in memory (up to 60 MB) and the URL is revoked on closing the viewer. A video the browser cannot play (an iPhone's HEVC on a computer) is offered as "Baixar vídeo" (the button of the first case, with the size). The first case's "These files are small" does not hold for videos. The viewer of both is `components/shared/media-viewer.tsx` (`MediaViewer`: an item with `kind: "video"` is a video, any other a photo); its texts are in `screens/tasks/attachments.md`. This case needs `img-src blob:` and `media-src blob:` in the CSP of `next.config`.
- **A table exported in the browser** (CSV, from the data already on screen, no API route; first used by `screens/finance/shareholder-position.md`): the button "Baixar CSV" (`Download`) builds the file on the client and saves it as a blob. UTF-8 with BOM, separator `;`, CRLF, decimal comma, no thousands separator and no "R$" in number cells (a spreadsheet reads them as numbers), file name in kebab-case with the date. A text cell starting with `=`, `+`, `-`, `@` or a tab gets a leading `'` (formula injection). Success is the polite status "Arquivo baixado."; an error is a toast "Não foi possível gerar o arquivo. Tente de novo." A PDF is the browser's print (6.23).
- The button is drawn only for a file that exists and that the member may read; the size is shown from the response when known.
