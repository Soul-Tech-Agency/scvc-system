SET LOCAL lock_timeout = '5s';

CREATE TABLE dashboard.dashboards (
    id UUID PRIMARY KEY,
    company_id UUID NOT NULL,
    user_id UUID NOT NULL,
    version INTEGER NOT NULL CONSTRAINT dashboards_version_positive CHECK (version >= 1),
    layout_schema SMALLINT NOT NULL CONSTRAINT dashboards_layout_schema_known CHECK (layout_schema = 1),
    layout JSONB NOT NULL CONSTRAINT dashboards_layout_object CHECK (jsonb_typeof(layout) = 'object'),
    created_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL,
    CONSTRAINT dashboards_layout_size CHECK (octet_length(layout::text) <= 65536),
    CONSTRAINT dashboards_member_key UNIQUE (company_id, user_id)
);

CREATE INDEX dashboards_user_idx ON dashboard.dashboards (user_id);

CREATE TABLE dashboard.inbox (
    event_id UUID NOT NULL,
    subscriber TEXT NOT NULL,
    processed_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (event_id, subscriber)
);
