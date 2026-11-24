# Decisions

Append-only log of the user's decisions. Reversals are new entries; past entries are never rewritten.

## 2026-11-20: Environment validation agent runs on this project only

- **Decision:** the delegation test recruited its agent with `agent scvc-system 2 auto`, not `agent all-win 2 auto`.
- **Context:** the Maestro of the SCVC group never starts agents on the other group's project.
- **Rejected:** running on `all-win` as first written; skipping the test.

## 2026-11-20: `agent <project> <account> auto` names agents automatically

- **Decision:** the `agent` script now turns `auto` into `w1`, `w2`, ..., and new worktrees open already trusted. Recruit with `auto`.
- **Context:** before the fix, `auto` was taken as a literal name, so every `auto` agent would share one worktree and branch.

## 2026-11-20: Maestri agents write code, subagents only read

- **Decision:** both are used. Every task that writes code goes to an agent recruited in Maestri, in its own worktree (`agent scvc-system <account> auto`), told to follow its role definition in `.claude/agents/<role>.md`. Subagents from `.claude/agents/` are used only for short, read-only tasks inside a session (quick review, research, spec check); a subagent never writes code.
- **Context:** the project's `CLAUDE.md` delegates to `.claude/agents/` subagents; the Maestro role recruits agents in separate worktrees.
- **Rejected:** only subagents; only Maestri agents.
- **Canonical document:** this entry, until the project's `CLAUDE.md` is updated.

## 2026-11-20: Test agent removed; delivery record created

- **Decision:** remove the test agent (`agent rm scvc-system auto`, `git branch -D agent/auto`) and create `docs/delivery/` (`board.md`, `decisions.md`, `log/`).
- **Context:** the test worktree and branch were already gone when the Maestro went to remove them.

## 2026-11-20: Slice #0 plan approved, with S0 split in two

- **Decision:** the slice #0 plan is approved. S0 splits into S0a (workspace `Cargo.toml` with pinned dependencies, skeletons of `party`, `auth`, and `app`, and the kernel's core types that S1 and S2 use), integrated quickly into `integration/slice-0`, and S0b (the rest of the kernel: the `http` and `postgres` features, outbox and inbox), in parallel with wave 2. S1 and S2 depend only on S0a; S3 depends on S0b.
- **Context:** S0 as one piece would hold up wave 2.
- **Also:** the Code Reviewer moves to account 2, because account 1 is loaded. The Database Architect and QA [Security] are recruited only when there is code to review.

## 2026-11-20: Devs and QA commit on their own branch

- **Decision:** every dev and QA agent commits only on its own branch `agent/<name>`; DevOps does the merges. This overrides the "never commits" line of the developer roles.
- **Rejected:** only DevOps commits.

## 2026-11-20: Slice integration goes through a local integration branch

- **Decision:** DevOps integrates into the local branch `integration/slice-0` and runs the checks there; the verdicts go to the user. A local merge into `main` happens only with the user's ok, and a push only when the user asks.

## 2026-11-20: Adding a member stays out of slice #0

- **Decision:** member `register` (adding a member by an existing account) is not part of #0. It is #1, done by the same developer as `party`.
- **Canonical document:** [backlog](../product/backlog.md), #1.

## 2026-11-20: Postgres version — open

- **Decision:** the local containers use the production version. The user's answer came as an unfilled placeholder, so the version is still open.

## 2026-11-20: Slice #0 business rules from the contract questions

- **Removed companies list:** `GET /companies?removed=true` stays out of #0; it belongs to #22.
- **Sign-up with a contact or document already taken:** the error says which field is taken (`email_in_use`, `phone_in_use`, `document_in_use`). Accepted trade-off: account existence becomes discoverable through sign-up. Required mitigation: `POST /users` is rate-limited per IP, like `/auth/*`.
- **Members list:** with `member:read`, each member shows name and e-mail only; the phone shows only to callers who can manage members (which permission that is: open).
- **User-facing word:** "empresa", not "companhia", in the error texts. Final texts: `last_owner` "A empresa precisa ter pelo menos um dono."; `sole_owner` "Você é o único dono da empresa {nome}. Defina outro dono antes de excluir sua conta." (lists every such company); `document_in_use` for company and partner "Já existe uma empresa com este CPF ou CNPJ." / "Já existe um parceiro com este CPF ou CNPJ."; `name_in_use` "Já existe uma chave com este nome.". The sign-up texts (`email_in_use`, `phone_in_use`, `document_in_use`) are open: as given they mention a password, and the system has none.
- **Sole owner:** the block on removing or purging one's account also applies when the company is removed and not yet purged.
- **Postgres:** a production database exists. Local containers use production's major version, which the user will confirm with `SELECT version()`; 17 only if this project uses a new, separate database (open).
- **Architect's technical decisions approved:** runtime `FromRow` queries with `#[sqlx::test]`; a cookie that doesn't authenticate gets 401 and is cleared; Bearer wins over the cookie; the 3 session routes; the `todo!()` public surface first; the error codes; 403 for granting a permission one doesn't hold.
- **Canonical documents:** [contract](../architecture/slice-0-contract.md) (Software Architect); `backend/crates/party/CLAUDE.md` and `backend/crates/auth/CLAUDE.md` (product-owner).

## 2026-11-20: "empresa" in every user-facing text

- **Decision:** every text the user reads (screens, messages, e-mails, PDFs, export file and folder names) says "empresa", never "companhia". Code, API, and database keep `company`; nothing is renamed there.
- **Canonical documents:** every module `CLAUDE.md` and spec with pt-BR texts (product-owner).

## 2026-11-20: Member phone visibility

- **Decision:** a member's phone is visible to the company owner, to members holding the new permission `member_contact:read`, and to the member themself; hidden for everyone else in member `get` and `list`.
- **Context:** no permission meant "can manage members". The user's "give it to owner/admin by default" maps to: the owner has it as every permission; there is no admin role, so a `Restricted` member gets it only when granted.
- **Canonical document:** `backend/crates/party/CLAUDE.md`.

## 2026-11-20: Postgres placement and TLS

- **Decision:** the new backend uses the same Postgres server as production, in the same database unless it is a separate service (e.g. the scale app); same major version as production; `sslmode=verify-full` whenever the connection leaves the host.
- **Open:** the production major version (`SELECT version()`, to be sent by the user).

## 2026-11-20: Security findings default and dependency audit policy

- **Decision:** a low-risk finding with a small fix is fixed now; otherwise it is logged as an accepted risk with a date to fix.
- **Decision:** dependency audit in CI on every PR and weekly: backend `cargo audit` and `cargo deny` (advisories, licenses, banned and duplicate crates); frontend the package manager's audit (`pnpm audit`). High/critical fails the build; medium/low warns and opens an issue. Every ignored advisory has a written reason and a review date in the config.

## 2026-11-20: Sign-up duplicate texts — open

- **Context:** the user's answer describes password recovery by link; the system has no passwords (login by code), and the answer's principle ("never reveal whether the e-mail has an account") contradicts the earlier decision that sign-up says which field is taken. Asked the user to resolve.

## 2026-11-20: Sign-up duplicate texts (option a)

