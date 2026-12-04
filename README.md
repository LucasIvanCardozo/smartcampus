# SmartCampus

Sistema para agilizar la fila del comedor universitario:

- Una **billetera digital** para el estudiante, que además le permite **hacer su pedido por adelantado** (pagando con la billetera o eligiendo efectivo al retirar). Cada pedido tiene un **código de barras** (Code128, código `SC-XXXXXX`).
- Una **app de caja** para el cajero: escanea el código de barras del pedido que el estudiante muestra en su celular (o tipea el código si no se lee) y canjea el pedido: cobrado y entregado. Los pedidos de **billetera se canjean solos al escanear** (ya están pagados); los de **efectivo** se canjean cuando el cajero cobra y presiona "Confirmar". Un pedido se canjea una sola vez.
- La **analítica** de la métrica *Tiempo promedio de identificación y pago por estudiante*.

| Carpeta | Qué es | Stack |
|---|---|---|
| `student_app/` | App del estudiante (Android + Linux) | Flutter / Dart |
| `api/` | API REST mínima que usa solo la app del estudiante (pedidos, billetera) | Rust (axum + sqlx) |
| `cashier/` | App de caja + core de canje de pedidos + emisor de eventos + simulador | Tauri + React/TS + Rust |
| `db/init/` | Schema, datos de prueba y vistas de la métrica | PostgreSQL 17 (Docker) |
| `docs/` | Entregables del TP | Markdown + PlantUML |

## Entregables del TP

| Consigna | Documento |
|---|---|
| Tracking plan y event tracking | [docs/tracking-plan.md](docs/tracking-plan.md) |
| Modelo UML de la arquitectura, herramienta, integración, SDK/API, sync/async, justificación y atributos de calidad | [docs/architecture.md](docs/architecture.md) (diagramas en [docs/uml/](docs/uml/)) |
| Funcionalidad mínima | `student_app/`, `api/`, `cashier/` |
| Recopilar datos y escenarios A/B con toma de decisiones | [docs/scenarios.md](docs/scenarios.md) |

Guía paso a paso para instalar y correr el proyecto en otra PC: [SETUP.md](SETUP.md).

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

| Email | Caso |
|---|---|
| ana@campus.edu | Saldo suficiente |
| bruno@campus.edu | Saldo suficiente |
| carla@campus.edu | Saldo suficiente |
| diego@campus.edu | **Saldo insuficiente** ($1.000): no puede pagar un pedido con la billetera (error 409), solo puede pedir en efectivo |
| elena@campus.edu | **Cuenta inactiva**: no puede iniciar sesión |

### Demo paso a paso

1. En la **app del estudiante** (por ejemplo con Ana) tocá **Hacer pedido** y elegí pagar con billetera (se descuenta el saldo) o en efectivo al retirar. En **Mis pedidos** se ve el pedido con su código de barras y el código escrito (`SC-XXXXXX`). Desde ahí también se puede cancelar un pedido no retirado (la billetera se reembolsa).
2. Abrí la **app de caja**: el lector está siempre activo (no hay botón de inicio) y el campo del código siempre tiene el foco. La pantalla dice "Escaneá el código del pedido".
3. Escaneá el código de barras del pedido con un lector (emula un teclado) o escribí el código y presioná Enter. Para la demo sin lector, usá los botones **Simular escaneo** (listan los pedidos abiertos de hoy y envían el código como si el estudiante lo pasara por el lector) y **Simular lectura fallida** (envía un código ilegible).
4. Si el pedido es de **billetera**, se canjea solo apenas se escanea: aparece unos segundos el aviso "✔ Pedido SC-XXXXXX entregado — nombre (Legajo …)", sin presionar nada. Si es de **efectivo**, la caja muestra "COBRAR EN EFECTIVO: $ X" con el nombre del estudiante: cobrá el importe y presioná **Enter** (o **Confirmar**) para canjearlo, o **Cancelar** con un motivo. Si se escanea otro código mientras un cobro en efectivo esperaba, ese cobro se cierra como "el estudiante se fue" y se atiende el nuevo. Si se intenta canjear de nuevo un pedido, la caja lo rechaza.
5. Los pedidos vencidos (valen hasta las 23:59, hora de Argentina, del día en que se hicieron), cancelados o ya canjeados dan un error de identificación, y el campo queda listo para reintentar. La atención empieza en el primer intento de escaneo; si pasan 60 s sin un escaneo válido, se cierra sola.

### Datos simulados y métricas

```bash
cd cashier/src-tauri
cargo run --bin simulate -- --reset           # borra solo los datos simulados
cargo run --bin simulate -- --scenario a      # escenario A: 5 días hábiles desde 2026-11-16, 120 atenciones por día
cargo run --bin simulate -- --scenario b      # escenario B: 5 días hábiles desde 2026-11-23
# opciones: --days N, --per-day N, --start AAAA-MM-DD, --seed N
docker exec -it smartcampus-db psql -U smartcampus -c "SELECT * FROM v_metric_daily ORDER BY day"
```

El simulador crea pedidos como lo haría la app del estudiante y luego los atiende con el mismo core de la caja.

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

Los tests de `api` cubren, entre otros, el pedido con billetera (débito atómico, saldo insuficiente, pedidos concurrentes), la cancelación con reembolso y la carrera entre cancelar y canjear. Los de `cashier` cubren la identificación por código, los motivos de error, que un pedido se canjee una sola vez (también en paralelo) y los eventos emitidos. Los de `student_app` cubren los flujos de pedido, código de barras y cancelación.
