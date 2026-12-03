// Trabajo Práctico Real – Smart Campus · Entrega Unidad 4 – Métricas II
#set document(
  title: "Trabajo Práctico Real – Smart Campus · Entrega Unidad 4 – Métricas II",
  author: ("Lucas Cardozo", "Santiago Lareu", "Valentino Chiola", "Augusto Sulsente", "Joan Szapowalo"),
)
#set page(
  paper: "a4",
  margin: (x: 2cm, top: 2cm, bottom: 2cm),
  numbering: "1",
  number-align: center,
)
#set text(font: "Libertinus Serif", size: 10.5pt, lang: "es", region: "ar")
#set par(justify: true, leading: 0.62em, spacing: 0.85em)
#set heading(numbering: "1.1")
#show heading: set text(font: "Noto Sans", fill: rgb("#1f3a5f"))
#show heading.where(level: 1): set text(size: 14pt)
#show heading.where(level: 1): set block(above: 1.3em, below: 0.7em)
#show heading.where(level: 2): set text(size: 11pt)
#show heading.where(level: 2): set block(above: 1em, below: 0.5em)
#show raw: set text(font: "DejaVu Sans Mono", size: 0.82em)
#show raw.where(block: true): it => block(
  breakable: false,
  fill: luma(245),
  inset: 7pt,
  radius: 2pt,
  width: 100%,
  it,
)
#show figure.caption: set text(size: 9pt)
#show figure: set block(above: 1em, below: 1em)
#show link: set text(fill: rgb("#1f3a5f"))

// Tablas compactas con encabezado destacado
#set table(
  stroke: (x, y) => (
    top: if y == 0 { 0.8pt + rgb("#1f3a5f") } else { 0.3pt + luma(190) },
    bottom: 0.8pt + rgb("#1f3a5f"),
  ),
  fill: (x, y) => if y == 0 { rgb("#e6edf5") },
  inset: (x: 5pt, y: 3.5pt),
  align: left,
)
#show table: set text(size: 8.8pt)
#show table: set par(justify: false)
#show table.cell.where(y: 0): set text(weight: "bold")
#set figure(gap: 0.7em)
#show figure.where(kind: table): set figure.caption(position: top)
#show figure.where(kind: table): set block(breakable: true)

// ---------------------------------------------------------------- Portada
#page(numbering: none)[
  #align(center)[
    #v(1.8cm)
    #text(size: 11pt, tracking: 0.08em, fill: luma(90))[ESTRATEGIAS PARA PRODUCTOS DE SOFTWARE]
    #v(1.4cm)
    #text(font: "Noto Sans", size: 25pt, weight: "bold", fill: rgb("#1f3a5f"))[Trabajo Práctico Real – Smart Campus]
    #v(0.5cm)
    #text(font: "Noto Sans", size: 15pt, fill: rgb("#1f3a5f"))[Entrega Unidad 4 – Métricas II]
    #v(0.5cm)
    #line(length: 40%, stroke: 0.8pt + rgb("#1f3a5f"))
    #v(0.5cm)
    #text(size: 12pt)[*Grupo 1*]
    #v(0.2cm)
    #text(size: 11.5pt)[
      Lucas Cardozo \
      Santiago Lareu \
      Valentino Chiola \
      Augusto Sulsente \
      Joan Szapowalo
    ]
    #v(0.5cm)
    #text(size: 11pt)[2026 – 2.º cuatrimestre]
  ]

  #v(1.4cm)
  #block(width: 100%, inset: (x: 1.2cm))[
    #text(font: "Noto Sans", size: 11pt, weight: "bold", fill: rgb("#1f3a5f"))[Índice]
    #v(0.1cm)
    #show outline.entry.where(level: 1): set block(above: 0.55em)
    #outline(title: none, depth: 1, indent: 0pt)
  ]
]

// ---------------------------------------------------------------- 1
= Contexto y métrica seleccionada

