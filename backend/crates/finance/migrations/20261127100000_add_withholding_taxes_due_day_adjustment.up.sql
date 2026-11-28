-- Funrural guide due date (spec funrural-due-date.md, DD-1): every tax, existing ones included,
-- moves a due day without bank service to the previous business day unless set to 'none'.
SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.withholding_taxes
    ADD COLUMN due_day_adjustment TEXT NOT NULL DEFAULT 'previous_business_day'
        CONSTRAINT withholding_taxes_due_day_adjustment_check
        CHECK (due_day_adjustment IN ('none', 'previous_business_day'));
