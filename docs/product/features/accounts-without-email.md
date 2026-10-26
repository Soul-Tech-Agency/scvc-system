# Accounts without e-mail (only the phone, by WhatsApp)

**Status:** slice 1 built, slice 2 ready (pending the database approval, see Open questions), slice 3 ready, slices 4 and 5 decided (to specify) · **Modules:** `party` (users, members, company purge, queries), `auth` (sign-up and login), `notification` (recipients without e-mail), `shared_kernel` (the `UserRegistered` payload); frontend: sign-up, the user's profile, members · **Company kinds:** all (above companies)

A shared change before [employees](employees.md) (#34).

Rules: [party, User](../../../backend/crates/party/docs/users.md#user), [User usecases](../../../backend/crates/party/docs/users.md#usecases), [Contact change](../../../backend/crates/party/docs/users.md#contact-change), [party, Member usecases and routes](../../../backend/crates/party/docs/companies-and-members.md#routes), [Purging a company](../../../backend/crates/party/docs/company-purge.md#purging-a-company), [party, Public queries and Events](../../../backend/crates/party/docs/integration.md#public-queries), [auth, How login works and Sign-up](../../../backend/crates/auth/docs/login-and-sessions.md#how-login-works), [auth, Ports](../../../backend/crates/auth/docs/integration.md#ports), [notification, How a message is sent](../../../backend/crates/notification/CLAUDE.md#how-a-message-is-sent), [shared_kernel, Catalog](../../../backend/crates/shared_kernel/docs/events.md#catalog).

## Problem

An account needs an e-mail and a phone. The farm's and the cerealista's employees will use the system on their phones, and the user: "Not everyone has e-mail, but everyone has WhatsApp." Without an e-mail they can't sign up, so they can't be members, punch the clock, or see their tasks.

## Decisions

| Topic | Decision | Where |
|---|---|---|
| E-mail | optional; unique when present | party, User |
| Phone | still required and unique: it is how a person without e-mail logs in | party, User |
| Sign-up without e-mail | the code goes by WhatsApp | party, User usecases; auth, Sign-up |
| Adding an e-mail later | through the contact change, as today | party, Contact change |
| Removing an e-mail | not offered | out of scope |
| Messages sent "by e-mail and by WhatsApp" | to a person without e-mail, by WhatsApp only | notification |
| An e-mail that was never proven (a WhatsApp sign-up's) | (decided 2026-10-26, finding I-2) it is a login channel only after a code sent to it has been confirmed | party, Proven e-mail; auth, How login works |
| A sign-up code asked for through the other contact | (PROVISÓRIA, Maestro, 2026-10-26, finding M-1) it goes only through the channel chosen at registration; any other contact gets the usual `202` and nothing is sent | auth, Sign-up |
| Existing accounts' e-mails (slice 3) | (decided 2026-10-26) an e-mail of a WhatsApp sign-up without a later contact change counts as unproven; the migration only fills the new information, and the user approves it before it runs | party, Proven e-mail |
| An unproven e-mail and uniqueness | (decided 2026-10-26) it stays unique, as today (`email_in_use`) | party, Proven e-mail |
| An e-mail sign-up's phone (slice 4) | (decided 2026-10-26) the same rule: a phone logs in only once a WhatsApp code to it has been confirmed | slice 4, to specify |
| Other uses of an unproven e-mail (slice 5) | (decided 2026-10-26) the company purge code, the notices, and adding a member treat an unproven e-mail as no e-mail (WhatsApp only) | slice 5, to specify |
| A wrong contact at sign-up, or someone else's pending sign-up on my CPF | (reopened 2026-10-26) a pending sign-up holds the document for at most 24 hours; meanwhile a new sign-up with the same document is a claim whose code goes by WhatsApp, and the first to confirm takes the document, purging the other pending ones. It replaces the immediate replacement, its cap of 3 per hour, and the accepted risk S-2 | party, Taking a CPF back from a pending sign-up; auth, Sign-up |

## User stories

- As an employee without e-mail, I want to sign up and log in with my phone and WhatsApp codes, so that I use the system on my phone.
- As an owner, I want to add a member by his phone, so that people without e-mail can work in the company.
- As a user without e-mail, I want to add one later, so that I can also get codes and notices by e-mail.
- As someone who typed a wrong phone when signing up, I want to sign up again at once with my CPF, so that I don't wait a day for it to be freed.
- As the real owner of a CPF someone else signed up with and hasn't confirmed, I want to take it back by confirming a code on my WhatsApp, so that a pending sign-up never locks me out.
- As a user who signed up by WhatsApp with an e-mail, I want nobody to log in to my account with an e-mail I never proved, so that a stranger's e-mail typed at my sign-up is not a way in.
- As that user, I want to confirm my e-mail from my profile, so that I can also log in with it.

## Acceptance criteria

- **AC-1** Given the sign-up with name, CPF, and phone (14) 99999-9999 and no e-mail, when the person sends it, then the account is created unconfirmed and the code goes by WhatsApp; confirming it logs him in ([User usecases](../../../backend/crates/party/docs/users.md#usecases), [auth, Sign-up](../../../backend/crates/auth/docs/login-and-sessions.md#sign-up)).
- **AC-2** Given a sign-up without e-mail asking for the code by e-mail, then 422 `invalid` on `email` ("Informe o e-mail para receber o código por e-mail."), and nothing is created.
- **AC-3** Given two sign-ups without e-mail, then both are created: only an e-mail that is present must be unique (`email_in_use` as today).
- **AC-4** Given José, an account without e-mail, when he types his phone at "Entrar", then the code goes by WhatsApp and he logs in; typing an e-mail nobody has answers the same `202` as today, and nothing is sent ([How login works](../../../backend/crates/auth/docs/login-and-sessions.md#how-login-works)).
- **AC-5** Given José logged in, then `GET /me` answers `email: null`, and his profile shows "Sem e-mail" with "Adicionar e-mail"; adding one sends the code to it and, once confirmed, sets it, as a contact change does today ([Contact change](../../../backend/crates/party/docs/users.md#contact-change)).
- **AC-6** Given José, when an owner adds him as a member by his phone, then he becomes a member and gets the notice by WhatsApp only; `GET /members` shows his `email` as `null` ([Member routes](../../../backend/crates/party/docs/companies-and-members.md#routes), [notification, How a message is sent](../../../backend/crates/notification/CLAUDE.md#how-a-message-is-sent)).
- **AC-7** Given an owner without e-mail, when he asks to purge the company with the code by e-mail, then 422 `invalid` on `channel` ("Você não tem e-mail cadastrado. Receba o código pelo WhatsApp."); by WhatsApp it works ([Purging a company](../../../backend/crates/party/docs/company-purge.md#purging-a-company)).
- **AC-8** Given an owner without e-mail, when any notice goes to the owners (certificate, purge, payment account changed), then he gets it by WhatsApp only, the others by both channels, and the event is done once every recipient has his deliveries ([notification](../../../backend/crates/notification/CLAUDE.md#how-a-message-is-sent)).
- **AC-9** Given the company's data export, then `membros.csv` has the e-mail column empty for a member without one ([party, Public queries](../../../backend/crates/party/docs/integration.md#public-queries)).
- **AC-9a** (slice 2, reopened 2026-10-26) Given José signed up with the wrong phone (14) 99999-9998 and never got the code, when he signs up again with the same CPF and (14) 99999-9999, then the new sign-up is created unconfirmed beside the first and its code goes by WhatsApp to (14) 99999-9999; when he confirms it, he is logged in and the first sign-up is purged (`party.user.purge`, actor System), so a code sent to (14) 99999-9998 no longer works ([Taking a CPF back](../../../backend/crates/party/docs/users.md#user), [auth, Sign-up](../../../backend/crates/auth/docs/login-and-sessions.md#sign-up)).
- **AC-9b** (slice 2) Given Pedro signed up with José's CPF and his own phone and hasn't confirmed, when José signs up with his CPF and phone and confirms the WhatsApp code first, then José's account is confirmed with the CPF and Pedro's sign-up is purged; a code Pedro confirms afterwards answers 422 `invalid_code`. If Pedro confirms first, José's pending sign-up is purged instead and his later sign-ups answer 409 `document_in_use` (support resolves it, [party, Pending 1](../../../backend/crates/party/CLAUDE.md#pending-do-not-implement-until-defined)). If both confirm at about the same time, only the first confirmation applied keeps the CPF; the other is purged and its session ends ([Taking a CPF back](../../../backend/crates/party/docs/users.md#user), [auth, Sign-up](../../../backend/crates/auth/docs/login-and-sessions.md#sign-up)).
- **AC-9c** (slice 2) Given a CPF with a pending sign-up, when a new sign-up with it asks for the code by e-mail, then 422 `invalid` on `confirmation_channel`, "Este CPF ou CNPJ tem um cadastro esperando confirmação. Receba o código pelo WhatsApp para confirmar que é seu.", and nothing is created; a claim's phone or e-mail held by any other user, pending ones included, answers `phone_in_use` or `email_in_use`; a CPF of a confirmed account answers 409 `document_in_use`; no cap per CPF (`too_many_sign_ups` no longer exists): the codes are bounded by the limits per destination (5 an hour per phone, purged users' codes included), the per-user caps, and the per-IP budget on `POST /users` ([Taking a CPF back](../../../backend/crates/party/docs/users.md#user), [auth, Sign-up](../../../backend/crates/auth/docs/login-and-sessions.md#sign-up)).
- **AC-9d** (slice 2) Given a pending sign-up, claim or not, not confirmed within 24 hours, then the daily job purges it and frees its CPF, phone, and e-mail ([Unconfirmed users](../../../backend/crates/party/docs/users.md#user)).
- **AC-11** (slice 3) Given José signed up with his CPF, phone (14) 99999-9999, and the e-mail jose@exemplo.com, with the code by WhatsApp, when he confirms it, then the account is confirmed with an unproven e-mail: `GET /me` answers `email: "jose@exemplo.com"` and `email_proven: false` ([Proven e-mail](../../../backend/crates/party/docs/users.md#proven-e-mail)).
- **AC-12** (slice 3) Given José's unproven e-mail, when anyone types jose@exemplo.com at "Entrar" (`POST /auth/codes`), then the answer is the same `202` as for an e-mail nobody has, and nothing is sent; `POST /auth/sessions` with jose@exemplo.com and any code answers 422 `invalid_code`, as for a contact without an account. Typing his phone still works ([How login works](../../../backend/crates/auth/docs/login-and-sessions.md#how-login-works)).
- **AC-13** (slice 3) Given the attack of finding I-2 (Pedro signs up with José's CPF, José's phone, and pedro@exemplo.com; José confirms the WhatsApp code), then Pedro can't log in with pedro@exemplo.com (AC-12), and José's profile shows the e-mail as "Não confirmado", with "Confirmar e-mail" and "Alterar e-mail".
- **AC-14** (slice 3) Given José logged in with an unproven e-mail, when he clicks "Confirmar e-mail" on his profile, then a code goes to jose@exemplo.com; once he types it, the e-mail is proven (`email_proven: true`), his other sessions end as in a contact change, the profile reads "E-mail confirmado. Agora você também pode entrar com ele.", and from then on the e-mail logs in. A wrong, expired, or replaced code answers `invalid_code`, the limits per destination and per user apply, and the e-mail stays unproven ([Proven e-mail](../../../backend/crates/party/docs/users.md#proven-e-mail), [Contact change](../../../backend/crates/party/docs/users.md#contact-change)).
- **AC-15** (slice 3) Given a sign-up whose code went by e-mail, when it is confirmed, then the e-mail is proven; given a user who adds or changes an e-mail by a contact change, when he confirms the code, then the new e-mail is proven. Changing the phone never changes whether the e-mail is proven ([Proven e-mail](../../../backend/crates/party/docs/users.md#proven-e-mail)).
- **AC-16** (slice 3, finding M-1) Given an unconfirmed sign-up that chose WhatsApp (every claim does), when someone asks for a code with its e-mail (`POST /auth/codes`), then the answer is the usual `202` and nothing is sent; with its phone, a new `SignUp` code goes by WhatsApp. Given an unconfirmed sign-up that chose e-mail, asking with its phone answers `202` and sends nothing; with its e-mail, a new `SignUp` code goes by e-mail. So a sign-up is always confirmed through the channel it chose ([auth, Sign-up](../../../backend/crates/auth/docs/login-and-sessions.md#sign-up)).
- **AC-17** (slice 3) Given the accounts already in production at the release, then nothing already stored changes (e-mail, phone, `confirmed_at`): an account whose sign-up code went by e-mail, or whose e-mail came from a confirmed contact change, has its e-mail proven; every other e-mail (a WhatsApp sign-up's) is unproven; the migration only fills the new information, and runs only after the user approves it; nobody loses access, because every account logs in by its phone ([production data](../../../backend/docs/production-data.md), [Proven e-mail](../../../backend/crates/party/docs/users.md#proven-e-mail)).
- **AC-10** Every account in production has an e-mail and keeps it; `UserRegistered` events already in the outbox still decode ([production data](../../../backend/docs/production-data.md), [shared_kernel, Catalog](../../../backend/crates/shared_kernel/docs/events.md#catalog)).

## Slices

| Slice | Delivers | Status |
|---|---|---|
| 1 | sign-up and login without e-mail, AC-1 to AC-10 with the old AC-9a (immediate replacement) | built (#46) |
| 2 | taking a CPF back from a pending sign-up (AC-9a to AC-9d), replacing the immediate replacement | ready under the PO recommendations (questions in Open questions); needs the user's approval for the database change below |
| 3 | an e-mail logs in only once proven (I-2, AC-11 to AC-15, AC-17) and a sign-up code only through the chosen channel (M-1, AC-16); built with the M-1 fix of slice 2 | ready; has a screen, so `ux-ui-designer` first; the migration waits for the user's approval |
| 4 | an e-mail sign-up's phone logs in only once a WhatsApp code to it has been confirmed (the same attack as I-2, the other way round) | decided 2026-10-26; to specify, after slice 3 |
| 5 | an unproven e-mail counts as no e-mail for the company purge code, the notices "by e-mail and by WhatsApp", and adding a member (WhatsApp only) | decided 2026-10-26; to specify, after slice 3 |

## Out of scope

- Removing an e-mail from an account (going back to phone only).
- An account without a phone.
- SMS ([notification, Pending 1](../../../backend/crates/notification/CLAUDE.md#pending-do-not-implement-until-defined)).

## Open questions (slice 2)

1. **Proof of ownership.** Recommended (written): confirming a WhatsApp code on the claimant's own phone; the first confirmation wins. It proves the phone, not the CPF: anyone with a CPF and a WhatsApp can still confirm first, as with any sign-up (support resolves disputes). A real CPF check (a government base, a document photo) would be a new integration, out of scope.
2. **Cap per CPF.** Recommended (written): none, relying on the limits per destination and per IP. A cap of pending sign-ups per CPF would let an outsider fill it with made-up phones and lock the owner out for 24 hours, which is the problem being solved.
3. **E-mail on a claim.** Recommended (written): refused with a message (AC-9c), so the owner proves the phone on WhatsApp as decided. Alternative: send it by WhatsApp silently; simpler for the form, but surprising.
4. **Database (needs explicit approval):** several unconfirmed users with the same document need the uniqueness of `party.users.document` to cover only confirmed users not removed (or the claims kept elsewhere; `backend-dev` decides how). Replacing that unique index is a drop under the production-data rule. The `replacements` column stops being written and stays.
5. **Old pending sign-up's phone.** Recommended: no notice to it when a claim takes the CPF (that phone may be the wrong one); out of scope.

## Notes for the team

- **Risk:** a person without e-mail who loses his WhatsApp number loses the account until the platform's support exists ([auth, Pending 1](../../../backend/crates/auth/CLAUDE.md#pending-do-not-implement-until-defined)). In Brazil the number usually comes back with a new chip from the carrier.
- Migration: `party.users.email` loses its `NOT NULL` (widening, additive); the unique index on it keeps working, because nulls don't collide.
- `UserRegistered.email` becomes `Option<String>`: payloads already stored hold a string, which still decodes. This is a type change, which the events rule doesn't allow ([Events](../../../backend/docs/events-and-queries.md#events)). It is accepted here because the new code still reads every old payload, and production only rolls forward.
- Ports that carry a user's e-mail now carry `Option`: `auth`'s `UserDirectory`, `notification`'s `RecipientDirectory`, and `party`'s queries `find_user_by_contact`, `find_member_contacts`, `find_user_contacts`, and `find_owner_contacts`.
- Slice 3, frontend: the profile's e-mail row of an unproven e-mail shows the badge "Não confirmado", the helper "Confirme o e-mail para também poder entrar com ele. Não é seu? Use \"Alterar e-mail\".", and the button "Confirmar e-mail", which opens the contact-change dialog in a confirm mode: title "Confirmar e-mail", description "Enviaremos um código de 6 dígitos para {e-mail}. Até você confirmar, entre pelo WhatsApp."; on success, "E-mail confirmado. Agora você também pode entrar com ele.". `ux-ui-designer` places them; the login screen doesn't change (its answers stay uniform).
- Frontend: on the sign-up form the e-mail is optional ("E-mail (opcional)"). The channel choice appears only when an e-mail is typed; otherwise the form says "Enviaremos o código pelo WhatsApp.". The profile and the members list show a missing e-mail. The purge dialog offers only WhatsApp to an owner without e-mail. `ux-ui-designer` writes the texts.
