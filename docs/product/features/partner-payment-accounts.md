# A partner's payment accounts, with the primary one

**Status:** ready · **Modules:** `party` (the accounts, the owners' notice event); `notification` (the notice); `shared_kernel` (the event); slice 2: `finance` (a payable's screen) through its `PartnerDirectory` port, with the adapter in `app` · **Company kinds:** `Farm`, `GrainMerchant`

Rules: [party, Payment accounts](../../../backend/crates/party/docs/payment-accounts.md) (PartnerPaymentAccount, Personal data, The owners are told, Usecases, Routes, Errors), [Partner usecases (purge)](../../../backend/crates/party/docs/partners.md#usecases), [party, Public queries and Events](../../../backend/crates/party/docs/integration.md), [notification, Templates](../../../backend/crates/notification/CLAUDE.md#templates), [shared_kernel, Events catalog](../../../backend/crates/shared_kernel/docs/events.md#catalog), [finance, Title routes](../../../backend/crates/finance/docs/titles-and-settlements.md#routes), [audit, Anonymization](../../../backend/crates/audit/CLAUDE.md#anonymization).

## Problem

The user:

> "Cada produtor pode ter mais de uma conta para pagamento (TED, PIX etc.), e tem que ser possível definir qual é a principal."

Evidence: their producer form has the bank, branch, account, checking or savings, the PIX key and its type (CPF/CNPJ, telefone, e-mail, aleatória), and the holder's name and CPF/CNPJ when the holder isn't the producer. Today the clerk looks the data up on paper or WhatsApp at each payment.

## Decisions

| Topic | Decision | Where |
|---|---|---|
| Which partners | any partner | the topic file's intro |
| An account | one way to pay: PIX (key type and key), bank account (bank, branch, number, checking or savings), boleto, cheque, or cash; the last three hold nothing but the holder and a note | PartnerPaymentAccount |
| Holder | optional: name and CPF/CNPJ of whoever receives, when not the partner | PartnerPaymentAccount |
| Primary | exactly one; the first account is primary; the primary isn't removed while there are others | The primary |
| Permission | its own, `partner_payment_account:*`, because changing where money goes is a fraud risk | Usecases |
| Owners told | every account added or changed (the primary included) is told to the owners in the bell (user, 2026-12-29: no e-mail or WhatsApp), without the key or the account | The owners are told; notification's template |
| Payable's screen | shows the partner's primary account (slice 2) | finance, Title routes |

## Slices

| Slice | Delivers |
|---|---|
| 1 | a partner's accounts (register, change, remove, the primary), with the audit, the purge, the export, and the owners' notice |
| 2 | the primary account on a payable's screen |

## User stories

- As a financial clerk, I want to register a partner's PIX keys, bank accounts, and the other ways he accepts (boleto, cheque, cash), so that I pay him without asking each time.
- As a financial clerk, I want to mark which account is the primary, so that I pay the right one by default.
- As a financial clerk, I want to register an account held by someone else, with the holder's name and document, so that I know who receives the money.
- As an owner, I want to be told whenever someone adds or changes where a partner is paid, and to choose who may do it, so that nobody diverts a payment.
- As a financial clerk, I want to see the partner's primary account when I pay his payable (slice 2).

## Acceptance criteria

- **AC-1** Given producer João without accounts, when the clerk registers a PIX key of type CPF, then it is saved without punctuation and is his primary account ([PartnerPaymentAccount](../../../backend/crates/party/docs/payment-accounts.md#partnerpaymentaccount)).
- **AC-2** Given João's PIX account, when the clerk registers a bank account (bank `001`, branch, number, `Corrente`), then it isn't primary; when he makes it primary, then it is, and the PIX account isn't; `primary: false` answers 422 `invalid` ("Escolha outra conta como principal.").
- **AC-3** Given a PIX key that doesn't match its type (an invalid CPF or CNPJ, phone, or e-mail, or a random key that isn't a UUID), then 422 `invalid` on `pix_key` ("A chave PIX não é válida para o tipo escolhido."); a phone key is kept in E.164, an e-mail and a random key in lowercase.
- **AC-4** Given a bank account without its bank, branch, number, or kind, then 422 `invalid` on the missing field.
- **AC-5** Given accounts of the methods boleto, cheque, and cash, then each is saved with only its holder and notes; a second boleto, cheque, or cash account for the same partner answers 409 `payment_account_exists`, as a repeated PIX key or bank account does ([Errors](../../../backend/crates/party/docs/payment-accounts.md#errors)).
- **AC-6** Given an account with a holder, then both the name and the CPF/CNPJ are required ("Informe o nome e o CPF ou CNPJ do titular."), and the document is checked.
- **AC-7** Given João with two accounts, when someone removes the primary, then 422 `primary_payment_account`; removing his only account is allowed.
- **AC-8** Given a PIX account, when an update tries to change its method (or sends a bank account's fields), then 422 `invalid` on `method` ("A forma de pagamento não muda. Cadastre outra conta.") ([Routes](../../../backend/crates/party/docs/payment-accounts.md#routes)).
- **AC-9** Given a member without `partner_payment_account:read`, then he doesn't see the accounts (403); without `:create`, `:update`, or `:delete`, he can't change them ([party permissions](../../../backend/crates/party/CLAUDE.md#this-modules-permissions)).
- **AC-10** Given a member who adds João's PIX key, then each owner of the company sees "Conta de pagamento alterada: João" in the bell for 30 days, one card for each account and author, saying who added it, when, and the method, without the key, and gets no e-mail or WhatsApp (user, 2026-12-29); the same when an account is changed or made primary ("alterada"), and nothing when one is removed ([The owners are told](../../../backend/crates/party/docs/payment-accounts.md#the-owners-are-told), [notification, Templates](../../../backend/crates/notification/CLAUDE.md#templates)).
- **AC-11** Every audit record of an account marks the key, the bank code, branch, and number, the holder's name and document, and the notes as personal fields, with the partner as subject ([Personal data](../../../backend/crates/party/docs/payment-accounts.md#personal-data)).
- **AC-12** Given a partner with accounts, when the owner purges him, then his accounts are deleted in the same transaction and `PartnerPurged` anonymizes their audit records; removing the partner keeps them ([Partner usecases](../../../backend/crates/party/docs/partners.md#usecases)).
- **AC-13** The company's data export adds `companhia/contas_de_pagamento_dos_parceiros.csv`, removed accounts included, documents and phones as the screens show them ([party, Public queries](../../../backend/crates/party/docs/integration.md#public-queries)).
- **AC-14** (slice 2) Given a payable to João, when a member with `title:read` and `partner_payment_account:read` opens it, then "Como pagar" shows João's primary account; when João has no account, it shows "João ainda não tem conta para pagamento." and, for a member who also has `partner_payment_account:create`, the link "Cadastrar conta para pagamento" to João's accounts; a member without `partner_payment_account:read` sees nothing of it. A receivable never carries the partner's account: the company doesn't pay that partner ([finance, Title routes](../../../backend/crates/finance/docs/titles-and-settlements.md#routes)).

## Out of scope

- Paying through the bank (sending a PIX or a TED) or checking a key with the bank.
- Recording on a settlement which account received the money.
- The company's own accounts (they are `finance`'s accounts).

## Notes for the team

- **Shared changes:** the event `PartnerPaymentAccountChanged` in `shared_kernel` (party publishes, notification consumes), with its subscriber wired in `app`; for slice 2, the `party` query `find_primary_payment_accounts`, the method `primary_payment_accounts` on `finance`'s `PartnerDirectory`, and its adapter in `app`.
- Additive only: one new table, `party.partner_payment_accounts`; a new `Template` value in `notification`.