*Smart Campus* agiliza la fila del comedor universitario. El estudiante carga saldo en una billetera digital y hace su pedido por adelantado desde una app (pagando con la billetera o eligiendo efectivo al retirar). Cada pedido tiene un código de barras que el cajero lee en caja, y el pedido se canjea una sola vez. El valor central del producto es reducir la espera en la fila durante las horas pico.

Del TP de Métricas I seleccionamos el siguiente _leading indicator_:

#block(
  fill: rgb("#e6edf5"),
  inset: 9pt,
  radius: 3pt,
  width: 100%,
)[
  *Tiempo promedio de identificación y pago por estudiante.* \
  *Definición:* tiempo que transcurre desde que el operador inicia la identificación del estudiante hasta que el pago se completa correctamente. \
  *Fórmula:* `duration_ms = payment_completed_at - identification_started_at` \
  `average_duration = SUM(duration_ms de operaciones válidas y completadas) / COUNT(operaciones válidas y completadas)`
]

Una operación es *válida y completada* cuando un mismo `service_id` tiene un `identification_started` y un `payment_completed` posterior. Las atenciones canceladas no entran en el promedio, pero se miden aparte (embudo y errores) para que una mejora del promedio no esconda abandonos.

*Por qué es leading:* si baja el tiempo de cada atención, debería bajar la espera en la fila en las horas pico, que es el valor del producto. El indicador se mueve antes que los resultados rezagados (_lagging_), como la satisfacción o la cantidad de viandas vendidas por franja.

// ---------------------------------------------------------------- 2
= Tracking plan

Los seis eventos los emite el core Rust de la app del cajero, que es donde ocurre la atención. Todos comparten `event_id` (UUID v4), `service_id`, `timestamp` y `data_source` (`cashier_app` o `simulator`); la tabla lista solo lo que cada uno agrega.

#figure(
  table(
    columns: (auto, 1fr, 1.15fr),
    [Evento], [Se genera cuando…], [Propiedades específicas],
    [`identification_started`],
    [Llega el *primer intento de escaneo* de una atención, válido o no, antes de identificar al estudiante.],
    [`payment_method` (siempre `pending`), `operator_id`],

    [`identification_completed`],
    [El sistema identifica correctamente al estudiante: el código corresponde a un pedido existente, abierto y vigente.],
    [`identification_duration_ms`, `identification_method` (`scan` | `manual`), `order_id`\*, `payment_method`\*],

    [`identification_failed` \*\*],
    [Un intento de identificación falla; la atención sigue abierta para reintentar.],
    [`identification_method`, `error_reason` (`invalid_format`, `order_not_found`, `order_already_redeemed`, `order_cancelled`, `order_expired`)],

    [`payment_completed`],
    [Exclusivamente después de que el canje del pedido se confirma en la base de datos.],
    [`transaction_id` (id del pedido), `payment_method`, `amount`, `currency`, `total_duration_ms` (valor de la métrica), `payment_duration_ms`],

    [`payment_failed`],
    [Falla un intento de canje; el pedido no se canjea y la atención sigue abierta.],
    [`payment_method`, `error_reason` (`order_already_redeemed`, `order_not_identified`, `db_error`, `order_cancelled`, `order_expired`, `order_not_found`)],

    [`service_cancelled`],
    [Una atención iniciada termina sin completarse.],
    [`cancellation_reason` (`operator_cancelled`, `student_left`, `no_cash`, `identification_failed`)],
  ),
  caption: [Eventos del tracking plan. \* Propiedad agregada al plan de la cátedra. \*\* Evento agregado.],
  kind: table,
)

*Evento agregado: `identification_failed`.* Sin él, un error de identificación (por ejemplo, un código mal leído) quedaría mezclado con un error de pago, y en el escenario B no se podría saber qué tramo de la atención genera la demora.

== Cambios respecto del plan de la cátedra

Los cambios surgen del flujo por pedidos y del lector de código de barras siempre activo. En ningún caso se modifica la definición de la métrica: sigue midiendo desde que empieza la identificación hasta que el pago se completa.

