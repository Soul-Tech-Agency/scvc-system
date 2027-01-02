# Login: constant-time confirmation and lock-out protection

**Status:** slice 1 merged on 2026-12-24 (PR #56), not deployed; slice 2 in progress (all questions answered by the user on 2026-11-27; ADR 0014, Amendment 1, says how it is built): all but the owner's notice (AC-9; its message kind is already accepted and read, approved by the user on 2027-01-02, and nothing sends it) is in code, with the texts of the three code screens, and the per-user caps stay until the protection is turned on; #89 (a) answered 2026-12-03; ported to main 2026-12-03 from `agent/po-rules` · **Backlog:** #89, #90 (and #125, the analysis it found) · **Modules:** `auth`, `notification` (slice 2: the owner's notice, a new template and event), `app` (the client IP, already read for the limit per IP) · **Company kinds:** above companies (login)

Rules: [auth, Constant time and Lock-out protection](../../../backend/crates/auth/docs/codes-and-security.md). User decisions of 2026-11-27 (SEC-04, R-01, and the answers A1–A3) and of 2026-12-03 (#89 (a) and (b)) in `docs/delivery/decisions.md`.

## Problem

| Who | Problem |
|---|---|
| Any user | The limits of wrong tries must hold back who is guessing, and never the owner of the account. |
| Any user | The confirmation must take the same time, as it already gives the same body, for an unknown contact, a capped user, and a wrong code. |

## User stories

- As a user, I want my login to keep working even when someone else types wrong codes for my contact, so that a stranger can't lock me out.
- As a user, I want a warning when there are repeated failed tries on my account, so that I know someone is trying.
- As a user, I want nobody to find out, by timing the login, whether my e-mail or phone has an account.

## Slices

| Slice | Delivers |
|---|---|
| 1 | constant-time `POST /auth/sessions` (SEC-04) |
| 2 | delays per account and per IP, the lock per IP or device with the device cookie, the cap of codes per IP or device, the owner's notice; the per-user caps removed |

## Acceptance criteria

### Slice 1 (SEC-04)

- **AC-1** Given a contact without an account, an unproven contact, a capped user, and a user with a wrong code, when each sends `POST /auth/sessions`, then all four get 422 `invalid_code` "Código incorreto ou vencido. Confira os números ou peça um novo código." with the same body, and their response times are indistinguishable in a test of at least 200 tries each (no case differs in median beyond the test's noise). Rule: [Constant time](../../../backend/crates/auth/docs/codes-and-security.md#security-rules).
- **AC-2** The unknown and capped cases record no try on any code and change no counter that a wrong code of an existing account wouldn't.
- **AC-2a** Given a logged-in user, when he confirms a contact change or a company purge, then "the contact doesn't match, or there is no code to check" and "wrong code (a try counted)" may keep different answers: accepted by the user 2026-12-03 (#89 (a)), since they concern only the caller's own pending code. The contact-change **request**'s uniqueness check is analysed apart (#125).

### Slice 2 (R-01). Rule: [Lock-out protection](../../../backend/crates/auth/docs/codes-and-security.md#lock-out-protection-r-01)

- **AC-3** Given an outsider sends 40 wrong codes for Ana's contact from one IP within an hour, when Ana, from another IP and browser, asks a code and confirms it, then she logs in.
- **AC-4** Given 5 wrong tries for one contact in the last hour, when a 6th, 7th, 8th, 9th, and 10th wrong confirmation arrive, then each is answered only after 2, 4, 8, 16, and 30 seconds, and every later wrong one after 30 seconds; the right code is always answered at once. A browser that already signed in to the account counts only its own wrong tries. After an hour without a wrong try, or after a login from that browser, the next wrong try has no delay.
- **AC-5** Given 10 wrong tries from one IP across several accounts in the last hour, then from the 11th the same curve applies to that IP; when the account's and the IP's delays both apply, the longer is used.
- **AC-6** Given 30 wrong tries in one hour from one IP or device, then for 1 hour its confirmations are refused without comparing the code (`invalid_code` on `POST /auth/sessions`, `too_many_attempts` on contact-change and company-purge confirmations), and other IPs and devices are unaffected.
- **AC-7** Given Ana's browser already signed in to her account (its device cookie), when its IP is locked, then that browser still confirms Ana's codes.
- **AC-8** Given an IP or device asked 20 codes in the last 24 hours (sent or not, for contacts with or without an account), then further code requests from it get the uniform `202` and send nothing; the same user, from another IP and device, still gets codes (within the limits per destination).
- **AC-9** Given Ana's account reaches its 6th wrong try in one hour, then she gets once within 24 hours, by e-mail to her proven e-mail, the subject "Tentativas de entrada na sua conta" and the body "Alguém tentou entrar na sua conta do {app_name} com códigos errados. Ninguém entrou: sem o código, não é possível acessar a conta. Se foi você, não precisa fazer nada. Nunca passe seus códigos para ninguém."; given she has no proven e-mail, the same body goes by WhatsApp to her proven phone. It never carries a code, an IP, or a place.
- **AC-10** Given a contact without an account, then the delays, answers, and times are the same as for an account (AC-1 still holds).

## Out of scope

- Longer codes, CAPTCHA, a second factor for every user.
- Changing the limits per destination (1 per minute, 5 per hour) or the 5 tries per code.

## Decisions (user, 2026-11-27 and 2026-12-03)

| Question | Decision |
|---|---|
| Q-R1 thresholds | per account 5 wrong tries/hour free, then 2/4/8/16 s, max 30 s; per IP the same from 10/hour; IP or device locked 1 h after 30/hour |
| Q-R2 device | IP + device cookie; a browser that already signed in keeps working |
| Q-R3 notice | e-mail at most once per 24 h, the proposed text |
| Q-R4 no proven e-mail | WhatsApp to the proven phone |
| Q-R5 cap of codes | 20 codes/24 h per IP or device, not per user |
| #89 (a), 2026-12-03 | the logged-in confirmations keep their different answers (AC-2a) |
| #89 (b), 2026-12-03 | a Phase 2 item analyses the contact-change request's uniqueness check (#125) |

## Note for the Architect

Done on 2026-12-30: ADR 0014, Amendment 1, says how wrong TOTP codes are counted and how slice 2 is built.

**For slice 2 (review of 2026-12-24):** a delay of 30 s equals the API request timeout of 30 s, so the routes that wait get 50 seconds, and at most 256 requests wait at the same time (Amendment 1, A2 and A3).
