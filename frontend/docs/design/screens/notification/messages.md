# Notifications (mensagens por e-mail e WhatsApp)

## No screens in wave 1

`notification` has no routes and no permissions (`crates/notification/CLAUDE.md`): it only sends messages, asked for by other modules' events. So there is no notification screen to build. This file records where the messages touch the screens, so the texts users see in the app and in their inbox agree.

Not designed (not in the API, and not asked): a notification bell or inbox in the header (Q5), a history of messages sent, per-user channel preferences, SMS (`notification` Pending 1).

## Where a message meets a screen

| Message (template) | Triggered from | What the screen says | Spec |
|---|---|---|---|
| `LoginCode` | login | "Enviamos um código para {destino mascarado}. Vale por 10 minutos." (`CodeStep`) | `auth/login.md` |
| `SignUpCode` | sign-up | same `CodeStep` | `auth/sign-up.md` |
| `ContactChangeCode` | my account, change e-mail or phone | same `CodeStep`, to the new contact | `party/my-account.md` |
| `CompanyPurgeCode` | removed companies / company purge | same `CodeStep` | `party/removed-companies.md` |
| `MemberAdded` | members, add member | toast "Membro adicionado." with the line "A pessoa recebe um aviso por e-mail e WhatsApp." (AC-7) | `party/members.md` |
| `TicketsAwaitingStock` (wave 2) | sent to the scale's responsible; the message says "Confira os vínculos de produtor e produto" | the tickets list must offer, at one click, the filter "Aguardando vínculos" and the scale codes screen; the wave 2 specs use the same words ("vínculos", "estoque") | `weighing/` (wave 2) |
| `CertificateExpiring`, `CompanyPurgeScheduled`, `CompanyPurgeCanceled`, `CompanyExportReady`, `CompanyPurgedNotice` | fiscal (#11, #13), company purge (#14) | their screens are specified with those features | later |

## Consistency rules for screen texts

- The code is valid for **10 minutes** in every template; screens say the same ("Vale por 10 minutos.").
- Codes are called "código de acesso" for login and "código" elsewhere, as the templates do.
- Screens never promise a channel the API didn't use: `CodeStep` shows the masked destination the user chose (e-mail or WhatsApp) and nothing about delivery success (the API answers 202 either way).
- Dates in messages are `dd/mm/aaaa` and `HH:mm` in Brasília time, like the screens (5.9).
- The app name in messages is `APP_NAME`; screens use the same product name in the header, so a user who reads "Envie o novo certificado no {app_name}" recognizes the place.

## Format of the messages

Messages are plain UTF-8 text (module doc): no HTML e-mail layout, logo, or button. Whether to have a branded HTML e-mail later is Q30; nothing here depends on it.

## Questions

Q5 (notification area in the header), Q30 (HTML e-mail and a "messages sent" history).
