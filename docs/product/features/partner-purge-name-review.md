# Review of name matches on a partner's purge

**Status:** specified, blocked by Q-N1 to Q-N4 · **Backlog:** #91 · **Modules:** `party` (`PartnerPurged`), `finance`, `procurement`, `weighing`, `audit`; frontend · **Company kinds:** all

Rules: [finance, Personal data on a partner's purge](../../../backend/crates/finance/CLAUDE.md#personal-data-on-a-partners-purge), [procurement, Typed names](../../../backend/crates/procurement/CLAUDE.md#typed-names), [weighing, Subjects of a `register` record linked later](../../../backend/crates/weighing/CLAUDE.md#subjects-of-a-register-record-linked-later). User decision of 2026-11-27 in `docs/delivery/decisions.md`.

## Problem

Some texts name a partner without his id: manual transactions, accounts, and categories in `finance`; who asked, who bought, and the stores in `procurement`; the names and plates of a ticket's `register` audit record when its aliases were linked only later in `weighing`. A partner's purge (owner only) anonymizes what is linked by id, never these texts. The user decided: records under legal retention (fiscal, financial, payroll) are kept (LGPD art. 16, I), and the texts that match the partner's name exactly are listed for review instead of being anonymized automatically.

## User story

- As a company owner, when I purge a partner, I want to see the records that still carry his name as typed text, so that I can decide what to do with each.

## Acceptance criteria (draft, final after Q-N1 to Q-N4)

- **AC-1** Given an owner purges partner "João da Silva", when the purge ends, then the owner can open a list of the company's records whose typed texts equal "João da Silva" exactly (comparison per Q-N2), naming the module, the record, the field, and the date; no text is changed by the purge itself.
- **AC-2** Only the company's owners see the list; the platform admin never does.
- **AC-3** Records under legal retention keep their texts (what a reviewer may do with the others is Q-N1).

## Out of scope

- Fuzzy or partial matches.
- Linking typed texts to partners or employees by id.

## Open questions

- **Q-N1 What the reviewer may do with a match.** (a) only see the list (information for an LGPD request); (b) anonymize a match one by one, except in records under legal retention (financial, fiscal, payroll), which stay as they are; (c) dismiss matches that are another person with the same name. Recommendation: (b) with (c).
- **Q-N2 "Exact" match.** (a) byte for byte; (b) ignoring case, accents, and repeated spaces. Recommendation: (b): typed names vary in those details.
- **Q-N3 How long the list stays.** Recommendation: until each match is handled or dismissed, at most 90 days.
- **Q-N4 A user's purge.** `procurement`'s typed names can also name a user (who asked, who bought). (a) the same review on `UserPurged`; (b) partners only. Recommendation: (a), shown to the owners of each company where the user was a member.
