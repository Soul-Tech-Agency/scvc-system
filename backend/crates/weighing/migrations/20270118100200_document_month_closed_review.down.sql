-- The previous version does not know the reason month_closed. The episodes keep their status, so
-- the tickets stay in the review list, with the reason of a refused reversal.
UPDATE weighing.ticket_scale_removals
SET reasons = array_replace(reasons, 'month_closed', 'stock_rejected')
WHERE 'month_closed' = ANY (reasons);
UPDATE weighing.ticket_scale_changes
SET reasons = array_replace(reasons, 'month_closed', 'stock_rejected')
WHERE 'month_closed' = ANY (reasons);
COMMENT ON COLUMN weighing.ticket_scale_removals.reasons IS NULL;
COMMENT ON COLUMN weighing.ticket_scale_changes.reasons IS NULL;
