# typeset (feature `typeset`)

The embedded Typst 0.15.1 renderer of ADR 0035 (D1, D8, D10, A2.7). A module keeps its own fixed Typst program (`Program::new(name, source)`, embedded with `include_str!`) and passes its data as JSON bytes; nothing a user typed ever becomes Typst source.

## Sandbox

- `World::source` and `World::file` serve the program only; every other id, a package spec included, is `FileError::AccessDenied`. No file system, network, packages or system fonts (`typst-kit` is banned in `deny.toml`, `typst-assets` has its `fonts` feature off, and no HTTP client may enter through `typst*`).
- `World::today` is `None`: `datetime.today()` fails. A date a document prints comes in its inputs.
- Fonts: the four DejaVu Sans 2.37 faces (Regular, Bold, Oblique, Bold Oblique) embedded with `include_bytes!`, license in `src/typeset/fonts/NOTICE` (`typeset::NOTICE`, for the release's third-party notices). The book holds only them; a font name the program asks for that isn't `DejaVu Sans` falls back to it.
- Every program starts with `#set text(font: "DejaVu Sans", lang: "pt", region: "BR", hyphenate: false)`.
- Inputs are bytes: `Job::input(name, bytes)` puts `Value::Bytes` in `sys.inputs`, read by the program as `json(bytes(sys.inputs.<name>))`.
- Errors carry only counts and the program's line (`TypesetError::Compile { errors, line }`); logs carry only the program's name. Never inputs, values or snippets.

## Rendering

```rust
let typesetter = Typesetter::new(concurrency);          // app: TYPESET_CONCURRENCY, default DEFAULT_CONCURRENCY (2)
let permit = typesetter.permit(company_id, wait).await?; // Err(Busy) after `wait`
let rendered = typesetter.render(permit, job).await?;    // Rendered { page_count, svg_pages, pdf, metadata }
```

- `permit` takes the company's own slot (one render at a time per company) and then one of the process's `concurrency` slots, both within `wait`; otherwise `TypesetError::Busy` (the module answers 503 `render_busy`). An issue takes its permit before `BEGIN` (D12).
- `render` runs the compile in `spawn_blocking`; the permit moves into the blocking closure and is released when the compile ends, even when the caller has gone. After `COMPILE_CAP` (3 s) the caller gets `Abandoned` while the compile finishes and frees its slot (logged with the program's name). A panic answers `Panicked` and releases the permit. `comemo::evict(EVICT_MAX_AGE)` runs after every compile.
- `Job { svg_pages, pdf: Option<PdfMeta { ident, timestamp }>, pdf_page_limit, metadata_label }`: the SVG of the first `svg_pages` pages; the PDF (with `ident` and `timestamp`, so the same inputs give the same bytes) only when `pdf` is set and the page count is within `pdf_page_limit`; the values of every `metadata(..) <label>` of `metadata_label`, as JSON.
- `covers(text)` / `first_uncovered(text)` (the index, in Unicode scalar values) check that every character is drawn by all four faces; a module refuses what isn't (D4, A2.8).

## Limits measured (1-K2)

The worst cases of `tests/typeset_limits.rs` (`cargo test --release -p shared_kernel --test typeset_limits -- --ignored --nocapture`) and the memory test of `tests/typeset_memory.rs`; the numbers are in the 1-K2 report, and the pre-compile size budget the module applies is in ADR 0035.