- *`payment_method = "pending"` en `identification_started`.* El medio de pago lo eligió el estudiante al hacer el pedido en su app; la caja lo conoce recién al escanear. El medio real viaja en `identification_completed` y en `payment_completed`, que es la propiedad que se usa para segmentar la métrica.
- *El inicio es el primer intento de escaneo.* La consigna habla de "Iniciar atención", pero como el lector está siempre activo ese botón no existe. La métrica no incluye el tiempo previo al primer escaneo y sí las lecturas fallidas, el tipeo manual y la espera del cobro en efectivo.
- *Regla de abandono de 60 s.* Si pasan 60 s desde el último intento sin un escaneo válido, la atención se cierra con `service_cancelled` (`identification_failed`) y no entra en el promedio.
- *`payment_completed` con tiempo de procesamiento medido.* Su timestamp es la hora de la solicitud más el tiempo real que tardó el servidor en procesar el canje, de modo que ninguna atención mide 0 ms. Con billetera el dinero ya se descontó al hacer el pedido y el escaneo válido canjea el pedido (pago completado y vianda entregada); con efectivo, el operador confirma tras cobrar.

== Calidad del dato

- `event_id` es la clave primaria: reintentar una inserción no duplica eventos.
- `payment_completed` se emite solo después de que el canje se confirmó; una confirmación rechazada nunca cuenta como completada.
- Un pedido se canjea una sola vez (`UPDATE` condicional y atómico, más `orders.service_id` único): no hay dos `payment_completed` para el mismo pedido.
- Un único reloj (el del core del cajero, en UTC) calcula todas las duraciones.
- Los datos simulados se separan con `data_source = 'simulator'` y `properties.scenario` (`A` o `B`).
- Riesgo aceptado: como la entrega es asincrónica, un cierre abrupto de la app puede perder los eventos que seguían en cola. Afecta a la analítica, no al canje.

// ---------------------------------------------------------------- 3
= Event tracking implementado

*Dónde se emiten.* Todos los eventos salen del core Rust de la app del cajero (`cashier/src-tauri`). Cada transición de la atención (`scan`, `confirm_service`, `cancel_service`, `expire_stale`) llama a `emitter.emit(evento)`. La app del alumno no emite eventos de esta métrica.

*Cómo.* El `Emitter` es un módulo propio que encola el evento en un canal `tokio::mpsc`; una tarea en background lo inserta en la tabla `analytics_events` de PostgreSQL (`event_id`, `event_name`, `service_id`, `occurred_at`, `data_source` y `properties` en JSONB). El canje no espera la escritura del evento, por lo que registrar la métrica no agranda el tiempo medido.

*Cómo se calcula la métrica.* Cuatro vistas SQL (`db/init/03_metrics.sql`) la resuelven:

#figure(
  table(
    columns: (auto, 1fr),
    [Vista], [Contenido],
    [`v_service_durations`],
    [`duration_ms` de cada atención válida y completada: JOIN de `identification_started` con `payment_completed` por `service_id`. Su `payment_method` sale de `payment_completed`.],

    [`v_metric_daily`],
    [Por día y `data_source`: promedio (`SUM/COUNT`, la métrica), p50, p90 y volumen.],

    [`v_service_outcomes`],
    [Embudo: atenciones iniciadas, completadas, canceladas, con errores de identificación y con errores de pago.],

    [`v_error_reasons`], [Desglose de errores y cancelaciones por motivo.],
  ),
  caption: [Vistas de la métrica.],
  kind: table,
)

```sql
-- Métrica: promedio por día, solo uso real
SELECT day, completed_services, avg_duration_ms / 1000.0 AS avg_seconds
FROM v_metric_daily WHERE data_source = 'cashier_app' ORDER BY day;
```

Las mismas cifras se ven en la pestaña *Métricas* de la app del cajero, con un filtro para separar uso real de datos simulados.

// ---------------------------------------------------------------- 4
= Arquitectura (modelo UML)

El modelo UML tiene cuatro diagramas (fuente PlantUML en `docs/uml/`). En todos, el dinero se mueve en un solo lugar por paso: la API descuenta el saldo al crear el pedido y la caja solo canjea el pedido y emite los eventos.

