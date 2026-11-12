-- A validated constraint stays valid; only the index is this migration's own.
DROP INDEX finance.settlements_intercompany_payment_idx;