- **Decision:** sign-up keeps saying which field is taken, with the per-IP limit; the earlier "recover password" answer is withdrawn. Texts: `email_in_use` "Este e-mail já está cadastrado. Entre com o código que enviaremos para ele."; `phone_in_use` "Este telefone já está cadastrado. Entre com o código que enviaremos para ele por WhatsApp."; `document_in_use` (user register) "Este CPF/CNPJ já está cadastrado. Se a conta é sua, entre com o e-mail ou telefone dela. Se não reconhece este cadastro, fale com o administrador da empresa." The response never shows which e-mail or phone belongs to that document.
- **Context:** the user's reason is that the login screen already reveals whether an e-mail has an account. Per `auth`'s spec it does not (`POST /auth/codes` always answers 202 with the same body); the Maestro told the user. Sign-up is now the only place that reveals it.
- **Rejected:** a generic sign-up answer that never reveals an account.

## 2026-11-20: Production schema check and local dependency audit

- **Decision:** before the first deploy, the Database Architect checks read-only that schemas `party`, `auth`, and `outbox` don't exist in the production database, and reports before anything runs.
- **Decision:** install `cargo-audit` and `cargo-deny` for the `dev` user only (`cargo install --locked`, no sudo) and run the dependency gate locally for slice #0 until CI may run.
- **Open:** the production Postgres version (the answer came as an unfilled placeholder again).

## 2026-11-20: Sign-up document text and Postgres version