*Componentes.* Dos aplicaciones cliente y una base compartida. La app del alumno (Flutter) habla con una API REST mínima en Rust (axum + sqlx), necesaria porque una app móvil no puede tener credenciales de la base. La app del cajero (Tauri) lleva un core Rust que canjea pedidos y emite eventos de forma asincrónica; el simulador usa ese mismo core.

#figure(
  image("img/components.png", width: 100%),
  caption: [Diagrama de componentes.],
)

*Despliegue.* La PC de caja (lector de código de barras que emula un teclado, app del cajero) y el celular del alumno (Android o Linux) se conectan al servidor del campus, donde corren la API y PostgreSQL 17 en Docker.

*Modelo de datos.* Estudiantes, billeteras, sesiones, pedidos (`orders`, con código `SC-XXXXXX` único y estado `paid`, `pending_cash`, `redeemed` o `cancelled`), movimientos de billetera y `analytics_events`, vinculada al pedido por `service_id`.

#figure(
  grid(
    columns: (1fr, 1.2fr),
    column-gutter: 0.6cm,
    align: bottom,
    image("img/deployment.png", width: 100%), image("img/data-model.png", width: 100%),
  ),
  caption: [Diagramas de despliegue (izquierda) y de modelo de datos (derecha).],
)

*Secuencia.* Recorre el pedido del alumno (billetera o efectivo) y la atención en caja, con el evento que se emite en cada paso. Billetera: un escaneo válido identifica y canjea en la misma operación. Efectivo: el operador cobra y confirma, o cancela con un motivo.

#figure(
  image("img/sequence-order.png", width: 75%),
  caption: [Diagrama de secuencia (a): el alumno hace el pedido en la app (billetera o efectivo).],
)

#figure(
  image("img/sequence-counter.png", width: 100%),
  caption: [Diagrama de secuencia (b): atención en caja y eventos del tracking plan.],
)

== Decisiones de integración de la analítica

#figure(
  table(
    columns: (auto, 1fr),
    [Pregunta], [Respuesta],
    [Herramienta seleccionada],
    [Solución propia sobre PostgreSQL: tabla `analytics_events`, vistas SQL de la métrica y pestaña *Métricas* en la app del cajero.],

    [Mecanismo de integración],
    [Instrumentación en el código del core Rust: cada transición de la atención llama a `emitter.emit(evento)`, que encola el evento; una tarea en background lo persiste.],

    [SDK o API],
    [Ni SDK de terceros ni API HTTP externa. Un módulo propio (`analytics.rs`) hace de "SDK interno", con una API interna de una sola función (`emit`) que escribe directo en la base con sqlx.],

    [Sincrónica o asincrónica],
    [*Asincrónica*: canal `tokio::mpsc` y tarea consumidora; el canje no espera el guardado. Las consultas de la app del alumno a la API son sincrónicas (request/response).],

    [Justificación],
    [(1) La métrica mide tiempo: un registro bloqueante agrandaría el valor medido. (2) La caja debe funcionar sin internet; una herramienta SaaS (PostHog, Mixpanel, Amplitude) suma dependencia externa, cuenta, costo y envío de datos de estudiantes a terceros. (3) Los eventos conviven con `orders` y se cruzan con SQL estándar. (4) Sin sobreingeniería: sin brokers ni ETL; la cola es un canal en memoria. (5) El simulador usa el mismo core y emisor que el uso real.],

    [Atributos de calidad favorecidos],
    [*Performance* (el tracking no suma latencia a la atención; el pago anticipado saca el débito del mostrador). *Disponibilidad* (sin dependencias externas). *Privacidad y seguridad* (los datos no salen del campus). *Integridad* de los datos de negocio (débito y canje con `UPDATE` condicional, saldo con `CHECK >= 0`). *Mantenibilidad* (un solo motor de base, SQL estándar). *Testeabilidad* (reloj inyectable). *Costo* (cero licencias).],

    [Atributos que podrían verse afectados],
    [*Confiabilidad del dato:* un cierre abrupto pierde los eventos en cola (aceptado; `flush()` al cerrar; alternativa: tabla _outbox_). *Consistencia:* `payment_completed` se guarda milisegundos después del canje (eventual; las vistas se consultan en diferido). *Usabilidad del análisis:* sin dashboards ni cohortes listos (se pueden conectar Metabase o Grafana a las vistas). *Escalabilidad:* analítica y transacciones comparten base (suficiente para un comedor). *Portabilidad:* el esquema de eventos es propio, pero simple y exportable.],
  ),
  caption: [Respuestas a los temas de la consigna sobre la arquitectura.],
  kind: table,
)

