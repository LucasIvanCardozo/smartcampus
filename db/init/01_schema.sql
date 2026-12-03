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

-- One row per meal order created by the student (one meal per order).
-- wallet orders are paid (debited) when created; cash orders are paid at the counter.
-- The counter redeems an order by scanning its barcode (= code); redemption means the
-- meal was handed over. An order can be redeemed only once (status transition + UNIQUE service_id).
CREATE TABLE orders (
    id             UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    code           TEXT NOT NULL UNIQUE,            -- printed under the barcode, e.g. SC-7K4P2Q
    student_id     UUID NOT NULL REFERENCES students(id),
    payment_method TEXT NOT NULL CHECK (payment_method IN ('cash', 'wallet')),
    amount_cents   BIGINT NOT NULL CHECK (amount_cents > 0),
    currency       TEXT NOT NULL DEFAULT 'ARS',
    status         TEXT NOT NULL CHECK (status IN ('paid', 'pending_cash', 'redeemed', 'cancelled')),
    data_source    TEXT NOT NULL DEFAULT 'student_app' CHECK (data_source IN ('student_app', 'simulator')),
    created_at     TIMESTAMPTZ NOT NULL DEFAULT now(),
    valid_until    TIMESTAMPTZ NOT NULL,            -- end of the local (Argentina) day of creation
    cancelled_at   TIMESTAMPTZ,
    redeemed_at    TIMESTAMPTZ,                     -- meal delivered at the counter
    service_id     UUID UNIQUE,                     -- counter service that redeemed it
    operator_id    TEXT
);
CREATE INDEX orders_student_idx ON orders (student_id, created_at DESC);
CREATE INDEX orders_redeemed_at_idx ON orders (redeemed_at DESC);

CREATE TABLE wallet_movements (
    id                  UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    student_id          UUID NOT NULL REFERENCES students(id),
    kind                TEXT NOT NULL CHECK (kind IN ('topup_simulated', 'purchase', 'refund')),
    amount_cents        BIGINT NOT NULL,   -- positive = credit, negative = debit
    balance_after_cents BIGINT NOT NULL,
    order_id            UUID REFERENCES orders(id),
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
