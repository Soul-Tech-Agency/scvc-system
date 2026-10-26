-- Read-only (SELECT only). Do not change it into anything that writes.
-- Run on production by someone with access: psql "$DATABASE_URL" -f docs/ops/farm-grain-merchant-records.sql
-- One row per active company of kind 'farm', with how many grain-merchant records it has
-- and whether those records touch stock, titles (payables/receivables) or the cash ledger.
--
-- board_prices, purchases, withdrawals ......... rows of finance.board_prices / purchases / withdrawals
-- purchases_*_status ........................... purchases by status (a canceled or reverted one no longer affects balances)
-- settings_* ................................... finance.settings row: withdrawal fee, drying/cleaning fee, payment terms; shareholders = finance.settings_shareholders
-- stock_movements_from_purchases ............... inventory.movements (origin 'purchase', origin_id = purchase id) + reversals of them
-- stock_movements_from_withdrawals ............. inventory.movements whose id is a withdrawal's movement_id + reversals of them
-- stock_lines_affected ......................... inventory.movement_lines of the two counts above (these feed inventory.stock_balances)
-- titles_from_* (live / settled) ............... finance.titles with origin 'purchase' / 'withdrawal' not removed; "with_settlement" = has a non-removed settlement
-- transactions_from_settlements ................ finance.transactions (origin 'settlement') of settlements of those titles, not removed: these move account balances
-- purchase_contracts (live) ..................... finance.contracts of kind 'purchase' not removed; contract_links_of_purchase_contracts = finance.contract_links to them
-- withholding_taxes .............................. finance.withholding_taxes not removed; producer_withholdings = per-producer rows; monthly_withholdings = finance.monthly_withholdings
-- purchase_withholdings .......................... finance.purchase_withholdings of the farm's purchases
-- titles_from_monthly_withholdings (+ _with_settlement) ... finance.titles with origin 'monthly_withholding', like the title counts above
-- harvest_closings (open / reopened) ............. finance.harvest_closings; open = not reopened
-- commissions_from_purchases ..................... finance.commissions with origin 'purchase' and origin_id = a purchase id, not canceled
-- Every count at 0 for a farm means nothing in it depends on those records.

