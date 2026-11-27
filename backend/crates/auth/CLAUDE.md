# Module: auth

Login without passwords, confirmation of new accounts, of new contacts, and of company purges, sessions, integration keys, and the AI assistant's OAuth authorization server (connections and tokens). It also authenticates every request for `app`.

**Not this module's responsibility:**
- User data (name, e-mail, phone, document): `party` module
- Sending e-mails and WhatsApp messages: `notification` module
- Memberships, roles, and permissions inside a company: `party` module

This file is the module's index: the rules every task here needs are below, and the rest live in the topic files in `docs/`, one subject each.

## Topics

| File | What it covers | Read it when |
|---|---|---|
| `docs/codes-and-security.md` | `LoginCode`, the security rules (code generation, expiry, limits per destination and per user, the caps of codes and wrong tries, what a capped user sees, constant time, secrets in logs, the cookie, the cleanup job), the lock-out protection (R-01), `invalid_code` and `too_many_attempts`, the code tables | anything that creates, sends, or confirms a code, or touches tokens, secrets, or the cookie |
| `docs/login-and-sessions.md` | How login works, sign-up, `Session`, the login code `register` and sign-up code usecases, the session usecases and routes (`/auth/codes`, `/auth/sessions`), the sessions table | login, logout, sign-up confirmation, or listing and ending sessions |
| `docs/confirmations.md` | The contact change and company purge confirmations: their flows, usecases, and routes (`/auth/contact-changes`, `/auth/company-purge-confirmations`) | confirming a new e-mail or phone, or a company purge |
| `docs/integration-keys.md` | `IntegrationKey`, the rules for a key's permissions, this module's permissions, the key usecases, routes, error, and table | creating, listing, changing, or revoking integration keys |
| `docs/assistant.md` | The AI assistant's OAuth 2.1 authorization server: the flow, clients (CIMD) and the redirect allow-list, the scope catalog, `AssistantAuthorization`, `AssistantConnection`, `AssistantToken`, the usecases, routes (`/oauth/*`, `/auth/assistant/*`, `/assistant-connections`), errors, settings, and tables | anything about connecting, consenting, tokens, introspection, or revoking the assistant |
| `docs/assistant-confirmations.md` | The assistant's preview and confirmation token: `AssistantConfirmation`, items and their hashes, `POST /assistant/confirmations`, the check on each write (`claim_confirmed_item`, `finish_confirmed_item`), its refusals, and tables | anything about the assistant's writes, previews, or confirmation tokens |
| `docs/integration.md` | The `UserDirectory` port, the public queries `app` and `audit` use (`authenticate_session`, `authenticate_key`, `find_integration_keys`), the events published and consumed, the inbox | changing request authentication, or what other modules send to or receive from `auth` |

## Glossary

Business terms (as users say them, in Portuguese) and their names in code.

| Business term (pt-BR) | Code name |
|---|---|
| Código de acesso | `LoginCode` |
| Confirmar cadastro | `LoginCodePurpose::SignUp` |
| Entrar | `LoginCodePurpose::Login` |
| Confirmar novo e-mail ou telefone | `LoginCodePurpose::ContactChange` |
| Confirmar o pedido para apagar a companhia | `LoginCodePurpose::CompanyPurge` |
| Sessão | `Session` |
| Sair | end the current session |
| Sair de todos os dispositivos | end all sessions |
| Chave de integração | `IntegrationKey` |
| Revogar chave | `remove` an integration key |
| Conectar o assistente | `AssistantAuthorization`, then `AssistantConnection` |
| Assistentes conectados | `AssistantConnection` list |
| Somente consultar | `AssistantScope::Read` (`read`) |
| Revogar o assistente | `remove` an assistant connection |

## Routes

- The `/auth/*` routes take only the `Caller`, so they ignore `X-Company-Id`.

## Account recovery

A user who lost access to both their e-mail and their phone contacts the platform's support, which gives the account back after checking an identity document that proves it is them. A user without e-mail has only his phone, so losing it is enough. Who does it: the platform admin, approved by the user on 2026-11-27 (a minimal role held only by the platform owner, every action audited, no general data access); the flow (`restore-access`, `UserAccessRestored`) is slice 3 of `docs/product/features/platform-admin.md` (at the repository root), whose later questions are asked when that slice is picked up.

## Pending (do not implement until defined)

1. **Values of the lock-out protection (R-01):** the rules are decided (see Lock-out protection in `docs/codes-and-security.md`); open, with the PO's proposals in `docs/product/features/login-lockout-protection.md` (at the repository root): the thresholds and the delay curve per account and per IP, how long the IP or device lock lasts, what identifies a device (the IP alone, or the IP and a device cookie), what replaces the cap of 20 codes per user, when the owner's notice is sent and its pt-BR text, and how a user without a proven e-mail is told. Until decided, the per-user caps stay as built. Constant time (SEC-04) is decided and can be built now.
