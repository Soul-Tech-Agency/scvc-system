# Check of published templates

`app check-printable-templates --until <moment> [--skip-files]` (ADR 0035 A3.11) proves that a release prints what the previous one printed. The user runs it in the API service's console, before and right after a deploy, with the same moment, and compares the last lines. The result shows the size of the business: it goes only to the Maestro, in private, never into the repository, a pull request or an issue. No agent runs it on production data.

- It only reads: one connection with `default_transaction_read_only`, short time limits, no migration. It needs `DATABASE_URL`, and `APP_ENV` and `S3_*` unless `--skip-files`.
- The report goes to stdout with ids, counts and hashes only; the log goes to stderr with ids and kinds of error.
- `--until` leaves out what was published or issued later, and must be at least 5 minutes ago, so no issue is under way.

| Line | Meaning |
|---|---|
| `version <template_id> <number> <filled or blank> <layout_revision> <pages> <pdf> <svg>` | one published version, archived templates included, with the values of `check_values.json`; `pages` is 0 when the tree was cut at the budget |
| `version <template_id> <number> ERROR` | it can't be read or rendered, or it draws images and they can't be read (always with `--skip-files`) |
| `versions <count> <hash of the lines above>` | |
| `issued <count> <hash>` | every issued document's id and recorded hash |
| `issued <id> ERROR` | it can't be rendered again |
| `rerender <count> <equal> <different> <not_checked>` | each issued document rendered in memory from its snapshot and compared with its recorded hash; `not_checked` has a snapshot without a text the version prints, printed another company logo than the current one, or draws images under `--skip-files` |
| `files <checked> <missing> <different>` | the stored PDFs, or `files skipped` |
| `end ok <versions> <issued>` | printed only when nothing failed; without it the command ends with an error status |

A check with issued documents where none came out equal fails.

`check_values.json` never changes: both releases must use the same values. A new variable is added there in the release that adds it to the catalog, before any template uses it, and its pinned hash with it.
