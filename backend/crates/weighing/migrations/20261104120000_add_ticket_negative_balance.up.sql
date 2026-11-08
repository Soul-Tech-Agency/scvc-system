-- ADR 0013 (D3, D5, D6): a producer's outbound ticket may leave his grain
-- balance below zero. The ticket keeps that fact as it was at posting, and the
-- tickets refused for insufficient_stock before the rule are flagged to be
-- reposted once by RepostDueTicketsUseCase.
SET LOCAL lock_timeout = '5s';

ALTER TABLE weighing.ticket_stock
  ADD COLUMN negative_balance_grams BIGINT,
  ADD COLUMN negative_balance_harvest_id UUID,
  ADD COLUMN repost_due BOOLEAN NOT NULL DEFAULT false,
  ADD CONSTRAINT ticket_stock_negative_balance_grams_check
    CHECK (negative_balance_grams < 0),
  ADD CONSTRAINT ticket_stock_negative_check CHECK (
    negative_balance_grams IS NULL OR stock_status IN ('posted', 'reversal_requested')),
  ADD CONSTRAINT ticket_stock_negative_harvest_check CHECK (
    negative_balance_harvest_id IS NULL OR negative_balance_grams IS NOT NULL);

CREATE INDEX ticket_stock_repost_due_idx ON weighing.ticket_stock (ticket_id) WHERE repost_due;

-- Freeze, at deploy time, the producer tickets refused for lack of balance:
-- outbound, not removed, not a pesagem avulsa, the producer's code not the
-- company's own stock (those are the harvest closing's sobra técnica).
UPDATE weighing.ticket_stock k SET repost_due = true
FROM weighing.tickets t
JOIN weighing.ticket_participants pp ON pp.ticket_id = t.id AND pp.partner_type = 'producer'
JOIN weighing.participant_aliases pra ON pra.id = pp.alias_id
WHERE k.ticket_id = t.id AND t.direction = 'outbound' AND t.deleted_at IS NULL
  AND NOT t.third_party AND NOT pra.own_stock
  AND k.stock_status = 'rejected' AND k.stock_rejection = 'insufficient_stock';
