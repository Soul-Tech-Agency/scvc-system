# 2026-10-27 — #45 scale resend by event id, and the kg discount columns dropped

- Scope: docs/product/features/scale-resend-by-event.md (AC-1..AC-14): POST /tickets takes an optional event_id; a repeat writes nothing; the same id with other data answers 409 event_id_reused; a new event is compared with the scale's last sent version. Drop of weighing.ticket_discounts.weight_kg and weighing.tickets.discount_weight_kg (user-approved 2026-10-27) after a row-by-row kg × 1000 = grams check.
- Revision: build/scale-event-id (dee180df, 0eb26f7e, 9bbaa903 QA, 0e478793 fix, 6ff2051e QA), merged locally into build/first-round (not pushed).
- Gates: backend QA changes required (1 major: a no-op event didn't become the last sent version), fixed and approved; QA [Security] approved (1 medium deploy action, 1 low, 3 info).
- Before release: run docs/ops/weighing-stale-kg.sql on production. Old tickets corrected after the grams migration keep a stale kg value; then the drop stops at boot without dropping anything, and the user decides.
- PROVISÓRIA: NULL kg is not a mismatch; no event_id in the audit.
- Follow-ups: per-integration-key rate limit on POST /tickets (security low, already on the board as SEC-1); the scale application (waits for the n8n export).
