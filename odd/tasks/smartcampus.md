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

S8 — Order-based flow (supersedes the DNI identification, the cashier-side wallet debit, `possible_duplicate` and the "Registrar entrega" step of S5/Design). User text (verbatim):
"En la atencion que tiene forma de pago con billetera se debe solo escanear un codigo de barras que identifica a un pedido ya pago por el alumno. En la aplicacion del alumno se debe poder realizar un pago por anticipado y este pago que quedara en mis compras, debera tener disponible ese codigo de barras para usarlo cuando quiere retirar la comida ya pagada por el. Es decir, el escaneo no es de su dni, el escaneo es del codigo de barras del pedido ya pagado del alumno. Ademas el paso de registrar venta es innecesario, cuando se confirma el pago ya esta, se da por hecho que se entrego la comida. En caso del pago en efectiovo tambien debe ser por escaneo de la aplicacion, y en ese caso el alumno es el que decide, al momento de hacer el pedido, seleccionoa pago en efectivo y ahi se crea su codigo de barras."
Decisions (L7): one meal per order; order valid until 23:59 Argentina time of its creation day; the student can cancel any non-redeemed order (also after expiry) and a wallet order is refunded; if the barcode can't be read the operator types the short code shown under it (identification_method `scan`/`manual`); `identification_started.payment_method = "pending"` (method unknown until the order is scanned), the real method goes in `identification_completed` and `payment_completed` — documented tracking-plan change.

