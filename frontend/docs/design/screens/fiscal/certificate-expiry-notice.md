# Aviso de certificado digital a vencer

**Route:** none: a banner in the shell's banner slot (`design-system.md` 3.4), on every page of the App layout · **Users:** the owners of the company (the certificate is owner only, so only they are told, by e-mail and WhatsApp and here) · **Permission:** owner only · **Company kinds:** farm and grain merchant

Rules: `docs/product/features/certificate-expiry-warning.md` (#13), `backend/crates/fiscal/docs/profile-and-certificate.md` (Certificate, Certificate expiry warning). Patterns: `design-system.md` 3.4 (banner slot), 6.8 (alerts), 6.9 (fiscal), 8.

## Purpose

The feature is mostly a message: a daily job tells every owner by e-mail and WhatsApp at 30, 15, 7, and 1 day before the certificate expires, and on the day. The feature leaves one thing to the interface: "showing the expiry on screen". This spec does that in two places:

1. **A banner for the owners,** on every page, from 30 days before the expiry until a new certificate is sent. It is the in-app side of the same warning: the messages can be missed, and a company without a valid certificate cannot issue a note, and a truck cannot leave without its NF-e.
2. **The certificate section of the fiscal profile** (`profile.md`), which has the date and a badge.

The banner is not a delivery receipt: it does not depend on whether the e-mail or the WhatsApp arrived, and it never says one was sent.

## When it shows

The shell asks for the fiscal profile once the active company is known, only when the member is an owner: `GET /fiscal-profile` (`fiscal_profile_get`; its `certificate` object has `owner` and `expires_at` and is `null` without a certificate), `staleTime` 5 minutes, refreshed when the window regains focus and after the certificate is sent or the environment changes. The banner needs only `certificate.expires_at`.

- A 404 (no profile yet), a profile without certificate, any other error, or a member who is not an owner: **nothing is drawn**, and no error is shown. A company that does not issue notes sees no banner.
- The days left are the date of `expires_at` minus today, both on the Brasília calendar, as the module counts them. The banner shows from 30 days down.
- Profiles in homologation are included: the certificate is the same (AC-11).
- It is drawn in the App layout only. The Bare layout has no company.

## The banner

```
+------------------------------------------------------------------------------+
| (i) O certificado digital vence em 30 dias (13/11/2026).  [Enviar novo certificado] |
+------------------------------------------------------------------------------+
```

An `Alert` (`role="status"`) with an icon, one sentence, and one action, as 3.4 says. Third in the stack (after the connection and the purge banners).

| Moment | Variant and icon | Sentence |
|---|---|---|
| 8 to 30 days left | `info`, `Info` | "O certificado digital vence em {n} dias ({dd/mm/aaaa})." |
| 2 to 7 days left | `warning`, `TriangleAlert` | "O certificado digital vence em {n} dias ({dd/mm/aaaa})." |
| 1 day left | `warning`, `TriangleAlert` | "O certificado digital vence amanhã ({dd/mm/aaaa})." |
| the day it expires, before the moment | `warning`, `TriangleAlert` | "O certificado digital vence hoje ({dd/mm/aaaa})." |
| after the moment | `destructive`, `XCircle` | "O certificado digital venceu em {dd/mm/aaaa} e a companhia não pode emitir notas fiscais." |

The words "vence em 30 dias", "vence amanhã", and "vence hoje" are the same as the e-mail's subject and the WhatsApp text (`notification` template `CertificateExpiring`), so the owner recognizes the warning.

- **The action** is always "Enviar novo certificado" (`outline`, `sm`). It goes to `/fiscal/perfil?certificado=enviar`, which opens `CertificateDialog` at once. Right of the sentence on desktop; under it, full width at 44 px, on phones.
- **It cannot be dismissed.** It is the warning that the owner must act on, it goes away when the cause does (a new certificate with more than 30 days left), and after the expiry it is the only in-app sign that notes are blocked. The banner is calm until 7 days (`info`), and louder only as the date gets close.
- **After the expiry** the banner stays `destructive` until a new certificate is sent, while the e-mails stop (AC-7). The module's block is real: `fiscal_profile_incomplete` on issuing.
- A new certificate with more than 30 days left removes the banner as soon as the profile is refreshed.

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
| Loading the profile | nothing (the banner slot takes no space) |
| No owner, no profile, no certificate, or an error | nothing |
| More than 30 days left | nothing |
| 30 to 8 days left | the `info` banner |
| 7 days to the day itself | the `warning` banner |
| Expired | the `destructive` banner |

## Responsive

360 px: the sentence wraps to two lines at most, and the button is full width under it. The banner uses `text-sm`, as every banner.

## Accessibility

- `role="status"`: a change of the sentence (the next day, a new certificate) is announced politely; the banner is not announced again on every page change.
- The date is in the sentence; the variant's icon and the words "vence", "venceu" carry the urgency, not the color.
- The button's accessible name is "Enviar novo certificado" and it is a real link styled as a button. It keeps 44 px on phones and at least 24 px elsewhere.

## Acceptance criteria covered

From `docs/product/features/certificate-expiry-warning.md`. Out of scope there: "Showing the expiry on screen"; this is that screen. Related:

| AC | Where |
|---|---|
| AC-8 (`Restricted` members never get it) | the banner is drawn for owners only |
| AC-11 (profiles in homologation are warned too) | the banner does not look at the environment |
| AC-7 (no warnings after the day it expires) | the e-mails stop; the banner stays until a new certificate, because the block is real |
| AC-1, AC-2, AC-3, AC-4, AC-5, AC-6, AC-9, AC-10 | the job and the messages: no interface |

## Open points

- A clerk with `invoice:create` is not told: the module's warning goes only to the owners and the profile is owner only (Q53).
- The banner counts days with the browser's clock converted to Brasília time; the job uses the server's. A wrong device clock can move the banner by a day. The e-mail is the reference.
