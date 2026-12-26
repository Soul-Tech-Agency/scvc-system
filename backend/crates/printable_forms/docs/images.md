# The templates' images (ADR 0035 A3.5, AC-81, AC-82)

The company's library of images and logos for its templates, in `printable_forms.logos`: `purpose` tells an `image` (offered only in the text) from a `logo` (offered only in the header). A draft takes them, and the previews and the documents draw them.

## Sending: `POST /printable-forms/images`

Multipart, in one request: `name`, `purpose` and `file`, with the file last. Only `printable_form_template:manage`; assistants and integration keys get 403.

The file goes whole, and not in parts through `/uploads`: it has at most 5 MB, and a new purpose there needs a migration in `app`, which the releases of A3.10 leave out.

**Order of the checks:**

1. `app`, before the handler: the uploads at once (8 held bodies in all, 2 per user, 4 per company; 503 `busy`), then 20 per hour per user (429; a busy answer spends nothing, any other answer spends one).
2. Before the body is read: the permission, then a first look at the company's limit of 200.
3. While it is read: 5 MB, or 1 MB when `purpose` came before the file and is `logo`. The purpose's limit is checked again before decoding.
4. The name (1 to 60 characters, under the rules of a template's name) and the purpose.
5. `shared_kernel::print_image`: the type by content, the pixels from the header, decoding and writing again.
6. The company still exists (`CompanyDirectory::kind`; 404 when it was removed meanwhile).
7. Both files stored, then the row.

**What is kept:** the print file (`printable_forms/<company_id>/<file_id>`) and the preview (`.preview`), both written by `print_image`; see "Images to print" in `crates/shared_kernel/docs/file-storage.md`. The bytes sent and the file's name are never kept. The decoders' versions (`zune-jpeg`, `png`) are held by `Cargo.lock`; the exact pin of `image` covers only that crate. `width_px`, `height_px`, `size_bytes` and `sha256` describe the print file.

**The row** is inserted in a READ COMMITTED transaction, under `pg_advisory_xact_lock(hashtextextended('printable_forms.logos:' || company_id, 0))`, taken as a statement of its own, with `lock_timeout` 5 s (503 `busy`). Under it, in this order:

- the company already has an image with the same print file, name and purpose: 200 with that one, and the new files are deleted. So sending again after a lost answer never keeps two;
- 200 images: 422 `invalid` on `file`;
- else the row and its audit event.

At the limit, a repeated sending is refused by the first look (step 2), before the server can know that it is the same image; the library already shows it.

**Failures:** storing and recording run in a task of their own, so a request dropped midway still ends in an image recorded or in nothing stored. A file that isn't recorded is deleted; when nobody can tell whether the commit happened, the files stay. A process that dies between storing and recording leaves files without a row: nothing reads them, and the company's purge deletes them with its folder. No job removes them earlier: `FileStorage` can't list a folder, and issued PDFs share it. A sending that passes step 6 just before the company is removed takes a few seconds more to end; only if the export and the purge also ended in those seconds would its files and row stay after them.

## The lock

Every transaction that writes images or stores a definition with one is READ COMMITTED and takes the lock above as a statement of its own before it searches (`infra/database/image_lock.rs`):

| Who | Mode | `lock_timeout` | On timeout |
|---|---|---|---|
| sending | exclusive | 5 s | 503 `busy` |
| deletion | exclusive | 2 s | 503 `render_busy` |
| draft save, draft edit, copy | shared, only when the definition has images | 5 s | 503 `render_busy` |
| the company's purge | exclusive | 5 s | the event is retried |

Draft save, draft edit and copy look the ids up in `logos` under the lock, by company and by purpose (a logo only in the header, an image only in the text), and answer 422 `invalid` "Imagem não encontrada. Envie a imagem de novo." with each path. So a deletion either finds the image in use, or the save that comes later doesn't find it. Publish and draft start take no lock: the row they start from already holds the ids.

## List, thumbnail and deletion

- `GET /printable-forms/images?purpose=&page=&per_page=`: newest first. An assistant gets fewer fields (`docs/assistant.md`).
- `GET /printable-forms/images/{id}/thumbnail`: the preview file, `no-store`, `nosniff`, with a fixed file name.
- `DELETE /printable-forms/images/{id}`: for good. `printable_forms.image_in_use` searches every version of every template of the company, published or draft, archived templates included: 409 `image_in_use`. The row, the audit event and `PrintImageDeleted` go in one transaction; the module's own subscriber then deletes both files. It changes no table, so it keeps no inbox entry; a missing file counts as deleted, and one that fails for good stays in the queue for `requeue-failed`.
- An unknown image, one already deleted and another company's answer 404, with no audit event.

## Drawing (`usecases/image/draw.rs`)

`DocumentImages` looks the ids up again at every render, by company and by purpose, and loads the files before the render permit:

| Route | File | An image that isn't the company's or for that place, or has no file |
|---|---|---|
| builder preview, publish | preview | 422 `invalid` with each path, "Imagem não encontrada. Envie a imagem de novo." |
| conversion | none, only the lookup | the same |
| issue preview | preview | 422 `invalid`, "Uma imagem deste modelo não foi encontrada. Avise quem edita os modelos da companhia." |
| issue, `check-printable-templates` | print | the same; the check prints an `ERROR` line |

- A print file must have the hash of its row. A preview has none recorded: its type, size and pixels are checked. A file that fails counts as missing; the log has the ids.
- **Turn:** at most 4 documents in the process, one per company, have their images in memory. The turn is taken before the first file is read and kept until the render ends, even one abandoned at its cap. Its wait counts in the render's (2 s in a preview or a publication, 10 s in an issue); past it, 503 `render_busy`. A document without images needs none.
- All the files together take at most 10 s, or 503 `render_busy`.
- **Memory** (measured on 2026-12-26, in release on Linux, over a process of 42 to 46 MB): the largest photos, 8 images and 5 MB, take 72 MB more for one document and 143 MB for two at once; 10 transparent images of 1,600 × 1,600 px take 125 MB and 263 MB. Two at once is the most there is (`DEFAULT_CONCURRENCY`). After the render the process goes back to where it was, because `typeset` forgets the decoded images at once; keeping them as the texts' (`EVICT_MAX_AGE`) left up to 200 MB held until 3 more renders. The system's allocator may give the freed memory back later.
- The print files of a definition weigh at most 6 MiB together, 1 MiB of it kept for the company's logo. Both previews answer at most 8 MB of SVG.
- An issued document keeps its images inside its PDF, so a later replacement or deletion changes nothing in it.
- **The company's logo** comes from `CompanyLogoSource`, always the current one. With none, the title starts at the margin, nothing is refused, and the builder's preview warns on `header.logo`: "A companhia não tem logotipo. Cadastre-o nas configurações da companhia.". Its file gone: 422 `invalid`, "O logotipo da companhia não foi encontrado. Envie-o de novo nas configurações da companhia.". `issued_forms.logo_sha256` records the one printed.

**Names already stored:** `ImageName::new` also runs when a row is read. A stricter rule later must apply only to new names and keep reading the stored ones, or the library, the previews and the export of a company would fail.

## Export and purge

- **Export:** `formularios/imagens.csv` on the first page (id, arquivo, nome, finalidade, tipo, tamanho_bytes, enviado_em, enviado_por_id, enviado_por). The files, `formularios/imagens/<name>-<end of the id>.<png|jpg>`, come after the issued PDFs, in the same pages of 500, with their size and hash checked.
- **Purge:** the folder, then the rows under the lock, then the folder again, for what a sending stored in between.

**Audit:** `printable_forms.image.upload` and `.delete` on `template_image`, with `file_id`, `purpose` and `size_bytes`; never the name.

## Errors

| Answer | When |
|---|---|
| 400 `bad_request` | not a form, no `file`, a repeated or unknown part, a body cut midway |
| 422 `invalid` on `name`, `purpose` | the name's rules; another purpose |
| 422 `invalid` on `file` | the size, the type, the pixels, a file that can't be read, one still above 1 MB after 4 reductions, the limit of 200 |
| 404 `not_found` | the company was removed during the sending; no such image |
| 409 `image_in_use` | "Esta imagem está em um modelo e não pode ser excluída." |
| 502 `gateway_error` | the storage failed; nothing is recorded |
| 503 `busy` | too many uploads at once, a decoding (its wait included) over 10 s, or the company's lock held for 5 s |