WITH farms AS (
  SELECT id, name, document FROM party.companies WHERE kind = 'farm' AND deleted_at IS NULL
),
purchase_movements AS (
  SELECT m.id, m.company_id FROM inventory.movements m
  WHERE m.origin = 'purchase' AND m.origin_id IN (SELECT id FROM finance.purchases)
),
withdrawal_movements AS (
  SELECT m.id, m.company_id FROM inventory.movements m
  WHERE m.id IN (SELECT movement_id FROM finance.withdrawals)
),
reversals AS (
  SELECT r.id, r.company_id, r.origin_id AS reverted_id FROM inventory.movements r WHERE r.origin = 'reversal'
),
all_movements AS (
  SELECT id, company_id, 'purchase' AS src FROM purchase_movements
  UNION ALL SELECT r.id, r.company_id, 'purchase' FROM reversals r JOIN purchase_movements p ON p.id = r.reverted_id
  UNION ALL SELECT id, company_id, 'withdrawal' FROM withdrawal_movements
  UNION ALL SELECT r.id, r.company_id, 'withdrawal' FROM reversals r JOIN withdrawal_movements w ON w.id = r.reverted_id
),
stock AS (
  SELECT a.company_id,
         count(DISTINCT a.id) FILTER (WHERE a.src = 'purchase')   AS from_purchases,
         count(DISTINCT a.id) FILTER (WHERE a.src = 'withdrawal') AS from_withdrawals,
         count(l.line)                                            AS lines_affected
  FROM all_movements a LEFT JOIN inventory.movement_lines l ON l.movement_id = a.id
  GROUP BY a.company_id
),
titles AS (
  SELECT t.company_id, t.origin, t.id,
         EXISTS (SELECT 1 FROM finance.settlements s WHERE s.title_id = t.id AND s.deleted_at IS NULL) AS has_settlement
  FROM finance.titles t
  WHERE t.origin IN ('purchase', 'withdrawal', 'monthly_withholding') AND t.deleted_at IS NULL
),
title_counts AS (
  SELECT company_id,
         count(*) FILTER (WHERE origin = 'purchase')                          AS purchase_titles,
         count(*) FILTER (WHERE origin = 'purchase' AND has_settlement)       AS purchase_titles_with_settlement,
         count(*) FILTER (WHERE origin = 'withdrawal')                        AS withdrawal_titles,
         count(*) FILTER (WHERE origin = 'withdrawal' AND has_settlement)     AS withdrawal_titles_with_settlement,
         count(*) FILTER (WHERE origin = 'monthly_withholding')               AS withholding_titles,
         count(*) FILTER (WHERE origin = 'monthly_withholding' AND has_settlement) AS withholding_titles_with_settlement
  FROM titles GROUP BY company_id
),
tx AS (
  SELECT t.company_id, count(DISTINCT x.id) AS transactions_from_settlements
  FROM titles t
  JOIN finance.settlements s ON s.title_id = t.id AND s.deleted_at IS NULL
  JOIN finance.transactions x ON x.origin = 'settlement' AND x.origin_id = s.id AND x.deleted_at IS NULL
  GROUP BY t.company_id
)
SELECT
  f.id AS company_id, f.name, f.document,
  (SELECT count(*) FROM finance.board_prices b WHERE b.company_id = f.id)                       AS board_prices,
  (SELECT count(*) FROM finance.purchases p WHERE p.company_id = f.id)                          AS purchases,
  (SELECT count(*) FROM finance.purchases p WHERE p.company_id = f.id AND p.status IN ('pending', 'priced')) AS purchases_open_or_priced,
  (SELECT count(*) FROM finance.purchases p WHERE p.company_id = f.id AND p.status IN ('canceled', 'reverted')) AS purchases_canceled_or_reverted,
  (SELECT count(*) FROM finance.withdrawals w WHERE w.company_id = f.id)                        AS withdrawals,
  (SELECT count(*) FROM finance.withdrawals w WHERE w.company_id = f.id AND w.status IN ('pending', 'priced')) AS withdrawals_open_or_priced,
  (SELECT count(*) FROM finance.withdrawals w WHERE w.company_id = f.id AND w.status IN ('canceled', 'reverted')) AS withdrawals_canceled_or_reverted,
  (SELECT count(*) FROM finance.settings s WHERE s.company_id = f.id)                           AS settings_rows,
  (SELECT s.withdrawal_markup_per_sack FROM finance.settings s WHERE s.company_id = f.id)       AS settings_withdrawal_fee_per_sack,
  (SELECT s.drying_cleaning_fee_per_sack FROM finance.settings s WHERE s.company_id = f.id)     AS settings_drying_cleaning_fee_per_sack,
  (SELECT count(*) FROM finance.settings_shareholders h WHERE h.company_id = f.id)              AS settings_shareholders,
  (SELECT s.buyer_payment_business_days IS NOT NULL OR s.producer_payment_business_days IS NOT NULL
     FROM finance.settings s WHERE s.company_id = f.id)                                         AS settings_payment_terms_set,
  COALESCE(st.from_purchases, 0)                AS stock_movements_from_purchases,
  COALESCE(st.from_withdrawals, 0)              AS stock_movements_from_withdrawals,
  COALESCE(st.lines_affected, 0)                AS stock_lines_affected,
  COALESCE(tc.purchase_titles, 0)               AS titles_from_purchases,
  COALESCE(tc.purchase_titles_with_settlement, 0)   AS titles_from_purchases_with_settlement,
  COALESCE(tc.withdrawal_titles, 0)             AS titles_from_withdrawals,
  COALESCE(tc.withdrawal_titles_with_settlement, 0) AS titles_from_withdrawals_with_settlement,
  COALESCE(tc.withholding_titles, 0)            AS titles_from_monthly_withholdings,
  COALESCE(tc.withholding_titles_with_settlement, 0) AS titles_from_monthly_withholdings_with_settlement,
  (SELECT count(*) FROM finance.contracts c WHERE c.company_id = f.id AND c.kind = 'purchase' AND c.deleted_at IS NULL) AS purchase_contracts,
  (SELECT count(*) FROM finance.contract_links k JOIN finance.contracts c ON c.id = k.purchase_contract_id
     WHERE k.company_id = f.id AND c.deleted_at IS NULL)                                        AS contract_links_of_purchase_contracts,
  (SELECT count(*) FROM finance.withholding_taxes x WHERE x.company_id = f.id AND x.deleted_at IS NULL) AS withholding_taxes,
  (SELECT count(*) FROM finance.producer_withholdings x WHERE x.company_id = f.id)              AS producer_withholdings,
  (SELECT count(*) FROM finance.monthly_withholdings x WHERE x.company_id = f.id)               AS monthly_withholdings,
  (SELECT count(*) FROM finance.purchase_withholdings x JOIN finance.purchases p ON p.id = x.purchase_id
     WHERE p.company_id = f.id)                                                                 AS purchase_withholdings,
  (SELECT count(*) FROM finance.harvest_closings h WHERE h.company_id = f.id)                   AS harvest_closings,
  (SELECT count(*) FROM finance.harvest_closings h WHERE h.company_id = f.id AND h.reopened_at IS NULL) AS harvest_closings_open,
  (SELECT count(*) FROM finance.commissions m JOIN finance.purchases p ON p.id = m.origin_id
     WHERE m.company_id = f.id AND m.origin = 'purchase' AND m.status <> 'canceled')            AS commissions_from_purchases,
  COALESCE(tx.transactions_from_settlements, 0) AS transactions_from_settlements
FROM farms f
LEFT JOIN stock st ON st.company_id = f.id
LEFT JOIN title_counts tc ON tc.company_id = f.id
LEFT JOIN tx ON tx.company_id = f.id
ORDER BY f.name;
