# Backups

**Route:** `/admin/backups` · **Layout:** Admin (3.8) · **Template:** Detail-like sections (3.5), `max-w-4xl` · **Users:** the platform admin · **Permission:** active admin with a fresh second factor

Rules: `docs/product/features/platform-admin.md` (D4, D5, AC-9 to AC-13); the services and runbook in `docs/deploy/easypanel.md` (branch `build/deploy-backup-r2`). Patterns: 6.3, 6.4, 6.6, 6.8, 6.9, 7.4, 7.5, 7.11.

## Purpose

Answer "are the database and the files backed up?" at a glance, and keep the log of restore tests. Status only (D4): the page reads what is in the R2 bucket. It has **no** button that runs, restores, or changes a backup, and shows no key or passphrase (AC-13). Schedule, retention, and credentials stay in EasyPanel.

## Layout

```
+------------------------------------------------------------------------------+
| Backups                                              [ + Registrar teste ]   |
| O que está guardado no destino do backup. Horário, retenção e chaves ficam   |
| no EasyPanel.                                                                |
| Consultado às 10:42  [ (RefreshCw) Atualizar ]                               |
|                                                                              |
| +----------------------------------+  +-----------------------------------+  |
| | (Database) Banco de dados  [Em dia]| | (FolderArchive) Arquivos [Atrasado]| |
| | Último backup   hoje, 03:01      |  | Último backup   02/11/2026 03:10  |  |
| | Tamanho         48,3 MB          |  | Tamanho         1,2 GB            |  |
| | Cópias guardadas 30              |  | Cópias guardadas 30               |  |
| | Destino   scvc-backups/scvc/     |  | Destino   scvc-backups/files/     |  |
| | Fazer um backup agora:           |  | Fazer um backup agora:            |  |
| | [docker exec scvc-backup sh  ]   |  | [docker exec scvc-backup-files ...]| |
| | [backup.sh          ] [Copiar]   |  | [Copiar]                          |  |
| +----------------------------------+  +-----------------------------------+  |
|                                                                              |
| Avisos de atraso                                                             |
| Quando um backup passa de 26 horas, avisamos por e-mail e WhatsApp, uma vez  |
| por dia: Ana Souza (ana@scvc.com.br · (14) 99999-9999)                       |
|                                                                              |
| Testes de restauração                                                        |
| (! warning) Faça um teste de restauração.                                    |
|   O último teste que funcionou foi em 01/07/2026. Restaure no console,       |
|   em scvc_teste, confira e apague, como diz o roteiro do EasyPanel.          |
| +--------------------------------------------------------------------------+ |
| | Data do teste  Resultado    Observações            Registrado por        | |
| | 01/07/2026     [Funcionou]  Restaurado em 4 min... Ana Souza, 01/07 10:20| |
| +--------------------------------------------------------------------------+ |
+------------------------------------------------------------------------------+
```

From 1024 px the two backup sections sit side by side (`lg:grid-cols-2 gap-4`); below, stacked. Each is a bordered `section` (`border rounded-lg p-4`, no shadow, no card inside it) with an `h2`, the status badge, and a `dl` of `LabeledValue`s. "Avisos de atraso" and "Testes de restauração" are `h2` sections under them, separated by `Separator`.

At 360 px: the "Registrar teste" button goes under the title, full width (3.5); the command block wraps (`break-all`) and its "Copiar" button sits under it, full width at 44 px; the history table becomes rows (date and result badge on the first line, who recorded and when below, notes truncated to 2 lines with "Ver tudo").

## Components

