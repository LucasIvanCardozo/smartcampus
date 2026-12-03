# Arquitectura — SmartCampus

Diagramas UML (fuente PlantUML en `docs/uml/*.puml`, renderizados a SVG):

| Diagrama | Archivo |
|---|---|
| Componentes | [uml/components.svg](uml/components.svg) |
| Secuencia de una atención con sus eventos | [uml/sequence-payment.svg](uml/sequence-payment.svg) |
| Despliegue | [uml/deployment.svg](uml/deployment.svg) |
| Modelo de datos | [uml/data-model.svg](uml/data-model.svg) |

Para regenerarlos: `java -jar /usr/share/java/plantuml/plantuml.jar -tsvg docs/uml/*.puml` (necesita Java 11 o superior).

![Componentes](uml/components.svg)

## Piezas y responsabilidades

| Pieza | Tecnología | Responsabilidad |
|---|---|---|
| `student_app/` | Flutter + Dart | Billetera del alumno: login, saldo, carga simulada, credencial, movimientos, compras y ayuda |
| `api/` | Rust (axum + sqlx) | API REST mínima, **solo** para la app del alumno. Es necesaria porque una app móvil no puede tener credenciales de la base de datos |
| `cashier/` | Tauri + React/TS + core Rust | Caja: identificación por DNI, cobro, antidoble cobro, entrega, operaciones recientes, métricas. **Emite los eventos del tracking plan** |
| `simulate` | Binario Rust del core del cajero | Genera atenciones realistas de los escenarios A y B usando el mismo core |
| PostgreSQL | Docker (`postgres:17`) | Datos transaccionales y eventos de analítica en la misma instancia |

Agregados al stack base y por qué:
- **API Rust:** la app Flutter necesita un intermediario seguro para llegar a Postgres. Usamos Rust para reutilizar el lenguaje del core del cajero.
- **Docker:** levanta Postgres igual en cualquier máquina con un solo comando.
- **pgcrypto:** se usa para hashear contraseñas con bcrypt dentro de la base, así la API no necesita sumar una librería de criptografía.

La lógica de cobro está **en un solo lugar**: el core Rust del cajero, dentro de una transacción. La API del alumno solo lee y hace cargas simuladas.

## Decisiones de integración de la analítica

| Pregunta de la consigna | Decisión |
|---|---|
| **Herramienta seleccionada** | **Solución propia sobre PostgreSQL:** tabla `analytics_events` con vistas SQL de la métrica (`v_metric_daily`, `v_service_outcomes`, `v_error_reasons`) y una pestaña "Métricas" en la app del cajero |
| **Mecanismo de integración** | Instrumentación en el código del core Rust del cajero. Cada transición de la atención llama a `emitter.emit(evento)`, que encola el evento. Una tarea en background lo persiste en Postgres |
| **¿SDK o API?** | **Ni SDK de terceros ni API HTTP externa.** Usamos un módulo propio (`analytics.rs`) que funciona como "SDK interno", con una API interna de una sola función (`emit`). Escribe directo en la base con sqlx |
| **¿Sincrónica o asincrónica?** | **Asincrónica:** canal `tokio::mpsc` y una tarea consumidora. El cobro no espera a que se guarde el evento. Las consultas de la app del alumno a la API sí son sincrónicas (request/response) |

### Justificación

1. **La métrica mide tiempo:** si registrar el evento bloqueara el cobro, la propia medición agrandaría el valor medido. Con la entrega asincrónica, el costo para la atención es encolar un mensaje en memoria.
2. **Contexto de campus:** la caja tiene que funcionar aunque no haya internet. Una herramienta SaaS (PostHog, Mixpanel, Amplitude) agrega dependencia externa, una cuenta, costo y envío de datos de estudiantes a terceros.
3. **Mismo lugar que los datos de negocio:** podemos cruzar eventos con `operations` usando SQL estándar, sin exportar nada. Para un TP y un solo comedor, el volumen (cientos de atenciones por día) es trivial para Postgres.
4. **Sin sobreingeniería:** no agregamos brokers (Kafka/RabbitMQ) ni pipelines ETL. La "cola" es un canal en memoria.
5. **Simulación fiel:** el simulador usa el mismo core y el mismo emisor, así que los datos de los escenarios pasan por el mismo camino que los reales.

### Atributos de calidad favorecidos

| Atributo | Cómo |
|---|---|
| **Performance (latencia de atención)** | El tracking no suma tiempo al cobro porque la escritura es asincrónica |
| **Disponibilidad** | Sin dependencias externas: si la analítica falla, la caja sigue cobrando |
| **Privacidad / seguridad** | Los datos de estudiantes no salen de la infraestructura del campus |
| **Integridad de datos de negocio** | Cobro en una transacción con `SELECT … FOR UPDATE`, saldo con `CHECK >= 0` y `service_id UNIQUE` (antidoble cobro) |
| **Mantenibilidad / simplicidad** | Un solo motor de base, SQL estándar y un módulo de unas pocas decenas de líneas |
| **Testeabilidad** | El reloj se inyecta (`now`) en el core, así las duraciones se prueban y se simulan de forma determinista |
| **Costo** | Cero licencias |

### Atributos de calidad que podrían verse afectados

| Atributo | Riesgo | Mitigación / aceptación |
|---|---|---|
| **Confiabilidad del dato analítico** | Si el proceso se cae, se pierden los eventos que estaban en la cola en memoria | Riesgo aceptado: afecta a la analítica y no al cobro. `flush()` al cerrar. Si hiciera falta, se puede pasar a una tabla "outbox" en la misma transacción |
| **Consistencia** | `payment_completed` se guarda unos milisegundos después del commit (consistencia eventual) | Las vistas se consultan en diferido. No afecta la métrica |
| **Usabilidad del análisis** | No hay dashboards, funnels ni cohortes "listos" como en una herramienta SaaS | Vistas SQL y pestaña de métricas. Para análisis más avanzado se puede conectar Metabase o Grafana a las vistas |
| **Escalabilidad** | Analítica y transacciones comparten la misma base | Para un comedor alcanza. A gran escala se separaría en una base o herramienta propia |
| **Portabilidad del tracking** | El modelo de eventos es propio y no sigue un estándar de un proveedor | El esquema es simple (nombre, timestamp, JSONB) y se puede exportar a cualquier herramienta |

## Integridad del cobro (antidoble cobro)

1. La UI deshabilita "Confirmar cobro" mientras la operación está en curso.
2. `operations.service_id UNIQUE`: si se confirma dos veces la misma atención, aunque sea en paralelo, se genera un solo cobro. El segundo intento termina en `payment_failed(duplicate_charge)`.
3. El wallet se bloquea con `FOR UPDATE` dentro de la transacción y el saldo nunca puede quedar negativo (`CHECK`).
4. Si el mismo estudiante compró hace menos de 120 s, el sistema pide una confirmación explícita (`possible_duplicate`) para evitar que se le cobre dos veces en dos atenciones distintas por error del operador.
