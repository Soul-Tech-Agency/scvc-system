# typeset (feature `typeset`)

The embedded Typst 0.15.1 renderer of ADR 0035 (D1, D8, D10, A2.7). A module keeps its own fixed Typst program (`Program::new(name, source)`, embedded with `include_str!`) and passes its data as JSON bytes; nothing a user typed ever becomes Typst source.

## Sandbox

- `World::source` and `World::file` serve the program only; every other id, a package spec included, is `FileError::AccessDenied`. No file system, network, packages or system fonts (`deny.toml` bans `typst-kit`, `ureq`, `curl`, `isahc`, `attohttpc`, `minreq` and the `fonts` feature of `typst-assets`, and keeps `reqwest` and `hyper` to their current users; `tests/typeset_supply_chain.rs` checks with `cargo tree` that no HTTP crate, `hyper-util` and `hyper-rustls` included, is reachable from `shared_kernel` with `typeset`).
- `World::today` is `None`: `datetime.today()` fails. A date a document prints comes in its inputs.
- Fonts belong to the program: `Program::new` gives it `FontSet::DejaVuSans`, the four DejaVu Sans 2.37 faces (Regular, Bold, Oblique, Bold Oblique), and `Program::with_fonts(FontSet::Documents)` those four plus Liberation Sans and Liberation Serif 2.1.5 (Regular, Bold, Italic, Bold Italic). They are embedded unmodified with `include_bytes!`, with their licenses in `src/typeset/fonts/` (`typeset::NOTICE`, `typeset::LIBERATION_NOTICE`). The book holds only the set's faces; another font name, or a character the font doesn't draw, falls back to DejaVu Sans.
- Every program starts with `#set text(font: "DejaVu Sans", lang: "pt", region: "BR", hyphenate: false)`.
- Inputs are bytes: `Job::input(name, bytes)` puts `Value::Bytes` in `sys.inputs`, read by the program as `json(bytes(sys.inputs.<name>))`.
- A program is fixed code that never reads, includes or evaluates anything: `assert_program_is_safe(&program)` (a test helper, with `program_hazards`) refuses the names `eval`, `plugin`, `bibliography`, `cite`, `read`, `image`, `xml` and `yaml` as whole words (called or not, so `#let e = eval` is caught, while `thread` or `my_image` pass), `include`, `#import`, and `raw(` with `syntaxes` or `theme`. Every module calls it in a test on each of its programs.
- **Images:** only a program declared with `drawing_files()` may use `image`, once, in the exact line `FILE_LINE`. It draws `Job::files`, at most 11 files and 6 MiB together (`TooLarge`), and each is a `StoredImage`: a PNG or JPEG that `print_image` wrote, read back and checked. The program gets them in `sys.inputs.files`, never by path; files given to another program answer `Sandbox`.
- Errors carry only counts and the program's line (`TypesetError::Compile { errors, line }`); logs carry only the program's name and the company id. Never inputs, values or snippets.

## Rendering

```rust
let typesetter = Typesetter::new(concurrency)?;         // app: TYPESET_CONCURRENCY, default DEFAULT_CONCURRENCY (2)
let permit = typesetter.permit(company_id, wait).await?; // Err(Busy) after `wait`
let rendered = typesetter.render(permit, job).await?;    // Rendered { page_count, svg_pages, pdf, metadata }
```

- **Exactly one `Typesetter` per process**, built at startup and kept in `app`'s state (1-I tests it): the slots, the per-company permits and the thread pool are only global if they are shared. Clones share them.
- `permit` takes the company's own slot (one render at a time per company) and then one of the process's `concurrency` slots, both within `wait`; otherwise `TypesetError::Busy` (the module answers 503 `render_busy`). An issue takes its permit before `BEGIN` (D12).
- `render` runs the compile in `spawn_blocking`; the permit moves into the blocking closure and is released when the compile ends, even when the caller has gone. After `COMPILE_CAP` (3 s) the caller gets `Abandoned` while the compile finishes and frees its slot (a warning with the program's name and the permit's company id; a panic logs the same). A panic answers `Panicked` and releases the permit. `RenderPermit::keeping(value)` holds a value as long as the permit. Inputs whose lengths add up to more than `MAX_INPUT_BYTES` (1 MiB) answer `TooLarge` before anything is spawned.
- Typst's parallel work (rayon) runs in the `Typesetter`'s own pool of `concurrency` threads (`pool.install` inside the blocking closure, threads named `typeset-<n>`), never in rayon's global pool, so a render uses at most the slots it holds. `comemo::evict(EVICT_MAX_AGE)` runs after every compile. After a job with files everything memoized goes at once (`evict(0)`), so no decoded image stays in memory.
- `Job { svg_pages, pdf: Option<PdfMeta { ident, timestamp }>, pdf_page_limit, metadata_label }`: the SVG of the first `svg_pages` pages; the PDF (with `ident` and `timestamp`, so the same inputs give the same bytes) only when `pdf` is set and the page count is within `pdf_page_limit`; the values of every `metadata(..) <label>` of `metadata_label`, as JSON.
- Test-only, behind the feature `typeset-testing` (never enabled in production, only in dev-dependencies): `typeset::testing::render_png(job, pixel_per_pt)` compiles the job and renders every page to PNG with `typst-render`, for the golden review images, and `typeset::testing::page_texts(job)` returns each page's text (footer included), lines top to bottom and runs left to right, one space between runs, for checking the rendered text without a PDF extractor. Both take no permit and run on the caller's thread.
- `covers(text)` / `first_uncovered(text)` (the index, in Unicode scalar values) check that every character is drawn by all four DejaVu faces, the fallback of every program; a module refuses what isn't (D4, A2.8).

## Limits measured (1-K2)

`tests/typeset_limits.rs` holds the worst cases the A2.7 budget admits (1,500 breaks in one paragraph, 750 blocks, 9 page breaks plus 59,000 characters), each under the 3 s cap in release (10 times that in a debug build); `cargo test --release -p shared_kernel --test typeset_limits -- --nocapture --test-threads=1` prints the time and the peak memory of each. `tests/typeset_memory.rs` checks that memory stays flat over many distinct compiles. The pre-compile size budget the module applies is in ADR 0035.

## Third-party notices (shipped by 1-I)

The release's third-party notices must carry, besides the crates' licenses the license gate checks:

- `crates/shared_kernel/src/typeset/fonts/NOTICE` (`typeset::NOTICE`): the DejaVu Sans fonts (Bitstream Vera and Arev licenses), which the gate doesn't see because they are files, not a crate.
- `crates/shared_kernel/src/typeset/fonts/LIBERATION-NOTICE` (`typeset::LIBERATION_NOTICE`): the Liberation fonts (OFL-1.1, in the allow-list of `deny.toml`), with the source address and hash of their archive. A test checks that `THIRD_PARTY_NOTICES.md` holds both fonts' notices.
- The `NOTICE` of `typst-assets` 0.15.1 (the ICC profiles and fonts it bundles; we never enable its `fonts` feature, but the notice ships whole).
- The `NOTICE` of `hayagriva` 0.10.1 (CC BY-SA 3.0 for the CSL styles and locales it bundles).

The 1-I integration task collects them into the release's notices file.