`PageHeader`, `Button`, `StatusBadge`, `LabeledValue`, `FileSize` (7.11), a code block (`<pre><code>` in `font-mono text-sm bg-muted rounded-md p-3`) with the copy button of 6.3, `Alert`, `Separator`, `DataTable`, `Dialog`, `Field`, `DateInput` (7.5), `RadioGroup`, `Textarea`, `FormActions` (in the dialog's footer), `Skeleton`, `Empty`, `Tooltip`.

## The two backups

One section per backup, the same shape. API (proposed): `GET /admin/backups` → `{ checked_at, database: Backup, files: Backup, alert_recipients: [{ name, email, phone }], last_alert_at }`, `Backup` = `{ status: on_time | late | unreachable | not_configured, last_backup_at, late_since, last_run_failed_at, size_bytes, copies, bucket, prefix, restore_test_due, last_worked_test_on }` (ADR 0014, Decision 7). The 26-hour rule is the API's (`status`, `late_since`); the screen never computes it. `size_bytes` and `copies` are `null` when unknown and their rows are hidden.

| Label | Value | Shown when |
|---|---|---|
| (h2) "Banco de dados" (`Database`) / "Arquivos" (`FolderArchive`), then the badge | **Em dia** (`success`, `CheckCircle2`), **Atrasado** (`destructive`, `TriangleAlert`), **Sem consulta** (`destructive`, `CloudOff`), **Não configurado** (`secondary`, `CircleOff`; the service has no destination yet, see below) (6.9, Platform) | always |
| Último backup | "hoje, 03:01", "ontem, 03:00", or "02/11/2026 03:10" (7.4, the exception for this panel, AC-9); "Nenhum backup encontrado" when the bucket has none | `status` ≠ `unreachable` |
| Atrasado desde | `dd/MM/yyyy HH:mm` (the last copy + 26 h) in `text-destructive` with `TriangleAlert` | `status` = `late` |
| Tamanho | `FileSize` of the last copy (7.11, with GB) | a copy exists |
| Cópias guardadas | the count, `tabular-nums` | a copy exists |
| A última execução falhou | line in `text-destructive`: "A última execução falhou em {dd/MM/yyyy HH:mm}." (from `last_run_failed_at`) | status on time or late and `last_run_failed_at` set |
| Destino | `{bucket}/{prefix}/` in `font-mono`; never the endpoint or keys; `—` when the API sends no bucket | always |
| Fazer um backup agora | the console command as text with "Copiar" (6.3: names "Copiar o comando do banco de dados" / "Copiar o comando dos arquivos", hidden status "Comando copiado."), and the line "Rode no console do servidor. O nome do contêiner pode ter um prefixo do EasyPanel." | always |

The commands are fixed text in the frontend, from the runbook (`docs/deploy/easypanel.md`, confirmed in F1): database `docker exec scvc-backup sh /backup-db.sh once`; files `docker exec scvc-backup-files sh /backup-files.sh once`.

**Not configured:** the badge "Não configurado" and, in place of the figures, a neutral `Alert` (`role="status"`) "Destino do backup não configurado."; "Destino" shows `—` and the command stays. It is not an alarm by itself: the API decides whether the admins are warned.

**Unreachable (AC-11):** the section shows the badge "Sem consulta", the `Alert` destructive "Não foi possível consultar o destino do backup." with the sentence "Confira o token de leitura do R2 no EasyPanel. Os administradores serão avisados como se o backup estivesse atrasado.", and keeps "Destino" and the command.

## Avisos de atraso

A short text section (no form; the recipients are the admins, AC-10):

- "Quando um backup passa de 26 horas, avisamos por e-mail e WhatsApp, uma vez por dia:" then a list of the admins: name, e-mail, and phone (7.7), each in one line.
- When `last_alert_at` exists: "Último aviso enviado em {dd/MM/yyyy HH:mm}." in `text-muted-foreground`.
- When the list is empty (should not happen): "Nenhum administrador para avisar."
- An admin without phone shows "sem WhatsApp"; without e-mail, "sem e-mail".

## Testes de restauração

- **Reminder (AC-12, per backup, ADR 0014 Q-3 (b)):** the reminder sits **on the card of that backup** (last item of its section), not in this section. When that backup has no test with "Funcionou" in the last 90 days (`restore_test_due`), an `Alert` `warning` (`role="status"`) titled "Faça um teste de restauração." with "O último teste que funcionou foi em {dd/MM/yyyy}." (`last_worked_test_on`) or, with none, "Nenhum teste que funcionou foi registrado." and a hint by backup: database, "Restaure no console, em scvc_teste, confira e apague, como diz o roteiro do EasyPanel."; files, "Restaure uma cópia em uma pasta de teste, confira e apague, como diz o roteiro do EasyPanel." (the runbook restores files with `rclone`, there is no `scvc_teste` for them). A test of one backup never clears the other's reminder.
- **History:** `DataTable` (newest first, 20 per page, the pager only past 20), `GET /admin/restore-tests?page&per_page` (the API also accepts `backup`; slice 1 has no filter control, the "Testado" column is enough for the 20-per-page history; add a filter if the log grows):

| Column | Content | Align |
|---|---|---|
| Data do teste | `dd/MM/yyyy` | right |
| Testado | "Banco de dados" or "Arquivos" | left |
| Resultado | **Funcionou** (`success`, `CheckCircle2`) or **Falhou** (`destructive`, `XCircle`) | left |
| Observações | first 120 characters; longer ones end in "…" and a `link` "Ver tudo" opening a `Popover` with the whole text (`whitespace-pre-wrap`); "—" when empty | left |
| Registrado por | the admin's name and, under it, `dd/MM/yyyy HH:mm` in `text-muted-foreground` | left |

No edit and no delete: a record is a fact (it is a change record with actor `Admin`, AC-12).

- **Empty:** `Empty` icon `History`, "Nenhum teste registrado", "Registre aqui cada restauração feita no console, mesmo as que falharam.", button "Registrar teste" (`outline`, since the page's primary is in the header).

## Dialog "Registrar teste de restauração"

Opened by the primary "Registrar teste" (`Plus`). `Dialog`, `max-w-lg`, a 4-question form (6.3, one page; "O que foi testado" first).

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| O que foi testado | `RadioGroup` (inline from 640 px): "Banco de dados", "Arquivos" | — | yes | none chosen | "Escolha o que foi testado." | `backup` (`database`, `files`) |
| Data do teste | `DateInput` (7.5) | `dd/mm/aaaa` | yes | today (Brasília) | "Informe uma data."; "Data inválida. Use dd/mm/aaaa."; future: "A data não pode ser depois de hoje." | `tested_on` (`yyyy-MM-dd`) |
| Resultado | `RadioGroup`, two options side by side from 640 px: "Funcionou", "Falhou" | — | yes | none chosen | "Escolha se o teste funcionou." | `result` (`worked`, `failed`) |
| Observações (opcional) | `Textarea`, 4 rows, counter "{n} de 1.000" | — | no | empty | over 1,000: "Use no máximo 1.000 caracteres." | `notes` |

Helper under Observações: "Por exemplo: qual cópia foi restaurada, quanto tempo levou, o que foi conferido." Footer: `Cancelar` (outline) and "Registrar teste" (submit, pending "Registrando…"). `POST /admin/restore-tests` → 201. Success: closes, toast "Teste registrado.", the history and the reminder refetch, focus returns to "Registrar teste". A 422 on `backup`, `tested_on`, `result` or `notes` goes to its field; the ADR's code `validation` without a field goes to an `Alert` at the top. Clicking outside the dialog does not close it (typed data is easy to lose); Esc, X and `Cancelar` ask first when dirty. A dirty dialog closed by Esc or `Cancelar` asks "Descartar as alterações?" (6.3). A "second factor required" answer opens the code dialog on top, keeping the form (`admin-verify.md`).

## Actions

| Action | What it does | Call |
|---|---|---|
| Load | the status of both backups, recipients, last alert | `GET /admin/backups` |
| Atualizar | reads the bucket again; the button shows `Spinner` and "Atualizando…"; the old values stay at `opacity-60` | same |
| Copiar | copies a console command | none |
| Registrar teste | the dialog above | `POST /admin/restore-tests` |
| History | the log | `GET /admin/restore-tests` |

No polling: the data changes once a day; it refetches on focus (30 s `staleTime`) and on "Atualizar".

## States and texts

| State | What the user sees |
|---|---|
| First load | two section skeletons (badge and four lines each), the history's 5 skeleton rows; the title at once |
| Both on time | the badges "Em dia"; no alert |
| Late | badge "Atrasado", the "Atrasado desde" row; a hidden polite status on load says "Backup de {banco de dados / arquivos} atrasado." |
| Never ran (bucket empty for that prefix) | badge "Atrasado", "Nenhum backup encontrado", and the sentence "Confira o serviço no EasyPanel." |
| Bucket unreachable | as above (AC-11) |
| `GET /admin/backups` fails (the API itself) | `Alert` destructive with the API's message and `Tentar de novo`, in place of the two sections; the history loads on its own |
| History error | `Alert` destructive inside its section, `Tentar de novo` |
| Saved | toast "Teste registrado." |

## Accessibility

- Each backup section is a `section` labelled by its `h2`; the status badge is text with an icon.
- "Consultado às 10:42" is plain text; after "Atualizar" a polite status says "Status dos backups atualizado."
- The command block is selectable text with `aria-label` "Comando do backup de {banco de dados / arquivos}"; it is not a field.
- The radio options are a `fieldset` with `legend` "Resultado".
- The dialog's title is "Registrar teste de restauração"; focus goes to "Data do teste".

## Acceptance criteria covered

AC-9 (last backup, size, copies, destination without keys), AC-10 (Atrasado, the recipients), AC-11 (the unreachable text), AC-12 (recording, history with who recorded, the 90-day reminder), AC-13 (the console command, no run/restore/change button, no secret).

## Open points

- The shape of `GET /admin/backups` and the files backup's "copies" (rclone keeps one synced tree plus dated folders of deleted files; what "cópias guardadas" counts for files is the backend's to define; hide the row when the API sends null).
- Closed (ADR 0014 Q-3 (b)): the test names the backup, required; the reminder is per backup.
