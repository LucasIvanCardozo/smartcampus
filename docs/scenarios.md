# Escenarios y toma de decisiones de producto

## Cómo se recopilaron los datos

Los datos salen del **simulador** (`cashier/src-tauri/src/bin/simulate.rs`). El simulador hace lo que haría la app del alumno (crea pedidos de billetera, con su débito y su movimiento, y pedidos en efectivo) y después usa **el mismo core del cajero** que la app: cada código que llega al lector (o que el operador tipea) entra por `scan`, que abre la atención en el primer intento, registra los intentos fallidos dentro de la misma atención, canjea solos los pedidos de billetera y deja los de efectivo esperando la confirmación del operador (o su cancelación); las atenciones abandonadas las cierra `expire_stale` a los 60 s del último intento. Por eso emite los mismos eventos con el mismo emisor asincrónico. Lo único simulado es el reloj (franja pico de 12:00 a 14:30, hora de Argentina) y el comportamiento de las personas: el primer intento es la llegada del estudiante al lector; lecturas fallidas (el lector tira basura o un código cortado) tras las cuales el operador tipea el código, errores de tipeo, pedidos vencidos o ya usados, estudiantes que se van, falta de efectivo. Las demoras de las personas (leer, tipear, contar el vuelto) son rangos propios de cada escenario; lo que no se simula es el tiempo previo al primer escaneo, porque la métrica no lo mide. Tras abandonar una atención el simulador espera 61 s antes de atender al siguiente (para que el siguiente estudiante no se mezcle con la atención abandonada); esa espera no entra en la métrica. Los eventos quedan con `data_source = 'simulator'` y `properties.scenario = 'A' | 'B'`, separados del uso real (`cashier_app`).

```bash
cd cashier/src-tauri
cargo run --bin simulate -- --reset          # borra solo los datos simulados
cargo run --bin simulate -- --scenario a     # 5 días hábiles desde 2026-11-16, 120 atenciones por día
cargo run --bin simulate -- --scenario b     # 5 días hábiles desde 2026-11-23
```

Las consultas de este documento usan las vistas `v_metric_daily`, `v_service_outcomes` y `v_error_reasons`, más consultas directas sobre `analytics_events`. Las mismas cifras se ven en la pestaña **Métricas** de la app del cajero.

## Umbrales de decisión (definidos antes de mirar los datos)

| Indicador | Objetivo | Alerta |
|---|---|---|
| **Tiempo promedio de identificación y pago** (leading) | ≤ 30 s | > 30 s durante 2 días seguidos |
| p90 del mismo tiempo | ≤ 45 s | > 60 s |
| Tasa de atenciones completadas (guardrail) | ≥ 95 % | < 90 % |
| Atenciones con error de identificación | ≤ 5 % | > 15 % |

> Supuesto: los umbrales son una propuesta del equipo. Si el TP de Métricas I fijó una línea base o una meta distinta, se reemplazan acá; las conclusiones no cambian de dirección.

El guardrail es necesario porque el promedio **solo incluye atenciones completadas**. Sin él, una baja del promedio podría deberse a que las atenciones problemáticas se cancelan en lugar de completarse.

## Resultados

Corrida del simulador con el flujo de escáner siempre activo (S10): `--reset`, `--scenario a`, `--scenario b`, 5 días hábiles y 120 atenciones por día en cada escenario.

| Indicador | Escenario A | Escenario B |
|---|---|---|
| Atenciones iniciadas | 600 | 600 |
| Completadas | 599 (**99,8 %**) | 536 (**89,3 %**) |
| Canceladas | 1 | 64 |
| **Tiempo promedio identificación + pago** | **2,5 s** | **36,8 s** |
| Rango diario del promedio | 1,9 – 3,5 s | 34,1 – 39,8 s |
| p90 diario | 12,3 – 16,4 s | 62,8 – 70,6 s |
| Tramo identificación (promedio) | 0,9 s | 12,8 s |
| Tramo pago / confirmación (promedio) | 1,6 s | 23,9 s |
| `identification_failed` | 45 eventos en 44 atenciones (7,3 %) | 320 eventos en 264 atenciones (44,0 %) |
| `payment_failed` | 0 | 0 |
| Mix de pago (completadas) | 90 % billetera (538) / 10 % efectivo (61) | 34 % billetera (183) / 66 % efectivo (353) |
| Identificaciones `manual` | 41 de 599 (7 %) | 234 de 582 (40 %) |