- **Decision:** `document_in_use` on user register ends with "fale com o suporte" (there is no admin role, and document disputes go to the platform's support), and names the document by its kind: "Este CPF já está cadastrado. Se a conta é sua, entre com o e-mail ou telefone dela. Se não reconhece este cadastro, fale com o suporte." or the same with "CNPJ".
- **Decision:** production runs PostgreSQL 16.15; local containers use `postgres:16.15`.
- **Rejected:** "administrador da empresa"; the literal "CPF/CNPJ".

## 2026-11-20: Accepted risk — chrono and chrono-tz unmaintained

- **Decision:** ignore RUSTSEC-2026-0543 (chrono 0.4.45) and RUSTSEC-2026-0555 (chrono-tz 0.10.4), both "unmaintained" with no vulnerability, in `backend/deny.toml`, with a written reason and review date 2027-02-20. The Software Architect evaluates moving to jiff as a separate task after slice #0.
- **Accepted by:** the user.
- **Rejected:** warn on every unmaintained crate (`unmaintained = "none"`); switch to jiff now.

## 2026-11-21: Permissions outside the catalog are kept (Maestro, pending user confirmation)

- **Decision:** saving a member's permissions never deletes `party.member_permissions` rows whose permission is not in the current catalog; load ignores them for authorization. Taken by the Maestro while the user was asleep, because the project rule forbids losing production data and the alternative would delete rows; to be confirmed by the user.
- **Rejected:** letting the next save delete those rows (data loss, needs explicit user approval).
- **Canonical document:** `backend/crates/party/CLAUDE.md` (Backend Dev B adds the line).

## 2026-11-21: webpki-roots license — open

- **Context:** the sqlx TLS feature (contract decision for `verify-full`) brings `webpki-roots`, licensed CDLA-Permissive-2.0, which `cargo deny` rejected. DevOps allowed it for that crate only, in a separate revertible commit on `agent/w10`. Waiting for the user to accept or reject.

## 2026-11-21: chrono-tz left the dependency tree

- **Context:** after the S3 changes `chrono-tz` is no longer in `Cargo.lock`, so `backend/deny.toml` ignores only RUSTSEC-2026-0543 (chrono). The 2026-11-20 acceptance for chrono stands; nothing to accept for chrono-tz.

## 2026-11-21: Accepted risks from the slice #0 security review (under the 2026-11-20 policy)

- **Decision:** logged as accepted risks with a date to fix, following the user's policy for findings without a small fix; fix date: before the first production deploy.
  - Response time of `POST /auth/codes` can reveal whether a contact has an account (low); fix: emit the code off the request path or equalize timing. Also raised to the user as a question.
  - Documented 429 on auth endpoints is not produced yet (low); fix: per-IP and global limits in the app middleware, required in the app review.
  - The 500 log writes the database error message (low); fix: log only the error kind; revisit when logs are shipped off the server.
- **Accepted by:** the user's policy; individual confirmation asked in the morning summary.

## 2026-11-21: Accepted risk — outbox events without a subscriber (under the 2026-11-20 policy)

- **Decision:** `RequestHandled` and `ActionPerformed` accumulate in `outbox.events` with no retention until the audit module subscribes; review by 2027-01-31 or when the audit module exists. Low-level follow-ups recorded: DB pool size set explicitly when notification (#3) lands; outbox CHECKs on attempts and failed_at; auth cleanup indexes; `sessions.ip` NOT NULL.

## 2026-11-21: AuthConfig::new returns Result (Maestro, technical)

- **Decision:** keep `auth::AuthConfig::new` returning `Result` with an English operator-facing config error; the app maps it to a startup configuration error. Contract updated by the Software Architect.
- **Rejected:** reverting to `-> Self` with the 32-byte rule only in the app.

## 2026-11-21: AuthConfig::new error type (correction)

- **Decision:** `AuthConfig::new` returns `Result<Self, DomainError>`; the English `AuthConfigError` from the earlier entry was reverted because `backend/CLAUDE.md` allows only shared_kernel error types. This replaces the error-type part of the earlier 2026-11-21 entry.

## 2026-11-21: Wave 1 plan (Maestro, delivery)

- **Decision:** after slice #0, build backlog #3 notification, #4 audit and #5 inventory in parallel on top of the unmerged slice #0 (`agent/w10` 7ef72a1a), per [wave-1-contract.md](../architecture/wave-1-contract.md). #1 and #2 wait because the security question on unverified contacts (P1) affects them. `notification` consumes `MemberAdded` in wave 1; `party` publishes it in #1. Inventory uses provisional error texts and the recommended average-cost unit until the user answers (display only, cheap to change).

## 2026-11-21: chrono-tz back in use

- **Context:** `notification` and `inventory` show dates in Brasília time with `chrono-tz`, so it is back in `Cargo.lock` and `backend/deny.toml` ignores RUSTSEC-2026-0555 again under the user's 2026-11-20 acceptance (review 2027-02-20). This supersedes the earlier 2026-11-21 note that it had left the tree. `quoted_printable` (0BSD, via lettre) has a per-crate license exception pending the user, like `webpki-roots`.

## 2026-11-21: Accepted risk — code delivered after the user's purge (under the 2026-11-20 policy)

- **Decision:** a `LoginCodeRequested` processed after the same user's `UserPurged` can still create a delivery holding the destination, kept with no retention; window of about 10 minutes. Fix with the deliveries retention decision (user question). Review at that decision.

## 2026-11-21: Inventory technical limits (Maestro, technical)

- **Decision:** quantity and cost above 10^15 are rejected as invalid to prevent bigint overflow (a technical ceiling far above any real value, not a business limit); repositories that check rules under lock return an outcome inside `Result<_, RepositoryError>` so `backend/CLAUDE.md` holds unchanged.

## 2026-11-21: Accepted risk — UserRegistered data in failed outbox events (under the 2026-11-20 policy)

- **Decision:** `UserRegistered` carries e-mail and phone and is not sensitive; if its subscriber fails 10 times the event stays failed in the outbox with that data. Review together with the deliveries retention decision. `chrono-tz` stays declared in `inventory` for the Brasília-time rule of scale tickets (#6).

## 2026-11-21: Tax reform calculator (#26) — first decisions

- **Decision:** (1) IBS and CBS are computed by the Receita Federal's official calculator; the accountant's tax rule keeps only the classification (CST and `cClassTrib`), the values come from the calculator (option a). (2) The server may run the calculator as a separate Java service. (3) Timing: together with #11/#12 going to production, right after wave 2. (4) Scope of the first slice: only the NF-e of a grain sale. (5) Simples Nacional applies: there are client companies in the Simples, and the user's own grain merchant is in the Simples Nacional, so the Simples Nacional calculator is in scope too.
- **Context:** user asked to use the calculator the Receita published (github.com/ReceitaFederal, MIT). Inputs: PO draft `docs/product/features/tax-reform-calculator.md` (agent/w6 1a2086b5) and Architect study `docs/architecture/tax-calculator-feasibility.md` (agent/w1 5cecb393).
- **Rejected:** (b) calculator suggests and the accountant approves each rule; (c) accountant's fixed values with the calculator only checking; porting the rules to Rust (Architect recommendation, implied by 1 and 2); starting before Jan 2027 ahead of wave 2; operations other than the sale NF-e in the first slice.
- **Canonical docs:** `backend/crates/fiscal/CLAUDE.md` (IBS and CBS calculation), `docs/product/features/tax-rules.md`, `docs/product/features/tax-reform-calculator.md` (agent/w6 4ec70f8d); study `docs/architecture/tax-calculator-feasibility.md` (agent/w1 1ce6a631).

## 2026-11-21: Merge slice #0 and wave 1 into main (user)

- **Decision:** the user authorized merging `agent/w10` (slice #0 at 7ef72a1a plus wave 1, head 72b46697) into `main`, with no push yet.
- **Context:** the `cargo deny` gate passes with per-crate license exceptions for `webpki-roots` (CDLA-Permissive-2.0) and `quoted_printable` (0BSD) still pending the user (question 1); that question stays open and blocks the push.
- **Rejected:** pushing to GitHub now.

## 2026-11-21: Merge executed by the Maestro (user)

- **Decision:** the user authorized the Maestro to run the fast-forward merge of `agent/w10` into `main` itself (no push), because DevOps #2's session refused an authorization relayed by another agent.

## 2026-11-21: Home dashboard (user)

- **Decision:** the home screen shows a dashboard with stock, finance and today's scale tickets, each part shown according to the logged-in member's permissions. Sent to the Product Owner to specify.

## 2026-11-21: Customizable dashboard and branches (user)

- **Decision:** the home dashboard is customizable: a grid where the user picks the information shown, adds cards and several kinds of charts, and computes values with formulas over the shown data (e.g. total sacks of corn x 2.5). The user also asked for an entity to have several CNPJs (branches) so that, when paying for grain or fixing the sack price, they choose which CNPJ issues the invoice and makes the payment. Both sent to the Product Owner to specify; whether "entity" means the user's company, the partner, or both is the first question.

## 2026-11-21: Branches belong to the partner (user)

- **Decision:** in the branches feature, the "entity" with several CNPJs is the partner/producer: when paying for grain or fixing the sack price, the user chooses which of the partner's CNPJs receives the payment and appears on the invoice.
- **Rejected:** (a) the user's own company having branches that issue notes and pay; (c) both.

## 2026-11-21: Wave 2 into main (user)

- **Decision:** merge the wave 2 trial integration (agent/w10 2b7aafcf: #6 weighing, #9 finance) into main locally. No push (question 0 still open).

## 2026-11-22: Push, licenses, frontend API gaps, screens, dashboard, partner CNPJs (user)

- **Push:** push main to GitHub, provided the tests pass and no secret is in the history. Frontend API gaps (agent/w3 9770e433) merged into main before the push.
- **Licenses:** CDLA-Permissive-2.0 for `webpki-roots` only and 0BSD for `quoted_printable` only are accepted (closes board question 1).
- **`compras.csv`:** the purchase `rejection_code` stays out of the export until the U4 texts are written.
- **U1:** `?ids=` returns removed partners, products and harvests with `deleted_at`, so history shows "(excluído)". Rejected: products/harvests only; none.
- **U2:** the audit API resolves the actor's current name when reading (`actor_name`), no new stored personal data. Rejected: store the name per record; no change.
- **U3:** no freight trip date for now; the list keeps filtering by `created_at`.
- **U4:** texts approved as proposed, except "any other" becomes "A compra foi cancelada por uma regra do estoque. Confira o saldo do produtor." The user asks to confirm that cancellation for lack of grain applies only to purchases: a withdrawal above the balance stays allowed with a warning (a producer's negative balance is normal).
- **Q25 (design):** cost on a manual non-grain entry is required, 0 allowed.
- **Q31 (design):** the owner may purge a ticket not in stock with typed confirmation; the purge must write an audit record (who, when, the ticket's data).
- **Home dashboard #27:** questions 1–20 answered with the recommended options.
- **Partner CNPJs #28:** questions 2 and 4–16 answered with the recommended options. Q3: several CNPJs of the same root and the same CPF with different state registrations are allowed, but not CPFs of different people in one partner. Rejected: any CNPJ or CPF mixed.
- **Fixation:** yes, a purchase contract "a fixar" with partial fixations, for producers. Changes the decided rules of #10; sent to the Product Owner to specify.

## 2026-11-22: Security and infrastructure, board questions 3–10 (user)

- **3:** the response time of `POST /auth/codes` may reveal an account; accepted (sign-up already reveals it). Rejected: equalize.
- **4:** partner search by part of the name stays without an index; install `pg_trgm` in production only when it gets slow.
- **5:** integration key name: at most 100 characters.
- **6:** store `email_verified_at` / `phone_verified_at`; member registration accepts only verified contacts. Rejected: confirm both contacts at sign-up.
- **7:** `POST /me/purge` requires a confirmation code, like the company purge.
- **8:** the audit of a request to an unknown route stores a fixed marker instead of the raw path.
- **9:** 405 text "Requisição inválida.", code `method_not_allowed`, final.
- **10:** permissions left out of the catalog are kept, never deleted.
- Question 2 (who issued the production Postgres TLS certificate) is informational and stays open.

## 2026-11-22: LGPD, audit and inventory, board questions 11–25 (user, recommended options)

- **11:** inventory rule error texts in wave-1-contract.md section 9 approved.
- **12:** average cost in cents per kg, L or unit, half up, display only (as built).
- **13:** slice #0 and wave 1 go to production together, in one deploy.
- **14:** notification deliveries are kept 90 days.
- **15:** audit of a purged user: true anonymization, each late record gets a new UUID with no link. Rejected: one replacement id (pseudonymization).
- **17:** audit readers who are not owners see personal fields (contact, document, IP, browser) masked; actor names stay visible (U2).
- **18:** purging a user also clears IP and browser of their anonymous sign-up/login requests linked by request_id.
- **19:** audit lists default to the last 90 days when no date range is given. Rejected: count capped at "10.000+".
- **20:** audit anonymization rule approved as implemented (purged id replaced in entity_id and exact-id strings in before/after; modules list every user/partner id in subject_ids; ids in free text and request params left as they are).
- **21:** stock balances hide zero balances and removed products/harvests by default.
- **22:** product names unique ignoring case and accents.
- **23:** a transfer between companies is visible in the destination company's audit too.
- **24:** the Evolution API URL may use http only for internal network hosts; https otherwise. The actual production URL is still to be given.
- **25:** purging a partner is blocked while they own stock (nonzero balance).

## 2026-11-22: Weighing and finance, board questions 26–42 (user, recommended options)

- **26:** tickets flagged `third_party` before #8 are skipped by #6 (never in stock). Rejected: 422 until #8.
- **27:** the 30 weighing/finance error texts in wave-2-contract.md section 10 approved.
- **28:** an input purchase inventory can't register gets a rejection event; finance cancels the purchase and its payable title, or marks it Reverted if already settled.
- **29:** ticket rejection texts approved: "A quantidade do ticket é inválida." and "O cliente do ticket não está cadastrado nesta empresa."
- **30:** a scale ticket has at most one active freight (unique partial index).
- **31:** purchase registration priced by the lousa goes inside the finance settings lock. Rejected: accept the race.
- **32:** registering a lousa may answer 409 when a producer sale of the same product arrives at the same moment; accepted, the user repeats it.
- **33:** `GET /finance/settings` requires a finance permission.
- **34:** descriptions of manual transactions (register, remove, account transfer) are personal data, anonymized like a title's description.
- **35:** the settlement transaction keeps copying the title's description, treated as personal data.
- **36:** member and integration-key registration refuse permissions of modules that don't apply to the company kind.
- **37:** once set, a sale's buyer can't go back to null; a producer sale from a Transfer always has its buyer.
- **38:** only the Exit producer sale can be canceled; the Transfer one can't.
- **39:** a purchase or sale that rounds to R$ 0,00 is Priced with no title (confirmed).
- **40:** `drying_cleaning_fee_per_sack` can't go back to null once defined; 0 is used instead.
- **41:** reversing a settlement in a removed account is refused with a clear rule ("Restaure a conta antes de estornar esta baixa."). Rejected: allow it.
- **42:** updating a freight whose title has settlements answers `title_has_settlements`; a freight whose ticket was reversed answers not found (intended).

## 2026-11-22: Remaining decisions, blocks I and I-2 (user, recommended options)

- **Producer negative balance:** keep the current rule: a producer can't withdraw more than they own; the outbound ticket is Rejected with `insufficient_stock` and the producer buys the difference. This supersedes the user's earlier remark (U4) that a withdrawal above the balance stays allowed. Rejected: allow a negative balance with a warning.
- **Ticket purge audit (Q31):** driver names and plates not linked to a partner are written already anonymized in the purge's audit record.
- **#28 Q17:** the same CPF/CNPJ can't be in two partners. **Q18:** text "Todos os CPF/CNPJ do parceiro precisam ser do mesmo CPF ou da mesma raiz de CNPJ." approved.
- **`compras.csv`:** includes the purchase `rejection_code`.
- **PO docs:** agent/w6 merged into main (docs only).
- **Verified contacts:** existing users' contacts start unverified until a code is confirmed. Text "Nenhuma conta confirmada com este e-mail ou telefone. Peça para a pessoa se cadastrar ou entrar uma vez com ele." approved.
- **Own account purge:** waits 24 hours, cancelable, like the company purge; `DELETE /me` needs no code; the code message texts go to the designer and come back for approval.
- **Texts:** "O nome pode ter até 100 caracteres.", "O parceiro ainda tem saldo em estoque." approved.
- **Audit list:** with only one date, the other stays open.
- **Product names:** existing duplicates stay; only new names are checked; punctuation is ignored too ("Diesel S-10" = "Diesel S10").
- **Inter-company transfers:** only new ones appear in the destination's audit.
- **Already anonymized records of a purged user:** each gets its own UUID.
- **Item 41:** text becomes "Esta baixa é de uma conta excluída e não pode ser estornada." (no account restore). **Item 33:** owner or any finance permission. **Item 36:** stored permissions of another company kind are kept and ignored; resending them is accepted. **Item 37:** the Transfer producer sale's buyer is fixed. **Item 34:** names typed in manual descriptions are not anonymized on partner purge (masked for non-owners, gone on company purge); accepted.
- **Texts approved:** "Esta permissão não se aplica a este tipo de empresa.", "Informe o comprador.", "Esta venda veio de uma transferência para o produtor e não pode ser cancelada. Estorne a transferência no estoque.", "Informe a taxa. Use 0 para não cobrar."; the input purchase rejection uses only the cancellation text.
- **Inventory (Dev A):** filter name `include_hidden` ok; invalid ids text "Requisição inválida."; missing cost "Informe o custo total. Use 0 se não houver."; cost is required on an adjustment increase too.
- Still open: the production Evolution API URL; board question 2 (Postgres TLS certificate).

## 2026-11-22: Product name comparison ignores spaces (user)

- Product names are compared ignoring case, accents, punctuation and spaces, so "Diesel S-10" = "Diesel S10" (and "Milho Verde" = "MilhoVerde"). No data rewrite: the stored `normalized_name` keeps punctuation replaced by space; the comparison drops the spaces. Context: Dev A found the written rule (punctuation becomes a space) does not match the S-10 example. Rejected: remove punctuation without a space (needs a migration rewriting existing `normalized_name`).

## 2026-11-22: Purchase to be fixed #29, block J (user, recommended options)

- **F1:** grain becomes the company's on delivery: each delivery is an unpriced purchase and the grain enters the company's stock; fixations price deliveries oldest first, as on the sale side. Rejected: ownership only at each fixation (current); a per-contract choice.
- **F2:** fixation price = the lousa of the moment + the contract's premium, not typed. Rejected: negotiated typed price; editable default.
- **F3:** one payable title per fixation, installments typed in the fixation.
- **F4:** fixing more than delivered is refused.
- **F5:** the contract has a fixation deadline; once past, an employee fixes the rest at the day's lousa, and the system lists overdue contracts. Rejected: no deadline; automatic fixation; grain back to the producer's balance.
- **F6:** a fixation can be undone while its title has no settlement.
- **F7:** a contract can be canceled only if no delivered grain is unfixed.
- **F8:** the company may sell unfixed grain (it owns it); the producer gets unfixed grain back only by reversing the purchase.
- **F9:** the producer's invoice model is defined with the accountant and doesn't block finance.
- **F10:** payment terms as in sales, counted from each fixation.
- **F11:** existing to-be-fixed contracts keep the current rule.
- **F12:** each fixation picks the producer's CPF/CNPJ; default the contract's, else the main one.
- **F13:** contract price used in margin = average of fixations.
- **F14:** only deliveries of the contract's harvest count.
- **F15:** screen texts come from the designer after F1–F5.

## 2026-11-22: Review questions on partner purge (user, recommended options)

- **Reversal of a movement of a purged partner:** refused with `owner_not_found`, like a new movement for an owner that no longer exists. Rejected: accept it as history (the balance would return to a purged partner, which item 25 prevents). Raised by the Code Reviewer.
- **Partner purge stock check window:** accepted and documented: the stock check (inventory) and the purge (party) run in separate transactions, so a movement landing in between (milliseconds) is not caught; the purge is a manual owner-only action. Rejected: a cross-module lock. Raised by QA [Security] (low) and QA Backend.

## 2026-11-22: Tax calculator #26, block K (user, recommended options)

- **T2:** from 2027, the accountant types each company's IBS (state and municipality) and CBS rates in the system until the calculator carries them.
- **T3:** presumed credit on rural producer purchases / checking IBS/CBS of received notes is deferred to its own backlog item.
- **T4:** never call the Receita's online calculator as a fallback.
- **T5:** a `Mei` company's notes are refused with a message until a MEI client appears.
- **T6:** the fiscal profile gets the option "Simples paying IBS/CBS in the regular regime", set by the owner with the accountant.
- **T7:** the month's Simples rate line is typed by the owner or the accountant with the fiscal permission; without it the note is refused (no first-bracket fallback).
- **T8:** stays a question for the accountant (whether Simples NF-e carries IBS/CBS in 2026).
- **T9:** texts approved: `simples_rates_missing` "Faltam as alíquotas do Simples Nacional deste mês. Peça-as ao seu contador."; `tax_calculator_unavailable` "O cálculo dos tributos está indisponível. Tente de novo em instantes."; `tax_calculation_refused` carries the calculator's message for the item.
- Still open: T1 (do companies charge storage with an NFS-e?), T8 (accountant), the production Evolution API URL, the Postgres TLS certificate.

## 2026-11-22: Block L (user, recommended options)

- **Manual reversal of a movement of a purged partner:** refused with the same partner 404 a new manual movement for a missing owner already returns (no new text). Rejected: a new `owner_not_found` rule text.
- **`owner_not_found` on the weighing screen** (ticket reversal refused): "O parceiro deste movimento não está mais cadastrado."
- **#29 G1:** reversing a delivery that has fixations makes the purchase Reverted and the user redoes the fixation. Rejected: keep fixations; deduct from titles from the last installment.
- **#29 G2:** a pending delivery with a fixed part can't be changed; undo the fixation first.
- **#29 G3:** the fixation deadline is required, never before the delivery start, editable.
- **#29 G4:** fixing after the deadline uses the day's lousa + the contract's premium.
- **#29 interpretations confirmed:** F7 is the contract close rule; the contract's fixation rule is chosen at registration and never changes; the average price is weighted by quantity, on the sale side too.
- **#26:** new fiscal permissions for typing rates (until then only the owner types them); texts "A emissão de notas para MEI ainda não está disponível no sistema." and "Faltam as alíquotas de IBS e CBS desta data. Peça-as ao seu contador." approved; a tax rule without IBS/CBS classification is refused before calling the calculator; rates from 2027 are stored by the date they take effect.
- **For the accountant** (with T1 and T8): a single rate table per company only works if the place of operation is the seller's; does SimplesExcess use the Simples calculator; where does `cAtivSN` go.
- **Scope (Maestro):** #28 Q17/Q18 apply when #28 is built; the verified-contact rule of member registration applies when that route is built.

## 2026-11-22: Audit questions from Dev C (user, recommended options)

- **Re-anonymization of already grouped records (explicit approval of a rewrite of existing data):** approved; `UngroupPurgedUsersUseCase` runs once, automatically, at the release's start-up; idempotent, batched, deletes nothing.
- **Actor name in the destination company's audit of a transfer:** looked up among the members of the origin company (the record's company). Rejected: null for the destination reader.
- **Sign-up/login IP and browser of users purged before the item 18 rule:** cleared too, where the records can be linked.
- **Anonymous sign-up request recorded after the user's purge:** accepted as is (not linkable).
- **Partner reversal (Maestro reading of block L, user confirmed):** refused only for a purged partner; a removed (soft-deleted) partner's movements can be reversed.
- **Retention job (Maestro):** keeps one ActionPerformed per run, even with 0 deleted, as the doc states.

## 2026-11-22 — Own account purge code message texts (item 7)

- **Decision:** the user approved the designer's `UserPurgeCode` texts as written in `frontend/docs/design/screens/party/account-purge.md` (U-1 e-mail subject and body, U-2 WhatsApp). This resolves notification Pending 3; the own-account purge flow (code + 24 hours) is unblocked.
- **Options rejected:** rewriting the texts.
- **Canonical documents:** `backend/crates/notification/CLAUDE.md` (Product Owner removes Pending 3 and records the template), `account-purge.md` (provisional mark removed).

## 2026-11-22 — Audit anonymization follow-ups from the wave 3 reviews

- **anonymized_at:** stored truncated to the month; the API exposes only whether a record is anonymized (no timestamp). Existing exact values are truncated to the month by the already approved start-up ungroup (rewrite of existing data approved; nothing deleted). Options rejected: drop the timestamp entirely; keep it as is (re-linkable, i.e. pseudonymization).
- **Partners purged before this release:** ungrouped too, like users (one new id per record, same start-up job, updates only). Option rejected: users only.
- **Ungroup failure at start-up:** log the error and keep serving; the next start-up retries (idempotent). Option rejected: stop the start-up.
- **Technical (Maestro, from QA [Security]):** anonymization replacement ids are random UUIDv4, not time-ordered UUIDv7.
- **Canonical document:** `backend/crates/audit/CLAUDE.md` (and `backend/app/CLAUDE.md` Jobs), written by Dev C in the same change because Dev C holds that file in this wave; the PO checks it afterwards.

## 2026-11-22 — Own account purge: user removed while the purge is scheduled (item 7)

- **Decision:** if the user removes their account (`DELETE /me`) while their purge is scheduled, the purge still runs at its time and deletes them: the code confirmation already expressed the will to delete everything. Option rejected: cancel the purge and keep the user soft-removed.
- **Technical (Maestro, from Dev D):** a request still awaiting its code is replaced by deletion (not marked Canceled), with no audit record of its own; confirm answers 200 `{ data: { purge_request_id, confirmed_at } }`; cancel answers 200 with the canceled request, 404 `not_found` when nothing to cancel; `purge_at` = 24 h after the code confirmation time in auth. Audit `anonymized_at` month is the 1st at 00:00 UTC.
- **Canonical document:** `backend/crates/party/CLAUDE.md` (Purging one's own account), written by Dev D in the same change.

## 2026-11-22 — Notice of one's own purge (party Pending 2, from QA [Security] L1)

- **Decision:** when a user's own purge is scheduled, a message "your account will be deleted on {date}, cancel here" goes to every contact on file (e-mail and WhatsApp), including the previous contact when it changed recently. Texts come from the designer for user approval; then the PO writes the rule and removes party Pending 2. Options rejected: notice only on contact change; block purge for some hours after a contact change; accept the risk.
- **Scope:** a follow-up slice after wave 3 integration; wave 3 ships with item 7 as built (no notice yet).

## 2026-11-22 — Negative stock: grain owners may go negative, item stock may not (reverses the earlier "producer negative balance" entry)

- **Decision (user correction):** the owner of a grain stock balance may go negative; stock of items (fuel, parts, inputs, etc.) may never go negative.
- **Reverses:** the 2026-11-22 entry "Producer negative balance: keep the current rule..." (outbound ticket Rejected with `insufficient_stock`, producer buys the difference).
- **Canonical documents:** `backend/crates/inventory/CLAUDE.md` (balance rule), `weighing/CLAUDE.md`, `finance/CLAUDE.md`; the Product Owner writes them after the open questions are answered.

## 2026-11-23 — Negative grain balance #32: N1–N14 (user, all recommended options)

- **N1:** grain = the existing product category `Grain`; seeds stay items (never negative). Rejected: Grain + Seed; a new per-product flag.
- **N2:** any owner's grain balance may go negative, the company's own included. Rejected: partners only.
- **N3:** every grain movement except a purchase may go negative; manual movements ask for confirmation on screen. Rejected: outbound tickets only; tickets and manual exits only.
- **N4:** an outbound ticket no harvest covers takes the whole quantity from the most recent harvest started on or before its date (or no harvest); one line. Rejected: split across harvests; always no harvest.
- **N5:** a purchase may not exceed the producer's balance (as today).
- **N6:** reversals that would go negative are allowed.
- **N7:** "producer buys the difference" is no longer required; the Sale transfer to a producer stays as an optional tool. Rejected: automatic sale; removing the flow.
- **N8:** drying/cleaning fee on the whole withdrawn quantity, as today. Open sub-question: is the fee charged when grain enters or when it leaves (current behavior kept).
- **N9:** no block, warnings only (screen confirmation, ticket note, "Saldos negativos" filter). Rejected for now: per-producer limit, notification, company-total check.
- **N10:** dashboard #27 shows net sums plus a "Produtores devendo" figure.
- **N11:** tickets already Rejected with `insufficient_stock` stay; the user reposts them.
- **N12:** purging a partner with a negative balance is blocked: "O parceiro ainda tem saldo em estoque, positivo ou negativo."
- **N13:** only the balance constraint is widened; no row changed or deleted (no narrowing approval needed).
- **N14:** added to the accountant's questions (with T1, T8): does the excess of a withdrawal over the deposit need a note?
- **Canonical documents:** [spec #32](../product/features/negative-grain-balance.md); inventory, weighing, finance CLAUDE.md and finance `docs/stock-and-pricing.md`, written by the Product Owner.

## 2026-11-23 — #32 screen texts and Q-N1–Q-N3 (user, all recommended)

- **Texts:** the designer's provisional #32 texts are approved as written (movement confirmation, ticket note, form warnings for item and grain, inbound ticket revert line, reversal line, balances tooltip/empty state/help, dashboard help and labels).
- **Q-N1:** a user without `stock_balance:read` always gets a confirmation on grain exits and losses, with the generic text "Este movimento pode deixar o saldo negativo. Deseja continuar?". Rejected: no confirmation; requiring `stock_balance:read`.
- **Q-N2:** the suggested harvest for a grain exit stays the most recent started by the date (N4). Rejected: prefer a harvest that covers the quantity.
- **Q-N3:** the ticket's negative-balance note stays hidden without `stock_balance:read`. Rejected: generic note with a new API field.
- **Publication:** user authorized pushing main with #32.
- **Canonical documents:** frontend/docs/design (designer removes the provisional marks).

## 2026-11-23 — Rules review (report "Regras do SCVC", 22/11/2026): 18 items PENDENTE

Source: the user's rules review compared with market systems. All items below are PENDENTE — decisão do Luan; options, recommendations and built-code impact are in [decisoes-para-o-luan.md](../product/decisoes-para-o-luan.md). Accountant questions: [perguntas-para-o-contador.md](../product/perguntas-para-o-contador.md). Docs only; nothing built changes until decided.

### B1.1 Weighing discounts and the producer's balance (PENDENTE)
Today the balance gets net weight; discounts are only recorded. Options: (a) final weight to stock; (b) net + a "quebra" movement; (c) keep. Recommended: (a), inbound only, from a cutoff date; posted tickets never change. Impact: weighing `TicketStockRequested.quantity_grams` (register, request, repost). Canonical: weighing Pending 1; backlog #33.

### B1.2 Drying/cleaning fee on receipt (PENDENTE; reopening proposal of #32 N8, 2026-11-23)
N8 kept the fee on the whole withdrawn quantity, with the timing sub-question open. Options: (a) charge at receipt, tiered by moisture, in kg or R$; (b) keep at withdrawal and also charge on purchases; (c) keep. Recommended: (a) in kg, transition by harvest. Impact: finance movement apply, withdrawals, settings; moisture must reach finance; new inventory TransferPurpose. Canonical: finance Pending 2; backlog #34.

### B1.3 Quebra técnica on third-party grain (PENDENTE)
Not modeled. Options: (a) monthly rate per product; (b) later, not blocked. Recommended: (b), with storage fee #24. Impact: none. Canonical: inventory Pending 2; backlog #35.

### B2.4 Lousa of a past-dated purchase or fixation (PENDENTE)
Today-dated operations already use the lousa of the moment; past-dated ones use the end-of-day entry. Options: (a) keep; (b) store the deal time (default now) and use the lousa then in effect; (c) no default for past dates. Recommended: (b). Impact: finance purchase register/update, new nullable column. Canonical: finance Pending 3; backlog #36.

### B2.5 Negative premium (PENDENTE)
Premium ≥ 0 today. Options: (a) keep; (b) negative on lousa purchases and contracts a fixar, with a permission, final price > 0; (c) for everyone. Recommended: (b). Impact: purchase entity, widening a CHECK (no rows changed), permission catalog. Canonical: finance Pending 4; backlog #37.

### B2.6 Typed fixation price (PENDENTE; reopening proposal of #29 F2 and G4, 2026-11-22)
F2 decided lousa of the moment + premium, typed price rejected; G4 the same after the deadline. Options: (a) keep; (b) typed price as an exception with permission and required reason. Recommended: (b) only if the business negotiates off the lousa. Impact: none built; #29 screen specs. Canonical: finance Pending 5; backlog #38.

### B2.7 One lousa per product (PENDENTE; already "Lousa per harvest: not now" in the #10 spec)
Options: (a) confirm; (b) lousa per harvest now. Recommended: (a). Canonical: finance Pending 6; backlog #39.

### B2.8 Average cost of own grain (PENDENTE)
Grain has no cost today. Options: (a) derived in finance per product and harvest; (b) stored in the inventory ledger; (c) later with #21. Recommended: (a), as part of #21. Impact: none for (a). Canonical: finance Pending 7; backlog #40.

### B3.9 Outbound harvest order (PENDENTE; reopening proposal of #32 N4 and Q-N2, 2026-11-23)
N4/Q-N2 decided the most recent harvest started by the date and rejected "prefer a harvest that covers". Options: (a) keep; (b) oldest with enough first. Recommended: (b) if that is how the business works. Impact: inventory `pick_outbound_harvest`, `choose_harvest`, #32 design texts. Canonical: inventory Pending 3; backlog #41.

### B3.10 Alert for rejected tickets (PENDENTE)
Since #32 grain outbound tickets are no longer rejected for balance; reframed as an alert for Rejected tickets of any code. Options: (a) include Rejected in the 24-hour alert; (b) keep. Recommended: (a). Impact: weighing alert, event payload, hourly job, new text. Canonical: weighing Pending 2; backlog #42.

### B3.11 Outbound ticket without a Producer (PENDENTE)
Waits in AwaitingLinks forever. Options: (a) confirm with the scale automation; (b) own stock, flagged; (b') the same only when it has a Customer. Recommended: (b'). Impact: weighing register/request/repost, new column. Canonical: weighing Pending 3; backlog #43.

### B3.12 Warning for grain sem safra (PENDENTE)
Options: (a) mark on the ticket and a dashboard figure; (b) keep. Recommended: (a). Canonical: inventory Pending 4; backlog #44.

### B3.13 Partner purge also checks open titles and contracts (PENDENTE; adds to question 25 and N12)
Options: (a) also block on open installments and contracts; (b) keep. Recommended: (a). Impact: party partner purge + a finance query. Canonical: party Pending 3; backlog #45.

### B3.14 Scale as a module per company (PENDENTE; changes the basis of question 36)
Options: (a) module per company; (b) keep; (c) changeable kind. Recommended: (a); needs the Software Architect. Impact: app company-kind gate, weighing, party memberships, auth integration keys, #27 scale card. Canonical: weighing Pending 4, party Pending 4; backlog #46.

### B4.15 Company data export on demand (PENDENTE)
Options: (a) on demand by an owner, same .zip, 30 days; (b) keep. Recommended: (a). Impact: none built. Canonical: data_export Pending 1; backlog #47.

### B4.16 Every owner downloads the .zip (PENDENTE; reopening proposal of the #14 spec "Other owners: only a notice", AC-16)
Options: (a) keep; (b) every owner at the export's start, 30 days. Recommended: (b). Impact: none built. Canonical: data_export Pending 2; backlog #48.

### B4.17 Audit retention (PENDENTE; removal of records needs explicit approval)
Kept forever today. Options: (a) changes 5 years, requests 1 year; (b) forever; (c) other periods (requests ≥ 6 months, Marco Civil, to confirm with a lawyer). Recommended: (a), dropping whole monthly partitions. Canonical: audit Pending 2; backlog #49.

### B4.18 "Margem bruta" label (PENDENTE)
Options: (a) "Margem bruta" with help, net margin later under #21; (b) "Margem". Recommended: (a). Canonical: finance Pending 8; backlog #50.

### Also recorded
- Accountant questions C1–C7: #31 (C1), #51 (C2, includes #19), #52 (C3), #30 (C4), #53 (C5, may reopen #26 T7), #54 (C6); C7 is a section of the accountant document.
- D (before the first real customer): #1, #2, #23 first stage (reopens the timing of the 2026-11-22 postponement of #23), #14/#22, terms acceptance (design Q7); PO's own addition: B1.1/B1.2 before go-live. PENDENTE approval.
- The task's premise "the producer balance never goes negative" (A1) is superseded by #32; the board row was cleared citing #32.

## 2026-11-23 — Design U-A (Q48) and U-B (Q49) (user, recommended options)

- **U-A / Q48, default account in "Dar baixa":** (b) the browser remembers the last account used on that computer; no API change; lost when browser data is cleared; an accepted exception to design-system rule 5.2. Rejected: (a) no default; (c) per-user default stored by the API.
- **U-B / Q49, purge of titles and accounts on screens:** (b) accounts only (owner, account without transactions, `POST /accounts/{id}/purge`); titles keep "Excluir". Rejected: (a) both; (c) neither.
- Canonical: `frontend/docs/design/design-system.md` section 12, `settlements.md`, `accounts.md` (Product Designer updates).

## 2026-11-23 — Account purge texts (user approved as proposed)

The pt-BR texts of "Apagar definitivamente" in `frontend/docs/design/screens/finance/accounts.md` (action, dialog title and body, typed confirmation, toast, extra line on `account_has_transactions`) are approved as written by the Product Designer. Canonical: `accounts.md` (designer marks them final).

## 2026-11-23 — #27 B1: CompanyPurged event added ahead of its publisher (Maestro, technical)

The `dashboard` module needs `CompanyPurged` (contract 6.6), but the event is only in the catalog doc; party's company purge is not built. Decision: (a) add `CompanyPurged { company_id }` to `shared_kernel` and the `dashboard` subscriber now (additive); party publishes it when the company purge is built. Rejected: (b) deletion usecase without subscriber. Canonical: `backend/crates/dashboard/CLAUDE.md`, kernel event catalog.

## 2026-11-23 — #27 B1: layout limits vs the 64 KiB body limit (Maestro, technical)

QA found that the per-card limits of contract 6.3 allow a layout (40 cards x 20 metrics with product_id, about 80 KB) larger than the 64 KiB body limit, which answers 400. Decision: (a) accept; the editor never gets near 800 metric references, and the QA test pins the behavior. Rejected: (b) raise the body limit to 128 KiB; (c) cap total metrics per layout. Revisit if the editor allows such layouts.

## 2026-11-23 — #27 B2: purge of an already removed membership publishes no MemberRemoved (Maestro, applying AC-35)

QA found that purging an old, already removed membership published `MemberRemoved` again; with the same user re-admitted (a new membership row), the dashboard subscriber would delete the current layout. Decision: member `purge` publishes `MemberRemoved` only when the purged membership is still active; the earlier `remove` already published it in its own transaction. Rejected: keep publishing (deletes the current membership's layout, against AC-35); add a membership id to the event (frozen payload change). Canonical: party `CLAUDE.md`, kernel event catalog, dashboard-contract 6.7.

## 2026-11-23 — #27 texts approved; push authorized (user)

Approved as written: "Escolha um produto." (`GET /stock-balances/totals` without `product_id`); "Painel inválido: {onde}." with the `{onde}` wording of `dashboard/CLAUDE.md`; the default-edit Alert ("Você está editando o padrão da empresa. Todos os membros da empresa podem ver este painel e os títulos dos cards, mesmo sem acesso aos valores. Quem ainda não personalizou o painel passa a ver estas mudanças."); the title hint ("Não use nomes de pessoas: o título fica guardado no histórico."). Other provisional texts of `dashboard.md` section 11 are not covered. The user authorized pushing main (#27 backend slices A and B). Canonical: `dashboard/CLAUDE.md`, inventory `CLAUDE.md`, `frontend/docs/design/screens/home/dashboard.md` (owners mark them final).

## 2026-11-23 — #55 live cameras: request v3, AI detection deferred (user)

The user replaced the camera request (v3): slice 4 (AI detection) is removed from this project; only groundwork goes into slices 1–3. Decisions the user marked as taken, not to reopen: SCVC Sistemas will be sold to other companies, so no Ultralytics/YOLO (AGPL-3.0) and no AGPL/GPL/SSPL code or model weights without the user's explicit approval (future candidates Apache-2.0 models via ONNX Runtime, `supervision`); future rule kinds: off-hours intrusion, vehicle count, person in danger zone first; phone use and dwell time behind a flag, off until the company lawyer's written opinion; never face recognition, person identification, links to employee records, per-employee scores; the detection worker runs on the separate media VPS, never on the main host (a separate media VPS is therefore the direction for A7); snapshots with people are personal data with the recordings' retention and deletion; every event carries `model_version`. Groundwork in slices 1–3: media VPS sizing, `internal_service` reader principal disabled by default, playback by timestamp, module boundaries, media-artifact kinds in cleanup, copyleft license gate in CI, ADR section "Future: detection". Spec questions C1–C14 are closed by this (no slice 4). A1–A13, B1–B15 still open. Canonical: `docs/product/features/live-cameras.md`.

## 2026-11-23 — #55 live cameras: answers A1–A14, B1–B15 (user)

All as the PO recommended (see `docs/product/features/live-cameras.md`), except:
- **A7:** separate media VPS (Docker Compose + its own Caddy); the API stays on EasyPanel untouched. Server: Cloud VPS 4 (4 vCPU, 8 GB RAM, 100 GB SSD, 200 Mbit/s, unlimited traffic fair use), São Paulo if available, Ubuntu 24.04 LTS; extra storage later from the provider. Disk is the binding constraint (7 days: ~75 GB per camera at 1 Mbit/s, ~38 GB at 0.5 Mbit/s); target 0.5–1 Mbit/s per camera (extra stream, H.264). The system estimates disk use (sum of cameras × bitrate × retention) and warns the admin when a new camera or a retention change would exceed ~80% of the media disk. Full quality stays on the camera's micro SD. CPU/RAM suffice for MediaMTX and the future detection worker (2–4 cameras). Private link API ↔ media server: Tailscale, never the open internet. Video goes to the browser from the media VPS, not through the API: the API issues a short-lived signed viewer token, the browser connects directly to the media VPS (Caddy HTTPS + WebRTC UDP), MediaMTX validates every read/playback against the API's auth endpoint over the private link. Hard constraint: the publish secret is never visible to the browser in any URL, path or response; how depends on the A9 field test; the Architect resolves it in the ADR. Recordings stay on the media VPS disk.
- **A10:** short-lived signed tokens/URLs for HLS playlists and segments, so segment fetches bypass per-request audit; the viewing-session start is audited through the API. No route is exempted from audit.
- **B6:** besides signage and the microphone off, employees receive a written notice about the cameras. "No consent screen" stands pending the company lawyer's confirmation.
- **A14:** GitHub Actions on PRs to main, configured by the Architect. Fail on AGPL, GPL, SSPL. Weak copyleft (LGPL, MPL) report-only; each new one needs the user's approval.

Slice 1 starts with the ADR. The user authorized pushing the spec (main) so CI can run.

## 2026-11-24 — #55 ADR Q1–Q8 and license gate G1–G3 (user)

Accepted as recommended: Q1 (AC-6 reworded: no browser-visible response, URL or log carries a publish credential; `cam/<id>` holds no secret), Q2 (15 min live session, renewed by the player), Q3 (`app` writes the viewer-token request record before answering), Q4 (internal route stays `Anonymous`), Q8 (Tailscale as a sidecar container next to the API on EasyPanel); G1 (b) for now: direct push to main, gate as an alert after the push; changing the gate files (`.github/`, `backend/deny.toml`) needs the user's approval and a QA [Security] review; (a) PRs with GitHub Pro/Team and a required check when there are paying customers; G2 (a) frontend allow-list like `deny.toml`, anything outside fails until the user approves it; G3 (a) 0BSD allowed in the frontend.
Changed by the user:
- **Q5:** approved explicitly: a daily job deletes stream events older than 90 days, keeping each camera's latest.
- **Q6:** do not refuse cameras with audio. The media server discards audio on ingest (never recorded nor relayed), and the microphone is turned off at installation. Rejected: refuse the publish; record audio.
- **Q7:** 512 kbps in H.265, and motion-based recording if the camera allows it. If the image is not good enough to identify, revisit the retention days or the disk size, never the bitrate. (Conflicts with the ADR's H.264-only live path; the Architect assesses.)
Canonical: `docs/architecture/media-architecture-adr.md` (Architect updates), `docs/product/features/live-cameras.md`.

## 2026-11-24 — #56 service contracts: answers S1–S19 (user)

Accepted as recommended: S2, S3, S4, S8, S10–S19. Changed by the user:
- **S1:** no price in code, seed or migration; the price is a field of the service line, filled by the user when registering the contract. Both per sack and per tonne are required. Tests use example values.
- **S6:** the PO/dev may prepare the list of Porto Cereais tickets and withdrawals; it runs only after the user has registered the Porto contract with its price and says "pode aplicar".
- **S7:** no automatic zero fee. A service contract option "isenta taxa de retirada" (off by default); the user turns it on for Porto Cereais.
- **S9:** contract number, signed flag and signed-copy attachment in v1, with the same sequence and fields as purchase and sale contracts. (Those fields don't exist in this repository today; follow-up question to the user.)
- **S5:** not answered (template left blank); asked again.
Canonical: `docs/product/features/service-contracts.md`, finance and weighing `CLAUDE.md` (PO writes).

## 2026-11-24 — #55 Q7, Q9, Q-S1, publish secret form; #56 S5, S9.1 (user)

- **#55 Q7:** field test first; if the camera pushes H.265 and the browsers decode it, (A) H.265 with (C) H.264 as a per-camera fallback; otherwise (C) H.264 at 512 kbps. Motion: record continuously and delete segments without motion from slice 2 (option ii). Rejected: (B).
- **#55 Q9:** (a) accept `bluenviron/mediamtx:1.21.4-ffmpeg` (GPL FFmpeg as a separate program on our server), on two conditions: confirm the build has no `--enable-nonfree`; the ADR states the decision must be revisited if the system is ever installed on a customer's server instead of hosted by us.
- **#55 Q-S1:** (a) approved explicitly: erase the IP of each camera's retained latest stream event after 90 days, keeping the event.
- **#55 publish secret:** the protections applied stay (hidepid=2, single-purpose media VPS); the query form is the default whenever the camera accepts it.
- **#56 S5:** (a) no client pays in grain; v1 in money only; the statement design must allow adding payment in grain later.
- **#56 S9.1:** the user states production already has the contract number ("016/2026", per-company sequence via `finance_contract_next_number`), `signed`, and the signed copy (`finance_contract_attachment_remove`); the service contract uses those same fields and sequence; no new fields, no renumbering. The Maestro must confirm where they are on main first. Finding (Maestro, same day): they are not on main; they are on `origin/build/first-round`, a separate lineage (see the board).

## 2026-11-24 — Canonical lineage (user)

(A) The production lineage `origin/build/first-round` is canonical; our `main` is frozen as reference. Port only the #55 spec and ADR, the #56 spec, and decisions.md, after PO and Architect review against that lineage's docs and ADRs (to 0032); #56 uses the existing contract number, `signed`, and signed copy. None of the ~640 commits is ported without the user's request. First: check whether any migration of our main ran in production, and EasyPanel's deploy branch and auto-deploy; if a migration ran, stop and tell the user before any fix. `origin/main` is not touched now. After both checks: branch `archive/main-2026-11-20` and tag `archive-main-2026-11-20` on our current main, pushed to origin; then show the exact commands to point `main` at `build/first-round`, run only on "pode aplicar". Then `main` becomes GitHub's default branch with force-push protection, and agents start new work only from it.
