# Jobs

Each job calls a usecase of its module as `System`. A run takes `pg_try_advisory_lock` with the job's own key on a dedicated connection and skips the run if another instance holds it, so only one instance runs each job at a time. A job first runs one minute after startup, then at its interval (the next run waits the interval after the previous one ends); the audit partitions run at startup, the ticket reposts five minutes after it, and the certificate expiry first runs at the next 08:00 in Brasília, then every 24 hours (the daily report the same way, at 18:00). Each run executes in its own task: a panic is caught and logged at `error` level like a failure, the lock is released, and the next run stays scheduled.

| Job | Runs | Calls |
|---|---|---|
| Audit partitions | at startup and daily | `audit`'s `EnsurePartitionsUseCase`: the partitions of the current month and the next two |
| Unconfirmed users | daily | `party`'s `PurgeUnconfirmedUsersUseCase`: users not confirmed within 24 hours |
| Auth cleanup | daily | `auth`'s `CleanUpUseCase`: old codes and sessions |
| Ticket stock | every minute | `weighing`'s `RequestTicketStockUseCase`: tickets whose links are now complete |
| Ticket reposts | every minute, first five minutes after startup | `weighing`'s `RepostDueTicketsUseCase` (`repost_due_tickets`): reposts once, up to 100 a run, the producer tickets refused for `insufficient_stock` before the negative-balance rule (ADR 0013, D6); the delay keeps an old instance still consuming events during a rolling deploy from refusing them again |
| Scale removals | every minute | `weighing`'s `resolve_scale_removals` with `FinanceTicketLinkDirectory`: the resolver of tickets deleted at the scale, then of tickets changed at the scale, then the redo pairing (ADR 0008 Delta 1; `crates/weighing/docs/scale-removals.md`) |
| Scale auto-reversal summaries | daily, at 07:00 Brasília time | `weighing`'s `summarize_scale_auto_reversals`: one summary per scale of the previous day's automatic reversals (AC-67) |
| Ticket alerts | every hour, only with `AWAITING_ALERT_MODE=hourly` (the default) | `weighing`'s `AlertAwaitingTicketsUseCase`: tickets more than 24 hours without reaching the stock |
| Awaiting alerts | every minute, only with `AWAITING_ALERT_MODE=immediate`, in place of Ticket alerts | `weighing`'s `DispatchAwaitingAlertsUseCase` (`dispatch_awaiting_alerts`): releases the held alerts whose time has come (ADR 0009) |
| Notes in processing | every 5 minutes, only when the NF-e gateway started (see `app/docs/startup.md`) | `fiscal`'s `CheckProcessingInvoicesUseCase`: notes SEFAZ hasn't answered yet |
| Certificate expiry | daily, at 08:00 Brasília time | `fiscal`'s `AlertExpiringCertificatesUseCase`: warns the owners before the A1 certificate expires |
| Scheduled company purges | every minute | `party`'s `StartScheduledCompanyPurgesUseCase`: purge requests whose 24 hours have passed |
| Company exports | every minute | `data_export`'s `BuildCompanyExportsUseCase`: builds the .zip of the exports waiting |
| Expired exports | daily | `data_export`'s `ExpireCompanyExportsUseCase`: deletes the files whose 30 days have passed |
| Expired documents | daily, at 03:00 Brasília time | `finance`'s `PurgeExpiredDocumentsUseCase` (`purge_expired_documents`, ADR 0016 Decision 4): purges the documents whose retention ended and retries the stored objects of purged versions that were not deleted; it also sweeps the upload idempotency keys older than 24 hours |
| Fiscal note snapshots | once, one minute after each startup, only when the NF-e gateway started | `fiscal`'s `publish_fiscal_note_snapshots`: replays a `FiscalNoteChanged` snapshot of every note so finance's projection of the fiscal notes (ADR 0016 Decision 6) catches up; idempotent, so every restart may repeat it |
| Routine runs | every 15 minutes | `tasks`' `CreateRoutineRunsUseCase`: the runs due from 6 days ago up to today that don't exist yet |
| Salary launch | daily, at 00:05 Brasília time, and once, one minute after startup (a second job with its own lock, `salary_launch_startup`) | `staff`'s `launch_salaries`: requests the scheduled-salary payables of every employee with a salary from `finance` by event (ADR 0015); idempotent, so the two runs never conflict |
| Stream watch | every 5 seconds, only with the cameras on (`FEATURE_CAMERAS=true` and `MEDIA_*`); one long-lived `monitoring::StreamWatch`, built once, so it keeps its count of failed polls; logs a success at debug, and a failure on the first run that fails, then at most once a minute, with `job recovered` on the next success | `monitoring`'s `WatchStreamsUseCase`: compares the media server's live paths and RTMP connections with each camera's latest state, kicks, and writes the stream events (ADR 0033 D6) |
| Stream event cleanup | daily, at 04:00 Brasília time, only with `FEATURE_CAMERAS=true` (whether `MEDIA_*` are set or not); not registered while the flag is off | `monitoring`'s `PruneStreamEventsUseCase` (`prune_stream_events`): deletes stream events older than 90 days but, for each camera, the latest state event, the latest `publish_started` and the latest rejection per reason, and erases the IP of the retained ones (ADR 0033 D6) |
| Daily report | daily, at 18:00 Brasília time | `tasks`' `SendDailyReportsUseCase`: publishes each company's day's report for its recipients |