// ---------------------------------------------------------------- 5
= Funcionalidad mínima implementada

#figure(
  table(
    columns: (auto, auto, 1fr),
    [Pieza], [Tecnología], [Funcionalidad],
    [App del alumno],
    [Flutter + Dart (Android y Linux)],
    [Inicio y cierre de sesión; saldo; carga de saldo mediante una simulación claramente identificada; credencial digital; precio de referencia de la vianda; movimientos; *hacer un pedido* con billetera o efectivo, con su *código de barras* Code128 y el código escrito debajo; *mis pedidos* (fecha, importe y estado); cancelar un pedido no retirado (la billetera se reembolsa); ayuda básica; confirmaciones visuales.],

    [API],
    [Rust (axum + sqlx)],
    [REST mínima solo para la app del alumno: autenticación con token Bearer, saldo, movimientos, carga simulada, `POST /orders` (débito atómico; `409 insufficient_balance` si no alcanza), `GET /orders`, `POST /orders/{id}/cancel` (con reembolso).],

    [App del cajero],
    [Tauri + React/TS + core Rust],
    [Escáner siempre activo, sin botón de inicio. *Billetera:* el escaneo válido canjea automáticamente y solo muestra el aviso de entrega. *Efectivo:* muestra "cobrar" con el nombre y el importe; el operador confirma (Enter o botón) o cancela con un motivo. Errores de identificación (formato, inexistente, vencido, ya canjeado, cancelado), *antidoble canje* (un pedido se canjea una sola vez, también en concurrencia), operaciones recientes y pestaña *Métricas*. Para la demo, botones que simulan el escaneo.],
  ),
  caption: [Funcionalidad implementada por pieza.],
  kind: table,
)

*Pruebas automáticas:* API, 31 pruebas; cajero, 19; app del alumno, 59. Cubren el pedido con billetera (débito atómico, saldo insuficiente, pedidos concurrentes), la cancelación con reembolso, que un pedido se canjee una sola vez (también en paralelo), los motivos de error y los eventos emitidos. La funcionalidad se muestra *en vivo* durante la presentación.

// ---------------------------------------------------------------- 6
= Recopilación de datos

Los datos salen de un *simulador* (`cashier/src-tauri/src/bin/simulate.rs`) que reproduce lo que haría la app del alumno (crear pedidos de billetera y de efectivo) y atiende cada código con el *mismo core del cajero*, de modo que emite los mismos eventos con el mismo emisor asincrónico. Lo único simulado es el reloj (franja pico de 12:00 a 14:30, hora de Argentina) y el comportamiento de las personas: lecturas fallidas seguidas de tipeo manual, errores de tipeo, pedidos vencidos o ya usados, estudiantes que se van y falta de efectivo. Las demoras de cada escenario son rangos propios; el tiempo previo al primer escaneo no se simula porque la métrica no lo mide.

Cada escenario genera 5 días hábiles con 120 atenciones por día. Los eventos quedan con `data_source = 'simulator'` y `properties.scenario = 'A' | 'B'`, separados del uso real (`cashier_app`).

```bash
cd cashier/src-tauri
cargo run --bin simulate -- --reset        # borra solo los datos simulados
cargo run --bin simulate -- --scenario a   # escenario A (desde 2026-11-16)
cargo run --bin simulate -- --scenario b   # escenario B (desde 2026-11-23)
```

// ---------------------------------------------------------------- 7
= Escenarios y toma de decisiones

