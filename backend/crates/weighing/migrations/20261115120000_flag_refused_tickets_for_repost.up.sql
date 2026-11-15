-- ADR 0013 Amendment 1 (A5): a partner's balance of any product may now go
-- below zero, so the producer tickets refused for insufficient_stock since
-- 20261104120000 (any product other than grain, or refused again by the
-- rollout) are flagged to be reposted once by RepostDueTicketsUseCase.
-- Data only, the same WHERE as 20261104120000: no column, constraint or
-- index changes, nothing is dropped, and no business value is rewritten.
SET LOCAL lock_timeout = '5s';

UPDATE weighing.ticket_stock k SET repost_due = true
FROM weighing.tickets t
JOIN weighing.ticket_participants pp ON pp.ticket_id = t.id AND pp.partner_type = 'producer'
JOIN weighing.participant_aliases pra ON pra.id = pp.alias_id
WHERE k.ticket_id = t.id AND t.direction = 'outbound' AND t.deleted_at IS NULL
  AND NOT t.third_party AND NOT pra.own_stock
  AND k.stock_status = 'rejected' AND k.stock_rejection = 'insufficient_stock';
