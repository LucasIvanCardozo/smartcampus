# Arquitectura — SmartCampus

Diagramas UML (fuente PlantUML en `docs/uml/*.puml`, renderizados a SVG):

| Diagrama | Archivo |
|---|---|
| Componentes | [uml/components.svg](uml/components.svg) |
| Secuencia: pedido del alumno y atención en caja con sus eventos | [uml/sequence-payment.svg](uml/sequence-payment.svg) |
| Despliegue | [uml/deployment.svg](uml/deployment.svg) |
| Modelo de datos | [uml/data-model.svg](uml/data-model.svg) |

Para regenerarlos: `java -jar /usr/share/java/plantuml/plantuml.jar -tsvg docs/uml/*.puml` (necesita Java 11 o superior).

![Componentes](uml/components.svg)

## Piezas y responsabilidades

| Pieza | Tecnología | Responsabilidad |
|---|---|---|
| `student_app/` | Flutter + Dart | Billetera y pedidos del alumno: login, saldo, carga simulada, **hacer un pedido** (pago anticipado con billetera o efectivo al retirar), **código de barras del pedido**, cancelar pedidos, movimientos, credencial digital y ayuda |
| `api/` | Rust (axum + sqlx) | API REST mínima, **solo** para la app del alumno. Es necesaria porque una app móvil no puede tener credenciales de la base de datos. Crea y cancela pedidos y descuenta/reembolsa el saldo |
| `cashier/` | Tauri + React/TS + core Rust | Caja: **lector siempre activo** (sin botón de inicio), lectura del código de barras del pedido (lector = teclado, o código tipeado), **canje atómico del pedido** (billetera: automático al escanear; efectivo: confirmación con Enter o botón tras cobrar; en ambos = pagado y entregado), operaciones recientes, métricas. **Emite los eventos del tracking plan** |
| `simulate` | Binario Rust del core del cajero | Genera atenciones realistas de los escenarios A y B usando el mismo core |
| PostgreSQL | Docker (`postgres:17`) | Datos transaccionales y eventos de analítica en la misma instancia |

Agregados al stack base y por qué:
- **API Rust:** la app Flutter necesita un intermediario seguro para llegar a Postgres. Usamos Rust para reutilizar el lenguaje del core del cajero.
- **Docker:** levanta Postgres igual en cualquier máquina con un solo comando.
- **pgcrypto:** se usa para hashear contraseñas con bcrypt dentro de la base, así la API no necesita sumar una librería de criptografía.

El dinero se mueve en **un solo lugar por cada paso**:
- **Billetera:** el débito lo hace la API cuando el alumno crea el pedido, en una transacción con un `UPDATE` condicional del saldo. Cancelar un pedido no retirado lo reembolsa en otra transacción.
- **Caja:** el core Rust del cajero no toca el saldo. Solo canjea el pedido (un `UPDATE` condicional atómico) y emite los eventos.

### Flujo del pedido

1. El alumno hace un pedido en la app (una vianda por pedido). Si elige billetera, se descuenta el saldo en ese momento y el pedido queda `paid`; si elige efectivo queda `pending_cash` y se paga en caja. Si el saldo no alcanza, la API responde 409 `insufficient_balance` y no escribe nada.
2. La app muestra el pedido en "Mis pedidos" con un **código de barras Code128** que codifica el código del pedido (`SC-7K4P2Q`) y el código escrito debajo.
3. Un pedido vale hasta las 23:59 (hora de Argentina) del día en que se hizo. El vencimiento no se guarda: un pedido abierto con `valid_until` pasado se informa como `expired`.
4. En caja **el lector está siempre activo**: no hay botón de inicio. El estudiante pasa el código de barras de la pantalla del celular por el lector (que tipea el código y un Enter en el campo, siempre enfocado) o, si no se lee, el operador tipea el código escrito. Cada código entra por una sola operación del core, `scan(operator_id, código, método)`: el **primer intento** abre la atención del operador y emite `identification_started` (ese es el inicio de la métrica); los intentos fallidos (`identification_failed`) se suman a la misma atención. Si pasan 60 s desde el último intento sin una identificación válida, la atención se cierra con `service_cancelled` (`identification_failed`): lo hace el próximo escaneo o `expire_stale`, que la UI invoca cada ~10 s. El canje (se da por cobrado y entregado) depende del medio de pago: **billetera** (ya pagado) = un escaneo válido identifica y **canjea en la misma operación**; la caja solo muestra el aviso "Pedido SC-XXXXXX entregado — nombre (legajo)" y el operador no toca ningún botón. **Efectivo** = un escaneo válido devuelve "cobrar en efectivo: $ X" y el operador cobra y confirma (Enter o botón, `confirm_service`) o cancela con un motivo; si llega un escaneo nuevo mientras el cobro esperaba, la atención pendiente se cierra como `student_left` y el escaneo nuevo abre otra. Los dos caminos usan el mismo canje atómico del core; solo cambia quién lo dispara: el propio escaneo (billetera) o el operador (efectivo).
5. El alumno puede cancelar cualquier pedido no canjeado (también uno vencido). Un pedido de billetera se reembolsa con un movimiento `refund`.

La credencial digital (QR con el DNI) sigue en la app del alumno como consulta de identificación, pero la caja ya no la usa.

## Decisiones de integración de la analítica

