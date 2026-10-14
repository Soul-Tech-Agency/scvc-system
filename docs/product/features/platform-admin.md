# Platform admin (suporte da plataforma)

**Status:** postponed to the near future; proposal not approved · **Modules:** `party`, `auth`, `audit`, `notification`, `shared_kernel`, `app` · **Company kinds:** above companies (no active company)

> **Postponed by the user:** "Por enquanto não quero pensar sobre uma página somente de recuperação de conta mas num futuro próximo, vamos fazer." Everything below stays a proposal, and its open questions stay open, until the feature is picked up. Until then, the Pending items below stay, and records without a company aren't exposed.

Pending items this resolves: [party, Pending 1 (document dispute)](../../../backend/crates/party/CLAUDE.md#pending-do-not-implement-until-defined), [auth, Pending 1 (account recovery)](../../../backend/crates/auth/CLAUDE.md#pending-do-not-implement-until-defined), [audit, Pending 1 (records without a company)](../../../backend/crates/audit/CLAUDE.md#pending-do-not-implement-until-defined).

## Problem

Nothing sits above a company: every user acts inside a company, as its owner or a member. Three of the user's decisions need the platform's own support team:

| Decision | User's words | Who has the problem |
|---|---|---|
| Document dispute | "Precisa entrar em contato com o suporte" | the real owner of a CNPJ or CPF someone else registered |
| Account recovery | "podemos devolver a conta se ele nos mandar um documento mostrando que realmente é ele" | a user who lost both their e-mail and their phone |
| Records without a company | "Somente Admin" | support, investigating sign-up and login problems |

## Proposal

Everything below changes rules in `backend/CLAUDE.md`, `backend/app/CLAUDE.md`, and `shared_kernel`, so it is only a proposal until the user approves it. After approval, the rules move to those docs and to `party`, `auth`, and `audit`.

### Who is an admin

- An admin is a user with a confirmed account, listed in `party.platform_admins` (`user_id`, `granted_at`, `reason`, `revoked_at`).
- Admins are granted and revoked only in the server's console (EasyPanel), with the binary's commands, like `requeue-failed`: `grant-admin --email <e-mail> --reason "<text>"` and `revoke-admin --email <e-mail> --reason "<text>"`. They call `party` usecases as `System`, audited. No API route grants or revokes admin, not even for admins.
- The middleware checks the list on every admin request, so a revoked admin loses access at once.
- An admin logs in like any user (a code by e-mail or WhatsApp) and keeps their normal access to their own companies. Admin powers exist only on `/admin/*` routes.

### Architecture (proposal)

| Change | Where |
|---|---|
| A new caller kind, `CallerKind::Admin(user_id)`, built by the middleware only on `/admin/*` routes, when the session's user is an active admin (`party::find_platform_admin(user_id)`, a new public query); anyone else gets 404 `not_found`, so the area isn't revealed | `shared_kernel` (`actor.rs`), `app` (middleware) |
| `Caller::require_admin()`, returning `Forbidden("admin")` for any other caller | `shared_kernel` |
| Admin usecases live in the module that owns the data, take `&Caller`, and start with `caller.require_admin()?`; every one that changes data requires a `reason` (10 to 500 characters, e.g., the support ticket's number) | `party`, `audit` |
| The `/admin` routers are mounted outside the active company: `X-Company-Id` is ignored, and there is no `COMPANY_KINDS` check | `app` |
| Admin routes share the `/auth/*` rate limit (20 requests per minute per IP) | `app` |
| `ActionPerformed` gains an optional `reason` (a payload only grows); `audit` gains `ActorKind::Admin` (`admin`) | `shared_kernel`, `audit` |

### What admins can do, in slices

**Slice 1: account recovery**

- Find a user by e-mail, phone, or document (`GET /admin/users?search=`): name, e-mail, phone, document, confirmed or not, created at, and their companies (name, document, kind, role). Nothing from inside the companies.
- Restore access (`POST /admin/users/{id}/restore-access`, with a new `email`, a new `phone`, or both, and the `reason`): `party` sets them at once, without a code (support checked an identity document), with the same uniqueness rules (`contact_in_use`); deletes the user's pending contact changes; and publishes `UserAccessRestored` (`user_id`). `auth` ends all of the user's sessions and invalidates their unused codes. The user then logs in with a code sent to the new contact, which proves they own it.
- The identity document is checked by support in its own channel (e-mail, WhatsApp) and is never uploaded to or stored in the system; only the `reason` is kept.

**Slice 2: records without a company**

- `GET /admin/request-records` and `GET /admin/change-records`: only the records with no company (sign-up, login, a user's own profile), with the filters of `audit`'s lists. Records of a company stay visible only to its members.

**Slice 3: document dispute**

The real owner proves they own the document (e.g., the cartão CNPJ and the contrato social, or a power of attorney). Support then does one of:

- **Move the company to its rightful owner** (`POST /admin/companies/{id}/transfer-ownership`, with the rightful user's e-mail or phone, who must have a confirmed account, and the `reason`): in one transaction, that user becomes the company's only `Owner` and every other member is removed. `party` publishes `CompanyOwnershipTransferred` (`company_id`), and `auth` revokes the company's integration keys, which the previous members created. The data stays.
- **Free the document** (`POST /admin/companies/{id}/release-document`, with the `reason`): `party` removes the company, as company `remove` does (publishing `CompanyRemoved`, so its keys are revoked). Uniqueness ignores removed companies, so the rightful owner can register theirs.

### What admins never do

- Read or change a company's business data: partners, products, stock, tickets, money, notes, certificates, settings, or the company's audit records.
- Act inside a company: an admin has no `Actor` from the admin area and can't "enter as the client".
- Purge a user or a company, or download a company's data export.
- Change roles inside a company, except in the ownership transfer above.
- See or create integration keys, codes, session tokens, or certificates.
- Grant admin through the API.

### Audit

- Every admin request is a `RequestHandled` with actor `Admin`, like any request; `search` is anonymized as today.
- Every admin change is an `ActionPerformed` with actor `Admin(user_id)`, its `reason`, before and after, personal fields, and the affected users in `subject_ids` (`party.user.restore_access`, `party.company.transfer_ownership`, `party.company.release_document`).
- A change to a company carries that company's `company_id`, so its owners see in their own audit what support did.
- Granting and revoking admin are `ActionPerformed`s by `System`, with the console's reason.

## User stories

- As a support agent, I want to restore a user's access after checking their identity document, so that someone who lost both their e-mail and their phone can log in again.
- As a support agent, I want to see the records without a company, so that I can find out why someone can't sign up or log in.
- As a support agent, I want to give a company to the real owner of its CNPJ, or free the CNPJ, so that a document registered by someone else can be used by its owner.
- As the system's operator, I want admins granted only in the server's console, so that no flaw in the API can create one.
- As a company owner, I want to see in my audit what support did in my company, so that I can trust the platform.

## Acceptance criteria (after approval)

- **AC-1** Given a user who isn't an admin, when they call any `/admin/*` route, then 404.
- **AC-2** Given the operator runs `grant-admin --email ana@example.com --reason "..."`, then Ana's next request to `/admin/*` works, and a change record by `System` exists. After `revoke-admin`, her next admin request gets 404.
- **AC-3** No API route creates or revokes an admin.
- **AC-4** Given an admin restores Bruno's access with a new phone and a reason, then Bruno's phone changes, all of his sessions end, and a code asked with the new phone reaches him.
- **AC-5** Given the new phone belongs to another user, then 422 `contact_in_use`, and nothing changes.
- **AC-6** Given an admin lists change records, then only records without a company appear.
- **AC-7** Given an admin transfers a company to Carla, then Carla is its only owner, the other members can't open it, and its integration keys stop working; the company's owners see `party.company.transfer_ownership` in its audit, with the reason.
- **AC-8** Given an admin frees a company's CNPJ, then the company is removed, and the rightful owner can register a company with that CNPJ.
- **AC-9** Every admin change without a `reason`, or with one shorter than 10 characters, gets 422 `invalid`.
- **AC-10** No admin route reads or changes partners, products, stock, tickets, money, notes, or a company's audit records.

## Out of scope

- A back-office for the platform's business (plans, billing, usage).
- Storing the identity documents sent to support.
- Impersonation ("entrar como o cliente").

## Open questions

1. **Approve the model.** Admins as users listed in `party`, granted only in the console, with powers only on `/admin/*`. Alternatives: a list of e-mails in an environment variable (simpler, but a redeploy per change and no history), or a separate admin app with its own login (stronger isolation, much more work). Recommendation: the model above.
2. **Stronger login for admins.** Options: (a) nothing extra; (b) admin routes accept only a session created in the last 12 hours; (c) a fresh code for every change. Recommendation: (b) now, (c) if the team grows.
3. **Restore without a code.** Written: support sets the new contact directly, and the first login proves it. Alternative: send a code to the new contact first. Recommendation: directly; the login already needs a code there.
4. **Warn the user.** Should a restore send "Seu acesso foi restaurado pelo suporte" to the new contact and also to the old one? The old one warns the real owner if support was tricked. Recommendation: both.
5. **Dispute outcomes.** Offer both (move the company, free the document), or only one? Recommendation: both; moving the company first, since it is the usual case (someone registered the cerealista's CNPJ for it).
6. **The removed company's data** after freeing a document: it stays removed and inaccessible. Should its former owner be able to purge it, with the data export? Recommendation: yes, through the normal purge, once the export exists.
7. **A user's CPF registered by someone else** (users' documents are unique too). Recommendation: the same support flow, with an admin action that removes the impostor's user after checking documents.
8. **Order.** Recommendation: slice 1 before the first real customers, since a locked-out user has no other way back; slices 2 and 3 after.
