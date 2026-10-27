SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF to_regclass('audit.change_records') IS NOT NULL THEN
    WITH sign_up AS (
      SELECT DISTINCT ON (u.id)
             u.id AS user_id,
             a.occurred_at,
             a.after->>'channel' AS channel,
             a.after->>'destination' AS destination
      FROM party.users u
      JOIN audit.change_records a
        ON a.action = 'auth.login_code.attempt'
       AND a.after->>'purpose' = 'sign_up'
       AND a.after->>'user_id' = u.id::text
       AND a.occurred_at <= u.confirmed_at
      ORDER BY u.id, a.occurred_at DESC
    ),
    evidence AS (
      SELECT s.user_id, s.occurred_at
      FROM sign_up s
      JOIN party.users u ON u.id = s.user_id
      WHERE s.channel = 'whatsapp' AND s.destination = u.phone
      UNION ALL
      SELECT u.id, c.occurred_at
      FROM party.users u
      JOIN audit.change_records c
        ON c.action = 'party.user.change_contact'
       AND c.entity_id = u.id
       AND c.after->>'phone' = u.phone
       AND c.before->>'phone' IS DISTINCT FROM c.after->>'phone'
    )
    UPDATE party.users u
    SET phone_proven_at = p.proven_at
    FROM (SELECT user_id, max(occurred_at) AS proven_at FROM evidence GROUP BY user_id) p
    WHERE u.id = p.user_id AND u.phone_proven_at IS NULL;
  END IF;

  UPDATE party.users
  SET phone_proven_at = confirmed_at
  WHERE phone_proven_at IS NULL AND confirmed_at IS NOT NULL AND email_proven_at IS NULL;
END $$;
