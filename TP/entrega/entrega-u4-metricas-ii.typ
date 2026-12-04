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

*Línea base:* según el TP de Métricas I, el proceso actual (DNI + efectivo + ticket) tarda aproximadamente *40 s* por estudiante.

*Por qué es leading:* si baja el tiempo de cada atención, debería bajar la espera en la fila en las horas pico, que es el valor del producto. El indicador se mueve antes que los resultados rezagados (_lagging_), como la satisfacción o la cantidad de viandas vendidas por franja.

// ---------------------------------------------------------------- 2
= Tracking plan

Los seis eventos los registra la app del cajero, que es donde ocurre la atención. Todos comparten `event_id` (identificador único), `service_id`, `timestamp` y `data_source` (`cashier_app` o `simulator`); la tabla lista solo lo que cada uno agrega.

#figure(
  table(
    columns: (auto, 1fr, 1.15fr),
    [Evento], [Se genera cuando…], [Propiedades específicas],
    [`identification_started`],
    [Llega el *primer intento de escaneo* de una atención, válido o no, antes de identificar al estudiante. La atención empieza en ese momento.],
    [`payment_method` (siempre `pending`: el medio de pago se conoce al identificar el pedido), `operator_id`],

    [`identification_completed`],
    [El sistema identifica correctamente al estudiante: el código corresponde a un pedido existente, abierto y vigente.],
    [`identification_duration_ms`, `identification_method` (`scan` | `manual`), `order_id`, `payment_method`],

    [`identification_failed`],
    [Un intento de identificación falla; la atención sigue abierta para reintentar.],
    [`identification_method`, `error_reason` (`invalid_format`, `order_not_found`, `order_already_redeemed`, `order_cancelled`, `order_expired`)],

    [`payment_completed`],
    [Exclusivamente después de que el sistema termina de procesar el canje del pedido y lo confirma. Con billetera el dinero ya se descontó al hacer el pedido y el escaneo válido lo canjea; con efectivo, el operador confirma tras cobrar.],
    [`transaction_id` (id del pedido), `payment_method`, `amount`, `currency`, `total_duration_ms` (valor de la métrica), `payment_duration_ms`],

    [`payment_failed`],
    [Falla un intento de canje; el pedido no se canjea y la atención sigue abierta.],
    [`payment_method`, `error_reason` (`order_already_redeemed`, `order_not_identified`, `db_error`, `order_cancelled`, `order_expired`, `order_not_found`)],

    [`service_cancelled`],
    [Una atención iniciada termina sin completarse; también cuando pasan 60 s desde el último intento sin un escaneo válido.],
    [`cancellation_reason` (`operator_cancelled`, `student_left`, `no_cash`, `identification_failed`)],
  ),
  caption: [Eventos del tracking plan.],
  kind: table,
)

El evento `identification_failed` distingue los errores de identificación (por ejemplo, un código mal leído) de los errores de pago. Sin él, ambos quedarían mezclados y en el escenario B no se podría saber qué tramo de la atención genera la demora.

== Calidad del dato

- Cada evento tiene un identificador único: reintentar su registro no lo duplica.
- `payment_completed` se registra solo después de confirmado el canje; una confirmación rechazada nunca cuenta como completada.
- Un pedido se canjea una sola vez, por lo que no hay dos `payment_completed` para el mismo pedido.
- Un único reloj (el de la app del cajero) calcula todas las duraciones.
- Los datos simulados se separan con `data_source = 'simulator'` y la propiedad `scenario` (`A` o `B`).
- Limitación: como el registro es en segundo plano, un cierre abrupto de la app puede perder los últimos eventos pendientes. Afecta a la analítica, no a los pedidos.

// ---------------------------------------------------------------- 3
= Event tracking implementado

La app del cajero registra como un evento cada paso de una atención: el primer escaneo, la identificación del pedido, el cobro, los errores y las cancelaciones. Los eventos se guardan en la base de datos del propio proyecto, en segundo plano, de modo que registrarlos no demora la atención ni agranda el tiempo que se mide. La app del alumno no registra eventos de esta métrica.

La métrica se calcula a partir de esos eventos: para cada atención completada se toma el tiempo entre el primer escaneo y el pago completado, y se promedia por día. Junto con el promedio se obtienen la cantidad de atenciones, el embudo (iniciadas, completadas y canceladas) y los motivos de error.

Los resultados se muestran en la pestaña *Métricas* de la app del cajero, con un filtro que separa el uso real de los datos simulados.

// ---------------------------------------------------------------- 4
= Arquitectura (modelo UML)

El modelo UML se compone de seis diagramas: la arquitectura de cada aplicación, el despliegue, el modelo de datos y dos secuencias. El dinero se mueve en un solo lugar por paso: la API descuenta el saldo al crear el pedido, y la caja solo canjea el pedido y registra los eventos.