| Pregunta de la consigna | Decisión |
|---|---|
| **Herramienta seleccionada** | **Solución propia sobre PostgreSQL:** tabla `analytics_events` con vistas SQL de la métrica (`v_metric_daily`, `v_service_outcomes`, `v_error_reasons`) y una pestaña "Métricas" en la app del cajero |
| **Mecanismo de integración** | Instrumentación en el código del core Rust del cajero. Cada transición de la atención llama a `emitter.emit(evento)`, que encola el evento. Una tarea en background lo persiste en Postgres |
| **¿SDK o API?** | **Ni SDK de terceros ni API HTTP externa.** Usamos un módulo propio (`analytics.rs`) que funciona como "SDK interno", con una API interna de una sola función (`emit`). Escribe directo en la base con sqlx |
| **¿Sincrónica o asincrónica?** | **Asincrónica:** canal `tokio::mpsc` y una tarea consumidora. El canje no espera a que se guarde el evento. Las consultas de la app del alumno a la API sí son sincrónicas (request/response) |

### Justificación

1. **La métrica mide tiempo:** si registrar el evento bloqueara la atención, la propia medición agrandaría el valor medido. Con la entrega asincrónica, el costo para la atención es encolar un mensaje en memoria.
2. **Contexto de campus:** la caja tiene que funcionar aunque no haya internet. Una herramienta SaaS (PostHog, Mixpanel, Amplitude) agrega dependencia externa, una cuenta, costo y envío de datos de estudiantes a terceros.
3. **Mismo lugar que los datos de negocio:** podemos cruzar eventos con `orders` usando SQL estándar, sin exportar nada. Para un TP y un solo comedor, el volumen (cientos de atenciones por día) es trivial para Postgres.
4. **Sin sobreingeniería:** no agregamos brokers (Kafka/RabbitMQ) ni pipelines ETL. La "cola" es un canal en memoria.
5. **Simulación fiel:** el simulador usa el mismo core y el mismo emisor, así que los datos de los escenarios pasan por el mismo camino que los reales.

### Atributos de calidad favorecidos

| Atributo | Cómo |
|---|---|
| **Performance (latencia de atención)** | El tracking no suma tiempo a la atención porque la escritura es asincrónica. El pago anticipado además saca el débito del saldo del mostrador |
| **Disponibilidad** | Sin dependencias externas: si la analítica falla, la caja sigue atendiendo |
| **Privacidad / seguridad** | Los datos de estudiantes no salen de la infraestructura del campus |
| **Integridad de datos de negocio** | Débito de billetera con `UPDATE` condicional en una transacción, saldo con `CHECK >= 0`, canje de pedido con `UPDATE` condicional y `service_id UNIQUE` (un pedido no se canjea dos veces) |
| **Mantenibilidad / simplicidad** | Un solo motor de base, SQL estándar y un módulo de unas pocas decenas de líneas |
| **Testeabilidad** | El reloj se inyecta (`now`) en el core, así las duraciones se prueban y se simulan de forma determinista |
| **Costo** | Cero licencias |

### Atributos de calidad que podrían verse afectados

| Atributo | Riesgo | Mitigación / aceptación |
|---|---|---|
| **Confiabilidad del dato analítico** | Si el proceso se cae, se pierden los eventos que estaban en la cola en memoria | Riesgo aceptado: afecta a la analítica y no al canje. `flush()` al cerrar. Si hiciera falta, se puede pasar a una tabla "outbox" en la misma transacción |
| **Consistencia** | `payment_completed` se guarda unos milisegundos después del canje (consistencia eventual) | Las vistas se consultan en diferido. No afecta la métrica |
| **Usabilidad del análisis** | No hay dashboards, funnels ni cohortes "listos" como en una herramienta SaaS | Vistas SQL y pestaña de métricas. Para análisis más avanzado se puede conectar Metabase o Grafana a las vistas |
| **Escalabilidad** | Analítica y transacciones comparten la misma base | Para un comedor alcanza. A gran escala se separaría en una base o herramienta propia |
| **Portabilidad del tracking** | El modelo de eventos es propio y no sigue un estándar de un proveedor | El esquema es simple (nombre, timestamp, JSONB) y se puede exportar a cualquier herramienta |

## Integridad del cobro (un pedido no se cobra ni se entrega dos veces)

1. **Débito de billetera** (API, al crear el pedido): `UPDATE wallets SET balance_cents = balance_cents - precio WHERE student_id = … AND balance_cents >= precio RETURNING …`. Si no actualiza ninguna fila, no hay saldo suficiente y no se escribe nada (409 `insufficient_balance`). El débito, el pedido (`paid`) y el movimiento `purchase` se guardan en la misma transacción. Además `CHECK (balance_cents >= 0)`. Dos pedidos simultáneos con saldo para uno solo no pasan los dos.
2. **Canje en caja:** `UPDATE orders SET status = 'redeemed', redeemed_at = …, service_id = …, operator_id = … WHERE … AND status IN ('paid', 'pending_cash') AND valid_until > ahora RETURNING …`. Si dos atenciones compiten por el mismo pedido, gana una; la otra no actualiza ninguna fila, se relee el pedido para informar el motivo y se emite `payment_failed`.
3. `orders.service_id UNIQUE`: una atención no puede canjear dos pedidos, y repetir el canje (por ejemplo, volver a presionar "Confirmar" en efectivo) no genera un segundo canje (termina en `payment_failed(order_already_redeemed)`).
4. **Cancelación** (API): también es un `UPDATE` condicional (`status IN ('paid', 'pending_cash')`) en la misma transacción que el reembolso. Un canje en caja y una cancelación simultáneos no pueden ganar los dos.
5. La UI deshabilita "Confirmar" mientras la operación está en curso. En billetera no hay botón: el canje automático se dispara una sola vez por escaneo válido.
