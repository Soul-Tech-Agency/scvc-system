# Module: printable_forms

## Responsibility

Printable documents built by the company's users (ADR 0035, Amendment 2, slice 1): document templates with variables and free fields, their drafts and published versions, the builder preview, the issue of numbered documents from a company, a partner or a contract, the stored PDFs and their reprint.

**Not this module's responsibility:** the records printed (`party` companies and partners, `fiscal` profiles, `finance` contracts, `inventory` names), read only through ports; the company logo (`party`, read through `CompanyLogoSource`); fichas (`kind: form`, slice 3).

This file is the module's index: the rules every task here needs are below, and the rest live in the topic files in `docs/`, one subject each.

## Rules every task needs

- A definition is data, never HTML or Typst source; nothing a user typed is evaluated. The only Typst programs are `document.typ` (frozen) and `document_v2.typ`, in `src/infra/render/`; they read `sys.inputs` JSON only, and `assert_program_is_safe` guards each in a test.
- Every usecase calls `guard`: users only; assistants and integration keys get 403. Only the operations of the assistant's list (`docs/assistant.md`) call `guard_draft` instead; a new one there needs an ADR.
- Every query filters by the actor's company; another company's template, document, contract or partner is 404.
- Only `document_definition_json(&parsed)` is stored; stored definitions and snapshots are read forever (`backend/docs/production-data.md`, stored JSON): variable keys and enum values are only ever added.
- No render reaches the engine without a `RenderTree` from `RenderTree::bound` (the 60,000 weighted budget and the 9-page-break rule); publish and issue use `Bounded::into_whole`.
- `render_busy` is 503 through `DetailedStatus::ServiceUnavailable`; compile failures are logged with ids and counts only, never text or values.
- Personal data (partner, broker, free fields) lives only in `issued_forms.field_values`, `search_text` and the stored PDF, and an image's content and name only in its files and `logos.name`; never in logs or audit values (`docs/personal-data.md`).

## Topics

| File | What it covers | Read it when |
|---|---|---|
| `docs/templates.md` | templates, drafts, publish, the builder preview, validation levels, limits, catalog, routes and errors | changing templates, the definition, validation or the builder |
| `docs/images.md` | the library of images and logos: sending, checks, limits, files, the lock, list, deletion, drawing, the company's logo, export | changing the images |
| `docs/assistant.md` | what an assistant may reach, the changes of a draft and their preview, the mark, the link to send an image | changing the assistant's operations or the edit of a draft |
| `docs/issue.md` | issue preview, contract picker, the issue transaction, numbering, the snapshot, issued reads and the PDF | changing the issue or the issued documents |
| `docs/personal-data.md` | what is personal, where it lives, the legal basis, audit, export and purge | touching personal data, audit, export or purge |
| `docs/export.md` | the files of the company export (AC-42, AC-70) | changing the export |
| `docs/check.md` | the read-only command that compares two releases on the published versions and the issued documents | changing the command, the renderer, the variables or the stored snapshot |
| `docs/integration.md` | ports, adapters `app` provides, events consumed, the inbox | changing what other modules give this module |

## Glossary

| Business term (pt-BR) | Code name |
|---|---|
| Modelo (documento) | `Template` with `TemplateKind::Document` |
| Rascunho / versão publicada | `TemplateVersion` (`VersionStatus::Draft` / `Published`) |
| Dados do documento | `DataSource` |
| Campo livre | `FreeField` |
| Variável | `VariableKey` |
| Documento emitido | `IssuedForm` |
| Imagem / logotipo do modelo | `TemplateImage` (`ImagePurpose::Image` / `Logo`), table `logos` |
| Prévia do modelo / da emissão | builder preview / issue preview |

## This module's permissions

```
printable_form_template:manage  printable_form:issue  printable_form:read
```

A member with `printable_form:issue` but without `printable_form:read` reads only the issued documents they issued themselves, and gets `issued_count: null` on templates, because that number is company-wide (user decision 2026-12-22; `docs/issue.md`).

Record permissions of other modules checked in the usecases (ADR 0035 A2.6, M-25): `partner:read`, `contract:read`.

## Pending (do not implement until defined)

1. Fichas (`kind: form`), blank print, "Emitir de novo" and the source `purchase` (slices 2 and 3).