*Arquitectura de cada aplicación.* La app del alumno consulta una API REST mínima, necesaria porque una app móvil no puede tener credenciales de la base de datos. La app del cajero trabaja directamente sobre la base: su núcleo canjea pedidos y registra los eventos en segundo plano, y un tablero de métricas los muestra.

#figure(
  image("img/arch-student.png", width: 100%),
  caption: [Arquitectura de la app del alumno.],
)

#figure(
  image("img/arch-cashier.png", width: 66%),
  caption: [Arquitectura de la app del cajero.],
)

*Despliegue.* La PC de caja (con el lector de código de barras y la app del cajero) y el celular del alumno (Android o Linux) se conectan al servidor del campus, donde corren la API y la base de datos PostgreSQL.

*Modelo de datos.* Estudiantes, billeteras, pedidos (con código único `SC-XXXXXX` y estado pagado, pendiente de cobro, canjeado o cancelado), movimientos de billetera y eventos de analítica, vinculados al pedido por la atención.

#figure(
  grid(
    columns: (1fr, 1.15fr),
    column-gutter: 0.6cm,
    align: bottom,
    image("img/deployment.png", width: 100%), image("img/data-model.png", width: 100%),
  ),
  caption: [Diagramas de despliegue (izquierda) y de modelo de datos (derecha).],
)

*Secuencia.* Recorre el pedido del alumno (billetera o efectivo) y la atención en caja, con el evento que se registra en cada paso. Billetera: un escaneo válido identifica y canjea en la misma operación. Efectivo: el operador cobra y confirma, o cancela con un motivo.

#figure(
  image("img/sequence-order.png", width: 58%),
  caption: [Diagrama de secuencia (a): el alumno hace el pedido en la app (billetera o efectivo).],
)

#figure(
  image("img/sequence-counter.png", height: 15.5cm),
  caption: [Diagrama de secuencia (b): atención en caja y eventos del tracking plan.],
)

== Decisiones de integración de la analítica

#figure(
  table(
    columns: (auto, 1fr),
    [Pregunta], [Respuesta],
    [Herramienta seleccionada],
    [Solución propia sobre la base de datos PostgreSQL del proyecto, con un tablero de métricas en la app del cajero.],

    [Mecanismo de integración],
    [Instrumentación en el código de la app del cajero: cada paso de la atención genera un evento que se registra.],

    [SDK o API],
    [Sin SDK de terceros: un módulo propio de registro de eventos, que guarda los eventos directamente en la base de datos.],

    [Sincrónica o asincrónica],
    [*Asincrónica*: el registro se hace en segundo plano y no demora la atención. Las consultas de la app del alumno a la API son sincrónicas (pedido y respuesta).],

    [Justificación],
    [(1) La métrica mide tiempo: un registro que demore agrandaría el valor medido. (2) La caja debe funcionar sin internet; una herramienta de analítica externa suma dependencia, cuenta, costo y envío de datos de estudiantes a terceros. (3) Los eventos conviven con los pedidos y se cruzan con consultas estándar. (4) Sin sobreingeniería: no hay intermediarios ni procesos de carga adicionales. (5) El simulador usa el mismo núcleo y el mismo registro que el uso real.],

    [Atributos de calidad favorecidos],
    [*Performance* (el registro no suma demora a la atención; el pago anticipado saca el cobro del mostrador). *Disponibilidad* (sin dependencias externas). *Privacidad y seguridad* (los datos no salen del campus). *Integridad* (el descuento del saldo y el canje se hacen en una sola operación, sin cobros duplicados). *Mantenibilidad* (un solo motor de base de datos). *Testeabilidad* (el tiempo puede simularse en las pruebas). *Costo* (cero licencias).],

    [Atributos que podrían verse afectados],
    [*Confiabilidad del dato:* un cierre abrupto pierde los eventos pendientes. *Consistencia:* `payment_completed` queda guardado milisegundos después del canje, por lo que las métricas se consultan en diferido. *Usabilidad del análisis:* el tablero propio no incluye cohortes ni segmentaciones avanzadas. *Escalabilidad:* analítica y pedidos comparten base, algo suficiente para un comedor. *Portabilidad:* el esquema de eventos es propio, pero simple y exportable.],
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
    [Inicio y cierre de sesión; saldo; carga de saldo mediante una simulación claramente identificada; credencial digital; precio de referencia de la vianda; movimientos; *hacer un pedido* con billetera o efectivo, con su *código de barras* y el código escrito debajo; *mis pedidos* (fecha, importe y estado); cancelar un pedido no retirado (la billetera se reembolsa); ayuda básica; confirmaciones visuales.],

    [API],
    [Rust],
    [Servicio REST mínimo solo para la app del alumno: autenticación, saldo, movimientos, carga simulada, creación de pedidos (con descuento del saldo en una sola operación y error si el saldo no alcanza), consulta de pedidos y cancelación con reembolso.],

    [App del cajero],
    [Tauri + React/TS + núcleo en Rust],
    [Lector siempre activo, sin botón de inicio. *Billetera:* el escaneo válido canjea automáticamente y solo muestra el aviso de entrega. *Efectivo:* muestra "cobrar" con el nombre y el importe; el operador confirma (Enter o botón) o cancela con un motivo. Errores de identificación (formato, inexistente, vencido, ya canjeado, cancelado), *antidoble canje* (un pedido se canjea una sola vez, también en concurrencia), operaciones recientes y pestaña *Métricas*. Para la demo, botones que simulan el escaneo.],
  ),
  caption: [Funcionalidad implementada por pieza.],
  kind: table,
)

