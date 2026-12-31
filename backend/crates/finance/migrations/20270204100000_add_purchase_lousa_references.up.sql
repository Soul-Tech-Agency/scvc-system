SET LOCAL lock_timeout = '5s';

CREATE TABLE finance.purchase_lousa_references (
  purchase_id    UUID PRIMARY KEY REFERENCES finance.purchases (id) ON DELETE CASCADE,
  board_price_id UUID NOT NULL REFERENCES finance.board_prices (id),
  board_price    BIGINT NOT NULL CHECK (board_price > 0)
);

CREATE INDEX purchase_lousa_references_board_price_idx
  ON finance.purchase_lousa_references (board_price_id);
