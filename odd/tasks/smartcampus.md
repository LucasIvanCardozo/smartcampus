# SmartCampus — feature document

University canteen: student digital wallet (Flutter), cashier desktop app (Tauri + React/TS + Rust core), shared PostgreSQL, product analytics for the metric "Tiempo promedio de identificación y pago por estudiante".
Branch `feat/smartcampus`. Hard rule: no over-engineering; functional over scalable.

## Specs

S1 — Assignment (verbatim):
"● Seleccionen al menos una métrica definida en el TP de Métricas I y hacer: ○ Tracking plan ○ Event traking a implementar
● Modelo UML de la arquitectura diseñada. Algunos temas a responder: ○ Herramienta seleccionada ○ Mecanismo de integración ○ Uso de SDK o API ○ Integración sincrónica o asincrónica ○ Justificación de la decisión ○ Atributos de calidad favorecidos ○ Atributos de calidad que podrían verse afectados
● Implementar funcionalidad mínima
● Recopilar datos
● Plantear dos escenarios y simular toma de decisiones de producto ○ Escenario A. Los valores van bien ○ Escenario B. Los valores van mal"

S2 — Metric (verbatim): LEADING INDICATOR: "Tiempo promedio de identificación y pago por estudiante".
DEFINICIÓN: "Tiempo que transcurre desde que el operador inicia la identificación del estudiante hasta que el pago se completa correctamente."
FÓRMULA: `duration_ms = payment_completed_at - identification_started_at`;
`average_duration = SUM(duration_ms de operaciones válidas y completadas) / COUNT(operaciones válidas y completadas)`

S3 — Tracking plan events (verbatim):
1. `identification_started` — "Se genera cuando el operador presiona "Iniciar atención", antes de identificar al estudiante." Props: event_id, service_id, timestamp, payment_method, operator_id, data_source
2. `identification_completed` — "Se genera cuando el sistema identifica correctamente al estudiante." Props: event_id, service_id, timestamp, identification_duration_ms, identification_method, data_source
3. `payment_completed` — "Se genera exclusivamente después de confirmar correctamente el pago." Props: event_id, service_id, transaction_id, timestamp, payment_method, amount, currency, total_duration_ms, payment_duration_ms, data_source
4. `payment_failed` — "Se genera cuando ocurre un intento de pago fallido." Props: event_id, service_id, timestamp, payment_method, error_reason, data_source
5. `service_cancelled` — "Se genera cuando una atención iniciada termina sin completarse." Props: event_id, service_id, timestamp, cancellation_reason, data_source
"Agregar identification_failed si resulta necesario para distinguir los errores de identificación de los errores de pago." → Decision: added. Props: event_id, service_id, timestamp, identification_method, error_reason, data_source.

S4 — Student app (Flutter + Dart), "Este debe poder:" (verbatim):
"- Iniciar sesión. - Visualizar su saldo disponible. - Cargar saldo mediante una simulación claramente identificada. - Consultar su identificación o credencial digital. - Consultar el precio de referencia de una vianda. - Visualizar movimientos de la billetera. - Consultar compras realizadas. - Consultar fecha, importe y estado de sus operaciones. - Recibir confirmaciones visuales claras. - Acceder a información básica de ayuda. - Cerrar sesión."
Platforms: Android + Linux desktop.

S5 — Cashier app (Tauri + React/TS + pure Rust core): "Aplicacion de escritorio simple que detecte mediante el codigo del dni al alumno y registre el cobro puede ser en efectivo o en transferencia, esta ultima solo si este tiene el dinero suficiente en su billerera digital." "Este debe poder:" (verbatim):
"- Identificar a un estudiante mediante ingreso o escaneo simulado de una credencial. - Consultar la validación de identidad y saldo suficiente. - Visualizar el importe a cobrar. - Confirmar una operación. - Descontar saldo correctamente. - Registrar la entrega de la vianda. - Mostrar confirmación de éxito. - Gestionar errores de identificación. - Detectar saldo insuficiente. - Evitar cobros duplicados. - Consultar operaciones recientes."
Context: DNI is read with an infrared reader of the DNI barcode (keyboard wedge); payment today is cash; ticket printed.

S6 — Stack: Flutter+Dart (student), Tauri + React/TS + pure Rust core (cashier), PostgreSQL for both; one folder per project in this repo. Any addition must be justified.

