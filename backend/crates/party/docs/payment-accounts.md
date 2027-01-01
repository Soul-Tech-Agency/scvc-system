# party: a partner's payment accounts

How the company pays a partner: his PIX keys, bank accounts, and the other ways he accepts (boleto, cheque, cash), with the one to use by default, the primary. Any partner can have them (producers, carriers, brokers...). They are the partner's own data, so they live here, are purged with him, and go into the company's data export. Spec: `docs/product/features/partner-payment-accounts.md` (at the repository root).

## Entities

### PartnerPaymentAccount

One way to pay one partner.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| partner_id | `Uuid` | a partner of the company, not removed |
| method | `PaymentMethod` | see the table below; doesn't change after `register` (another way to pay is another account) |
| holder | `Option<AccountHolder>` | who receives, when it isn't the partner (e.g., his spouse or his company): `name` and `document` (the kernel's `Document`), both required when there is a holder; every holder error is `invalid` on `holder`: one without both ("Informe o nome e o CPF ou CNPJ do titular."), or an invalid document, with the kernel's message ("CPF inválido."); `None` means the partner himself |
| notes | `Option<String>` | e.g., "o boleto chega por e-mail" |
| primary | `bool` | exactly one primary among the partner's accounts not removed; stored as `is_primary`; a removed account keeps the value it had (only a partner's only account can be removed while primary, so it stays `true`, in the row and in the export) |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

| Method | pt-BR | Holds |
|---|---|---|
| `Pix` | PIX | `pix_key_type` and `pix_key`, checked by type: `Document` (CPF/CNPJ), a valid kernel `Document`, kept without punctuation; `Phone` (celular), a kernel `Phone`, kept in E.164; `Email`, a kernel `Email`, kept in lowercase; `Random` (aleatória), a UUID in its 36-character form with hyphens, as the banks show it (the 32-character form without hyphens is refused), kept in lowercase. A missing type is `invalid` on `pix_key_type` ("Escolha o tipo da chave."); a missing key, `invalid` on `pix_key` ("Informe a chave PIX."); a key that doesn't match its type, `invalid` on `pix_key` ("A chave PIX não é válida para o tipo escolhido.") |
| `BankAccount` | Conta bancária (TED) | `bank_code` (e.g., `001`), `branch`, `number` (with its check digit, as typed), all required, and `account_kind`: `Checking` (corrente) or `Savings` (poupança); a missing kind is `invalid` on `account_kind` ("Escolha o tipo de conta.") |
| `Boleto` | Boleto | nothing more: each boleto comes with its charge; the notes may say how |
| `Check` | Cheque | nothing more: the holder, when set, is who the cheque is made out to |
| `Cash` | Dinheiro | nothing more: the holder, when set, is who receives it |

