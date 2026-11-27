# Login: constant-time confirmation and lock-out protection

**Status:** slice 1 ready; slice 2 specified, blocked by Q-R1 to Q-R5 · **Backlog:** #89, #90 · **Modules:** `auth`, `notification` (slice 2: the owner's notice), `app` (the client IP, already read for the limit per IP) · **Company kinds:** above companies (login)

Rules: [auth, Constant time and Lock-out protection](../../../backend/crates/auth/docs/codes-and-security.md), [auth, Pending 1](../../../backend/crates/auth/CLAUDE.md#pending-do-not-implement-until-defined). User decisions of 2026-11-27 (SEC-04, R-01) in `docs/delivery/decisions.md`.

## Problem

| Who | Problem |
|---|---|
| Any user | An outsider who knows his e-mail or phone can lock him out of login for 24 hours, every day, with about 25 requests (the per-user caps). |
| Any user | The confirmation answers the same body for an unknown contact, a capped user, and a wrong code, but not in the same time, so timing can tell who has an account. |

## User stories

- As a user, I want my login to keep working even when someone else types wrong codes for my contact, so that a stranger can't lock me out.
- As a user, I want an e-mail when there are repeated failed tries on my account, so that I know someone is trying.
- As a user, I want nobody to find out, by timing the login, whether my e-mail or phone has an account.

## Slices

| Slice | Delivers | Needs |
|---|---|---|
| 1 | constant-time `POST /auth/sessions` (SEC-04) | nothing open |
| 2 | progressive delay per account and per IP, lock per IP or device, the owner's notice; the per-user caps removed | Q-R1 to Q-R5; a `notification` template |

## Acceptance criteria

### Slice 1 (SEC-04)

- **AC-1** Given a contact without an account, an unproven contact, a capped user, and a user with a wrong code, when each sends `POST /auth/sessions`, then all four get 422 `invalid_code` "Código incorreto ou vencido. Confira os números ou peça um novo código." with the same body, and the distributions of their response times are indistinguishable in a test of at least 200 tries each (no case differs in median by more than the test's noise). Rule: [Constant time](../../../backend/crates/auth/docs/codes-and-security.md#security-rules).
- **AC-2** The unknown and capped cases record no try on any code and change no counter that a wrong code of an existing account wouldn't (the rules of Security rules are otherwise unchanged).

### Slice 2 (R-01): after Q-R1 to Q-R5

- **AC-3** Given an outsider sends any number of wrong codes for Ana's contact from one IP, when Ana asks a code from another IP and device and confirms it, then she logs in (no lock per account). Rule: [Lock-out protection](../../../backend/crates/auth/docs/codes-and-security.md#lock-out-protection-r-01).
- **AC-4** Given repeated wrong tries for one account, then each further confirmation for it waits longer, by the curve of Q-R1; and the same per IP across accounts.
- **AC-5** Given an IP or device passes the lock threshold of Q-R1, then its confirmations are refused for the lock's duration, with `invalid_code` on `POST /auth/sessions` and `too_many_attempts` on the logged-in confirmations, while other IPs and devices are unaffected.
- **AC-6** Given repeated failed tries on Ana's account (the trigger of Q-R3), then Ana gets one notice (text of Q-R3), at most once in the period of Q-R3; the notice never carries a code, the IP, or the place.
- **AC-7** Given a contact without an account, then the delays, answers, and times are the same as for an account (AC-1 still holds).

## Out of scope

- Longer codes, CAPTCHA, a second factor for every user.
- Changing the limits per destination (1 per minute, 5 per hour) or the 5 tries per code.

## Open questions (PO proposals, not decided)

- **Q-R1 Thresholds, curve, lock.** Proposal: per account, no delay for the first 5 wrong tries in 1 hour, then the next confirmation waits 2, 4, 8, 16, 30 seconds (cap 30 s), reset 1 hour after the last wrong try or by a login; per IP, the same curve after 10 wrong tries in 1 hour across accounts; lock of an IP or device after 30 wrong tries in 1 hour, for 1 hour.
- **Q-R2 What identifies a device.** (a) the IP alone: simplest; a farm or office behind one IP, or a mobile carrier's shared IP (CGNAT), locks everyone there. (b) the IP plus a random device cookie: the lock follows the cookie when present; a browser that already logged in to the account keeps working for it even if its IP is locked. Recommendation: (b).
- **Q-R3 The owner's notice.** Proposal: sent when the account reaches the delay (5 wrong tries in 1 hour), at most once every 24 hours. Subject "Tentativas de entrada na sua conta"; body "Alguém tentou entrar na sua conta do {app_name} com códigos errados. Ninguém entrou: sem o código, não é possível acessar a conta. Se foi você, não precisa fazer nada. Nunca passe seus códigos para ninguém."
- **Q-R4 Users without a proven e-mail** (accounts without e-mail, #46). (a) the same notice by WhatsApp to the proven phone; (b) no notice. Recommendation: (a).
- **Q-R5 The cap of 20 codes per user.** It also locks the account (no code is sent for 24 hours). (a) remove it, keeping the limits per destination; (b) replace it with a cap per IP or device (proposal: 20 codes in 24 hours). Recommendation: (b), with the destination limits unchanged.
