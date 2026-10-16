# Add a member by an existing account

**Status:** ready · **Modules:** `party`, `notification`, `shared_kernel` · **Company kinds:** all

Rules: [party, Member usecases](../../../backend/crates/party/docs/companies-and-members.md#member-1), [notification, How a message is sent](../../../backend/crates/notification/CLAUDE.md#how-a-message-is-sent) and [Templates](../../../backend/crates/notification/CLAUDE.md#templates), [shared_kernel, Catalog](../../../backend/crates/shared_kernel/docs/events.md#catalog) (`MemberAdded`).

## Problem

An owner needs to give an employee, a partner in the business, or an accountant access to the company. The user decided there is no invitation: "A pessoa já precisa ter conta". The person signs up first, then the owner adds them, and the person is told ("Sim, pode avisar").

## User stories

- As an owner, I want to add a person to my company by their e-mail or phone, so that they can work in it with the permissions I choose.
- As a member with `member:create`, I want to add a colleague with only permissions I hold, so that I can delegate without giving more access than mine.
- As the person added, I want a message telling me which company I was added to, so that I know I can now open it.

## Acceptance criteria

Each points to [party, Member usecases](../../../backend/crates/party/docs/companies-and-members.md#member-1) unless noted.

- **AC-1** Given a confirmed user with e-mail `ana@example.com`, when the owner adds a member with contact `ana@example.com`, role `restricted`, and permissions `ticket:read`, then Ana becomes a member with exactly that permission (201).
- **AC-2** Given a confirmed user with phone `+5514999999999`, when the owner types `(14) 99999-9999`, then the contact is normalized and Ana is found.
- **AC-3** Given no user with that contact, or only an unconfirmed or removed one, when the owner adds the member, then the answer is 422 `user_not_found` with "Nenhuma conta confirmada com este e-mail ou telefone. Peça para a pessoa se cadastrar primeiro.", and nothing is written.
- **AC-4** Given a `Restricted` member with `member:create` and `ticket:read` only, when they add someone with `ticket:update`, then it is refused (privilege escalation; [party, permissions](../../../backend/crates/party/CLAUDE.md#this-modules-permissions)).
- **AC-5** Given a `Restricted` member, when they try to add someone as `owner`, then it is refused: making an owner is owner only.
- **AC-6** Given Ana is already a member, when she is added again, then the answer is 409 and nothing changes.
- **AC-7** Given Ana was added to "Cerealista Boa Safra", then she gets an e-mail with subject "Você foi adicionado à companhia Cerealista Boa Safra" and a WhatsApp: "Você foi adicionado à companhia Cerealista Boa Safra no {app_name}. Para acessar, entre com o seu e-mail ou telefone." ([notification, Templates](../../../backend/crates/notification/CLAUDE.md#templates)).
- **AC-8** Given Ana was removed from the company before the message went out, then nothing is sent.
- **AC-9** The change is audited (`party.member.register`), with Ana in `subject_ids`; each message is a `Delivery`.

## Out of scope

- Invitations, or a membership created when the person signs up later.
- Messages when a member's role or permissions change, or when a member is removed.

## Notes

- Identifying the person by e-mail or phone lets a member with `member:create` find out whether a contact has an account. Sign-up already reveals it (unique e-mail and phone), so the risk is accepted.
