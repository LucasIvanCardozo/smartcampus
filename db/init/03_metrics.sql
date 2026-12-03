-- Metric views for "Tiempo promedio de identificación y pago por estudiante".
-- duration_ms = payment_completed_at - identification_started_at
-- A service is valid and completed when it has exactly one identification_started
-- and one payment_completed, and the payment happened after the start.

CREATE VIEW v_service_durations AS
SELECT s.service_id,
       s.data_source,
       s.occurred_at                              AS identification_started_at,
       p.occurred_at                              AS payment_completed_at,
       (EXTRACT(EPOCH FROM (p.occurred_at - s.occurred_at)) * 1000)::BIGINT AS duration_ms,
       p.properties ->> 'payment_method'          AS payment_method,  -- known only once the order is scanned
       s.properties ->> 'operator_id'             AS operator_id
FROM analytics_events s
JOIN analytics_events p
  ON p.service_id = s.service_id AND p.event_name = 'payment_completed'
WHERE s.event_name = 'identification_started'
  AND p.occurred_at >= s.occurred_at;

-- Daily metric per data source: average (the leading indicator), median, p90, volume.
CREATE VIEW v_metric_daily AS
SELECT date_trunc('day', identification_started_at)::DATE AS day,
       data_source,
       COUNT(*)                                            AS completed_services,
       ROUND(AVG(duration_ms))::BIGINT                     AS avg_duration_ms,
       percentile_cont(0.5) WITHIN GROUP (ORDER BY duration_ms)::BIGINT AS p50_duration_ms,
       percentile_cont(0.9) WITHIN GROUP (ORDER BY duration_ms)::BIGINT AS p90_duration_ms
FROM v_service_durations
GROUP BY 1, 2;

-- Funnel per day: how started services ended (supporting diagnostics for scenario B).
CREATE VIEW v_service_outcomes AS
SELECT date_trunc('day', s.occurred_at)::DATE AS day,
       s.data_source,
       COUNT(*) AS started,
       COUNT(*) FILTER (WHERE EXISTS (SELECT 1 FROM analytics_events e WHERE e.service_id = s.service_id AND e.event_name = 'payment_completed'))  AS completed,
       COUNT(*) FILTER (WHERE EXISTS (SELECT 1 FROM analytics_events e WHERE e.service_id = s.service_id AND e.event_name = 'service_cancelled'))  AS cancelled,
       COUNT(*) FILTER (WHERE EXISTS (SELECT 1 FROM analytics_events e WHERE e.service_id = s.service_id AND e.event_name = 'identification_failed')) AS with_identification_errors,
       COUNT(*) FILTER (WHERE EXISTS (SELECT 1 FROM analytics_events e WHERE e.service_id = s.service_id AND e.event_name = 'payment_failed'))  AS with_payment_errors
FROM analytics_events s
WHERE s.event_name = 'identification_started'
GROUP BY 1, 2;

-- Error breakdown (identification vs payment) by reason.
CREATE VIEW v_error_reasons AS
SELECT data_source, event_name, properties ->> 'error_reason' AS error_reason, COUNT(*) AS occurrences
FROM analytics_events
WHERE event_name IN ('identification_failed', 'payment_failed')
GROUP BY 1, 2, 3
UNION ALL
SELECT data_source, event_name, properties ->> 'cancellation_reason', COUNT(*)
FROM analytics_events
WHERE event_name = 'service_cancelled'
GROUP BY 1, 2, 3;