- Texts (the holder's name, `branch`, `number`, `bank_code`, the notes) follow the Text fields in the module's `CLAUDE.md`: trimmed, `invalid` with a control character or past 200 characters; the notes take up to 10,000 ("O texto das observações deve ter no máximo 10.000 caracteres.").
- No two accounts of a partner, not removed, have the same PIX key, the same `bank_code`, `branch`, and `number`, or, for `Boleto`, `Check`, and `Cash`, the same method (`payment_account_exists`).
- **The primary:** a partner's first account is his primary. `register` or `update` with `primary: true` makes an account the primary and unmarks the previous one in the same transaction; without `primary`, a `register` adds an account that isn't primary (unless it is the first). `primary: false` is `invalid` on `primary` ("Escolha outra conta como principal."), on `register` too. The primary isn't removed while the partner has other accounts (`primary_payment_account`); his only account can be, and then he has none.
- Removing a partner keeps his accounts; purging him deletes them (see Partner usecases in `docs/partners.md`).

### Value objects

- `PaymentMethod`: `Pix`, `BankAccount`, `Boleto`, `Check`, or `Cash`. Stored as `pix` / `bank_account` / `boleto` / `check` / `cash`.
- `PixKeyType`: `Document`, `Phone`, `Email`, or `Random`. Stored as `document` / `phone` / `email` / `random`.
- `BankAccountKind`: `Checking` or `Savings`. Stored as `checking` / `savings`.

## Personal data

Every audit record of an account (`party.partner_payment_account.register`, `.update`, `.remove`) marks as `personal_fields` `/pix_key`, `/bank_code`, `/branch`, `/number`, `/holder/name`, `/holder/document`, and `/notes`. The record's `before` and `after` are flat, unlike the HTTP response: `pix_key`, `bank_code`, `branch`, `number`, `holder: { name, document }`, and `notes` at the top, beside the account's other fields. Each record has the partner in `subject_ids`, so `PartnerPurged` anonymizes them. Each record also sets `read_permission` to `partner_payment_account:read`, so a member who reads the audit (`change_record:read`) without that permission sees those values as `"[restricted]"` (see Protected values in `crates/audit/CLAUDE.md`); the records written before this rule show as stored. A change of the primary records one change for each account it changes. The holder may be a person who isn't a partner: his data has no subject of its own and is anonymized with the partner's.

## The owners are told

Every `register`, and every `update` that changes anything (the primary included), is told to the company's owners in the bell: changing where the money goes is a fraud risk. It also publishes `PartnerPaymentAccountChanged`, which `notification` only records: since the bell shows it, nothing goes out by e-mail or WhatsApp (user, 2026-12-29).

**In the bell (user, 2026-12-29).** `GET /payment-account-changes` answers an owner every account registered or changed, by anyone: the partner, the method, whether it is new, who did it, and when, never the key, the account, or the holder. An account that only stopped being the primary because another became it isn't told, nor is a removal. It is read from the audit, through `PaymentAccountChangeDirectory`, so there is no table of its own.

How it is told (engineering choices after the security review of 2026-12-30, not rules given by the user):

- **One item for each account and author**, with his newest change, grouped before any limit: changing one account many times never pushes another change out. `added` is true when that author registered it in the period.
- **The last 30 days**, at most the 20 newest items, and `total`, how many there are. With more than 20 the bell shows the total first, with a link to the audit, where every change is.
- **The owner's own changes come too** (`by_you`), with the same sound and toast as any other, so he notices one made with his access.
- **Another change of the same account** by the same author has the sound and the toast again: the bell compares the time of the newest change and then the total, so one that reaches the audit late is told too.

**In the other companies.** The bell reads only the active company, so `GET /payment-account-changes/companies` answers a user, for each company he owns now (not removed) with something to tell, its id and its `total`: nothing else crosses companies. It takes no active company, and the assistant and the integration keys are refused. The company switcher shows it. It reads one company at a time, which is enough for the few companies one person owns.

## Usecases

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `partner_payment_account:create` | see PartnerPaymentAccount; publishes `PartnerPaymentAccountChanged` |
| get / list | owner or `partner_payment_account:read` | a partner's accounts not removed, the primary first, then by `created_at`, `id` |
| update | owner or `partner_payment_account:update` | everything but `method`; publishes `PartnerPaymentAccountChanged` when anything changes |
| remove | owner or `partner_payment_account:delete` | see The primary |
| changes | owner, signed in (no assistant, no integration key) | `ListPaymentAccountChangesUseCase`: what the bell tells the owner, see The owners are told |
| count_changes | the user himself, signed in (no assistant, no integration key) | `CountPaymentAccountChangesUseCase`: how many changes there are in each company he owns, see The owners are told |

## Routes

`GET` and `POST /partners/{id}/payment-accounts`; `GET`, `PATCH`, and `DELETE /partners/{id}/payment-accounts/{account_id}`. A partner removed, or an account of another partner, answers 404 `not_found`. Their operation ids are `party_partner_payment_account_*`. `GET /payment-account-changes` (`party_payment_account_change_list`) is the bell's, and `GET /payment-account-changes/companies` (`party_payment_account_change_count`) the company switcher's.

- `POST` takes `method`, `pix: { key_type, key }`, `bank_account: { bank_code, branch, number, kind }`, `holder: { name, document }`, `notes`, and `primary`. Only the chosen method's object is sent (`pix` for `pix`, `bank_account` for `bank_account`, neither for `boleto`, `check`, and `cash`); another method's object is `invalid` on `method` ("Envie só os dados da forma de pagamento escolhida."). `holder`, `notes`, and `primary` are optional.
- `PATCH` takes `pix`, `bank_account`, `holder` (`null` clears it), `notes` (`null` clears them), and `primary`, each only when it changes, and only the account's own method's object; `method`, or another method's object, is `invalid` on `method` ("A forma de pagamento não muda. Cadastre outra conta.").
- `key_type` is `document`, `phone`, `email`, or `random`; `kind` is `checking` or `savings`.
- An account answers `{ id, partner_id, method, pix: { key_type, key } | null, bank_account: { bank_code, branch, number, kind } | null, holder: { name, document } | null, notes | null, primary, created_at, deleted_at | null }`.

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `payment_account_exists` | 409 | Esta conta já está cadastrada para este parceiro. | `register` or `update` repeating a PIX key, a bank account, or a boleto, cheque, or cash account of the partner |
| `primary_payment_account` | 422 | Esta é a conta principal. Escolha outra conta principal antes de removê-la. | `remove` of the primary while the partner has other accounts |

## Tables

| Table | Description |
|---|---|
| `party.partner_payment_accounts` | the accounts; index on `partner_id`; `is_primary` (`primary` is a reserved word in SQL); unique `partner_id` where `is_primary` and not removed; unique `(partner_id, pix_key)`, `(partner_id, bank_code, branch, number)`, and `(partner_id, method)` for `boleto`, `check`, and `cash`, among those not removed; `pix_key_type`, `pix_key`, `bank_code`, `branch`, `number`, `account_kind`, `holder_name`, `holder_document`, `notes`, and `deleted_at` are its only nullable columns |