*Pruebas automáticas:* API, 31 pruebas; cajero, 19; app del alumno, 59. Cubren el pedido con billetera (descuento atómico, saldo insuficiente, pedidos simultáneos), la cancelación con reembolso, que un pedido se canjee una sola vez (también en paralelo), los motivos de error y los eventos registrados.

// ---------------------------------------------------------------- 6
= Recopilación de datos

Los datos salen de un *simulador* que reproduce lo que haría la app del alumno (crear pedidos de billetera y de efectivo) y atiende cada código con el *mismo núcleo de la app del cajero*, de modo que registra los mismos eventos con el mismo registro en segundo plano. Lo único simulado es el reloj (franja pico de 12:00 a 14:30, hora de Argentina) y el comportamiento de las personas: lecturas fallidas seguidas de tipeo manual, errores de tipeo, pedidos vencidos o ya usados, estudiantes que se van y falta de efectivo. Las demoras de cada escenario se definen por rangos; el tiempo previo al primer escaneo no se simula porque la métrica no lo mide.

Cada escenario genera 5 días hábiles con 120 atenciones por día: el escenario A corresponde a la semana del 16/11/2026 y el B a la del 23/11/2026. Los eventos quedan con `data_source = 'simulator'` y la propiedad `scenario` (`A` o `B`), separados del uso real (`cashier_app`).

// ---------------------------------------------------------------- 7
= Escenarios y toma de decisiones

== Umbrales de decisión

La meta del indicador se evalúa sobre el promedio diario y se compara también con la línea base del TP de Métricas I: el proceso actual (DNI + efectivo + ticket) tarda aproximadamente 40 s por estudiante.

#figure(
  table(
    columns: (1fr, auto, auto, auto),
    [Indicador], [Línea base], [Objetivo], [Alerta],
    [*Tiempo promedio de identificación y pago* (leading, promedio diario)], [≈ 40 s], [≤ 10 s], [> 15 s],
    [Atenciones completadas (guardrail)], [–], [≥ 95 %], [< 90 %],
    [Atenciones con error de identificación (guardrail)], [–], [≤ 5 %], [> 15 %],
  ),
  caption: [Línea base, objetivo y alerta de cada indicador.],
  kind: table,
)

Los guardrails son necesarios porque el promedio solo incluye atenciones completadas: sin ellos, una baja podría deberse a que las atenciones problemáticas se cancelan.

== Resultados

Corrida del simulador con el flujo vigente: 5 días hábiles y 120 atenciones por día en cada escenario.

#figure(
  table(
    columns: (1fr, 1fr, 1fr),
    [Indicador], [Escenario A], [Escenario B],
    [Atenciones iniciadas], [600], [600],
    [Completadas], [599 (*99,8 %*)], [536 (*89,3 %*)],
    [Canceladas], [1], [64],
    [*Tiempo promedio identificación + pago*], [*2,5 s*], [*36,8 s*],
    [Diferencia contra la línea base (≈ 40 s)], [≈ 94 % menos], [≈ 8 % menos],
    [Rango diario del promedio], [1,9 – 3,5 s], [34,1 – 39,8 s],
    [p90 diario (dato observado)], [12,3 – 16,4 s], [62,8 – 70,6 s],
    [Tramo identificación (promedio)], [0,9 s], [12,8 s],
    [Tramo pago / confirmación (promedio)], [1,6 s], [23,9 s],
    [Atenciones con `identification_failed`], [44 (7,3 %)], [264 (44,0 %)],
    [`payment_failed`], [0], [0],
    [Mix de pago (completadas)], [90 % billetera / 10 % efectivo], [34 % billetera / 66 % efectivo],
    [Identificaciones `manual`], [41 de 599 (7 %)], [234 de 582 (40 %)],
    [Total por medio: billetera / efectivo], [0,9 s / 16,5 s], [11,7 s / 49,8 s],
  ),
  caption: [Resultados de las corridas de los escenarios A y B.],
  kind: table,
)

