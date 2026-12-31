# tasks: the day's report

The inspection sheet's report per day: each area's sectors with their score and what was seen, the tasks the findings opened, what wasn't visited, and the routines not done. Seen on screen for any day, and sent every evening to the members an owner chose (Magno Antonio, or the team).

## On screen

`GET /daily-reports/{date}`, for the owner or `observation:read`; a date after today is `invalid` on `date` ("A data não pode ser no futuro."). It answers:

| Part | Holds |
|---|---|
| `date` | |
| `inspected_by` | the authors of that day's observations with a sector: `user_id`, `name`, `member` |
| `areas` | each area (by name) with its sectors that have observations that day (by name), each with its `score` (see `docs/observations.md`) and its observations grouped by `point` (the ones without a point first, then by point), each with its situation, text, author, time, attachments, `opened_task`, and `record_of` (the task's number, or the routine's title) |
| `not_visited` | the sectors falta visitar that day (see `docs/observations.md`): area, name, and the date of their last observation (`null` when never) |
| `routines` | that day's runs not concluded, concluded after it (atrasada), or with items left unchecked, by title: `run_id`, `title`, `responsibles`, `status`, `not_done`, `late`, `concluded_at`, and `unchecked_items` (empty while it isn't concluded) |

A sector shows under its current area.

## Who receives the message

Each company keeps its list of recipients: up to 10 members, each an owner or holding `observation:read`, since the message carries the observations (otherwise `DomainError::Rule` with code `invalid_recipient`, "Escolha membros que podem ver as observações."; above 10, `invalid` on `recipient_ids`, "Escolha no máximo 10 destinatários."). `GET /daily-report-settings` and `PATCH /daily-report-settings` (`{ recipient_ids }`), owner only. An empty list sends nothing.

## The message

- Every day at 18:00 Brasília time, `app` runs `SendDailyReportsUseCase` (`System`). For each company with recipients whose name `CompanyDirectory` still finds, it builds that day's report and publishes `DailyReportReady` once per company and day (`tasks.daily_report_sends`), with the recipients that are still members and still owners or holding `observation:read` (`MemberDirectory`); with none left, it publishes nothing.
- It is sent also on a day without observations: the message then says "Nenhuma vistoria registrada hoje."
- The payload (see `docs/integration.md`) carries the summary: who inspected, each area's visited sectors with their score, the Grave and Média findings with their point, text, and the task they opened (number, title, responsibles' names, deadline, status), falta visitar, how many runs of the day are not done, and how many tasks are Atrasada now. Leve, OK, and Feito observations aren't listed, only counted in the score.
- `notification` renders it and sends it to each recipient by e-mail and by WhatsApp, in plain text, never with photos (see its Templates).
- A company that fails is logged at `error` with its id and doesn't stop the others; the next day's run doesn't resend a past day.
- Each send records an `ActionPerformed` (`tasks.daily_report.send`, `System`), with the date and the counts only.

## Tables

| Table | Description |
|---|---|
| `tasks.report_recipients` | primary key `(company_id, user_id)` |
| `tasks.daily_report_sends` | primary key `(company_id, date)`, with `sent_at` |