== Umbrales de decisión

Se definieron antes de mirar los datos. Son una propuesta del equipo; si el TP de Métricas I fijó otra línea base, se reemplazan y las conclusiones no cambian de dirección.

#figure(
  table(
    columns: (1fr, auto, auto),
    [Indicador], [Objetivo], [Alerta],
    [*Tiempo promedio de identificación y pago* (leading)], [≤ 30 s], [> 30 s durante 2 días seguidos],
    [p90 del mismo tiempo], [≤ 45 s], [> 60 s],
    [Tasa de atenciones completadas (guardrail)], [≥ 95 %], [< 90 %],
    [Atenciones con error de identificación], [≤ 5 %], [> 15 %],
  ),
  caption: [Umbrales y guardrail.],
  kind: table,
)

El guardrail es necesario porque el promedio solo incluye atenciones completadas: sin él, una baja podría deberse a que las atenciones problemáticas se cancelan.

== Resultados

Corrida del simulador con el flujo vigente (escáner siempre activo): 5 días hábiles y 120 atenciones por día en cada escenario.

#figure(
  table(
    columns: (1fr, 1fr, 1fr),
    [Indicador], [Escenario A], [Escenario B],
    [Atenciones iniciadas], [600], [600],
    [Completadas], [599 (*99,8 %*)], [536 (*89,3 %*)],
    [Canceladas], [1], [64],
    [*Tiempo promedio identificación + pago*], [*2,5 s*], [*36,8 s*],
    [Rango diario del promedio], [1,9 – 3,5 s], [34,1 – 39,8 s],
    [p90 diario], [12,3 – 16,4 s], [62,8 – 70,6 s],
    [Tramo identificación (promedio)], [0,9 s], [12,8 s],
    [Tramo pago / confirmación (promedio)], [1,6 s], [23,9 s],
    [Atenciones con `identification_failed`], [44 (7,3 %)], [264 (44,0 %)],
    [`payment_failed`], [0], [0],
    [Mix de pago (completadas)], [90 % billetera / 10 % efectivo], [34 % billetera / 66 % efectivo],
    [Identificaciones `manual`], [41 de 599 (7 %)], [234 de 582 (40 %)],
    [Total por medio: billetera / efectivo], [0,9 s / 16,5 s], [11,7 s / 49,8 s],
  ),
  caption: [Resultados de las corridas de los escenarios A y B (`v_metric_daily`, `v_service_outcomes` y consultas sobre `analytics_events`).],
  kind: table,
)

Los tramos se promedian sobre eventos distintos (todas las identificaciones y solo los pagos completados), por lo que la suma puede diferir en una décima del total. El p50 de A es de pocos milisegundos (4 a 41 ms): la mayoría de las atenciones es un pedido de billetera leído a la primera, en el que lo único que se mide es el procesamiento del servidor sobre la base local.

== Escenario A — Los valores van bien

*Lectura.*
- El promedio (2,5 s) está muy por debajo del objetivo de 30 s y es estable (1,9 a 3,5 s por día); el p90 (12,3 a 16,4 s) también cumple su objetivo de 45 s todos los días.
- El guardrail se cumple: se completa el 99,8 %, por lo que el buen promedio *no* se explica por abandonos.
- El 7,3 % de atenciones con error de identificación, casi todas lecturas fallidas (41 `invalid_format`), supera el objetivo de 5 % pero queda lejos de la alerta de 15 %.
- El 90 % de los pedidos es con billetera: en caja solo se escanea y el canje es automático (0,9 s). El efectivo es el segmento más lento (61 atenciones, 16,5 s).

*Decisiones de producto.*
+ *Mantener el flujo de caja actual* (escáner siempre activo, canje automático de billetera) y no invertir en optimizarlo más: pasar de 2,5 s a 2 s no cambia la experiencia del estudiante.
+ *Validar con el _lagging indicator_:* confirmar que baja la espera en la fila y suben las viandas vendidas por franja (se propone medir 2 semanas con muestreo manual de la fila).
+ *Ajustar la meta* a ≤ 10 s para detectar regresiones antes; 30 s quedó demasiado holgado.
+ *Monitorear el efectivo* como próxima oportunidad (10 % de las atenciones, 16,5 s contra 0,9 s de billetera), por ejemplo invitando a pagar por adelantado.
+ *Seguir mirando* el 7,3 % de errores de identificación y el 7 % de identificaciones manuales (13,3 s): son los primeros síntomas que el escenario B muestra amplificados.

