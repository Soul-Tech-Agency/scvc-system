# Change e-mail or phone with a code

**Status:** ready · **Modules:** `party`, `auth`, `notification`, `shared_kernel` · **Company kinds:** not company data (the user's own profile)

Rules: [party, Contact change](../../../backend/crates/party/docs/users.md#contact-change), [auth, Contact change](../../../backend/crates/auth/docs/confirmations.md#contact-change), [notification, Templates](../../../backend/crates/notification/CLAUDE.md#templates), [shared_kernel, Catalog](../../../backend/crates/shared_kernel/docs/events.md#catalog).

## Problem

Login has no password: a code goes to the user's e-mail or WhatsApp. So the contact is the user's credential, and a wrong or someone else's contact locks the user out or hands the account over. The user decided: "Para trocar contato é necessário confirmar com código". A new e-mail or phone takes effect only after the user confirms a code sent to it.

## Flow

1. The user asks for the change: `POST /me/contact-changes` with `email` or `phone`. Nothing changes yet (202).
2. `party` publishes `ContactChangeRequested`; `auth` creates a `ContactChange` code and `notification` sends it to the new contact (e-mail for an e-mail, WhatsApp for a phone).
3. The user types the code: `POST /auth/contact-changes` with the new contact and the code. `auth` ends the user's other sessions and publishes `ContactChangeConfirmed`.
4. `party` changes the e-mail or phone.

## User stories

- As a user, I want to change my e-mail or phone, so that my login codes reach the contact I use now.
- As a user, I want the change to need a code sent to the new contact, so that a typo or someone with my open session can't move my account to a contact that isn't mine.

## Acceptance criteria

- **AC-1** Given a logged-in user, when they ask to change their e-mail to a free one, then the answer is 202, the profile still shows the old e-mail, and an e-mail with "Confirme seu novo e-mail: {code}" goes to the new address ([party](../../../backend/crates/party/docs/users.md#contact-change), [notification](../../../backend/crates/notification/CLAUDE.md#templates)).
- **AC-2** Given a phone change, then the code goes by WhatsApp to the new number: "{code} é o seu código para confirmar este número na sua conta do {app_name}. Vale por 10 minutos. Não compartilhe este código."
- **AC-3** Given the e-mail of another user not removed, or a phone another user proved, when the user asks for it, then 422 `contact_in_use` "Este e-mail ou telefone já está em uso por outra conta.", and no code is sent ([party](../../../backend/crates/party/docs/users.md#contact-change)).
- **AC-4** Given the user's current e-mail, when they ask for it, then 422 `contact_unchanged` "Este já é o seu contato atual.".
- **AC-5** Given a code sent less than 10 minutes ago, when the user sends the new contact and that code, then the answer is 200, every other session of the user ends, the current one stays, and the profile shows the new contact shortly after ([auth](../../../backend/crates/auth/docs/confirmations.md#contact-change)).
- **AC-6** Given a wrong or expired code, then 422 `invalid_code`; after 5 wrong attempts the code stops working ([auth, Security rules](../../../backend/crates/auth/docs/codes-and-security.md#security-rules)).
- **AC-7** Given a `ContactChange` code, when someone tries to log in with it (`POST /auth/sessions`), then `invalid_code`.
- **AC-8** Given two requests for the e-mail (first A, then B), then only B's code works, and confirming it changes the e-mail to B.
- **AC-9** Given the new contact was taken by someone else between the request and the confirmation, then the change is dropped and the user keeps the old contact.
- **AC-10** After the change, a login code asked with the new contact reaches the user, and the old contact finds nobody (the answer is still 202, as for any contact).
- **AC-11** Audit: the request (`party.contact_change.register`), the confirmation (`auth.login_code.confirm_contact_change`), and the change (`party.user.change_contact`, before and after) are recorded, with the contacts as personal data; the code never is.
- **AC-12** At most 1 code per minute and 5 per hour for the same destination; above that, no code is sent.

## Out of scope

- Changing the name: plain `PATCH /me`, no code.
- Changing the document: not allowed.
- A message to the old contact: decided against, since the user may have lost it ("e se a pessoa perdeu o antigo contato").
- A user who lost both contacts: support restores access ([platform admin](platform-admin.md), postponed).

## Decisions

- Confirming ends every other session of the user and keeps the current one.
- No message to the old contact.
