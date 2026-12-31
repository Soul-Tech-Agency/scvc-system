# Module: party

The system's organizational structure: users, companies, members (with roles and permissions), partners, and partner types.

**Not this module's responsibility:**
- Login, access codes, and sessions: `auth` module
- Sending e-mail and WhatsApp messages: `notification` module
- Data specific to a partner type (a driver's license, a carrier's license plates): lives in the module that uses that data, referencing the `partner_id`

This file is the module's index: the rules every task here needs are below, and the rest live in the topic files in `docs/`, one subject each.

## Topics

| File | What it covers | Read it when |
|---|---|---|
| `docs/users.md` | `User` and `ContactChange`, unconfirmed users, the user usecases and routes (`/users`, `/me`), the contact change flow, their errors and tables | sign-up, the user's own profile, removing or purging a user, or changing an e-mail or phone |
| `docs/companies-and-members.md` | `Company` and `Member`, `Role`, `Contact`, the company and member usecases and routes, privilege escalation in practice, their errors and tables | creating, listing, or changing companies, or adding, changing, or removing members |
| `docs/company-purge.md` | `CompanyPurgeRequest`, the purge usecases and routes, the purge flow (request, code, 24 hours, start, purge, a removed company), their errors and table | anything about purging a company |
| `docs/partners.md` | `Partner`, `PartnerType`, the partners' personal data, the partner usecases and the `search` filter, their error and tables | registering, listing, changing, or purging partners |
| `docs/payment-accounts.md` | `PartnerPaymentAccount`: a partner's ways to be paid (PIX, bank account, boleto, cheque, cash), the primary one, their personal data, the owners' notice, usecases, routes, errors, and table | a partner's payment accounts, or purging a partner |
| `docs/company-links.md` | links between companies: a farm ↔ its partner record in a cerealista, who sets and who reads them | anything a company reads from another company through a link (#61, #50) |
| `docs/integration.md` | Concurrency (the `Company` aggregate), the ports to `inventory` and `finance`, the public queries other modules and `app` use (including `export_company`), the events published and consumed, the inbox | changing what other modules read or receive from `party`, or the company and member writes |

## Glossary

Business terms (as users say them, in Portuguese) and their names in code.

| Business term (pt-BR) | Code name |
|---|---|
| Usuário | `User` |
| Companhia | `Company` |
| Tipo de companhia (fazenda, cerealista) | `CompanyKind` (shared_kernel) |
| Membro | `Member` |
| Dono | `Role::Owner` |
| Restringido | `Role::Restricted` |
| Permissão | `Permission` |
| Parceiro | `Partner` |
| Tipo de parceiro | `PartnerType` (shared_kernel) |
| Corretor | `PartnerType::Broker` |
| Fornecedor | `PartnerType::Supplier` |
| Funcionário | `PartnerType::Employee` |
| Conta para pagamento do parceiro | `PartnerPaymentAccount` |
| Forma de pagamento (PIX, conta bancária, boleto, cheque, dinheiro) | `PaymentMethod` |
| Conta principal / titular | `primary` / `holder` |
| Documento (CPF ou CNPJ) | `Document` (shared_kernel) |
| Troca de e-mail ou telefone | `ContactChange` |
| Pedido para apagar a companhia | `CompanyPurgeRequest` |

## Text fields

Names (user, company, partner) are trimmed, and are `DomainError::Invalid` on `name` when empty ("Informe o nome."), when they hold a control character such as a line break or NUL ("O nome tem caracteres inválidos."), or above 200 characters ("O nome deve ter no máximo 200 caracteres."). The address's text fields follow the same limits in the kernel's `Address`. The 200-character limit is a technical guard, to be confirmed with the user.

## This module's permissions

Exported in `pub const PERMISSIONS`:

```
company:update
member:create   member:read   member:update   member:delete
partner:create  partner:read  partner:update  partner:delete
partner_payment_account:create  partner_payment_account:read  partner_payment_account:update  partner_payment_account:delete
```

**Owner only (cannot be granted):** removing or purging the company, making someone an owner, demoting an owner, and every `purge`.

**Against privilege escalation:**
- A `Restricted` member with `member:update` can only grant permissions they hold themselves, with everything those imply (#158: who sees the bills without the pay can't give the pay, nor leave a member, themselves included, seeing it in Lançamentos, Baixas or Auditoria without Contas a pagar: `Actor::require_pay_to_open`).
- Only an owner adds a permission of `shared_kernel::value_objects::OWNER_GRANTED_PERMISSIONS` (`shared_account:use`, ADR 0025 D1.2; `shareholder_account:read` and `shareholder_account:post`, ADR 0042 D8.1; `manual_ticket:create`, ADR 0049 D5; `manual_ticket:manage`, approving a manual ticket; `linked_ticket:manage`, undoing a ticket linked to a nota, a contract or a bill; `bank_statement:create`, `bank_statement:reconcile`, `payroll_guide:manage`; `tax_rule:create`, `tax_rule:update`, `tax_rule:delete`, `fiscal_profile:read`, `product_tax:update`, `tax_profile:create`, `tax_profile:update`, `tax_profile:delete`, `partner_tax_profile:update`, `withholding_tax:create`, `withholding_tax:update`, and `withholding_tax:delete`, `docs/product/features/accountant-tax-rules.md` AC-7 and AC-8) to a member, on register and on update: a `Restricted` member who holds it and `member:update` gets 403 `forbidden`, "Só um dono pode dar esta permissão." Removing it stays open to whoever may update the member, since it narrows access.
- A `Restricted` member cannot change or remove an owner.
- Breaking any of these rules, or an owner-only one, answers 403 `forbidden`. When adding a member, every permission granted must be held; on member update, only the permissions being added must be held, so a permission the member already has can be kept.

## Routes

Users and companies don't follow the standard routes, because they act on the logged-in user or on the active company. Members and partners do (`/members`, `/partners`), and a partner's payment accounts are nested under him (`/partners/{id}/payment-accounts`).

- `PATCH` bodies carry only the fields that change; an unknown field answers 400 `bad_request`. In `PATCH /partners/{id}`, `address: null` and `state_registration: null` clear them.
- An update that changes nothing writes nothing and records no `ActionPerformed`.

## Document dispute

Resolved by hand by the platform admin (approved 2026-11-27): slice 4 of `docs/product/features/platform-admin.md` (at the repository root).

## Pending (do not implement until defined)

Nothing for now. Open for analysis (backlog #125, Phase 2): whether the contact-change request's uniqueness check of the new contact tells a logged-in user that the contact belongs to another account.
