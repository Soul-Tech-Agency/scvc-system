# Module: notification

Sends messages to users by e-mail or WhatsApp: `auth`'s access codes (login, sign-up confirmation, confirmation of a new contact, and confirmation of a company purge), `weighing`'s alerts about tickets that don't reach the stock, `fiscal`'s warnings about A1 certificates about to expire, and `party`'s and `data_export`'s notices (a member added, a company purge scheduled, canceled, or done, a partner's payment account added or changed).

**Not this module's responsibility:**
- Deciding when to send a message, and what it is about: `auth` (codes), `weighing` (ticket alerts), `fiscal` (certificate warnings), `party` (member, purge, and payment account notices), and `data_export` (the export's notice)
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
   - **Alert** (`TicketsAwaitingStockDetected`): the scale's responsible, if they are still a member of the company, or else the company's owners, found with `RecipientDirectory.members`; by WhatsApp, at each one's phone.
   - **Certificate warning** (`CertificateExpiryDetected`): the company's owners (`members`), each one by e-mail and by WhatsApp.
   - **Member added** (`MemberAdded`): the user in the event, if still a member of the company (`members`), by e-mail and by WhatsApp.
   - **Purge scheduled or canceled** (`CompanyPurgeScheduled`, `CompanyPurgeCanceled`): the company's owners (`RecipientDirectory.owners`, which also finds them when the company is removed, since its owners can still ask for its purge), each one by e-mail and by WhatsApp; the names of who asked and who canceled come from the same list or, when not there, from `members`.
   - **Payment account changed** (`PartnerPaymentAccountChanged`): the company's owners (`members`, those that are owners), each one by e-mail and by WhatsApp. The name of who changed it comes from `members`; without `changed_by` it is `Uma integração`, and a user no longer among the members is `Um membro`, so this notice never fails for a name.
   - **Export ready** (`CompanyExportReady`): the company is already removed, so the contacts come from `RecipientDirectory.users`: the owner who asked (`requested_by`) gets `CompanyExportReady`, and every other owner in `owner_ids` gets `CompanyPurgedNotice`, each one by e-mail and by WhatsApp.
   - With nobody to send to (the company was removed, the user left or was removed), it records only the inbox entry.
   - A name the template needs that can't be found (who asked or who canceled is neither among the owners nor in `members`, or who asked no longer exists in `users` while other owners must get `CompanyPurgedNotice`) fails the event with `UseCaseError::NotFound("user")`, without sending anything: the outbox retries it and, after the 10th attempt, keeps it as failed. What to send instead is an open question (see Pending).
   - Invalid event data is rejected with `DomainError::Invalid` (field `ticket_count` for a `ticket_count` below 1, field `days_left` for a `days_left` below 0, field `method` for a `PartnerPaymentAccountChanged` whose `method` isn't `pix`, `bank_account`, `boleto`, `check`, or `cash`, and field `change` for one whose `change` isn't `added` or `updated`), without sending anything, and the event ends failed in the outbox the same way. The publishers never send such data.
3. For each recipient and channel without a delivery for this event yet, it renders the template, sends it through the `MessageGateway`, and saves the `Delivery`. The inbox entry is recorded once every recipient has a delivery.
4. If a send fails, it returns the error, and the outbox tries again later; the retry skips the recipients that already have a delivery. For a code, step 2 ends the retries once it expires.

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

- `Template`: `LoginCode`, `SignUpCode`, `ContactChangeCode`, `CompanyPurgeCode`, `TicketsAwaitingStock`, `CertificateExpiring`, `MemberAdded`, `CompanyPurgeScheduled`, `CompanyPurgeCanceled`, `CompanyExportReady`, `CompanyPurgedNotice`, or `PaymentAccountChanged`. Stored as `login_code` / `sign_up_code` / `contact_change_code` / `company_purge_code` / `tickets_awaiting_stock` / `certificate_expiring` / `member_added` / `company_purge_scheduled` / `company_purge_canceled` / `company_export_ready` / `company_purged_notice` / `payment_account_changed`. It renders its own texts (see Templates).

## Templates

Texts in pt-BR, sent as plain UTF-8 text. `{app_name}` comes from `APP_NAME`; the other values come from the event, and the names from `RecipientDirectory`. Dates and times are in Brasília time, as `dd/mm/aaaa` and `HH:mm`.

- In `CertificateExpiring`, `{when}` is `em {days_left} dias` when `days_left` is 2 or more, `amanhã` for 1, and `hoje` for 0, and `{expires_on}` is the date of `expires_at`.
- In `CompanyPurgeScheduled`, `{purge_on}` and `{purge_time}` are the date and time of `purge_at`. In `CompanyExportReady`, `{expires_on}` is the date of `expires_at`.
- In `PaymentAccountChanged`, `{method}` is `PIX`, `conta bancária`, `boleto`, `cheque`, or `dinheiro`; `{action}` is `cadastrou` (`added`) or `alterou` (`updated`), and `{done}` is `cadastrada` or `alterada`; `{primary}` is ` Ela é a forma de pagamento principal desse parceiro.` when `primary`, and empty otherwise. The key and the account never go in the message.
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
| `CertificateExpiring` | `Email` and `WhatsApp` | Subject: `Certificado digital vence {when}`. Body: `O certificado digital A1 da companhia {company_name} vence {when} ({expires_on}). Sem um certificado válido, não é possível emitir notas fiscais. Envie o novo certificado no {app_name}.` |
| `MemberAdded` | `Email` and `WhatsApp` | Subject: `Você foi adicionado à companhia {company_name}`. Body: `Você foi adicionado à companhia {company_name} no {app_name}. Para acessar, entre com o seu e-mail ou telefone.` |
| `CompanyPurgeScheduled` | `Email` and `WhatsApp` | Subject: `A companhia {company_name} será apagada em {purge_on}`. Body: `{requester_name} pediu para apagar a companhia {company_name} do {app_name}. Ela será apagada em {purge_on} às {purge_time}. Até lá, qualquer dono pode cancelar o pedido no {app_name}. Depois, os dados serão exportados para quem pediu e apagados.` |
| `CompanyPurgeCanceled` | `Email` and `WhatsApp` | Subject: `Pedido para apagar a companhia {company_name} cancelado`. Body, with `canceled_by`: `{canceled_by_name} cancelou o pedido para apagar a companhia {company_name}. Nada foi apagado.` Without it: `O pedido para apagar a companhia {company_name} foi cancelado, porque quem pediu não é mais dono dela. Nada foi apagado.` |
| `CompanyExportReady` | `Email` and `WhatsApp` | Subject: `Os dados da companhia {company_name} estão prontos`. Body: `A companhia {company_name} foi apagada do {app_name}. Os dados dela estão em um arquivo .zip que você pode baixar no {app_name} até {expires_on}. Guarde os XMLs das notas fiscais por 5 anos: é uma obrigação legal da empresa.` |
| `CompanyPurgedNotice` | `Email` and `WhatsApp` | Subject: `A companhia {company_name} foi apagada`. Body: `A companhia {company_name} foi apagada do {app_name} a pedido de {requester_name}. O arquivo com os dados dela ficou com quem pediu.` |
| `PaymentAccountChanged` | `Email` and `WhatsApp` | Subject: `Forma de pagamento de {partner_name} {done}`. Body: `{changed_by_name} {action} uma forma de pagamento ({method}) do parceiro {partner_name} na companhia {company_name}.{primary} Se você não reconhece essa alteração, confira no {app_name} antes de pagar esse parceiro.` |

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
| `RecipientDirectory` | `members(company_id)`: the `user_id`, `name`, `phone`, `email`, and whether they are an owner, of each member of the company (none if the company is removed); `owners(company_id)`: the `user_id`, `name`, `phone`, and `email` of the company's owners (memberships and users not removed), even when the company is removed; `users(ids)`: the `user_id`, `name`, `phone`, and `email` of the users that exist and aren't removed | `party::find_member_contacts`, `party::find_owner_contacts`, and `party::find_user_contacts` |

## This module's permissions

None: `PERMISSIONS` is empty, and the module has no routes.

## Usecases

### Delivery

| Usecase | Who can | Rules |
|---|---|---|
| send_code | `System` only | `SendCodeUseCase`, called by the `LoginCodeRequested` subscriber; see How a message is sent |
| send_alert | `System` only | `SendAlertUseCase`, called by the `TicketsAwaitingStockDetected` subscriber |
| send_certificate_alert | `System` only | `SendCertificateAlertUseCase`, called by the `CertificateExpiryDetected` subscriber |
| send_member_added | `System` only | `SendMemberAddedUseCase`, called by the `MemberAdded` subscriber |
| send_company_purge_scheduled | `System` only | `SendCompanyPurgeScheduledUseCase`, called by the `CompanyPurgeScheduled` subscriber |
| send_company_purge_canceled | `System` only | `SendCompanyPurgeCanceledUseCase`, called by the `CompanyPurgeCanceled` subscriber |
| send_company_export_ready | `System` only | `SendCompanyExportReadyUseCase`, called by the `CompanyExportReady` subscriber |
| send_payment_account_changed | `System` only | `SendPaymentAccountChangedUseCase`, called by the `PartnerPaymentAccountChanged` subscriber |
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
| `CertificateExpiryDetected` | `fiscal` | sends the certificate warning to the company's owners |
| `MemberAdded` | `party` | tells the person they were added |
| `CompanyPurgeScheduled` | `party` | tells the owners the company will be purged, and when |
| `CompanyPurgeCanceled` | `party` | tells the owners the purge was canceled |
| `CompanyExportReady` | `data_export` | tells the owner who asked that the .zip is ready, and the other owners that the company was purged |
| `PartnerPaymentAccountChanged` | `party` | tells the company's owners that a partner's payment account was added or changed |
| `UserPurged` | `party` | deletes the user's deliveries |

## Tables

All tables live in the `notification` schema (see Migrations in `backend/docs/database.md`) and follow Table design in `backend/docs/database.md`.

| Table | Description |
|---|---|
| `notification.deliveries` | deliveries; unique `(event_id, user_id, channel)`; index on `user_id` |
| `notification.inbox` | events already processed (see Events in `backend/docs/events-and-queries.md`) |

## Pending (do not implement until defined)

1. **SMS:** not used for now. Adding it means a `Channel::Sms` variant, its templates, and a gateway.
2. **A name that can't be found:** when who asked or who canceled a company purge is neither among the owners nor in `members`, or who asked an export no longer exists while other owners must get `CompanyPurgedNotice`, the notice can't be rendered. Today the event fails (see How a message is sent); the user decides what to send instead (e.g., the notice without the name, or the name from `users`).
