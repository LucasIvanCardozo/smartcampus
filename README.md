# SmartCampus

Sistema para agilizar la fila del comedor universitario:

- Una **billetera digital** para el estudiante.
- Una **app de caja** para el cajero, que identifica al estudiante escaneando el DNI y cobra en efectivo o con la billetera.
- La **analítica** de la métrica *Tiempo promedio de identificación y pago por estudiante*.

| Carpeta | Qué es | Stack |
|---|---|---|
| `student_app/` | App del estudiante (Android + Linux) | Flutter / Dart |
| `api/` | API REST mínima que usa solo la app del estudiante | Rust (axum + sqlx) |
| `cashier/` | App de caja + core de cobro + emisor de eventos + simulador | Tauri + React/TS + Rust |
| `db/init/` | Schema, datos de prueba y vistas de la métrica | PostgreSQL 17 (Docker) |
| `docs/` | Entregables del TP | Markdown + PlantUML |

## Entregables del TP

| Consigna | Documento |
|---|---|
| Tracking plan y event tracking | [docs/tracking-plan.md](docs/tracking-plan.md) |
| Modelo UML de la arquitectura, herramienta, integración, SDK/API, sync/async, justificación y atributos de calidad | [docs/architecture.md](docs/architecture.md) (diagramas en [docs/uml/](docs/uml/)) |
| Funcionalidad mínima | `student_app/`, `api/`, `cashier/` |
| Recopilar datos y escenarios A/B con toma de decisiones | [docs/scenarios.md](docs/scenarios.md) |

## Requisitos

Docker, Rust (stable), Node + pnpm, Flutter 3.50+ y, para Android, el Android SDK.

## Cómo correrlo

```bash
# 1. Base de datos (puerto 5433)
docker compose up -d

# 2. API del estudiante (http://localhost:8080)
cd api && cargo run

# 3. App de caja
cd cashier && pnpm install && pnpm tauri dev

# 4. App del estudiante
cd student_app && flutter pub get && flutter run -d linux
#   Android: adb reverse tcp:8080 tcp:8080 && flutter run -d <device-id>
#   Otra URL de API: --dart-define=API_URL=http://host:8080
```

`DATABASE_URL` tiene un valor por defecto en todos los proyectos: `postgres://smartcampus:smartcampus@localhost:5433/smartcampus`.

### Usuarios de prueba (contraseña `campus123`)

| Email | DNI | Caso |
|---|---|---|
| ana@campus.edu | 40111222 | Saldo suficiente |
| bruno@campus.edu | 41222333 | Saldo suficiente |
| carla@campus.edu | 42333444 | Saldo suficiente |
| diego@campus.edu | 43444555 | **Saldo insuficiente** ($1.000) |
| elena@campus.edu | 44555666 | **Cuenta inactiva** (error de identificación) |

En la caja se puede tipear el DNI, usar los botones "Simular escaneo" o conectar un lector real de DNI. El lector emula un teclado y lee el código PDF417.

### Datos simulados y métricas

```bash
cd cashier/src-tauri
cargo run --bin simulate -- --reset           # borra solo los datos simulados
cargo run --bin simulate -- --scenario a      # escenario A: los valores van bien
cargo run --bin simulate -- --scenario b      # escenario B: los valores van mal
docker exec -it smartcampus-db psql -U smartcampus -c "SELECT * FROM v_metric_daily ORDER BY day"
```

Las métricas también se ven en la pestaña **Métricas** de la app de caja, con un filtro para separar uso real (`cashier_app`) de datos simulados (`simulator`).

### Reiniciar la base desde cero

```bash
docker compose down -v && docker compose up -d
```

Ojo: esto borra **todos** los datos.

## Tests

```bash
cd api && cargo test                       # necesita la base levantada
cd cashier/src-tauri && cargo test         # necesita la base levantada
cd student_app && flutter analyze && flutter test
```
