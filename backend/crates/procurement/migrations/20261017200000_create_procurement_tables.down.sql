SET LOCAL lock_timeout = '5s';

DROP TABLE procurement.inbox;
DROP TABLE procurement.settings;
DROP TABLE procurement.request_expenses;
DROP TABLE procurement.request_cancellations;
DROP TABLE procurement.request_buys;
DROP TABLE procurement.request_approvals;
DROP TABLE procurement.request_choices;
DROP TABLE procurement.quotes;
DROP TABLE procurement.purchase_requests;
DROP FUNCTION procurement.fold(TEXT);
