# Jobs

Each job calls a usecase of its module as `System`. A run takes `pg_try_advisory_lock` with the job's own key on a dedicated connection and skips the run if another instance holds it, so only one instance runs each job at a time. A job first runs one minute after startup, then at its interval (the next run waits the interval after the previous one ends); the audit partitions run at startup, the ticket reposts five minutes after it, and the certificate expiry first runs at the next 08:00 in Brasília, then every 24 hours (the daily report the same way, at 18:00). Each run executes in its own task: a panic is caught and logged at `error` level like a failure, the lock is released, and the next run stays scheduled.

| Job | Runs | Calls |
|---|---|---|
| Audit partitions | at startup and daily | `audit`'s `EnsurePartitionsUseCase`: the partitions of the current month and the next two |
| Unconfirmed users | daily | `party`'s `PurgeUnconfirmedUsersUseCase`: users not confirmed within 24 hours |
| Auth cleanup | daily | `auth`'s `CleanUpUseCase`: old codes and sessions |
| Ticket stock | every minute | `weighing`'s `RequestTicketStockUseCase`: tickets whose links are now complete |
| Ticket reposts | every minute, first five minutes after startup | `weighing`'s `RepostDueTicketsUseCase` (`repost_due_tickets`): reposts once, up to 100 a run, the producer tickets refused for `insufficient_stock` before the negative-balance rule (ADR 0013, D6); the delay keeps an old instance still consuming events during a rolling deploy from refusing them again |
| Ticket alerts | every hour, only with `AWAITING_ALERT_MODE=hourly` (the default) | `weighing`'s `AlertAwaitingTicketsUseCase`: tickets more than 24 hours without reaching the stock |
| Awaiting alerts | every minute, only with `AWAITING_ALERT_MODE=immediate`, in place of Ticket alerts | `weighing`'s `DispatchAwaitingAlertsUseCase` (`dispatch_awaiting_alerts`): releases the held alerts whose time has come (ADR 0009) |
| Notes in processing | every 5 minutes, only when the NF-e gateway started (see `app/docs/startup.md`) | `fiscal`'s `CheckProcessingInvoicesUseCase`: notes SEFAZ hasn't answered yet |
| Certificate expiry | daily, at 08:00 Brasília time | `fiscal`'s `AlertExpiringCertificatesUseCase`: warns the owners before the A1 certificate expires |
| Scheduled company purges | every minute | `party`'s `StartScheduledCompanyPurgesUseCase`: purge requests whose 24 hours have passed |
| Company exports | every minute | `data_export`'s `BuildCompanyExportsUseCase`: builds the .zip of the exports waiting |
| Expired exports | daily | `data_export`'s `ExpireCompanyExportsUseCase`: deletes the files whose 30 days have passed |
| Routine runs | every 15 minutes | `tasks`' `CreateRoutineRunsUseCase`: the runs due from 6 days ago up to today that don't exist yet |
| Salary launch | daily, at 00:05 Brasília time, and once, one minute after startup (a second job with its own lock, `salary_launch_startup`) | `staff`'s `launch_salaries`: requests the scheduled-salary payables of every employee with a salary from `finance` by event (ADR 0015); idempotent, so the two runs never conflict |
| Daily report | daily, at 18:00 Brasília time | `tasks`' `SendDailyReportsUseCase`: publishes each company's day's report for its recipients |
