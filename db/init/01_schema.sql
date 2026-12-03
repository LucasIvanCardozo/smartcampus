-- SmartCampus schema. Money is stored in integer cents (ARS).
CREATE EXTENSION IF NOT EXISTS pgcrypto;

CREATE TABLE settings (
    id               SMALLINT PRIMARY KEY DEFAULT 1 CHECK (id = 1),
    meal_price_cents BIGINT NOT NULL CHECK (meal_price_cents > 0),
    currency         TEXT   NOT NULL DEFAULT 'ARS'
);

CREATE TABLE students (
    id            UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    dni           TEXT NOT NULL UNIQUE,
    legajo        TEXT NOT NULL UNIQUE,
    full_name     TEXT NOT NULL,
    email         TEXT NOT NULL UNIQUE,
    password_hash TEXT NOT NULL,           -- bcrypt via pgcrypto crypt()
    active        BOOLEAN NOT NULL DEFAULT TRUE,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE wallets (
    student_id    UUID PRIMARY KEY REFERENCES students(id),
    balance_cents BIGINT NOT NULL DEFAULT 0 CHECK (balance_cents >= 0),
    updated_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE sessions (
    token      TEXT PRIMARY KEY,
    student_id UUID NOT NULL REFERENCES students(id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    expires_at TIMESTAMPTZ NOT NULL DEFAULT now() + INTERVAL '7 days'
);

-- One row per charged service (purchase). service_id UNIQUE makes confirm idempotent
-- and is the primary guard against duplicate charges.
CREATE TABLE operations (
    id                UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    service_id        UUID NOT NULL UNIQUE,
    student_id        UUID NOT NULL REFERENCES students(id),
    operator_id       TEXT NOT NULL,
    payment_method    TEXT NOT NULL CHECK (payment_method IN ('cash', 'wallet')),
    amount_cents      BIGINT NOT NULL CHECK (amount_cents > 0),
    currency          TEXT NOT NULL DEFAULT 'ARS',
    status            TEXT NOT NULL DEFAULT 'completed' CHECK (status IN ('completed')),
    data_source       TEXT NOT NULL CHECK (data_source IN ('cashier_app', 'simulator')),
    created_at        TIMESTAMPTZ NOT NULL DEFAULT now(),
    meal_delivered_at TIMESTAMPTZ
);
CREATE INDEX operations_created_at_idx ON operations (created_at DESC);
CREATE INDEX operations_student_idx ON operations (student_id, created_at DESC);

CREATE TABLE wallet_movements (
    id                  UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    student_id          UUID NOT NULL REFERENCES students(id),
    kind                TEXT NOT NULL CHECK (kind IN ('topup_simulated', 'purchase')),
    amount_cents        BIGINT NOT NULL,   -- positive = credit, negative = debit
    balance_after_cents BIGINT NOT NULL,
    operation_id        UUID REFERENCES operations(id),
    created_at          TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX wallet_movements_student_idx ON wallet_movements (student_id, created_at DESC);

-- Product analytics (tracking plan). Written asynchronously by the cashier core.
CREATE TABLE analytics_events (
    event_id    UUID PRIMARY KEY,
    event_name  TEXT NOT NULL CHECK (event_name IN (
                    'identification_started', 'identification_completed', 'identification_failed',
                    'payment_completed', 'payment_failed', 'service_cancelled')),
    service_id  UUID NOT NULL,
    occurred_at TIMESTAMPTZ NOT NULL,      -- the tracking-plan "timestamp" property
    data_source TEXT NOT NULL CHECK (data_source IN ('cashier_app', 'simulator')),
    properties  JSONB NOT NULL DEFAULT '{}'::jsonb,  -- remaining event-specific properties
    received_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX analytics_events_service_idx ON analytics_events (service_id);
CREATE INDEX analytics_events_name_time_idx ON analytics_events (event_name, occurred_at);
