# Aviso de certificado digital a vencer

**Route:** none: a notice in the bell of the header (`design-system.md` 3.3), on every page of the App layout · **Users:** the owners of the company (the certificate is owner only, so only they are told, and only here) · **Permission:** owner only · **Company kinds:** farm and grain merchant

Rules: `docs/product/features/certificate-expiry-warning.md` (#13), `backend/crates/fiscal/docs/profile-and-certificate.md` (Certificate, Certificate expiry warning). Patterns: `design-system.md` 3.3 (the bell), 6.9 (fiscal), 8.

> **Bell, not a band (user, 2026-12-26).** This was a full-width banner at the top of every screen. It is now a notice in the bell of the header, with the same permission and destination. Since 2026-12-27 it is a card of the category "Notas fiscais", with a short title and a line (3.3).

## Purpose

**Since 2026-12-29 (user) this notice is the only warning:** the e-mail and WhatsApp messages mentioned below are no longer sent.

The feature is mostly a message: a daily job tells every owner by e-mail and WhatsApp at 30, 15, 7, and 1 day before the certificate expires, and on the day. The feature leaves one thing to the interface: "showing the expiry on screen". This spec does that in two places:

1. **A notice for the owners,** in the bell of every page, from 30 days before the expiry until a new certificate is sent. It is the in-app side of the same warning: the messages can be missed, and a company without a valid certificate cannot issue a note, and a truck cannot leave without its NF-e.
2. **The certificate section of the fiscal profile** (`profile.md`), which has the date and a badge.

The notice is not a delivery receipt: it does not depend on whether the e-mail or the WhatsApp arrived, and it never says one was sent.

## When it shows

The shell asks for the fiscal profile once the active company is known, only when the member is an owner: `GET /fiscal-profile` (`fiscal_profile_get`; its `certificate` object has `owner` and `expires_at` and is `null` without a certificate), `staleTime` 5 minutes, refreshed when the window regains focus and after the certificate is sent or the environment changes. The notice needs only `certificate.expires_at`.

- A 404 (no profile yet), a 403, a profile without certificate, or a member who is not an owner: **nothing is drawn**, and no error is shown. A company that does not issue notes sees no notice. Any other error is said inside the bell, with "Tentar de novo" (3.3).
- The days left are the date of `expires_at` minus today, both on the Brasília calendar, as the module counts them. The notice shows from 30 days down.
- Profiles in homologation are included: the certificate is the same (AC-11).
- It is drawn in the App layout only. The Bare layout has no company.

## The notice

```
+------------------------------------------------+
| Avisos                                         |
| [nota]    Certificado digital vencendo       > |
|           Vence em 30 dias                     |
+------------------------------------------------+
```

A card of "Notas fiscais" (3.3), without a pill, the last of the list; in the last 7 days right under the urgent ones; once expired, urgent and the first.

| Moment | Look | Title | Detail |
|---|---|---|---|
| 8 to 30 days left | blue, the category's | "Certificado digital vencendo" | "Vence em {n} dias" |
| 2 to 7 days left | the same color, the detail in bold | the same | "Vence em {n} dias, em {dd/mm/aaaa}" |
| 1 day left | the same | the same | "Vence amanhã, em {dd/mm/aaaa}" |
| the day it expires, before the moment | the same | the same | "Vence hoje, em {dd/mm/aaaa}" |
| after the moment | urgent: red, "Urgente" in the pill | "Certificado digital vencido" | "Venceu em {dd/mm/aaaa}. A companhia não pode emitir notas fiscais." |

The words "vence em 30 dias", "vence amanhã", and "vence hoje" are the same as the e-mail's subject and the WhatsApp text (`notification` template `CertificateExpiring`), so the owner recognizes the warning.

- **The card** goes to `/fiscal/perfil?certificado=enviar`, which opens `CertificateDialog` at once. Following it closes the bell, and the focus goes to the dialog.
- **It cannot be dismissed.** It is the warning that the owner must act on, it goes away when the cause does (a new certificate with more than 30 days left), and after the expiry it is the only in-app sign that notes are blocked. It is calm until the expiry and urgent after it; the days left are in words.
- **After the expiry** the notice stays urgent until a new certificate is sent, while the e-mails stop (AC-7). The module's block is real: `fiscal_profile_incomplete` on issuing.
- A new certificate with more than 30 days left removes the notice as soon as the profile is refreshed.

## Other places that show the expiry

| Where | What |
|---|---|
| `profile.md`, certificate section | the date and the badge: "Válido", "Vence em {n} dias", "Vence amanhã", "Vence hoje", "Vencido" (6.9, fiscal) |
| `profile.md`, status block | "O certificado digital venceu" once expired |
| `issue-invoice-dialog.md` | the module's refusal `fiscal_profile_incomplete`, with the link to the profile for an owner and the words "Peça a um dono da companhia para enviar um novo certificado." for anyone else |

A member who is not an owner sees none of this before issuing: the profile is owner only (Q53).

## States and texts

| State | What the user sees |
|---|---|
| Loading the profile | the bell with no number; "Carregando…" inside |
| No owner, no profile, or no certificate | nothing |
| An error | "Não foi possível carregar. Tentar de novo." inside the bell |
| More than 30 days left | nothing |
| 30 days to the day itself | the card in the color of its category; from 7 days on, higher in the list, with the date in bold |
| Expired | the urgent card |

## Responsive

360 px: the bell opens as a sheet from the bottom, the text wraps, and the whole card is the target.

## Accessibility

- Not a live region. The bell's accessible name has the number of notices ("Avisos: {n}"); a change is not announced.
- The words "vence", "venceu", and "Urgente" carry the urgency, not the color.
- The card is one link named "Notas fiscais: Certificado digital vencendo. Vence em {n} dias" ("Urgente, Notas fiscais: …" once expired), higher than 44 px at every width.

## Acceptance criteria covered

From `docs/product/features/certificate-expiry-warning.md`. Out of scope there: "Showing the expiry on screen"; this is that screen. Related:

| AC | Where |
|---|---|
| AC-8 (`Restricted` members never get it) | the notice is drawn for owners only |
| AC-11 (profiles in homologation are warned too) | the notice does not look at the environment |
| AC-7 (no warnings after the day it expires) | the e-mails stop; the notice stays until a new certificate, because the block is real |
| AC-1, AC-2, AC-3, AC-4, AC-5, AC-6, AC-9, AC-10 | the job and the messages: no interface |

## Open points

- A clerk with `invoice:create` is not told: the module's warning goes only to the owners and the profile is owner only (Q53).
- The notice counts days with the browser's clock converted to Brasília time; the job uses the server's. A wrong device clock can move the notice by a day. The e-mail is the reference.