Los tramos se promedian sobre eventos distintos (todas las identificaciones y solo los pagos completados), por lo que la suma puede diferir en una décima del total. El p50 de A es de pocos milisegundos (4 a 41 ms): la mayoría de las atenciones es un pedido de billetera leído a la primera, donde solo se mide el procesamiento del sistema.

== Escenario A — Los valores van bien

*Lectura.*
- El promedio (2,5 s) cumple el objetivo de ≤ 10 s todos los días (1,9 a 3,5 s) y está muy por debajo de la línea base de 40 s (≈ 94 % menos). El p90 observado (12,3 a 16,4 s) también queda muy por debajo de los 40 s.
- Los guardrails se cumplen: se completa el 99,8 % (objetivo ≥ 95 %), por lo que el buen promedio *no* se explica por abandonos.
- El 7,3 % de atenciones con error de identificación, casi todas lecturas fallidas (41 `invalid_format`), supera el objetivo de 5 % pero queda lejos de la alerta de 15 %.
- El 90 % de los pedidos es con billetera: en caja solo se escanea y el canje es automático (0,9 s). El efectivo es el segmento más lento (61 atenciones, 16,5 s).

*Decisiones de producto.*
+ *Mantener el flujo de caja actual* (lector siempre activo, canje automático de billetera) y no invertir en optimizarlo más: pasar de 2,5 s a 2 s no cambia la experiencia del estudiante.
+ *Atender el efectivo* como próxima oportunidad (10 % de las atenciones, 16,5 s contra 0,9 s de billetera), por ejemplo invitando a pagar por adelantado.
+ *Dar seguimiento* al 7,3 % de errores de identificación y al 7 % de identificaciones manuales (13,3 s): son los primeros síntomas que el escenario B muestra amplificados.

== Escenario B — Los valores van mal

*Lectura.*
- El promedio (36,8 s) supera la alerta de 15 s todos los días (34,1 a 39,8 s) y mejora apenas la línea base de 40 s (≈ 8 % menos, unos 3 s por estudiante): en B el producto no entrega su valor. El p90 observado (62,8 a 70,6 s) supera incluso la línea base.
- Los guardrails también fallan: solo el 89,3 % se completa (alerta < 90 %), con 64 cancelaciones (32 `no_cash`, 18 por 60 s sin escaneo válido y 14 `student_left`). El 44,0 % de las atenciones tiene errores de identificación, muy por encima de la alerta de 15 %.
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
+ *Día 0:* se dispara la alerta (promedio diario > 15 s). Con el embudo y el desglose de errores por motivo se aísla la causa y se priorizan la acción 1 (mayor peso: 40 % de identificaciones manuales), la 4 (bajo esfuerzo, solo la app) y luego la 3, que ataca el tramo de pago.
+ *Semana 1:* se implementan las acciones 1 y 4 y se compara la semana siguiente contra los valores de esta corrida (36,8 s; 89,3 % de completadas). La acción 2 entra si `order_not_found` persiste.
+ *Criterio de éxito:* promedio ≤ 10 s *y* completadas ≥ 95 %. Si el promedio baja pero las completadas no suben, la mejora es falsa (se cancelan las atenciones lentas) y se revisa.
+ *Si no mejora:* se escala la acción 3 y se evalúa una segunda caja en la franja de 12:30 a 13:30.

El escenario A representa el estado al que apuntan estas acciones (7 % manual, 90 % billetera, pocos pedidos vencidos o ya usados, 2,5 s), lo que respalda que las causas identificadas en B explican la diferencia.

// ---------------------------------------------------------------- 8
= Conclusiones

- Se eligió como _leading indicator_ el *tiempo promedio de identificación y pago por estudiante* y se lo instrumentó con seis eventos, incluido `identification_failed`, que permite distinguir los errores de identificación de los de pago.
- La analítica es una solución propia sobre PostgreSQL con registro *asincrónico*: favorece la performance, la disponibilidad y la privacidad, a costa de aceptar la posible pérdida de eventos pendientes ante un cierre abrupto.
- La funcionalidad mínima cubre el recorrido completo: pedido y código de barras en la app del alumno, API, y canje en caja con antidoble canje. Los datos de los escenarios salen del mismo núcleo que el uso real.
- *Escenario A:* 2,5 s de promedio (objetivo ≤ 10 s, línea base de 40 s) y 99,8 % de atenciones completadas; se mantiene el flujo actual.
- *Escenario B:* 36,8 s de promedio, por encima de la alerta de 15 s y casi igual a la línea base de 40 s, con solo 89,3 % de completadas. Los eventos ubican las causas en la lectura del código (40 % de identificaciones manuales) y en el efectivo (66 % del mix), y de ahí salen las acciones priorizadas.