S7 — Decisions (L2): small Rust API (axum+sqlx) only for the student app; Tauri Rust core owns payment logic and writes to Postgres directly; analytics = own `analytics_events` table in Postgres written asynchronously (tokio channel) + SQL views/dashboard; data collection = manual use + simulator through the same core (scenarios A and B); docs (tracking plan, UML, scenarios) in `docs/`.

## Design (shared contract — workers must follow it)

Layout: `docker-compose.yml`, `db/init/*.sql` (schema + seed, run by the postgres image), `api/` (Rust axum), `cashier/` (Tauri: `src/` React, `src-tauri/` Rust), `student_app/` (Flutter), `docs/`.
Postgres: docker, host port **5433** (5432 is taken locally), db/user/password `smartcampus`. `DATABASE_URL=postgres://smartcampus:smartcampus@localhost:5433/smartcampus`.
Money: integer cents (`*_cents BIGINT`), currency `ARS`. Meal price in `settings.meal_price_cents`.
Duplicate-charge rule: `operations.service_id UNIQUE` (idempotent confirm) + wallet row locked `FOR UPDATE` in the same transaction as the debit; balance `CHECK (>= 0)`.
`data_source`: `cashier_app` (real use) or `simulator`.
API (port 8080, JSON, `Authorization: Bearer <token>`; errors `{"error": "<code>", "message": "<es text>"}`):
- `POST /auth/login {email, password}` → `{token, student}`; `POST /auth/logout`
- `GET /me` → `{id, dni, legajo, full_name, email}`
- `GET /wallet` → `{balance_cents, currency}`
- `POST /wallet/topup-simulated {amount_cents}` → `{balance_cents, movement}` (1..=5_000_000)
- `GET /wallet/movements` → `[{id, kind, amount_cents, balance_after_cents, created_at, operation_id}]`
- `GET /purchases` → `[{id, created_at, amount_cents, payment_method, status, meal_delivered_at}]`
- `GET /meal-price` → `{meal_price_cents, currency}`
Seed students (password `campus123`): see `db/init/02_seed.sql`.

## Tasks

| ID | Specs | Route | Commit |
|---|---|---|---|
| T1 | S6,S7 — docker compose + schema + seed + analytics table/views | inline | 10100b2 (done: schema/seed/views verified via psql) |
| T2 | S3,S5,S7 — cashier: Rust core, analytics emitter, Tauri commands, React UI, metrics view, simulator bin | writer A | 862e11d (done: 4+9 tests, clippy clean, pnpm build OK; UI not clicked manually) |
| T3 | S4,S7 — api (Rust axum) | writer B | 7bd1675 (done: 15/15 tests, clippy clean, curl smoke) |
| T4 | S4 — student_app (Flutter, Android+Linux) | writer C | be9b060 (done: analyze clean, 44/44 tests, linux + apk builds; not run against live API) |
| T5 | S1,S2 — collect data: run simulator scenarios A/B + manual sanity | inline | data in DB (A: 600 svc avg 11.7 s; B: 625 svc avg 50.5 s); manual app sanity pending |
| T6 | S1,S2,S3,S7 — docs: tracking plan, UML architecture, scenarios A/B, README | inline | 086e8cc (README pending) |
| T7 | Risk items 2 (auth) + 4 (concurrent duplicate charge) — independent verify | gentle-ai-verify | PASS A+B (mutation-tested); regression tests d4b6b24; advisories accepted: login timing enumeration, empty 404 bodies |

## Log

L1 — User request (verbatim): see the session's first message; key parts quoted in S1–S6. Hard rule: "Muy importante que no quiero sobreingenieria, este proyecto necesita ser funcional, no necesita sobre pensarse para ser ultra escalable."
L2 — User decisions: backend "API Rust mínima + Tauri directo a DB"; analytics "Tabla propia en Postgres + dashboard SQL"; student platforms "Android + Linux"; data/docs "Simulador + docs en repo".
L3 — Environment: Flutter 3.50.1, Dart MCP configured in `.pi/mcp.json`, Flutter/Dart skills in `.agents/skills`; local Postgres occupies 5432 → docker uses 5433.

L4 — Quota pause: user said "se pausaron ambos agentes por el limite de la cuota, ya se recupero! volvelos a lanzar para que continuen su trabajo" → T2/T4 workers resumed and completed.
L5 — T7 verifier: auth and duplicate-charge PASS; FOR UPDATE regression gap closed with tests/concurrency_probe.rs. Manual GUI click-through of cashier and student app left to the user.
