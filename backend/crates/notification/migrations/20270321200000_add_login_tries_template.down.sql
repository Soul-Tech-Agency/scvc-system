SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM notification.deliveries WHERE template = 'login_tries') THEN
    RAISE EXCEPTION 'notification.deliveries has deliveries of template login_tries';
  END IF;
END
$$;

ALTER TABLE notification.deliveries
  DROP CONSTRAINT deliveries_template_check,
  ADD CONSTRAINT deliveries_template_check CHECK (template IN (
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
    'company_purged_notice',
    'payment_account_changed',
    'withholding_tax_payment_changed',
    'ticket_removed_at_scale',
    'ticket_awaiting_link',
    'tickets_awaiting_link_summary',
    'scale_auto_reversal_cap_reached',
    'scale_auto_reversals_summary',
    'ticket_changed_at_scale',
    'account_period_reopened'
  ));
