# Accounts without e-mail (only the phone, by WhatsApp)

**Status:** slice 1 built, slice 2 ready (pending the database approval, see Open questions) · **Modules:** `party` (users, members, company purge, queries), `auth` (sign-up and login), `notification` (recipients without e-mail), `shared_kernel` (the `UserRegistered` payload); frontend: sign-up, the user's profile, members · **Company kinds:** all (above companies)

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
| A wrong contact at sign-up, or someone else's pending sign-up on my CPF | (reopened 2026-10-26) a pending sign-up holds the document for at most 24 hours; meanwhile a new sign-up with the same document is a claim whose code goes by WhatsApp, and the first to confirm takes the document, purging the other pending ones. It replaces the immediate replacement, its cap of 3 per hour, and the accepted risk S-2 | party, Taking a CPF back from a pending sign-up; auth, Sign-up |

## User stories

- As an employee without e-mail, I want to sign up and log in with my phone and WhatsApp codes, so that I use the system on my phone.
- As an owner, I want to add a member by his phone, so that people without e-mail can work in the company.
- As a user without e-mail, I want to add one later, so that I can also get codes and notices by e-mail.
- As someone who typed a wrong phone when signing up, I want to sign up again at once with my CPF, so that I don't wait a day for it to be freed.
- As the real owner of a CPF someone else signed up with and hasn't confirmed, I want to take it back by confirming a code on my WhatsApp, so that a pending sign-up never locks me out.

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
- **AC-10** Every account in production has an e-mail and keeps it; `UserRegistered` events already in the outbox still decode ([production data](../../../backend/docs/production-data.md), [shared_kernel, Catalog](../../../backend/crates/shared_kernel/docs/events.md#catalog)).

## Slices

| Slice | Delivers | Status |
|---|---|---|
| 1 | sign-up and login without e-mail, AC-1 to AC-10 with the old AC-9a (immediate replacement) | built (#46) |
| 2 | taking a CPF back from a pending sign-up (AC-9a to AC-9d), replacing the immediate replacement | ready under the PO recommendations (questions in Open questions); needs the user's approval for the database change below |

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
- Frontend: on the sign-up form the e-mail is optional ("E-mail (opcional)"). The channel choice appears only when an e-mail is typed; otherwise the form says "Enviaremos o código pelo WhatsApp.". The profile and the members list show a missing e-mail. The purge dialog offers only WhatsApp to an owner without e-mail. `ux-ui-designer` writes the texts.
