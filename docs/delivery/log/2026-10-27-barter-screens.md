# 2026-10-27 — #60 slice 1 barter screens

- Scope: docs/product/features/barter.md (screens of slice 1): the Troca step between Pagamento and Entrega on a sale contract with a fixed price, choosing the buyer's open input purchases; the contract page's Troca section (invoice, purchase date, total, open amount; links need input_purchase:read); the "Compensado na troca" badge and its reversal dialog; AC-13 (whoever reads the contract sees the barter summary) and AC-14 (a barter above the contract quantity is a notice; the API refuses it on save).
- Revision: build/barter-fe bb5e291 (WIP), 796ab4f, 54c8d79 (review fix), cbf8d72 (whitespace + QA tests), b9f3a08 and 3ee594f (spec).
- Gates: QA [Frontend] approved 54c8d79 at vitest level (axe checks in the tests, 5 QA tests added: purchase-contract refusal, locked edit, clearing, A fixar, 409 on reversal); Code Reviewer changes required (1 medium: every 404 was shown as a vanished input purchase), fixed and approved; QA [Security] approved (0 findings, 2 info).
- User decisions: the barter summary is visible with contract:read; a barter above the contract quantity stays a notice.
- PROVISÓRIA: every 404 shows the API message (the API carries no entity on a 404); the contract's barter answer keeps the purchase id and date under contract:read.
- Not verified: Playwright with the real backend and the 360 px check (release checkpoint on the board).
- Follow-ups: 404 with an entity (board); finance/docs/contracts.md wording of the barter answer; the screen spec's 404 text (designer).
