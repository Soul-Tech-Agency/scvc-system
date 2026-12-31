SET LOCAL lock_timeout = '5s';

CREATE INDEX login_activity_occurred_idx ON auth.login_activity (occurred_at);
