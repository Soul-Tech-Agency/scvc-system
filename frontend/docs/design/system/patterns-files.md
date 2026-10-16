# Patterns: sending and downloading files (sections 6.17 and 6.18)

### 6.17 Choosing a file to send (`FileInput`)

Used by the certificate (`screens/fiscal/certificate-dialog.md`) and by the XML and PDF of a received note (`screens/fiscal/invoice-attach-form.md`). The file stays in the browser until the form is submitted; nothing uploads on choosing.

```
XML da nota (opcional)
[ Escolher arquivo ]  Nenhum arquivo escolhido
Arquivo (after choosing):  [ Trocar arquivo ]  nf-4821.xml  (310 KB)  [x]
```

- **Control:** a real `<input type="file">` (kept in the tab order, visually hidden) with an `outline` `Button` as its visible face, "Escolher arquivo" and, once there is a file, "Trocar arquivo"; to its right the name (truncated, full name in `title`), the size (`FileSize`, 7.11), and a `ghost` icon button `X` named "Remover o arquivo". Always inside a `Field` with its label, helper, and error. There is no drop zone: the button is the one way, so the keyboard, the phone, and the screen reader have the same path.
- **Props:** `accept` (extensions and types), `maxBytes`, and whether it is required. The screen's spec gives the three.
- **Checks before sending** (the API stays the authority): the extension and type, then the size, then an empty file. Messages, with the spec's own wording for the kind of file: "Use o arquivo {XML/PDF/do certificado}, com final {.xml/.pdf/.pfx}." · "O arquivo passa de {1 MB}. Escolha um menor." · "O arquivo está vazio." A refused file is not kept. Choosing a new file replaces the old one.
- **Phones:** the button is full width at 44 px and opens the system picker; no camera is requested.
- **Accessibility:** the visible button is the native input's label and takes the focus ring; the choice is announced politely ("Arquivo escolhido: nf-4821.xml, 310 KB"); the error is tied with `aria-describedby`.
- **Sending:** a form with files is submitted as `multipart/form-data`, with the submit button's pending label; a file is never read into the page's memory beyond what the browser needs.

### 6.18 Downloading a file

Two cases, both a button (or a link styled as one) that says what it downloads and, when it is large, its size: "Baixar XML", "Baixar DANFE (PDF)", "Baixar PDF", "Baixar .zip".

- **A company file** (a note's XML or PDF, `GET /invoices/{id}/xml`): the route needs the session and `X-Company-Id`, which a plain link cannot send. The button calls the API client, shows `Spinner` and "Baixando…", saves the blob with the name from `Content-Disposition` (fallback "nota-{chave de acesso}.xml"), and says "Arquivo baixado." in a polite status. An error is a toast with the API's message. These files are small (an XML up to 1 MB, a PDF up to 5 MB).
- **A user's file with no company** (the company export, `GET /company-exports/{id}/download`): large, and it needs only the session cookie. It is a plain `<a href>` to the API styled as a `Button` with `Download`: the browser downloads it without loading it into memory, and `Content-Disposition: attachment` keeps the page where it is. The page cannot show the API's message if it answers 404; it refreshes its list on focus and draws the link only for a file that still exists.
- The button is drawn only for a file that exists and that the member may read; the size is shown from the response when known.
