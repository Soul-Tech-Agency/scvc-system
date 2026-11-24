# Delivery board

Current state only. Finished slices leave this board once they appear in a [delivery log](log/) entry. Decisions are in [decisions.md](decisions.md).

Status: specified · in progress · implemented · QA verified · reviewed · integrated · deployed · business accepted.

## HOLD 2026-11-24: two lineages (user decision needed)

Production runs from `origin/build/first-round` (last push 2026-11-19, ed520ad6; ~2,458 commits after 8d97ebdd, frontend, ADRs to 0032, backlog past #82, contract number/signed/attachments, MCP assistant). Our `main` restarted on 2026-11-20 from 8d97ebdd (2026-10-14) and holds ~640 commits that are not in production (slice #0, waves 1-3, #27, #32, #55 spec/ADR, #56 spec). No new design or code starts until the user decides which lineage is canonical. #55 Architect's last delta: agent/w81 55d3531b (not yet re-reviewed). Maestri bridge down at 01:45.

| Slice | Owner | Status | Revision | Blockers | Next step |
|---|---|---|---|---|---|
| #0 S0 kernel + S3 app (carries S1, S2, QA tests, contract) | Backend Dev A (w9, account 2) | QA verified, reviewed (QA Backend, Code Reviewer, QA [Security] approved; delta 06cb802f approved) | agent/w9 06cb802f | — | in agent/w10 |
| #0 S0 kernel fixes | QA Backend, Code Reviewer, QA [Security] | QA verified, reviewed | in agent/w9 | — | — |
| #0 S1 party | Backend Dev B (w3, account 3) | QA verified, reviewed (Code Reviewer, QA [Security], Database Architect approved) | agent/w3 bdfde71b | P1, P4 are user questions, not blocking #0 | integration |
| #0 S2 auth | Backend Dev C (w11, account 1) | QA verified, reviewed (QA [Security], Code Reviewer approved; custom error type reverted per backend/CLAUDE.md) | agent/w11 fe3a8e34 | — | in agent/w9 |
| #0 S4 integration + dependency gate | DevOps (w10, account 2) | QA verified, reviewed; trial integration green (fmt, clippy, 601 tests, 122 DB tests, cargo deny, cargo audit) | agent/w10 7ef72a1a | webpki-roots/quoted_printable licenses (q. 1) block the push only | merged into main by the Maestro (no push) |
| Wave 1 (#3 notification, #4 audit, #5 inventory) | DevOps (w10) integrates | QA verified, reviewed; trial integration green; see [log](log/2026-11-21-wave-1-notification-audit-inventory.md) | agent/w10 72b46697 (on top of slice #0) | user questions 11–25 | merged into main by the Maestro (no push) |
| #0 C contract | Software Architect (w1, account 3) | implemented (AuthConfig::new Result<Self, DomainError>, IP limit, 405) | agent/w1 | — | in agent/w9; follow-up after #0: evaluate jiff |
| Tax calculator (Receita Federal CBS/IBS/IS), backlog #26 | Product Owner (w6) + Software Architect (w1) | specified, direction decided (decisions.md 2026-11-21); rules in fiscal CLAUDE.md, tax-rules.md, #26 spec; study with both calculators and gateway draft | agent/w6 4ec70f8d, agent/w1 1ce6a631 | fiscal pending 1, 4–7 (accountant: CST/cClassTrib per case, Simples inputs, 2027 rates, place of operation, failure handling); T1–T9 | after wave 2, with #11/#12: ux-ui-designer, then backend |

| Home dashboard #27, partner CNPJs #28, purchase to be fixed #29 | Product Owner | #27 decided (AC-19 updated by #32); #28 decided (Q17–Q18 on 2026-11-22); #29 decided (F1–F15, G1–G4); negative balance settled by #32 (grain may go negative, items never) | main | — | designer (#27 slice A); Architect (dashboard module, my-permissions read) |
| Negative grain balance #32 | Maestro | backend integrated and pushed (main 635b7643), [log](log/2026-11-23-negative-grain-balance.md); design specs final (texts approved, Q-N1–Q-N3 decided) | main | N8 fee timing; AC-12 with #27; Q-N4 with full dashboard | frontend-dev when the frontend starts |
| Rules review 2026-11-23 (B1–B4, C1–C7, D) | Product Owner | specified as PENDENTE; docs on main; [decisoes-para-o-luan.md](../product/decisoes-para-o-luan.md), [perguntas-para-o-contador.md](../product/perguntas-para-o-contador.md); backlog #33–#54 | main | Luan: B1–B4 (B1 first, B2 before #10), D; accountant: C1–C7 | PO writes the rules once decided |
| Dashboard #27 frontend | — | backend integrated (slices A and B, main be9368b2, [log A](log/2026-11-23-dashboard-27-backend-slice-a.md), [log B](log/2026-11-23-dashboard-27-backend-slice-b.md)); design specified | main | texts approved 2026-11-23 (owners mark them final); frontend not started | frontend-dev when the frontend starts; DevOps: remove w75-w79, w76 (unused) after push |
| Live cameras #55 (slices 1-3; AI detection future) | Software Architect SCVC (w81, account 2, Opus) | ADR Q1-Q6, Q8, G1-G3 written (dcc7266c); Code Reviewer changes requested, QA [Security] approved with reservations; Architect fixing (delta) | agent/w81 | user: Q7 (codec), Q9 (FFmpeg GPL image), Q-S1 (IP of retained event); A9 field test | after fixes: re-review; user approves the ADR; then Database Architect + backend |
| Service contracts #56 (cleaning, drying) | Product Owner SCVC (w80) | specified, decided S1-S19 (rules in finance/weighing CLAUDE.md, main) | main | user: S5 (payment in grain), S9.1 (contract number for all contracts, where the signed copy lives) | user answers; then Software Architect (ADR: aggregate, app company-kind gate, weighing query), Database Architect, ux-ui-designer |
| Design Q48/Q49 decided (U-A b, U-B b) | Product Designer (design2, account 2, Opus) | specified, texts approved, merged into main 0b3f9fd8 (accounts.md uses has_transactions, also for the edit lock) | main | needs A2 in main before frontend-dev | — |
| FunRural withholding #31 | Product Owner | specified (draft), [spec](../product/features/funrural-withholding.md) | main b56cef12 | user Q1–Q15 (accountant on Q3–Q5, Q8, Q11); Architect: finance reads fiscal contract | user answers |
| Own-purge notices (party Pending 2) | Product Designer → PO → Dev D | texts drafted U-8–U-11 in account-purge.md | main | user approval of U-8–U-11; previous contact text | PO writes rule; backend after wave 3 |
| Design system + screens (slice #0, wave 1, wave 2) | Product Designer (design1, account 3) | specified: design system, slice #0, wave 1 (d961613e), wave 2 (0973b0ea); #10 contracts reserved | main 777bde2d (incl. account purge and #29 screens) | design Q19–Q51 (design-system.md section 12); #27/#28 wait for user answers | Software Architect: API gaps (Q19, Q23–Q28, Q40–Q51); user: copy texts and Q25, Q31; then frontend-dev |

## Published

main 33c44306 pushed to origin on 2026-11-23: #27 backend slices A and B (fast-forward, secret scan clean). GitHub reports the repository moved to another owner; origin URL not changed (user to confirm).

main 7688c828 pushed to origin on 2026-11-23: #32 negative grain balance and the rules review docs (2026-11-23).

Wave 3 integrated (2343abf1) and main 6b9b7ef9 pushed to origin on 2026-11-22 ([log](log/2026-11-22-wave-3.md)).


main 7480814d pushed to origin on 2026-11-22 (all checks green, secret scan of the full history clean).

## Infrastructure note (2026-11-22 02:50)

The Maestri server dropped around 01:17; every session restarted empty. Relaunched nodes opened new empty worktrees w37–w42; the developers were re-briefed to continue in their original worktrees (w32, w3, w33, w36). w37–w42 hold no work and can be removed by DevOps once confirmed idle.

## Infrastructure note (2026-11-21 23:15)

Agent sessions dropped around 18:15 and sat idle until 23:15; DevOps (w10) and Product Designer (design1) were relaunched and re-briefed. The other nodes are fresh sessions with no context.

## Infrastructure note (2026-11-21 17:40)

The `auto` nodes relaunched at 17:22 took new names w25–w30 (empty branches at 8d97ebdd). Branches w13–w16 and w18–w30 hold no work and can be removed by DevOps (`agent rm`) once confirmed idle.

## Questions for the user (morning)


1. (decided 2026-11-22: accepted) Allow the CDLA-Permissive-2.0 license for `webpki-roots` only (Mozilla root certificates, needed by sqlx TLS), and 0BSD for `quoted_printable` only (needed by lettre for e-mail)?
2. Who issued the production Postgres TLS certificate? A private CA or self-signed one needs `sslrootcert`.
3. (decided 2026-11-22) Response time of `POST /auth/codes` can reveal an account: accept (sign-up already reveals it) or equalize?
4. (decided 2026-11-22) Partner search by part of the name: install `pg_trgm` in the shared production database when needed, or keep it without an index?
5. (decided 2026-11-22) Integration key name: maximum length (security suggests 100 characters)?
6. (decided 2026-11-22) (Security, high, before member registration) Sign-up does not verify e-mail and phone, and member registration finds users by contact. Confirm both contacts at sign-up, or store email_verified_at / phone_verified_at and accept only verified contacts?
7. (decided 2026-11-22) (Security, low, before production) `POST /me/purge` deletes the account with the session alone: require a confirmation code like the company purge?
8. (decided 2026-11-22) Audit of a request to an unknown route stores the raw path (may contain e-mail or CPF): store a fixed marker instead?
9. (decided 2026-11-22) Text of the 405 response (wrong HTTP method): temporarily "Requisição inválida." with code `method_not_allowed`; confirm or give the final text.
10. (decided 2026-11-22) Confirm: permissions left out of the catalog are kept, never deleted (decided by the Maestro to avoid data loss).
11. (decided 2026-11-22) Inventory rule error texts (pt-BR): provisional texts in `docs/architecture/wave-1-contract.md` section 9; approve or rewrite.
12. (decided 2026-11-22) Average cost in stock balances: unit and rounding (recommended: cents per kg, L or unit, half up, display only). Built provisionally with the recommendation.
13. (decided 2026-11-22) Will slice #0 go to production before wave 1? (Either way, audit partitions start at 2026-11.)
14. (decided 2026-11-22) How long to keep notification deliveries (they hold the destination e-mail or phone)? Today: until the user is purged. Suggested: 90 days.
15. (decided 2026-11-22) Audit of a purged user: keep grouping their records under one replacement id (pseudonymization, still personal data under LGPD), or give late records a new UUID with no link (true anonymization)?
17. (decided 2026-11-22) Audit readers: `change_record:read` shows before/after with personal data of every entity (e.g. a member's phone without `member_contact:read`), and `request_record:read` shows colleagues' IP and browser. Keep it (the permission screen says "access to all data"), or mask personal fields, IP and browser for non-owners?
18. (decided 2026-11-22) When a user is purged, also clear IP and browser of their anonymous sign-up/login requests (linked by request_id)? Today only requests they authored are anonymized; needs a rule in the audit doc.
19. (decided 2026-11-22) Total in audit lists: count capped at "10.000+", or a default period (e.g. last 90 days) when no date range is given?
20. (decided 2026-11-22) Audit anonymization rule to write in the audit doc (already implemented): a purged id is replaced also in `entity_id` and in exact-id strings inside before/after; every module puts in `subject_ids` every user or partner whose id it writes; ids inside free text and request params are left as they are. Approve so the PO writes it?
21. (decided 2026-11-22) Stock balances: hide zero balances and removed products/harvests in `GET /stock-balances` by default?
22. (decided 2026-11-22) Product names: unique ignoring case and accents (normalized name), so "Diesel S10" and "diesel s10" can't coexist?
23. (decided 2026-11-22) Transfers between companies: the change record stays only in the origin company's audit; should the destination company's auditors see it too?
24. (decided 2026-11-22) Production Evolution API URL: the gateway now accepts only https; if EasyPanel reaches Evolution on the internal network over http (e.g. http://evolution:8080), production start fails. Which URL is used?
25. (decided 2026-11-22) Purging a partner doesn't check whether they still own stock in inventory; the balance keeps the id of a partner that no longer exists. Block the purge, or allow it?
26. (decided 2026-11-22) Scale tickets flagged third-party (`third_party: true`) before #8: (a) #6 already skips them (never in stock), or (b) #6 answers 422 until #8? Provisional: (b); the Architect recommends (a).
27. (decided 2026-11-22) pt-BR texts of 30 weighing/finance rule errors (28 + harvest_crop_mismatch, withdrawal_not_open): provisional texts in `docs/architecture/wave-2-contract.md` section 10; approve or rewrite.
28. (decided 2026-11-22) Input purchase that inventory can't register (product missing in the company, invalid quantity or cost): add a rejection event so finance cancels the purchase and its payable title (or marks it Reverted if already settled)? Provisional: the event fails and the operator handles it.
29. (decided 2026-11-22) pt-BR texts of the two new ticket rejection codes: provisional "A quantidade do ticket é inválida." and "O cliente do ticket não está cadastrado nesta empresa."
30. (decided 2026-11-22) (Database Architect) Can a scale ticket have more than one active freight? If at most one, a unique partial index enforces it.
31. (decided 2026-11-22) (Code Reviewer) Purchase priced by the lousa is outside the settings lock: a lousa registered at the same moment, effective the same day, may leave the purchase on the previous lousa. Accept, or put purchase registration in the lock too?
32. (decided 2026-11-22) (Code Reviewer) Registering a lousa answers 409 when a producer sale of the same product waiting for a lousa arrives at the same moment; the user repeats it. Accept?
33. (decided 2026-11-22) (Security) `GET /finance/settings` needs no permission (any member, including an integration key with no finance permission), and the first read seeds the row (audited write). Intended, or require a finance permission?
34. (decided 2026-11-22) (Security, LGPD) Are descriptions of manual transactions (transaction register/remove, account transfer) personal data, like a title's description?
35. (decided 2026-11-22) (Security, LGPD) Should the settlement transaction keep copying the title's description ("Baixa da parcela n de ...")?
36. (decided 2026-11-22) (Security) Should member and integration-key registration refuse permissions of modules that do not apply to the company kind (e.g. `scale:*`, `ticket:*` in a Farm)? Today they are stored but useless (routes answer 404).
37. (decided 2026-11-22) (QA Backend, blocks a W2-F fix) Can a sale go back to having no buyer, especially a producer sale from a Transfer (buyer comes from the movement)? Today PATCH accepts buyer null and then every retroactive lousa of that product answers 409.
38. (decided 2026-11-22) (QA Backend) Does canceling a sale apply to the Transfer producer sale, or only to the Exit one? Today both; the grain the producer bought to withdraw is left uncharged.
39. (decided 2026-11-22) (QA Backend) A purchase or sale that rounds to R$ 0,00 is Priced with no title; the doc says this only for withdrawals. Confirm for purchases and sales.
40. (decided 2026-11-22) (QA Backend) Can `drying_cleaning_fee_per_sack` go back to null once defined?
41. (decided 2026-11-22) (QA Backend) Reversing a settlement in a removed account (zero balance) answers AccountNotFound: allow it, or refuse with a clear rule?
42. (decided 2026-11-22) (QA Backend) Updating a freight whose title is already settled answers `title_has_settlements` even for terms or informed value only; a freight whose ticket was reversed answers not found on any update. Intended?

### Tax calculator (#26), not blocking wave 2 (Architect study, agent/w1 1ce6a631, section 9)

T1. Do the companies charge storage with a service note (NFS-e)?
T2. From 2027, who provides each state's and municipality's IBS rate and the CBS rate until the calculator carries them?
T3. Producer purchases: compute the presumed credit, or check IBS/CBS of notes received? (new feature)
T4. Use the Receita's online calculator as fallback when ours is down? Recommended: no.
T5. MEI: refuse the note or issue without IBS/CBS? Does any client issue as MEI?
T6. Has any Simples company opted to pay IBS/CBS under the regime regular?
T7. Simples rates: who enters the month's row, owner or accountant? Fall back to the calculator's first-bracket rates when missing? Provisional: no, the note is refused.
T8. (for the accountant) Does a Simples company's NF-e carry IBS/CBS values already in 2026, or only from 2027?
T9. pt-BR texts of `tax_calculation_refused`, `tax_calculator_unavailable`, `simples_rates_missing`.
