SET LOCAL lock_timeout = '5s';

CREATE TABLE notification.deliveries (
  id                  UUID PRIMARY KEY,
  event_id            UUID NOT NULL,
  user_id             UUID NOT NULL,
  channel             TEXT NOT NULL CHECK (channel IN ('email', 'whatsapp')),
  destination         TEXT NOT NULL,
  template            TEXT NOT NULL CHECK (template IN (
                        'login_code',
                        'sign_up_code',
                        'contact_change_code',
                        'company_purge_code',
                        'tickets_awaiting_stock',
                        'certificate_expiring',
                        'member_added',
                        'company_purge_scheduled',
                        'company_purge_canceled',
                        'company_export_ready',
                        'company_purged_notice'
                      )),
  provider_message_id TEXT,
  sent_at             TIMESTAMPTZ NOT NULL
);

CREATE UNIQUE INDEX deliveries_event_user_channel_key ON notification.deliveries (event_id, user_id, channel);
CREATE INDEX deliveries_user_idx ON notification.deliveries (user_id);

CREATE TABLE notification.inbox (
  event_id     UUID NOT NULL,
  subscriber   TEXT NOT NULL,
  processed_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  PRIMARY KEY (event_id, subscriber)
);
