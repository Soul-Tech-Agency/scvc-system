-- ADR 0048 D9: the list of encontros, newest first. Only adds.
SET LOCAL lock_timeout = '5s';

CREATE INDEX offsets_encontro_company_idx
    ON finance.offsets (company_id, settled_on DESC, created_at DESC, id)
    WHERE purpose = 'encontro';