S8 design (binding):
- Table `orders` (see db/init/01_schema.sql): `code` UNIQUE like `SC-7K4P2Q` (prefix `SC-` + 6 chars from `ABCDEFGHJKMNPQRSTUVWXYZ23456789`), status `paid` (wallet, debited at creation) | `pending_cash` (cash, pay at counter) | `redeemed` | `cancelled`; "expired" is NOT stored: an open order with `valid_until <= now` is expired. `valid_until = (date_trunc('day', now() AT TIME ZONE 'America/Argentina/Buenos_Aires') + interval '1 day') AT TIME ZONE 'America/Argentina/Buenos_Aires'`. `wallet_movements.order_id`, kinds `topup_simulated` | `purchase` (wallet order, negative) | `refund` (cancel of wallet order, positive). Table `operations` no longer exists.
- Barcode = Code128 encoding exactly the order `code`.
- API (student): `POST /orders {payment_method: "wallet"|"cash"}` → 201 order; wallet: atomic `UPDATE wallets SET balance_cents = balance_cents - price WHERE student_id=$1 AND balance_cents >= price RETURNING` + insert order (`paid`) + movement `purchase`, all in one transaction; 0 rows → 409 `insufficient_balance`; cash: insert order `pending_cash`, no movement. `GET /orders` (replaces `/purchases`; newest first, limit 100). `POST /orders/{id}/cancel` → only own, non-redeemed, non-cancelled orders (else 409 `order_not_cancellable`, 404 `order_not_found` for others' ids); wallet → refund movement + balance back, in one transaction. Order JSON: `{id, code, payment_method, amount_cents, currency, status, created_at, valid_until, redeemed_at, cancelled_at}` where `status` is the stored status, except open orders past `valid_until` are reported as `expired`.
- Cashier: "Iniciar atención" (no payment-method selector) → scan/type order code → shows student name + legajo, payment method, amount, state ("Pagado con billetera" / "Cobrar en efectivo: $ X") → "Confirmar" = redeem (meal delivered; no separate delivery step). Redeem is one atomic `UPDATE orders SET status='redeemed', redeemed_at=$now, service_id=$sid, operator_id=$op WHERE code=$code AND status IN ('paid','pending_cash') AND valid_until > $now RETURNING ...`; 0 rows → re-read the order to report the reason. An order can never be redeemed twice ("Evitar cobros duplicados").
- Events: `identification_started` (payment_method `pending`, operator_id); `identification_completed` (identification_duration_ms, identification_method, + order_id, payment_method); `identification_failed` (error_reason `invalid_format` | `order_not_found` | `order_already_redeemed` | `order_cancelled` | `order_expired`); `payment_completed` on confirm (transaction_id = order id, payment_method of the order, amount, currency, total_duration_ms, payment_duration_ms); `payment_failed` (`order_already_redeemed` when lost a race between scan and confirm, `order_not_identified`, `db_error`); `service_cancelled` (`operator_cancelled` | `student_left` | `no_cash` | `identification_failed`).

S9 — Wallet auto-redeem (amends S8). User text (verbatim): "quiero quitar un paso del flujo al escanear un pago con billetera (no con efectivo), quiero que al escanear el codigo de barra directamente, no deba el cajero poner confirmar, sino que directamente se cobre una vez escaneado correctamente." → wallet orders are redeemed right after a valid scan; cash orders keep "Confirmar".

S10 — Always-on scanner, no "Iniciar atención" (amends S8/S9). User text (verbatim): "en teoria el scaner del codigo de abrras esta siempre activado, por ende el boton de iniciar atencion no es necesario. - Cuando un alumno pase su codigo de barras valido por el scaner le debe salir al cajero el pedido con el nombre del cliente y la confirmacion de la entrega del pedido (no debe haber boton de absolutamente nada, solo debe saslir como aviso la confirmacion del pedido si tuvo exito), de esta manera el cajero realmente en el proceso no debe tocar nunca un boton. Obviamente aqui como simulamos si va a haber el boton de simular pedido de tal, como ya existe, nada mas que ahora este boton simularia al alumno como si pasara su codigo por el scaner"
Decisions (L11): cash orders keep a confirmation ("COBRAR $ X" → Enter or button, plus cancel); the attention starts at the FIRST scan attempt (valid or not) — `identification_started` is emitted then; it ends when the order is redeemed; if 60 s pass since the last attempt without a valid scan the service is closed with `service_cancelled(identification_failed)`.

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
| T6 | S1,S2,S3,S7 — docs: tracking plan, UML architecture, scenarios A/B, README | inline | 086e8cc, b98fd99 (done) |
| T7 | Risk items 2 (auth) + 4 (concurrent duplicate charge) — independent verify | gentle-ai-verify | PASS A+B (mutation-tested); regression tests d4b6b24; advisories accepted: login timing enumeration, empty 404 bodies |
| T8 | S8 — DB: orders table, recreate DB | inline | see commit "feat(db): replace operations with orders" (DB recreated, schema verified) |
| T9 | S8 — cashier: order scan/redeem flow, events, simulator, tests | writer A2 | aa3b31d (done: 12 tests, clippy/fmt clean, pnpm build OK; UI not clicked) |
| T10 | S8,S4 — api orders endpoints + student_app order/barcode/cancel | writer B2 | fec9891 (done: api 27/27, flutter 59/59, analyze clean, linux+apk builds, curl smoke) |
| T11 | S1,S2,S3,S8 — rerun simulator A/B; update tracking plan, UML, architecture, scenarios, README | after T9/T10 | f69a780 (done: A 8.9 s, B 47.3 s; docs cross-checked vs DB; UML rendered) |
| T12 | Risk item 2/4 — verify order redeem/cancel/refund concurrency | gentle-ai-verify | PASS 1-5 (mutation-tested); regression tests 17b6cb3; advisory accepted: redeem expiry uses cashier clock |
| T13 | S9 — wallet auto-redeem in cashier UI + simulator; rerun A/B; docs | inline + docs writer | bfc957a (code: pnpm build, 13 tests, clippy OK; A 6.7 s, B 43.5 s); docs a4c63c3 |
| T14 | S10 — always-on scanner flow in cashier core/UI/simulator + tests + docs | writer | 4631cf9 (done: 18 tests, clippy OK, pnpm build OK, app starts; A 2.5 s, B 36.8 s; UI not clicked) |
| T15 | S2 — payment_completed stamped after measured server processing (no 0 ms services); DB reset to seed + simulator data | inline | bdd1e78 (RED→GREEN, 19 tests; wallet p50 4 ms) |
| T16 | S1 — TP U4 PDF (Typst) in TP/entrega/ | writer + inline fix | 29c8563 (10 pages; sequence diagram split in two for legibility) |
| T17 | S1 — revise TP PDF with team feedback (L14) | writer | 29415bb (9 pages; greps clean; lagging only in leading justification) |

## Log

L1 — User request (verbatim): see the session's first message; key parts quoted in S1–S6. Hard rule: "Muy importante que no quiero sobreingenieria, este proyecto necesita ser funcional, no necesita sobre pensarse para ser ultra escalable."
L2 — User decisions: backend "API Rust mínima + Tauri directo a DB"; analytics "Tabla propia en Postgres + dashboard SQL"; student platforms "Android + Linux"; data/docs "Simulador + docs en repo".
L3 — Environment: Flutter 3.50.1, Dart MCP configured in `.pi/mcp.json`, Flutter/Dart skills in `.agents/skills`; local Postgres occupies 5432 → docker uses 5433.

L4 — Quota pause: user said "se pausaron ambos agentes por el limite de la cuota, ya se recupero! volvelos a lanzar para que continuen su trabajo" → T2/T4 workers resumed and completed.
L5 — T7 verifier: auth and duplicate-charge PASS; FOR UPDATE regression gap closed with tests/concurrency_probe.rs. Manual GUI click-through of cashier and student app left to the user.
L6 — User change request (verbatim in S8): "Me gusto mucho, pero hay un par de cambios que son necesarios: ..." (barcode of a prepaid/cash order instead of DNI; no delivery step).
L7 — User decisions: payment_method "pending" at start, real one at scan; fallback = typing the short order code; order valid for the day, student may cancel (refund if wallet); one meal per order. DB recreation authorized ("Sí, recreala").
L8 — T12 verifier: order redeem/cancel/refund/auth PASS; weak cancel-race test complemented with deterministic lock-interleaving test.
L9 — User: "perfectoi, igual quiero quitar un paso del flujo al escanear un pago con billetera ..." (S9).
L10 — User: "Bien, solo una cosa mas que quiero modificar con respecto al flujo de atencion: ..." (S10).
L11 — User decisions: "Mantener una confirmación solo para efectivo"; "Primer intento de escaneo (Recomendado)".
L12 — User: "1. si me parece bien, la latencia simulada deberia ser lo que tardaria en procesarse en el servidor 2. si la estuve probando, quiero que resetees la db (osea que queden los datos creados por vos)".
L13 — User: "genial! ahora con todo lo que hicimos quiero que generes un pdf para el tp .../TP/OPT-EPS 2026 2C TP Real Entrega U4 Métricas II.pdf". Decisions: integrantes Lucas Cardozo, Santiago Lareu, Valentino Chiola, Augusto Sulsente, Joan Szapowalo; Grupo 1; materia Estrategias para productos de Software; sin docente ni universidad; sin capturas (demo en vivo); compacto ~8-10 páginas.
L14 — Team PDF feedback: remove 2.1 (no cátedra plan existed; it was an internal refactor), simpler non-technical section 3, no project paths, one high-level UML per app before 4.1, no AI hints/recommendations/hedging, no deep technical terms. Data: metric target <= 10 s, alert > 15 s; guardrails confirmed (completed >= 95%/<90%, identification errors <= 5%/>15%); baseline from TP Métricas I ≈ 40 s; remove the before/after iterations section.
L15 — User: "una cosa mas, es lagging indicator?no es leading indicator?" → confirmed leading; team defined no related lagging indicator: remove lagging validation mentions (Scenario A decision + conclusion), keep only the section-1 leading justification.
