# The templates' images (ADR 0035 A3.5, AC-81, AC-82)

The company's library of images and logos for its templates, in `printable_forms.logos`: `purpose` tells an `image` (offered only in the text) from a `logo` (offered only in the header). Built so far (V-5a): sending. The list, the thumbnail, the deletion and the export come with V-5b, and no definition takes an image before V-5b and V-6.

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

**Failures:** storing and recording run in a task of their own, so a request dropped midway still ends in an image recorded or in nothing stored. A file that isn't recorded is deleted; when nobody can tell whether the commit happened, the files stay. A process that dies between storing and recording leaves files without a row: nothing reads them, and the company's purge deletes them with its folder. A sending that passes step 6 just before the company is removed takes a few seconds more to end; only if the export and the purge also ended in those seconds would its files and row stay after them.

**Audit:** `printable_forms.image.upload` on `template_image`, with `file_id`, `purpose` and `size_bytes`; never the name.

## Errors

| Answer | When |
|---|---|
| 400 `bad_request` | not a form, no `file`, a repeated or unknown part, a body cut midway |
| 422 `invalid` on `name`, `purpose` | the name's rules; another purpose |
| 422 `invalid` on `file` | the size, the type, the pixels, a file that can't be read, one still above 1 MB after 4 reductions, the limit of 200 |
| 404 `not_found` | the company was removed during the sending |
| 502 `gateway_error` | the storage failed; nothing is recorded |
| 503 `busy` | too many uploads at once, a decoding (its wait included) over 10 s, or the company's lock held for 5 s |