Los tramos se promedian sobre eventos distintos (todas las identificaciones y solo los pagos completados), por eso la suma puede diferir en una décima del total. El tramo de identificación va desde el **primer intento de escaneo** hasta la identificación correcta; el de pago, desde esa identificación hasta el canje. Las atenciones con error de identificación salen de `v_service_outcomes` (`with_identification_errors`).

Detalle diario (`SELECT * FROM v_metric_daily WHERE data_source = 'simulator'`):

| Día | Escenario | Completadas | Promedio | p50 | p90 |
|---|---|---|---|---|---|
| 2026-11-16 | A | 120 | 1,9 s | 4 ms | 12,3 s |
| 2026-11-17 | A | 120 | 2,5 s | 4 ms | 13,0 s |
| 2026-11-18 | A | 119 | 2,7 s | 41 ms | 14,0 s |
| 2026-11-19 | A | 120 | 3,5 s | 38 ms | 16,4 s |
| 2026-11-20 | A | 120 | 2,1 s | 4 ms | 12,4 s |
| 2026-11-23 | B | 111 | 36,1 s | 34,4 s | 62,8 s |
| 2026-11-24 | B | 108 | 36,6 s | 32,8 s | 67,8 s |
| 2026-11-25 | B | 109 | 39,8 s | 37,8 s | 69,4 s |
| 2026-11-26 | B | 106 | 37,4 s | 33,4 s | 70,6 s |
| 2026-11-27 | B | 102 | 34,1 s | 33,8 s | 63,9 s |

El p50 de A es de pocos milisegundos (4 a 41 ms) porque la mayoría de las atenciones es un pedido de billetera leído a la primera: el escaneo identifica y canjea en una sola operación, y lo que se mide es el tiempo que tarda el servidor en procesarla (en el simulador, el tiempo real de la base de datos local; en producción sumaría la latencia de red).

Por medio de pago (atenciones completadas; el medio sale de `payment_completed`, porque `identification_started` siempre dice `pending`):

| Escenario | Medio | Completadas | Tiempo total promedio | Tramo de pago promedio |
|---|---|---|---|---|
| A | Efectivo | 61 | 16,5 s | 15,8 s |
| A | Billetera | 538 | 0,9 s | 18 ms |
| B | Efectivo | 353 | 49,8 s | 36,3 s |
| B | Billetera | 183 | 11,7 s | 3 ms |

Por método de identificación (`identification_completed`):

| Escenario | Método | Identificaciones | Duración promedio |
|---|---|---|---|
| A | `manual` | 41 | 13,3 s |
| A | `scan` | 558 | 0,0 s |
| B | `manual` | 234 | 31,3 s |
| B | `scan` | 348 | 0,4 s |

Un escaneo válido al primer intento tiene identificación 0,0 s porque ese mismo intento abre la atención; el tiempo de procesamiento del servidor se registra en el canje (`payment_completed`).

Errores y cancelaciones por motivo (consulta por escenario sobre `analytics_events`; `v_error_reasons` da el mismo desglose sumando los dos escenarios):

| Evento | Motivo | A | B |
|---|---|---|---|
| `identification_failed` | `invalid_format` | 41 | 241 |
| `identification_failed` | `order_not_found` | 1 | 27 |
| `identification_failed` | `order_expired` | 3 | 27 |
| `identification_failed` | `order_already_redeemed` | 0 | 25 |
| `service_cancelled` | `identification_failed` (60 s sin escaneo válido) | 1 | 18 |
| `service_cancelled` | `no_cash` | 0 | 32 |
| `service_cancelled` | `student_left` | 0 | 14 |

---

## Efecto de quitar "Confirmar" en billetera (decisión de producto S9)

Cifras de la corrida de esa decisión (el cajero todavía tenía el botón "Iniciar atención"). Antes, el cajero tenía que presionar "Confirmar" también en los pedidos de billetera, que ya están pagados. La decisión de producto fue **canjearlos automáticamente tras un escaneo válido** y dejar "Confirmar" solo para efectivo. La métrica no cambia de definición, así que el efecto se ve directamente en los mismos indicadores:

| Indicador | A antes | A con S9 | B antes | B con S9 |
|---|---|---|---|---|
| **Promedio identificación + pago** | 8,9 s | **6,7 s** | 47,3 s | **43,5 s** |
| Billetera: tiempo total | 7,0 s | **4,1 s** | 27,3 s | **19,5 s** |
| Billetera: tramo de pago | 2,9 s | **0,4 s** | 8,0 s | **0,4 s** |
| Efectivo: tiempo total | 20,1 s | 19,9 s | 56,8 s | 54,7 s |

