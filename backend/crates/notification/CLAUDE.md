# Module: notification

Sends messages to users by e-mail or WhatsApp: `auth`'s access codes (login, sign-up confirmation, confirmation of a new contact, and confirmation of a company purge), `weighing`'s alerts about tickets that don't reach the stock or wait for a link, `fiscal`'s warnings about A1 certificates about to expire, `party`'s and `data_export`'s notices (a member added, a company purge scheduled, canceled, or done, a partner's payment account added or changed), `finance`'s notices of a withheld tax's new payee or due day and of an account's closed months reopened, `tasks`' day's report, and `procurement`'s notices of a purchase request waiting for approval and of its approval or rejection.

**Not this module's responsibility:**
- Deciding when to send a message, and what it is about: `auth` (codes), `weighing` (ticket alerts), `fiscal` (certificate warnings), `party` (member, purge, and payment account notices), `finance` (the withheld tax's payment notice and the reopen notice), `data_export` (the export's notice), `tasks` (the day's report and who receives it), and `procurement` (the approval's notices and who receives them)
- Users' contacts: `party` module (a code brings its destination; every other message's recipients come through the `RecipientDirectory` port)
- The providers' credentials: environment variables managed by the operator (see `app/CLAUDE.md`)

## Glossary

Business terms (as users say them, in Portuguese) and their names in code.

| Business term (pt-BR) | Code name |
|---|---|
| Envio | `Delivery` |
| Destinatário | recipient |
| Modelo de mensagem | `Template` |
| Canal (e-mail, WhatsApp) | `Channel` (shared_kernel) |
| Provedor (SMTP, Evolution API) | a gateway |

## How a message is sent

