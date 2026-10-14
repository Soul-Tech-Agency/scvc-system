# Module: notification

Sends messages to users by e-mail or WhatsApp: `auth`'s access codes (login and sign-up confirmation) and `weighing`'s alerts about tickets that don't reach the stock.

**Not this module's responsibility:**
- Deciding when to send a message, and what it is about: `auth` (codes) and `weighing` (alerts)
- Users' contacts: `party` module (a code brings its destination; an alert's recipients come through the `RecipientDirectory` port)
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
   - **Code** (`LoginCodeRequested`): the user, at the event's `destination`, by the event's `channel`. If `expires_at` has passed, it stops without writing anything.
   - **Alert** (`TicketsAwaitingStockDetected`): the scale's responsible, if they are still a member of the company, or else the company's owners, found with `RecipientDirectory`; by WhatsApp, at each one's phone. If there is nobody (the company was removed), it records only the inbox entry.
3. For each recipient without a delivery for this event yet, it renders the template, sends it through the `MessageGateway`, and saves the `Delivery`. The inbox entry is recorded once every recipient has a delivery.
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

- `Template`: `LoginCode`, `SignUpCode`, or `TicketsAwaitingStock`. Stored as `login_code` / `sign_up_code` / `tickets_awaiting_stock`. It renders its own texts (see Templates).

## Templates

Texts in pt-BR, sent as plain UTF-8 text. `{app_name}` comes from `APP_NAME`; the other values come from the event.

| Template | Channel | Text |
|---|---|---|
| `LoginCode` | `Email` | Subject: `Seu código de acesso: {code}`. Body: `Use o código {code} para entrar no {app_name}. Ele vale por 10 minutos. Se você não pediu este código, ignore esta mensagem.` |
| `LoginCode` | `WhatsApp` | `{code} é o seu código de acesso ao {app_name}. Vale por 10 minutos. Não compartilhe este código.` |
| `SignUpCode` | `Email` | Subject: `Confirme seu cadastro: {code}`. Body: `Use o código {code} para confirmar seu cadastro no {app_name}. Ele vale por 10 minutos. Se você não se cadastrou, ignore esta mensagem.` |
| `SignUpCode` | `WhatsApp` | `{code} é o seu código para confirmar o cadastro no {app_name}. Vale por 10 minutos. Não compartilhe este código.` |
| `TicketsAwaitingStock` | `WhatsApp` | With 1 ticket: `Balança {scale_name}: 1 ticket está há mais de 24 horas sem entrar no estoque. Confira os vínculos de produtor e produto no {app_name}.` With more: `Balança {scale_name}: {ticket_count} tickets estão há mais de 24 horas sem entrar no estoque. Confira os vínculos de produtor e produto no {app_name}.` |

## Gateways

The usecases depend on one gateway, `MessageGateway`, with `send(&self, message: &Message) -> Result<Option<String>, UseCaseError>`, which returns the provider's message id, if any. `Message` has `channel`, `destination`, `template`, `subject` (e-mail only), and `body` (the rendered text).

Implementations in `infra/gateways/`, built by `app`:

| Implementation | What it does |
|---|---|
| `ChannelRouter` | the one the usecases get: holds one gateway per channel and forwards each message by `channel` |
| `SmtpGateway` | e-mail through SMTP with `lettre`, always over TLS: implicit TLS on port 465 (`relay`), STARTTLS on any other port (`starttls_relay`); configured by `SMTP_*` |
| `EvolutionGateway` | WhatsApp through the Evolution API, with the instance connected by Baileys (WhatsApp Web): `POST {EVOLUTION_API_URL}/message/sendText/{EVOLUTION_INSTANCE}`, with the header `apikey: {EVOLUTION_INSTANCE_TOKEN}` (the instance's own token, never the global key) and the body `{ "number": "<the phone's digits, without +>", "text": "<body>" }`; the provider's message id is the response's `key.id` |
| `LogGateway` | writes the message to the log instead of sending it; used for every channel when `APP_ENV=development` |

`SmtpGateway` and `EvolutionGateway` give up after 10 seconds: a timeout is a failed send (`UseCaseError::Gateway`), and the outbox tries again later.

## Ports

Reads this module needs from other modules (see Queries between modules in `backend/CLAUDE.md`).

| Port | Methods | `app` implements it with |
|---|---|---|
| `RecipientDirectory` | `members(company_id)`: the `user_id`, `name`, `phone`, `email`, and whether they are an owner, of each member of the company (none if the company is removed) | `party::find_member_contacts` |

## This module's permissions

None: `PERMISSIONS` is empty, and the module has no routes.

## Usecases

### Delivery

| Usecase | Who can | Rules |
|---|---|---|
| send_code | `System` only | `SendCodeUseCase`, called by the `LoginCodeRequested` subscriber; see How a message is sent |
| send_alert | `System` only | `SendAlertUseCase`, called by the `TicketsAwaitingStockDetected` subscriber; see How a message is sent |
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
| `UserPurged` | `party` | deletes the user's deliveries |

## Tables

All tables live in the `notification` schema (see Migrations in `backend/CLAUDE.md`) and follow Table design in `backend/CLAUDE.md`.

| Table | Description |
|---|---|
| `notification.deliveries` | deliveries; unique `(event_id, user_id, channel)`; index on `user_id` |
| `notification.inbox` | events already processed (see Events in `backend/CLAUDE.md`) |

## Pending (do not implement until defined)

1. **SMS:** not used for now. Adding it means a `Channel::Sms` variant, its templates, and a gateway.