== Escenario B — Los valores van mal

*Lectura.*
- El promedio (36,8 s) supera el objetivo y está sobre 30 s todos los días (34,1 a 39,8 s); el p90 (62,8 a 70,6 s) supera la alerta de 60 s todos los días.
- El guardrail también falla: solo el 89,3 % se completa (alerta < 90 %), con 64 cancelaciones (32 `no_cash`, 18 por 60 s sin escaneo válido y 14 `student_left`). El 44,0 % de las atenciones tiene errores de identificación, muy por encima de la alerta de 15 %.
- *¿Dónde se pierde el tiempo?* Separar `identification_failed` y los métodos de identificación muestra que el problema está en los dos tramos:

#figure(
  table(
    columns: (auto, auto, auto, 1fr),
    [Tramo], [A], [B], [Causa observada en los eventos],
    [Identificación],
    [0,9 s],
    [*12,8 s*],
    [El código no se lee y el operador lo tipea: el *40 %* de las identificaciones es `manual` y tarda *31,3 s* contra 0,4 s por `scan`. Las lecturas fallidas son 241 `invalid_format`; el tipeo suma 27 `order_not_found`.],

    [Pago / confirmación],
    [1,6 s],
    [*23,9 s*],
    [*66 % de efectivo* (353 de 536): el pago en efectivo tarda *36,3 s* contra milisegundos en billetera. Además, 32 atenciones se cancelan por `no_cash`.],
  ),
  caption: [Escenario B: diagnóstico por tramo.],
  kind: table,
)

- Hay pedidos que no sirven: 27 `order_expired` y 25 `order_already_redeemed` (52 de los 320 errores de identificación).
- La billetera también es más lenta en B (11,7 s contra 0,9 s), pero su tramo de pago es el mismo: toda la diferencia está en la identificación. La lectura del código es el cuello de botella en ambos medios de pago.

*Decisiones de producto* (priorizadas por impacto esperado y esfuerzo):

#figure(
  table(
    columns: (auto, 1fr, 1.2fr, 1fr, auto),
    [\#], [Hipótesis], [Acción], [Resultado esperado], [Cómo se mide],
    [1],
    [El código no se lee bien en la pantalla del celular (poco brillo, código chico) o el lector es deficiente.],
    [Subir el brillo automáticamente y agrandar el código con mayor contraste en la app; revisar o reemplazar el lector.],
    [`manual` < 10 % (A: 7 %); tramo de identificación < 5 s.],
    [`identification_method` e `identification_duration_ms`],

    [2],
    [Sin lectura, el código `SC-XXXXXX` es difícil de tipear sin errores.],
    [Búsqueda de pedidos abiertos por apellido o legajo en caja.],
    [`order_not_found` ≈ 0; `invalid_format` en baja.],
    [`identification_failed` por `error_reason`],

    [3],
    [El efectivo agrega pasos y se llega sin el importe.],
    [Impulsar el pago anticipado con billetera (beneficio o fila rápida de pedidos pagados); aviso al elegir efectivo y acceso directo a cargar saldo.],
    [Billetera > 60 % (A: 90 %); `no_cash` < 1 %.],
    [`payment_method` y `service_cancelled` por motivo],

    [4],
    [Se muestran pedidos vencidos o ya usados.],
    [En la app, mostrar primero el pedido vigente, marcar los vencidos y retirados, y avisar el vencimiento (23:59).],
    [`order_expired` y `order_already_redeemed` casi nulos (A: 3 en 600).],
    [`identification_failed` por `error_reason`],
  ),
  caption: [Escenario B: hipótesis y acciones.],
  kind: table,
)

