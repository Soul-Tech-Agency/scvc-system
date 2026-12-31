# Warn before the A1 certificate expires

**Status:** ready · **Modules:** `fiscal`, `notification`, `shared_kernel`, `app` (the job) · **Company kinds:** `Farm`, `GrainMerchant`

Rules: [fiscal, Certificate expiry warning](../../../backend/crates/fiscal/docs/profile-and-certificate.md#certificate-expiry-warning), [notification, How a message is sent](../../../backend/crates/notification/CLAUDE.md#how-a-message-is-sent) and [Templates](../../../backend/crates/notification/CLAUDE.md#templates), [shared_kernel, Catalog](../../../backend/crates/shared_kernel/docs/events.md#catalog).

**Replaced (user, 2026-12-29):** the owners are warned only in the bell. No e-mail or WhatsApp is sent; the stories and criteria below about messages describe the releases before this one.

## Problem

The A1 certificate lasts one year. When it expires, the company can't issue notes, and a truck can't leave without its NF-e. The user decided: "Sim, é bom avisar".

## User stories

- As an owner, I want to be warned by e-mail and WhatsApp before the company's certificate expires, so that I renew it in time and never stop issuing notes.

## Acceptance criteria

All point to [fiscal, Certificate expiry warning](../../../backend/crates/fiscal/docs/profile-and-certificate.md#certificate-expiry-warning) unless noted.

- **AC-1** Given a certificate that expires on 13/11/2026, when the daily job runs on 14/10/2026 (Brasília), then every owner of the company gets an e-mail with subject "Certificado digital vence em 30 dias" and a WhatsApp: "O certificado digital A1 da companhia {company_name} vence em 30 dias (13/11/2026). Sem um certificado válido, não é possível emitir notas fiscais. Envie o novo certificado no {app_name}." ([notification, Templates](../../../backend/crates/notification/CLAUDE.md#templates)).
- **AC-2** The same happens at 15, 7, and 1 day before ("vence amanhã") and on the day ("vence hoje").
- **AC-3** Given the job runs twice on the same day, then each owner gets the warning once.
- **AC-4** Given the job didn't run on the 30-day mark, when it runs the next day, then the owners get the warning with 29 days.
- **AC-5** Given a certificate uploaded with 10 days left, then the next run warns at once ("vence em 10 dias"), and then at 7, 1, and 0.
- **AC-6** Given a new certificate uploaded after a warning, then the warnings start over for the new expiry date.
- **AC-7** After the day it expires, no more warnings go out.
- **AC-8** `Restricted` members never get it, even with fiscal permissions: the certificate is owner only.
- **AC-9** Given a removed company, then nothing is sent.
- **AC-10** Each warning is audited (`fiscal.certificate.warn_expiry`) and each message sent is a `Delivery`.
- **AC-11** Profiles in `Homologation` are warned too: the certificate is the same.

## Out of scope

- Warnings after the certificate expired.
- Showing the expiry on screen: the profile's `get` already returns `expires_at`; the frontend can show a banner (a task for `ux-ui-designer`).

## Notes

- The thresholds (30, 15, 7, and 1 day before, and on the day) are as written; the user didn't change them.
- The job is daily; at 00:05 a WhatsApp message is unwelcome, so it should run at 08:00 Brasília (a change to the jobs in `backend/app/docs/jobs.md`).