1. If the event is already in the inbox, the usecase stops.
2. It finds the recipients:
   - **Code** (`LoginCodeRequested`): the user, at the event's `destination`, by the event's `channel`, with the template of the event's `purpose` (`Login`: `LoginCode`; `SignUp`: `SignUpCode`; `ContactChange`: `ContactChangeCode`; `CompanyPurge`: `CompanyPurgeCode`). If `expires_at` has passed, it stops without writing anything.
   - **Awaiting-link alert** (`TicketAwaitingLinkDetected`, one ticket) and **summary** (`TicketsAwaitingLinkSummarized`, a scale; reason `catch_up`, `night`, or `ceiling`): the scale's responsible, if still a member of the company **and** with a proven phone, or else the company's owners (`members`); by WhatsApp only, at proven phones only. Texts that come from the scale (scale name and code, producer name and code, product name and code) are cleaned when rendered: control, line-break, and bidi/format characters removed, whitespace collapsed, and each cut at 80 characters with `…`. With nobody reachable it records only the inbox entry. The link is `{APP_URL}/balanca/tickets?situacao=awaiting_links&balanca={scale_id}&periodo=todos` (ADR 0009, C4). The producer's name and code (the alert only) are personal data: they stay out of logs, `Debug` output, and the audit, and `TicketAwaitingLinkDetected` is `sensitive` (its outbox payload is cleared when it fails for good, see `shared_kernel`'s events doc). The summaries carry only the number of producer codes, never the codes or names. Invalid data (`ticket_count` below 1, a negative code count, or an alert with neither a missing product nor a missing producer, field `missing`) is rejected with `DomainError::Invalid` and nothing is sent. Without `Settings.app_url` the two subscribers are not registered.
   - **Alert** (`TicketsAwaitingStockDetected`, kept one release for events already in the outbox): the scale's responsible, if they are still a member of the company, or else the company's owners, found with `RecipientDirectory.members`; by WhatsApp, at each one's phone.
   - **Scale notices** (ADR 0008 Delta 1, scale-app AC-67 and AC-77; texts approved by the user 2026-12-03 and 2026-12-13): a deletion or a change sent to review (`TicketScaleRemovalToReview`, by its `kind`) and the daily summary of automatic reversals (`ScaleAutoReversalsSummarized`) go to the scale's responsible, if still a member **and** with a proven phone, or else the company's owners; the daily cap reached (`ScaleAutoReversalCapReached`) goes to the owners. By WhatsApp only, at proven phones only; the scale's name and codes are cleaned as in the awaiting-link alert. Invalid data (`daily_cap` or `ticket_count` below 1) is rejected with `DomainError::Invalid` and nothing is sent.
   - **Certificate warning** (`CertificateExpiryDetected`): the company's owners (`members`), each one by e-mail and by WhatsApp.
   - **Member added** (`MemberAdded`): the user in the event, if still a member of the company (`members`), by e-mail and by WhatsApp.
   - **Purge scheduled or canceled** (`CompanyPurgeScheduled`, `CompanyPurgeCanceled`): the company's owners (`RecipientDirectory.owners`, which also finds them when the company is removed, since its owners can still ask for its purge), each one by e-mail and by WhatsApp; the names of who asked and who canceled come from the same list or, when not there, from `members`.
   - **Payment account changed** (`PartnerPaymentAccountChanged`): the company's owners (`members`, those that are owners), each one by e-mail and by WhatsApp. The name of who changed it comes from `members`; without `changed_by` it is `Uma integração`, and a user no longer among the members is `Um membro`, so this notice never fails for a name.
   - **Withheld tax's payment changed** (`WithholdingTaxPaymentChanged`): the company's owners (`members`, those that are owners), each one by e-mail and by WhatsApp; who changed it is named as in the payment account notice. A payee without a name in the event (a partner `finance` no longer finds) is `um parceiro removido`, so this notice never fails for a name either.
   - **Account reopened** (`AccountPeriodReopened`, ADR 0045 D7.1, AC-36): the company's owners (`members`, those that are owners), each one by e-mail and by WhatsApp. Who reopened (`reopened_by`) is named as in the payment account notice. The `reason` is personal data written by the owner: it goes in the message (Q-14), cleaned like the scale texts (control, line-break, and every Unicode format (`Cf`) character removed, whitespace collapsed, cut at 200 characters), and never in logs (except the development `LogGateway`, see below), `Debug` output, error strings, the audit, or the delivery. A `months` list that is empty is rejected with `DomainError::Invalid` (field `months`) and nothing is sent. The account is named by the event's optional `account_name`; an event without it (one stored before the field) says `uma conta`.
   - **Export ready** (`CompanyExportReady`): the company is already removed, so the contacts come from `RecipientDirectory.users`: the owner who asked (`requested_by`) gets `CompanyExportReady`, and every other owner in `owner_ids` gets `CompanyPurgedNotice`, each one by e-mail and by WhatsApp.
   - **Day's report** (`DailyReportReady`): the event's `recipient_ids` that are still members of the company (`members`), each one by e-mail and by WhatsApp.
   - **Purchase waiting for approval** (`PurchaseApprovalRequested`): the event's `recipient_ids` that are still members of the company (`members`), each one by e-mail and by WhatsApp. Who chose (`chosen_by`) is named as in the payment account notice.
   - **Purchase approved or not** (`PurchaseApprovalDecided`): the event's `recipient_id`, if still a member of the company (`members`), by e-mail and by WhatsApp. Who decided (`decided_by`) is named as in the payment account notice.
   - A recipient without e-mail (the e-mail is optional for users) gets the messages meant "by e-mail and by WhatsApp" by WhatsApp only; that is not an error. From slice 5 of `docs/product/features/accounts-without-email.md`, so does a recipient whose e-mail is unproven (see Proven e-mail in `crates/party/docs/users.md`). From slice 6, a recipient whose phone is unproven (see Proven phone there) gets those messages by e-mail only, and a WhatsApp-only alert (`TicketsAwaitingStock`) isn't sent to them, not kept to send later; that is not an error. A code always goes to the event's `destination`.
   - With nobody to send to (the company was removed, the user left or was removed), it records only the inbox entry.
   - Who asked for or canceled a purge, when that name can't be found (neither among the owners nor in `members`; or, in `CompanyPurgedNotice`, no longer in `users`), is `um usuário da empresa` (`Um usuário da empresa` at the start of a sentence), so these notices never fail for a name (user, 2026-11-27, backlog #93).
   - Invalid event data is rejected with `DomainError::Invalid` (field `ticket_count` for a `ticket_count` below 1, field `days_left` for a `days_left` below 0, field `method` for a `PartnerPaymentAccountChanged` whose `method` isn't `pix`, `bank_account`, `boleto`, `check`, or `cash`, field `change` for one whose `change` isn't `added` or `updated`, field `due_day` for a `WithholdingTaxPaymentChanged` whose `previous_due_day` or `due_day` is outside 1 to 31, field `due_day_adjustment` for one whose adjustment isn't `none` or `previous_business_day`, and, in a `DailyReportReady`, field `score_tenths` for a score outside 10 to 50, field `situation` for a finding that isn't `severe` or `moderate`, and field `status` for a task whose status isn't `to_do`, `in_progress`, `done`, or `canceled`; field `amount` for a `PurchaseApprovalRequested` or `PurchaseApprovalDecided` whose `amount` isn't above 0, field `quote_count` for a `quote_count` below 0, and field `decision` for a decision that isn't `approved` or `rejected`), without sending anything, and the event ends failed in the outbox the same way. The publishers never send such data.
3. For each recipient and channel without a delivery for this event yet, it renders the template, sends it through the `MessageGateway`, and saves the `Delivery`. The inbox entry is recorded once every recipient has a delivery on each channel he has.
   - In any 24 hours, one person gets at most 5 notices of one kind (`Template::daily_limit`) by each channel, counted in `notification.deliveries`; 50 of the kinds that tell of one ticket or one payment account (`TicketsAwaitingStock`, `TicketAwaitingLink`, `TicketsAwaitingLinkSummary`, `TicketRemovedAtScale`, `TicketChangedAtScale`, `PaymentAccountChanged`). The last one allowed ends with one more paragraph, on both channels: "Este é o último aviso deste tipo nas próximas 24 horas. Se houver outros, eles só aparecem dentro do sistema.". Above that, the notice is not sent nor kept to send later, the event ends as handled, and one warning a day is logged.
4. If a send fails, it goes on to the other recipients and channels and returns the first error at the end, and the outbox tries again later; the retry skips the recipients that already have a delivery. For a code, step 2 ends the retries once it expires.

- A recipient can get the same message twice if saving fails right after a successful send. That is harmless.
- The code and the message text are never stored, logged, or audited: the `Delivery` keeps only the template. The only exception is the `LogGateway`, in development.

## Entities

### Delivery

A message sent to one recipient.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| event_id | `Uuid` | the event that asked for the message; unique together with `user_id` and `channel` |
| user_id | `Uuid` | the recipient |
| channel | `Channel` (shared_kernel) | |
| destination | `String` | the e-mail or phone it went to; personal data |
| template | `Template` | |
| provider_message_id | `Option<String>` | the message's id at the provider, when it returns one |
| sent_at | `DateTime<Utc>` | |

### Value objects

- `Template`: `LoginCode`, `SignUpCode`, `ContactChangeCode`, `CompanyPurgeCode`, `TicketsAwaitingStock`, `TicketAwaitingLink`, `TicketsAwaitingLinkSummary`, `TicketRemovedAtScale`, `TicketChangedAtScale`, `ScaleAutoReversalCapReached`, `ScaleAutoReversalsSummary`, `CertificateExpiring`, `MemberAdded`, `CompanyPurgeScheduled`, `CompanyPurgeCanceled`, `CompanyExportReady`, `CompanyPurgedNotice`, `PaymentAccountChanged`, `WithholdingTaxPaymentChanged`, `AccountPeriodReopened`, `DailyReport`, `PurchaseApprovalRequested`, or `PurchaseApprovalDecided`. Stored as `login_code` / `sign_up_code` / `contact_change_code` / `company_purge_code` / `tickets_awaiting_stock` / `ticket_awaiting_link` / `tickets_awaiting_link_summary` / `ticket_removed_at_scale` / `ticket_changed_at_scale` / `scale_auto_reversal_cap_reached` / `scale_auto_reversals_summary` / `certificate_expiring` / `member_added` / `company_purge_scheduled` / `company_purge_canceled` / `company_export_ready` / `company_purged_notice` / `payment_account_changed` / `withholding_tax_payment_changed` / `account_period_reopened` / `daily_report` / `purchase_approval_requested` / `purchase_approval_decided`. It renders its own texts (see Templates).

## Templates

Texts in pt-BR, sent as plain UTF-8 text. `{app_name}` comes from `APP_NAME`; the other values come from the event, and the names from `RecipientDirectory`. Dates and times are in Brasília time, as `dd/mm/aaaa` and `HH:mm`.

- In `CertificateExpiring`, `{when}` is `em {days_left} dias` when `days_left` is 2 or more, `amanhã` for 1, and `hoje` for 0, and `{expires_on}` is the date of `expires_at`.
- In `CompanyPurgeScheduled`, `{purge_on}` and `{purge_time}` are the date and time of `purge_at`. In `CompanyExportReady` and `CompanyPurgedNotice`, `{expires_on}` is the date of `expires_at`.
- In `PaymentAccountChanged`, `{method}` is `PIX`, `conta bancária`, `boleto`, `cheque`, or `dinheiro`; `{action}` is `cadastrou` (`added`) or `alterou` (`updated`), and `{done}` is `cadastrada` or `alterada`; `{primary}` is ` Ela é a forma de pagamento principal desse parceiro.` when `primary`, and empty otherwise. The key and the account never go in the message.
- In `WithholdingTaxPaymentChanged`, `{at_company}` is ` na companhia {company_name}`, with the name from `RecipientDirectory.company_name`, and empty when the company isn't found; `{previous_payee_name}` and `{payee_name}` are `um parceiro removido` when the event has no name, and the days are numbers from 1 to 31. `{previous_adjustment}` and `{adjustment}` are `, antecipado para o dia útil anterior quando não há expediente` (`previous_business_day`) or `, mantido mesmo quando não há expediente` (`none`) when the event carries both adjustments, and empty when it doesn't (an event stored before them). The payees' documents never go in the message.
- In `AccountPeriodReopened`, `{first_month}` is the earliest of `months`, and `{months}` lists the account's months reopened, in order, as `mm/aaaa`, joined by `, ` and a final ` e `. `{account}` is `a conta {account_name}`, or `uma conta` without a name; the subject then is `Conta reaberta em {first_month}`. `{company_months}` is empty without company months, ` Com isso, o mês {mm/aaaa} também foi reaberto no financeiro.` for one, and ` Com isso, os meses {list} também foram reabertos no financeiro.` for more.
- `DailyReport` is built line by line from the event, in its order: the first line; then `Vistoriado por: {names, separated by ", "}.`, or `Nenhuma vistoria registrada hoje.` when `inspected_by` is empty; then each area's name on its own line, followed by each sector as `• {sector}: nota {score}` (`score_tenths` as `3,5`, or `5` with no decimal) and each of its findings as `  {GRAVE or MÉDIA}{ — point}: {text}`, plus, when it opened a task, ` Ação: nº {number} {title} — {responsible names, separated by ", "}{, até dd/mm/aaaa when it has a deadline} ({A fazer, Em andamento, Concluída, or Cancelada}).`; then `Falta visitar: {sectors, separated by ", "}.` when there are any; then `Rotinas não feitas: {routines_not_done}.` and `Tarefas atrasadas: {overdue_tasks}.`; then the last line. Photos never go in it.
- In `PurchaseApprovalRequested` and `PurchaseApprovalDecided`, `{amount}` is in reais as `R$ 1.234,56`, and `{item}` and `{note}` go as typed. `PurchaseApprovalRequested`'s second line, `{comparison}`, is `É o menor preço entre {quote_count} cotações.` when `lowest` is true and `quote_count` is 2 or more; `É a única cotação.` when `quote_count` is 1; `Não é o menor preço entre {quote_count} cotações. Motivo: {reason}` when `lowest` is false; and `Compra sem cotação.` when `lowest` is `None`. `PurchaseApprovalDecided`'s line `Observação: {note}` is left out without a note.
- A row for "`Email` and `WhatsApp`" uses the same body on both; the subject is the e-mail's.

| Template | Channel | Text |
|---|---|---|
| `LoginCode` | `Email` | Subject: `Seu código de acesso: {code}`. Body: `Use o código {code} para entrar no {app_name}. Ele vale por 10 minutos. Se você não pediu este código, ignore esta mensagem.` |
| `LoginCode` | `WhatsApp` | `{code} é o seu código de acesso ao {app_name}. Vale por 10 minutos. Não compartilhe este código.` |
| `SignUpCode` | `Email` | Subject: `Confirme seu cadastro: {code}`. Body: `Use o código {code} para confirmar seu cadastro no {app_name}. Ele vale por 10 minutos. Se você não se cadastrou, ignore esta mensagem.` |
| `SignUpCode` | `WhatsApp` | `{code} é o seu código para confirmar o cadastro no {app_name}. Vale por 10 minutos. Não compartilhe este código.` |
| `ContactChangeCode` | `Email` | Subject: `Confirme seu novo e-mail: {code}`. Body: `Use o código {code} para confirmar este e-mail na sua conta do {app_name}. Ele vale por 10 minutos. Se você não pediu esta alteração, ignore esta mensagem.` |
| `ContactChangeCode` | `WhatsApp` | `{code} é o seu código para confirmar este número na sua conta do {app_name}. Vale por 10 minutos. Não compartilhe este código.` |
| `CompanyPurgeCode` | `Email` | Subject: `Código para apagar a companhia: {code}`. Body: `Use o código {code} para confirmar o pedido para apagar a companhia no {app_name}. Ele vale por 10 minutos. Depois de confirmado, o pedido ainda pode ser cancelado por 24 horas. Se você não fez esse pedido, ignore esta mensagem.` |
| `CompanyPurgeCode` | `WhatsApp` | `{code} é o seu código para confirmar o pedido para apagar a companhia no {app_name}. Vale por 10 minutos. Não compartilhe este código.` |
| `TicketsAwaitingStock` | `WhatsApp` | With 1 ticket: `Balança {scale_name}: 1 ticket está há mais de 24 horas sem entrar no estoque. Confira os vínculos de produtor e produto no {app_name}.` With more: `Balança {scale_name}: {ticket_count} tickets estão há mais de 24 horas sem entrar no estoque. Confira os vínculos de produtor e produto no {app_name}.` |
| `TicketAwaitingLink` | `WhatsApp` | `Balança {scale_name}: o ticket nº {scale_code} de {date} às {time}{, produtor {producer_name}}, está aguardando vínculo.{ Ele chegou durante a noite.} Falta vincular: {missing}. Vincule em: {link}`. `{missing}` is `produto «{name}» (código {code})` (`produto (código {code})` without a name), `produtor (código {code})` (`produtor (o ticket veio sem produtor)` without a code; a code that, ignoring `.`, `-`, `/`, and spaces, is 11 or 14 digits, like a CPF or CNPJ, shows only its last 4 digits: `***1234`), or both joined by ` e `. The producer part is left out without a name; the night sentence is only for `held`. Text proposed by the PO in `docs/product/features/immediate-awaiting-alert.md` (text 1), with the weighing's time added (ADR 0009, C4). |
| `TicketsAwaitingLinkSummary` | `WhatsApp` | `Balança {scale_name}: {intro} Faltam {p} códigos de produto: {name (code), …} e mais {k} e {q} códigos de produtor. Vincule em: {link}`. `{intro}` by reason: `catch_up`: `{n} tickets enviados entre {from} e {to} aguardam vínculo.` (`em {date}` when both days are the same; `1 ticket enviado … aguarda`); `night`: `{n} tickets chegaram entre 22h e 6h e aguardam vínculo.`; `ceiling`: `mais {n} tickets aguardam vínculo desde {HH:mm}; passamos de 20 avisos nesta hora e juntamos o restante aqui.` (`{HH:mm}` is the start of the ceiling's hour, `ceiling_window_start`, or `from` when absent; `{dd/MM HH:mm}` when it is not the day the message is sent, in Brasília time) The list shows at most 5 products (` e mais {k}` for the rest of `product_code_count`); a part with zero codes is left out; singular for 1. Texts 2 to 4 of the PO's spec. |
| `TicketRemovedAtScale` | `WhatsApp` | `O ticket {scale_code} da balança {scale_name} foi excluído na balança e precisa de revisão em Balança: para revisar.` |
| `TicketChangedAtScale` | `WhatsApp` | `O ticket {scale_code} da balança {scale_name} foi alterado na balança e precisa de revisão em Balança: para revisar.` |
| `ScaleAutoReversalCapReached` | `WhatsApp` | `A balança {scale_name} atingiu o limite de {daily_cap} estornos automáticos nas últimas 24 horas. Os próximos tickets excluídos ou alterados nesta balança vão para revisão em Balança: para revisar.` |
| `ScaleAutoReversalsSummary` | `WhatsApp` | With 1 ticket: `Ontem, {dd/mm}, 1 ticket da balança {scale_name} foi estornado automaticamente porque foi excluído na balança: {code}. Veja em Tickets, no filtro «Excluídos na balança».` With more: `Ontem, {dd/mm}, {ticket_count} tickets da balança {scale_name} foram estornados automaticamente porque foram excluídos na balança: {code}, {code}. Veja em Tickets, no filtro «Excluídos na balança».` (`{dd/mm}` is the event's `day`) |
| `CertificateExpiring` | `Email` and `WhatsApp` | Subject: `Certificado digital vence {when}`. Body: `O certificado digital A1 da companhia {company_name} vence {when} ({expires_on}). Sem um certificado válido, não é possível emitir notas fiscais. Envie o novo certificado no {app_name}.` |
| `MemberAdded` | `Email` and `WhatsApp` | Subject: `Você foi adicionado à companhia {company_name}`. Body: `Você foi adicionado à companhia {company_name} no {app_name}. Para acessar, entre com o seu e-mail ou telefone.` To a recipient who gets it by WhatsApp only (no e-mail, or an unproven one), the last sentence is `Para acessar, entre com o seu telefone.` (decided 2026-10-27). To a recipient who gets it by e-mail only (an unproven phone), it is `Para acessar, entre com o seu e-mail.` With the system's address configured, each of these sentences ends with ` em {address}` before the period |
| `CompanyPurgeScheduled` | `Email` and `WhatsApp` | Subject: `A companhia {company_name} será apagada em {purge_on}`. Body: `{requester_name} pediu para apagar a companhia {company_name} do {app_name}. Ela será apagada em {purge_on} às {purge_time}. Até lá, qualquer dono pode cancelar o pedido no {app_name}. Depois, os dados serão exportados para os donos e apagados.` |
| `CompanyPurgeCanceled` | `Email` and `WhatsApp` | Subject: `Pedido para apagar a companhia {company_name} cancelado`. Body, with `canceled_by`: `{canceled_by_name} cancelou o pedido para apagar a companhia {company_name}. Nada foi apagado.` Without it: `O pedido para apagar a companhia {company_name} foi cancelado, porque quem pediu não é mais dono dela. Nada foi apagado.` |
| `CompanyExportReady` | `Email` and `WhatsApp` | Subject: `Os dados da companhia {company_name} estão prontos`. Body: `A companhia {company_name} foi apagada do {app_name}. Os dados dela estão em um arquivo .zip que você pode baixar no {app_name} até {expires_on}. Guarde os XMLs das notas fiscais por 5 anos: é uma obrigação legal da empresa.` |
| `CompanyPurgedNotice` | `Email` and `WhatsApp` | Subject: `A companhia {company_name} foi apagada`. Body: `A companhia {company_name} foi apagada do {app_name} a pedido de {requester_name}. O arquivo com os dados dela fica disponível para você baixar por 30 dias, até {expires_on}.` (user, 2026-11-27, N-102) When the event's `owners_can_download` is `false` (an export registered before ADR 0059), the last sentence is `O arquivo com os dados dela ficou com quem pediu.` |
| `PaymentAccountChanged` | `Email` and `WhatsApp` | Subject: `Forma de pagamento de {partner_name} {done}`. Body: `{changed_by_name} {action} uma forma de pagamento ({method}) do parceiro {partner_name} na companhia {company_name}.{primary} Se você não reconhece essa alteração, confira no {app_name} antes de pagar esse parceiro.` |
| `WithholdingTaxPaymentChanged` | `Email` and `WhatsApp` | Subject: `Pagamento do imposto {tax_name} alterado`. Body: `{changed_by_name} alterou o pagamento do imposto {tax_name}{at_company}. Antes, ele era pago a {previous_payee_name}, com vencimento no dia {previous_due_day}{previous_adjustment}. Agora, é pago a {payee_name}, com vencimento no dia {due_day}{adjustment}. Se você não reconhece essa alteração, confira no {app_name} antes de pagar esse imposto.` |
| `AccountPeriodReopened` | `Email` and `WhatsApp` | Subject: `Conta {account_name} reaberta em {first_month}` (`Conta reaberta em {first_month}` without a name). Body: `{reopened_by_name} reabriu {account} em {months}.{company_months} Motivo: «{reason}». Se você não reconhece essa reabertura, confira no {app_name}.` (*proposed*, #129 S1-N; awaiting the user's approval) |
| `DailyReport` | `Email` and `WhatsApp` | Subject: `Vistoria de {date} — {company_name}`. Body: first line `Vistoria de {date} — {company_name}`, the lines above, and last line `Veja o relatório completo no {app_name}.` |
| `PurchaseApprovalRequested` | `Email` and `WhatsApp` | Subject: `Pedido de compra {number} aguarda aprovação`. Body, one line each: `{chosen_by_name} escolheu {store_name} por {amount} para o pedido de compra {number} ({item}), na companhia {company_name}.`, `{comparison}`, and `Aprove ou recuse no {app_name}.` |
| `PurchaseApprovalDecided` | `Email` and `WhatsApp` | Approved: subject `Pedido de compra {number} aprovado`; body, one line each: `{decided_by_name} aprovou a compra do pedido {number} ({item}) em {store_name} por {amount}, na companhia {company_name}.`, `Observação: {note}`, and `Já pode comprar: marque a compra no {app_name}.` Rejected: subject `Pedido de compra {number} não aprovado`; body: `{decided_by_name} não aprovou a compra do pedido {number} ({item}) em {store_name} por {amount}, na companhia {company_name}.`, `Observação: {note}`, and `Escolha outra loja ou cancele o pedido no {app_name}.` |

## Gateways

The usecases depend on one gateway, `MessageGateway`, with `send(&self, message: &Message) -> Result<Option<String>, UseCaseError>`, which returns the provider's message id, if any. `Message` has `channel`, `destination`, `template`, `subject` (e-mail only), and `body` (the rendered text).

Implementations in `infra/gateways/`, built by `app`:

| Implementation | What it does |
|---|---|
| `ChannelRouter` | the one the usecases get: holds one gateway per channel and forwards each message by `channel` |
| `SmtpGateway` | e-mail through SMTP with `lettre`, always over TLS: implicit TLS on port 465 (`relay`), STARTTLS on any other port (`starttls_relay`); configured by `SMTP_*`. SMTP returns no message id, so its deliveries have no `provider_message_id` |
| `EvolutionGateway` | WhatsApp through the Evolution API, with the instance connected by Baileys (WhatsApp Web): `POST {EVOLUTION_API_URL}/message/sendText/{EVOLUTION_INSTANCE}`, with the header `apikey: {EVOLUTION_INSTANCE_TOKEN}` (the instance's own token, never the global key) and the body `{ "number": "<the phone's digits, without +>", "text": "<body>" }`; the provider's message id is the response's `key.id`, and a success without it saves the delivery with no `provider_message_id`. In production `EVOLUTION_API_URL` must be `https://` (`app` refuses to start otherwise), so the token, the numbers, and the codes never travel in clear text; outside production the `EVOLUTION_*` variables aren't read at all, since every message goes to the `LogGateway`. Redirects are never followed, so the token never goes to another address |
| `LogGateway` | writes the message to the log instead of sending it; used for every channel when `APP_ENV=development` |

`SmtpGateway` and `EvolutionGateway` give up after 10 seconds: a timeout is a failed send (`UseCaseError::Gateway`), and the outbox tries again later. A failed send's error carries only fixed text (for SMTP: timeout, TLS, transient, or permanent, and the numeric status code), never the provider's reply, which can echo the recipient.

## Ports

Reads this module needs from other modules (see Queries between modules in `backend/docs/events-and-queries.md`).

| Port | Methods | `app` implements it with |
|---|---|---|
| `RecipientDirectory` | every recipient carries `email_proven` and `phone_proven`: the messages go only to a proven contact (`Recipient::usable_email` and `usable_phone`). `members(company_id)`: the `user_id`, `name`, `phone`, `email` (`None` for a user without e-mail, as in the other two), and whether they are an owner, of each member of the company (none if the company is removed); `owners(company_id)`: the `user_id`, `name`, `phone`, and `email` of the company's owners (memberships and users not removed), even when the company is removed; `users(ids)`: the `user_id`, `name`, `phone`, and `email` of the users that exist and aren't removed; `company_name(company_id)`: the name of the company, none if it is removed (an implementation that doesn't answer it answers none) | `party::find_member_contacts`, `party::find_owner_contacts`, `party::find_user_contacts`, and `party::find_companies` |

## This module's permissions

None: `PERMISSIONS` is empty, and the module has no routes.

## Usecases

### Delivery

| Usecase | Who can | Rules |
|---|---|---|
| send_code | `System` only | `SendCodeUseCase`, called by the `LoginCodeRequested` subscriber; see How a message is sent |
| send_alert | `System` only | `SendAlertUseCase`, called by the `TicketsAwaitingStockDetected` subscriber |
| send_awaiting_link_alert | `System` only | `SendAwaitingLinkAlertUseCase`, called by the `TicketAwaitingLinkDetected` subscriber |
| send_awaiting_link_summary | `System` only | `SendAwaitingLinkSummaryUseCase`, called by the `TicketsAwaitingLinkSummarized` subscriber |
| send_certificate_alert | `System` only | `SendCertificateAlertUseCase`, called by the `CertificateExpiryDetected` subscriber |
| send_member_added | `System` only | `SendMemberAddedUseCase`, called by the `MemberAdded` subscriber |
| send_company_purge_scheduled | `System` only | `SendCompanyPurgeScheduledUseCase`, called by the `CompanyPurgeScheduled` subscriber |
| send_company_purge_canceled | `System` only | `SendCompanyPurgeCanceledUseCase`, called by the `CompanyPurgeCanceled` subscriber |
| send_company_export_ready | `System` only | `SendCompanyExportReadyUseCase`, called by the `CompanyExportReady` subscriber |
| send_payment_account_changed | `System` only | `SendPaymentAccountChangedUseCase`, called by the `PartnerPaymentAccountChanged` subscriber |
| send_withholding_tax_payment_changed | `System` only | `SendWithholdingTaxPaymentChangedUseCase`, called by the `WithholdingTaxPaymentChanged` subscriber |
| send_account_period_reopened | `System` only | `SendAccountPeriodReopenedUseCase`, called by the `AccountPeriodReopened` subscriber |
| send_daily_report | `System` only | `SendDailyReportUseCase`, called by the `DailyReportReady` subscriber |
| send_purchase_approval_requested | `System` only | `SendPurchaseApprovalRequestedUseCase`, called by the `PurchaseApprovalRequested` subscriber |
| send_purchase_approval_decided | `System` only | `SendPurchaseApprovalDecidedUseCase`, called by the `PurchaseApprovalDecided` subscriber |
| purge_user | `System` only | `PurgeUserDeliveriesUseCase`, called by the `UserPurged` subscriber; deletes the user's deliveries |
| get / list / register / update / remove / purge | — | not exposed |

Every delivery saved records an `ActionPerformed` (`notification.delivery.register`), with `personal_fields` `["/destination"]` and the recipient in `subject_ids`.

## Events

**Publishes:** none.

**Consumes**

| Event | Source module | What it does |
|---|---|---|
| `LoginCodeRequested` | `auth` | sends the code; a sensitive event |
| `TicketsAwaitingStockDetected` | `weighing` | sends the alert about the scale's tickets |
| `TicketAwaitingLinkDetected` | `weighing` | sends the alert about one ticket awaiting a link; a sensitive event |
| `TicketsAwaitingLinkSummarized` | `weighing` | sends the summary of tickets awaiting a link (catch-up, night, or ceiling) |
| `TicketScaleRemovalToReview` | `weighing` | tells the scale's responsible (else the owners) that a ticket deleted or changed at the scale needs review |
| `ScaleAutoReversalCapReached` | `weighing` | tells the owners that a scale reached its daily cap of automatic reversals |
| `ScaleAutoReversalsSummarized` | `weighing` | sends the scale's responsible (else the owners) the previous day's automatic reversals |
| `CertificateExpiryDetected` | `fiscal` | sends the certificate warning to the company's owners |
| `MemberAdded` | `party` | tells the person they were added |
| `CompanyPurgeScheduled` | `party` | tells the owners the company will be purged, and when |
| `CompanyPurgeCanceled` | `party` | tells the owners the purge was canceled |
| `CompanyExportReady` | `data_export` | tells the owner who asked that the .zip is ready, and the other owners that the company was purged |
| `PartnerPaymentAccountChanged` | `party` | tells the company's owners that a partner's payment account was added or changed |
| `WithholdingTaxPaymentChanged` | `finance` | tells the company's owners that a withheld tax's payee, due day, or due day adjustment changed |
| `AccountPeriodReopened` | `finance` | tells the company's owners who reopened which account's months (and the company months reopened with them), and why |
| `DailyReportReady` | `tasks` | sends the day's report to the recipients the company chose |
| `PurchaseApprovalRequested` | `procurement` | tells the approvers that a purchase request waits for approval |
| `PurchaseApprovalDecided` | `procurement` | tells whoever chose the store that the purchase was approved or not |
| `UserPurged` | `party` | deletes the user's deliveries |

## Tables

All tables live in the `notification` schema (see Migrations in `backend/docs/database.md`) and follow Table design in `backend/docs/database.md`.

| Table | Description |
|---|---|
| `notification.deliveries` | deliveries; unique `(event_id, user_id, channel)`; index on `user_id` |
| `notification.inbox` | events already processed (see Events in `backend/docs/events-and-queries.md`) |

## Pending (do not implement until defined)

1. **SMS:** not used for now. Adding it means a `Channel::Sms` variant, its templates, and a gateway.