*Proceso de decisión.*
+ *Día 0:* se dispara la alerta (promedio > 30 s durante 2 días). Con `v_service_outcomes` y `v_error_reasons` se aísla la causa y se priorizan la acción 1 (mayor peso: 40 % de identificaciones manuales), la 4 (bajo esfuerzo, solo la app) y luego la 3, que ataca el tramo de pago.
+ *Semana 1:* se implementan las acciones 1 y 4 y se compara la semana siguiente contra esta línea base (36,8 s; 89,3 % de completadas). La acción 2 entra si `order_not_found` persiste.
+ *Criterio de éxito:* promedio < 30 s *y* completadas ≥ 95 %. Si el promedio baja pero las completadas no suben, la mejora es falsa (se cancelan las atenciones lentas) y se revisa.
+ *Si no mejora:* se escala la acción 3 y se evalúa una segunda caja en la franja de 12:30 a 13:30.

El escenario A representa el estado al que apuntan estas acciones (7 % manual, 90 % billetera, pocos pedidos vencidos o ya usados, 2,5 s), lo que respalda que las causas identificadas en B explican la diferencia.

== Evolución de las decisiones de producto

Durante el desarrollo se tomaron dos decisiones de producto que se evaluaron con la misma métrica: *canjear automáticamente los pedidos de billetera* tras un escaneo válido (antes el cajero presionaba "Confirmar" también en esos pedidos, ya pagados) y *dejar el escáner siempre activo*, quitando el botón "Iniciar atención".

#figure(
  table(
    columns: (1fr, auto, auto),
    [Etapa (promedio identificación + pago)], [A], [B],
    [Con "Confirmar" también en billetera], [8,9 s], [47,3 s],
    [Con canje automático de billetera], [6,7 s], [43,5 s],
    [Con escáner siempre activo (corrida vigente)], [*2,5 s*], [*36,8 s*],
  ),
  caption: [Evolución del promedio entre corridas del simulador.],
  kind: table,
)

Son corridas distintas del simulador y el modelo de comportamiento cambió con el flujo, por lo que es una *estimación del efecto*, no una medición; debe confirmarse con uso real (`data_source = 'cashier_app'`). Además, parte de la baja de la última decisión *no es una mejora del flujo sino un cambio de dónde empieza la métrica*: ya no cuenta el tiempo entre que el operador abre la atención y el primer escaneo ni la demora del canje automático. Lo que sí mejora es que el operador no tiene ese paso previo. En contrapartida, los errores de identificación suben (en A, de 2,5 % a 7,3 %), porque las lecturas fallidas ahora son eventos `identification_failed` que antes ocurrían fuera del sistema.

// ---------------------------------------------------------------- 8
= Conclusiones

- Se eligió como _leading indicator_ el *tiempo promedio de identificación y pago por estudiante* y se lo instrumentó con seis eventos, incluido `identification_failed`, que permite distinguir los errores de identificación de los de pago. Los cambios respecto del plan de la cátedra están documentados y no alteran el significado de la métrica.
- La analítica es una solución propia sobre PostgreSQL con entrega *asincrónica* (canal `tokio::mpsc`): favorece la performance, la disponibilidad y la privacidad, a costa de aceptar la posible pérdida de eventos en cola ante un cierre abrupto.
- La funcionalidad mínima cubre el recorrido completo: pedido y código de barras en la app del alumno, API, y canje en caja con antidoble canje. Los datos de los escenarios salen del mismo core que el uso real.
- *Escenario A:* 2,5 s de promedio y 99,8 % de atenciones completadas; se mantiene el flujo y se propone una meta más exigente (≤ 10 s).
- *Escenario B:* 36,8 s, p90 sobre la alerta y solo 89,3 % de completadas. Los eventos ubican las causas en la lectura del código (40 % de identificaciones manuales) y en el efectivo (66 % del mix), y de ahí salen las acciones priorizadas.
- Todas las cifras provienen del simulador: el siguiente paso es confirmarlas con uso real (`cashier_app`) y contrastarlas con el _lagging indicator_.
