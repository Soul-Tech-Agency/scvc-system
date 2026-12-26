# 2026-12-26: retries of a register, second group

**Só para a frente.** The previous `api` does not start on the migrated database. If something fails, publish a fix.

**Not published yet.** It enters after the tenth release, and has to be in production before R-2 of the templates.

## What goes in

A register sent again with the same `Idempotency-Key` saves once ([register-retries.md](../../../backend/crates/shared_kernel/docs/register-retries.md)), now also in:

- attaching a received note, including the restore of a removed one (`POST /invoices`);
- adding a step to a task (`POST /tasks/{id}/steps`).

A step or a comment already saved is said on the screen, and "Registrar outro" adds a new one. The window "Não cobrar" keeps the open amount of when it was opened.

Not included: the photo of an observation.

## Migration and return

One migration, which only adds a table: `backend/crates/fiscal/migrations/20270101120000_add_write_idempotency.up.sql`. Its rows live 7 days, and the purge of a company deletes them.

The last resort is the dump of this Deploy restored together with the previous version: it loses everything recorded since ([easypanel.md](../../deploy/easypanel.md), "Voltar para uma versão anterior").
