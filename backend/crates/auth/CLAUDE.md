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
| `docs/codes-and-security.md` | `LoginCode`, the security rules (code generation, expiry, limits per destination and per user, the caps of codes and wrong tries, what a capped user sees, secrets in logs, the cookie, the cleanup job), `invalid_code` and `too_many_attempts`, the code tables | anything that creates, sends, or confirms a code, or touches tokens, secrets, or the cookie |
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

## Pending (do not implement until defined)

1. **Account recovery:** decided: a user who lost access to both their e-mail and their phone contacts the platform's support, which gives the account back after checking an identity document that proves it is them. How (a platform admin, above companies) is proposed in `docs/product/features/platform-admin.md` (at the repository root), not approved yet. A user without e-mail has only his phone, so losing it is enough.
2. **Account enumeration (SEC-04):** part of the open question about sign-up enumeration: whether to equalize the timing of login confirmations for unknown, capped and wrong-code cases. Today `POST /auth/sessions` gives the same answer in all three, but not in the same time.
3. **Lock-out by an outsider (R-01):** the caps of 20 codes and 20 wrong tries per user let an anonymous outsider who knows a contact lock that user out for 24 hours, every day (see Security rules in `docs/codes-and-security.md`). Count wrong tries per network with a higher per-user ceiling, notify the user when a cap is reached, or use longer codes?