- Se mueve lo que se esperaba: el tramo de pago en billetera cae a 0,4 s (solo la ida y vuelta del sistema) y efectivo casi no cambia.
- El promedio baja −2,2 s en A (−25 %) y −3,8 s en B (−8 %). En B pesa menos porque su tiempo está sobre todo en la identificación manual y en el efectivo, que esta decisión no toca.
- Cómo leerlo: "antes" y "con S9" son corridas distintas del simulador, y el simulador suponía que después de un escaneo válido de billetera no hay abandono ni demora. Por eso la comparación es una **estimación del efecto**, no una medición; hay que confirmarla con uso real (`data_source = 'cashier_app'`).

## Efecto de dejar el escáner siempre activo (decisión de producto S10)

Antes, el operador presionaba "Iniciar atención" y recién ahí se identificaba el pedido. La decisión fue **quitar el botón**: el lector está siempre activo, la atención nace con el primer escaneo (válido o no), el cajero no toca ningún botón en billetera, y en efectivo solo confirma (Enter) o cancela. El cambio de la métrica está documentado en el [tracking plan](tracking-plan.md#1-identification_started): ahora mide desde el **primer escaneo** hasta la entrega. "Antes" son las cifras de la corrida con S9; "ahora" es la corrida de este documento.

| Indicador | A antes | A ahora | B antes | B ahora |
|---|---|---|---|---|
| **Promedio identificación + pago** | 6,7 s | **2,5 s** | 43,5 s | **36,8 s** |
| Billetera: tiempo total | 4,1 s | **0,9 s** | 19,5 s | **11,7 s** |
| Efectivo: tiempo total | 19,9 s | 16,5 s | 54,7 s | 49,8 s |
| Completadas | 98,5 % | 99,8 % | 88,2 % | 89,3 % |
| Atenciones con error de identificación | 2,5 % | 7,3 % | 15,2 % | 44,0 % |
| Identificaciones `manual` | 5 % | 7 % | 38 % | 40 % |

- El promedio baja −4,2 s en A (−63 %) y −6,7 s en B (−15 %). La billetera pasa a menos de 1 s en A porque el escaneo identifica y canjea en el mismo paso.
- Parte de la baja **no es una mejora del flujo sino un cambio de dónde empieza a contar la métrica**: ya no cuenta el tiempo entre que el operador abre la atención y el primer escaneo (en el modelo anterior, 2 a 4 s en A y 4 a 9 s en B), ni la demora del canje automático (0,2 a 0,6 s). Lo que sí mejora de verdad es que el operador ya no tiene ese paso previo.
- Lo que la métrica ahora captura mejor: las lecturas fallidas y el tipeo manual cuentan **desde el primer intento**, así que son los que explican el tiempo en B. Por la misma razón los errores de identificación suben (en A de 2,5 % a 7,3 %): los intentos fallidos de lectura ahora son eventos `identification_failed` que antes ocurrían fuera del sistema. Ese 7,3 % de A supera el objetivo de 5 % y está lejos de la alerta de 15 %.
- Las atenciones abandonadas se cierran solas a los 60 s: 1 en A y 18 en B (`service_cancelled` con motivo `identification_failed`).
- Cómo leerlo: igual que en S9, "antes" y "ahora" son corridas distintas del simulador, y el modelo de comportamiento cambió con el flujo (el primer intento es la llegada al lector, y una lectura fallida es un intento visible). Es una **estimación del efecto**, no una medición; hay que confirmarla con uso real (`data_source = 'cashier_app'`).

---

## Escenario A — Los valores van bien

**Lectura:**
- El promedio (2,5 s) está muy por debajo del objetivo de 30 s y es estable día a día (1,9 a 3,5 s).
- El p90 (12,3 a 16,4 s) está por debajo del objetivo de 45 s todos los días: tampoco hay una cola larga de atenciones lentas.
- El guardrail se cumple: el 99,8 % de las atenciones se completa, así que el buen promedio **no** se explica por abandonos. El 7,3 % de las atenciones tiene algún error de identificación, casi todos lecturas fallidas (41 `invalid_format`); supera el objetivo de 5 % pero queda lejos de la alerta de 15 %.
- El 90 % de los pedidos es con billetera, ya pagado desde la app: en caja solo se escanea y el canje es automático (0,9 s en total). El código de barras se lee casi siempre: 558 de 599 identificaciones fueron por `scan`, y 41 por `manual` (7 %, 13,3 s de promedio).
- El efectivo es el segmento más lento: 61 atenciones con 16,5 s en total y 15,8 s en el tramo de pago.

**Decisiones de producto:**
1. **Mantener el flujo actual de caja** (escáner siempre activo, canje automático de billetera) y no invertir en optimizarlo más. Pasar de 2,5 s a 2 s no le cambia la experiencia al estudiante.
2. **Validar el impacto con el lagging indicator.** El leading mejoró (de 8,9 s a 6,7 s al quitar "Confirmar" en billetera, y a 2,5 s con el escáner siempre activo, aunque esto último incluye el cambio de dónde empieza a contar la métrica); ahora hay que confirmar que baja el tiempo de espera en la fila y que suben las viandas vendidas por franja. Se propone medir 2 semanas con muestreo manual de la fila.
3. **Ajustar la meta:** bajar el objetivo a ≤ 10 s para detectar regresiones antes, ya que 30 s quedó demasiado holgado.
4. **Monitorear el segmento de efectivo como próxima oportunidad:** 10 % de las atenciones completadas pero 16,5 s contra 0,9 s de billetera. Es el primer lugar donde buscar mejoras si hay que seguir bajando el tiempo (por ejemplo, invitar a pagar por adelantado con billetera).
5. Seguir mirando el 7,3 % de atenciones con error de identificación y el 7 % de identificaciones manuales (13,3 s). Hoy son bajos, pero son los primeros síntomas que dispara el escenario B.

---

## Escenario B — Los valores van mal

**Lectura:**
- El promedio (36,8 s) supera el objetivo y está por encima de 30 s todos los días (34,1 a 39,8 s). El p90 (62,8 a 70,6 s) supera la alerta de 60 s todos los días. El canje automático de billetera y el escáner siempre activo mejoraron el promedio (47,3 s en la primera corrida), pero no alcanza.
- El guardrail también falla: solo el 89,3 % se completa (alerta < 90 %), con 64 cancelaciones. Las atenciones con error de identificación (44,0 %) superan por mucho la alerta de 15 %.
- **¿Dónde se pierde el tiempo?** Gracias a separar `identification_failed` y los métodos de identificación, sabemos que el problema está en los dos tramos:

| Tramo | A | B | Causa observada en los eventos |
|---|---|---|---|
| Identificación | 0,9 s | **12,8 s** | El código de barras no se lee y el operador lo tipea: el **40 %** de las identificaciones es `manual` (234 de 582) y tarda **31,3 s** contra 0,4 s por `scan`. Esa minoría concentra casi todo el tiempo de identificación. Las lecturas fallidas son 241 `invalid_format` y el tipeo suma 27 `order_not_found` (código mal escrito) |
| Pago / confirmación | 1,6 s | **23,9 s** | **66 % de efectivo** (353 de 536): el tramo de pago en efectivo tarda **36,3 s** contra milisegundos en billetera (solo el procesamiento del servidor), y concentra prácticamente todo el tiempo de este tramo. Además, 32 atenciones se cancelan por `no_cash` |

- Hay pedidos que no sirven: 27 `order_expired` y 25 `order_already_redeemed` (52 de los 320 errores de identificación). El estudiante muestra un pedido vencido o ya usado y hay que buscar otro.
- Cancelaciones: 32 `no_cash`, 18 por `identification_failed` (el estudiante se fue sin lograr un escaneo válido y la atención se cerró a los 60 s) y 14 `student_left`, consistentes con una fila lenta y con el efectivo como punto de fricción.
- La billetera también es más lenta en B (11,7 s contra 0,9 s en A), pero el tramo de pago es el mismo (milisegundos de procesamiento del servidor): toda la diferencia está en la identificación. Esto indica que, además del efectivo, **la lectura del código es el cuello de botella en los dos medios de pago**.

**Decisiones de producto (priorizadas por impacto esperado / esfuerzo):**

| # | Hipótesis | Acción | Resultado esperado | Cómo se mide |
|---|---|---|---|---|
| 1 | El código de barras no se lee bien en la pantalla del celular (poco brillo, código chico) o el lector no es bueno, y por eso se tipea | La app **sube el brillo de la pantalla automáticamente** al mostrar el pedido y **agranda el código de barras con mayor contraste**. Revisar o reemplazar el lector | Identificaciones `manual` < 10 % (en A: 7 %); tramo de identificación < 5 s | `identification_completed.identification_method` e `identification_duration_ms` |
| 2 | Cuando no se puede leer, el código `SC-XXXXXX` es difícil de tipear sin errores | Agregar en caja una **búsqueda de pedidos abiertos por apellido o legajo** del estudiante, en vez de tipear el código | `order_not_found` ≈ 0 e `invalid_format` en baja | `identification_failed` por `error_reason` |
| 3 | El efectivo agrega pasos y los estudiantes llegan sin el importe | **Impulsar el pago anticipado con billetera** y dejar el efectivo para excepciones: beneficio por pagar con billetera o fila rápida "solo pedidos pagados", y aviso en la app al elegir efectivo (hay que llevar el importe) con acceso directo a cargar saldo | Mix de billetera > 60 % (en A: 90 %); `no_cash` < 1 % de las atenciones | `payment_completed.payment_method` y `service_cancelled` por motivo |
| 4 | Los estudiantes muestran pedidos vencidos o ya usados | En la app, **mostrar primero el pedido vigente**, marcar claramente los vencidos y retirados, y **avisar cuando el pedido vence** (hasta las 23:59 del día) | `order_expired` + `order_already_redeemed` casi nulos (en A: 3 en 600) | `identification_failed` por `error_reason` |

**Proceso de decisión:**
1. **Día 0:** se dispara la alerta (promedio > 30 s durante 2 días). Con `v_service_outcomes` y `v_error_reasons` se aísla la causa, y se priorizan las acciones 1 (mayor peso: 40 % de identificaciones manuales) y 4 (bajo esfuerzo, solo la app) y luego la 3, que ataca el tramo de pago.
2. **Semana 1:** se implementan las acciones 1 y 4 y se compara la semana siguiente contra esta línea base (36,8 s; 89,3 % de completadas). La acción 2 entra si `order_not_found` persiste.
3. **Criterio de éxito:** promedio < 30 s **y** completadas ≥ 95 %. Si el promedio baja pero las completadas no suben, la mejora es falsa (se están cancelando las atenciones lentas) y se revisa.
4. **Si no mejora:** se escala la acción 3 y se evalúa sumar una segunda caja en la franja de 12:30 a 13:30, donde se concentra el pico.

**Validación con los datos de A:** el escenario A representa el estado al que apuntan estas acciones: código de barras que se lee (7 % manual), 90 % de pedidos pagados con billetera, pocos pedidos vencidos o ya usados y un promedio de 2,5 s. Esto respalda que las causas identificadas en B son las que explican la diferencia.

## Consultas usadas

```sql
-- Totales y tramos por escenario
SELECT properties->>'scenario' AS sc,
       COUNT(*) FILTER (WHERE event_name='identification_started') AS started,
       COUNT(*) FILTER (WHERE event_name='payment_completed')      AS completed,
       COUNT(*) FILTER (WHERE event_name='service_cancelled')      AS cancelled,
       COUNT(*) FILTER (WHERE event_name='identification_failed')  AS id_fail,
       COUNT(*) FILTER (WHERE event_name='payment_failed')         AS pay_fail,
       ROUND(AVG((properties->>'identification_duration_ms')::numeric)/1000,1) AS avg_ident_s,
       ROUND(AVG((properties->>'payment_duration_ms')::numeric)/1000,1)        AS avg_pay_s,
       ROUND(AVG((properties->>'total_duration_ms')::numeric)/1000,1)          AS avg_total_s
FROM analytics_events WHERE data_source='simulator' GROUP BY 1 ORDER BY 1;

-- Por medio de pago (atenciones completadas)
SELECT properties->>'scenario' AS sc, properties->>'payment_method' AS payment_method,
       COUNT(*) AS completed,
       ROUND(AVG((properties->>'total_duration_ms')::numeric)/1000,1)   AS avg_total_s,
       ROUND(AVG((properties->>'payment_duration_ms')::numeric)/1000,1) AS avg_pay_s
FROM analytics_events
WHERE event_name='payment_completed' AND data_source='simulator' GROUP BY 1, 2 ORDER BY 1, 2;

-- Por método de identificación
SELECT properties->>'scenario' AS sc, properties->>'identification_method' AS method,
       COUNT(*) AS identifications,
       ROUND(AVG((properties->>'identification_duration_ms')::numeric)/1000,1) AS avg_ident_s
FROM analytics_events
WHERE event_name='identification_completed' AND data_source='simulator' GROUP BY 1, 2 ORDER BY 1, 2;

-- Errores y cancelaciones por motivo (por escenario)
SELECT properties->>'scenario' AS sc, event_name,
       COALESCE(properties->>'error_reason', properties->>'cancellation_reason') AS reason, COUNT(*)
FROM analytics_events
WHERE data_source='simulator' AND event_name IN ('identification_failed','service_cancelled')
GROUP BY 1, 2, 3 ORDER BY 1, 2, 3;

-- Lo mismo, sumando los dos escenarios
SELECT * FROM v_error_reasons WHERE data_source='simulator';
```
