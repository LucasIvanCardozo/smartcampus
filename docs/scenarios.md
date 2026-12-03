# Escenarios y toma de decisiones de producto

## Cómo se recopilaron los datos

Los datos salen del **simulador** (`cashier/src-tauri/src/bin/simulate.rs`). El simulador hace lo que haría la app del alumno (crea pedidos de billetera, con su débito y su movimiento, y pedidos en efectivo) y después usa **el mismo core del cajero** que la app: inicia atenciones, identifica el pedido por su código, canjea (en billetera, automáticamente tras el escaneo válido; en efectivo, con la confirmación del operador) y cancela, y por lo tanto emite los mismos eventos con el mismo emisor asincrónico. Tras un escaneo válido de un pedido de billetera el simulador no modela abandono ni demora: el canje es automático (0,2 a 0,6 s). Lo único simulado es el reloj (franja pico de 12:00 a 14:30, hora de Argentina) y el comportamiento de las personas: códigos de barras que no se leen, errores de tipeo, pedidos vencidos o ya usados, abandonos, falta de efectivo. Los eventos quedan con `data_source = 'simulator'` y `properties.scenario = 'A' | 'B'`, separados del uso real (`cashier_app`).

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

| Indicador | Escenario A | Escenario B |
|---|---|---|
| Atenciones iniciadas | 600 | 600 |
| Completadas | 591 (**98,5 %**) | 529 (**88,2 %**) |
| Canceladas | 9 | 71 |
| **Tiempo promedio identificación + pago** | **6,7 s** | **43,5 s** |
| Rango diario del promedio | 6,0 – 7,5 s | 42,6 – 44,7 s |
| p90 diario | 17,0 – 19,3 s | 69,4 – 79,9 s |
| Tramo identificación (promedio) | 3,8 s | 19,1 s |
| Tramo pago / confirmación (promedio) | 2,9 s | 24,5 s |
| `identification_failed` | 15 eventos en 15 atenciones (2,5 %) | 103 eventos en 91 atenciones (15,2 %) |
| `payment_failed` | 0 | 0 |
| Mix de pago (completadas) | 84 % billetera (496) / 16 % efectivo (95) | 32 % billetera (169) / 68 % efectivo (360) |
| Identificaciones `manual` | 31 de 594 (5 %) | 224 de 584 (38 %) |

Los tramos se promedian sobre eventos distintos (todas las identificaciones y solo los pagos completados), por eso la suma puede diferir en una décima del total.

Detalle diario (`SELECT * FROM v_metric_daily WHERE data_source = 'simulator'`):

| Día | Escenario | Completadas | Promedio | p50 | p90 |
|---|---|---|---|---|---|
| 2026-11-16 | A | 117 | 6,0 s | 3,6 s | 17,0 s |
| 2026-11-17 | A | 119 | 6,7 s | 3,8 s | 18,8 s |
| 2026-11-18 | A | 117 | 6,4 s | 3,5 s | 19,3 s |
| 2026-11-19 | A | 119 | 6,6 s | 3,6 s | 17,6 s |
| 2026-11-20 | A | 119 | 7,5 s | 3,9 s | 19,1 s |
| 2026-11-23 | B | 108 | 44,7 s | 40,4 s | 79,9 s |
| 2026-11-24 | B | 104 | 44,2 s | 40,9 s | 79,0 s |
| 2026-11-25 | B | 109 | 43,0 s | 39,7 s | 69,4 s |
| 2026-11-26 | B | 107 | 42,8 s | 41,4 s | 74,6 s |
| 2026-11-27 | B | 101 | 42,6 s | 40,7 s | 74,3 s |

Por medio de pago (atenciones completadas; el medio sale de `payment_completed`, porque `identification_started` siempre dice `pending`):

| Escenario | Medio | Completadas | Tiempo total promedio | Tramo de pago promedio |
|---|---|---|---|---|
| A | Efectivo | 95 | 19,9 s | 15,9 s |
| A | Billetera | 496 | 4,1 s | 0,4 s |
| B | Efectivo | 360 | 54,7 s | 35,8 s |
| B | Billetera | 169 | 19,5 s | 0,4 s |

Por método de identificación (`identification_completed`):

| Escenario | Método | Identificaciones | Duración promedio |
|---|---|---|---|
| A | `manual` | 31 | 16,7 s |
| A | `scan` | 563 | 3,0 s |
| B | `manual` | 224 | 38,5 s |
| B | `scan` | 360 | 7,0 s |

Errores y cancelaciones por motivo (consulta por escenario sobre `analytics_events`; `v_error_reasons` da el mismo desglose sumando los dos escenarios):

| Evento | Motivo | A | B |
|---|---|---|---|
| `identification_failed` | `invalid_format` | 4 | 25 |
| `identification_failed` | `order_not_found` | 0 | 30 |
| `identification_failed` | `order_expired` | 8 | 28 |
| `identification_failed` | `order_already_redeemed` | 3 | 20 |
| `service_cancelled` | `student_left` | 6 | 41 |
| `service_cancelled` | `no_cash` | 3 | 29 |
| `service_cancelled` | `identification_failed` | 0 | 1 |

---

## Efecto de quitar "Confirmar" en billetera (decisión de producto S9)

Antes de esta corrida, el cajero tenía que presionar "Confirmar" también en los pedidos de billetera, que ya están pagados. La decisión de producto fue **canjearlos automáticamente tras un escaneo válido** y dejar "Confirmar" solo para efectivo. La métrica no cambia de definición, así que el efecto se ve directamente en los mismos indicadores:

| Indicador | A antes | A ahora | B antes | B ahora |
|---|---|---|---|---|
| **Promedio identificación + pago** | 8,9 s | **6,7 s** | 47,3 s | **43,5 s** |
| Billetera: tiempo total | 7,0 s | **4,1 s** | 27,3 s | **19,5 s** |
| Billetera: tramo de pago | 2,9 s | **0,4 s** | 8,0 s | **0,4 s** |
| Efectivo: tiempo total | 20,1 s | 19,9 s | 56,8 s | 54,7 s |

- Se mueve lo que se esperaba: el tramo de pago en billetera cae a 0,4 s (solo la ida y vuelta del sistema) y efectivo casi no cambia. En A la atención con billetera pasa a ~4 s en total.
- El promedio baja −2,2 s en A (−25 %) y −3,8 s en B (−8 %). En B pesa menos porque su tiempo está sobre todo en la identificación manual y en el efectivo, que esta decisión no toca.
- Cómo leerlo: "antes" y "ahora" son corridas distintas del simulador, y el simulador ahora supone que después de un escaneo válido de billetera no hay abandono ni demora. Por eso la comparación es una **estimación del efecto**, no una medición; hay que confirmarla con uso real (`data_source = 'cashier_app'`).

---

## Escenario A — Los valores van bien

**Lectura:**
- El promedio (6,7 s) está muy por debajo del objetivo de 30 s y es estable día a día (6,0 a 7,5 s).
- El p90 (17,0 a 19,3 s) está por debajo del objetivo de 45 s todos los días: tampoco hay una cola larga de atenciones lentas.
- El guardrail se cumple: el 98,5 % de las atenciones se completa y solo el 2,5 % tiene un error de identificación, así que el buen promedio **no** se explica por abandonos.
- El 84 % de los pedidos es con billetera, ya pagado desde la app: en caja solo se escanea y el canje es automático (4,1 s en total, 0,4 s en el tramo de pago). El código de barras se lee casi siempre: 563 de 594 identificaciones fueron por `scan`, con 3,0 s de promedio.
- El efectivo es el segmento más lento: 95 atenciones con 19,9 s en total y 15,9 s en el tramo de pago.

**Decisiones de producto:**
1. **Mantener el flujo actual de caja** (con el canje automático de billetera ya aplicado) y no invertir en optimizarlo más. Pasar de 6,7 s a 5 s no le cambia la experiencia al estudiante.
2. **Validar el impacto con el lagging indicator.** El leading mejoró (de 8,9 s a 6,7 s al quitar "Confirmar" en billetera); ahora hay que confirmar que baja el tiempo de espera en la fila y que suben las viandas vendidas por franja. Se propone medir 2 semanas con muestreo manual de la fila.
3. **Ajustar la meta:** bajar el objetivo a ≤ 15 s para detectar regresiones antes, ya que 30 s quedó demasiado holgado.
4. **Monitorear el segmento de efectivo como próxima oportunidad:** 16 % de las atenciones pero 19,9 s contra 4,1 s de billetera. Es el primer lugar donde buscar mejoras si hay que seguir bajando el tiempo (por ejemplo, invitar a pagar por adelantado con billetera).
5. Seguir mirando los 15 errores de identificación (2,5 %) y el 5 % de identificaciones manuales (16,7 s). Hoy son bajos, pero son los primeros síntomas que dispara el escenario B.

---

## Escenario B — Los valores van mal

**Lectura:**
- El promedio (43,5 s) supera el objetivo en un 45 % y está por encima de 30 s todos los días (42,6 a 44,7 s). El p90 (69,4 a 79,9 s) supera la alerta de 60 s todos los días. El canje automático de billetera mejoró el promedio (47,3 s antes), pero no alcanza.
- El guardrail también falla: solo el 88,2 % se completa (alerta < 90 %), con 71 cancelaciones. Los errores de identificación (15,2 %) superan el objetivo de 5 % y apenas la alerta de 15 %.
- **¿Dónde se pierde el tiempo?** Gracias a separar `identification_failed` y los métodos de identificación, sabemos que el problema está en los dos tramos:

| Tramo | A | B | Causa observada en los eventos |
|---|---|---|---|
| Identificación | 3,8 s | **19,1 s** | El código de barras no se lee y el operador lo tipea: el **38 %** de las identificaciones es `manual` (224 de 584) y tarda **38,5 s** contra 7,0 s por `scan`. Esa minoría concentra cerca del 77 % del tiempo de identificación. El tipeo además produce errores: 30 `order_not_found` (código mal escrito) y 25 `invalid_format` |
| Pago / confirmación | 2,9 s | **24,5 s** | **68 % de efectivo** (360 de 529): el tramo de pago en efectivo tarda **35,8 s** contra 0,4 s en billetera, y concentra prácticamente todo el tiempo de este tramo. Además, 29 atenciones se cancelan por `no_cash` |

- Hay pedidos que no sirven: 28 `order_expired` y 20 `order_already_redeemed` (48 de los 103 errores de identificación). El estudiante muestra un pedido vencido o ya usado y hay que buscar otro.
- Cancelaciones: 41 `student_left` y 29 `no_cash` (más 1 por `identification_failed`), consistentes con una fila lenta y con el efectivo como punto de fricción.
- La billetera también es más lenta en B (19,5 s contra 4,1 s en A), pero el tramo de pago es el mismo (0,4 s): toda la diferencia está en la identificación. Esto indica que, además del efectivo, **la lectura del código es el cuello de botella en los dos medios de pago**.

**Decisiones de producto (priorizadas por impacto esperado / esfuerzo):**

| # | Hipótesis | Acción | Resultado esperado | Cómo se mide |
|---|---|---|---|---|
| 1 | El código de barras no se lee bien en la pantalla del celular (poco brillo, código chico) o el lector no es bueno, y por eso se tipea | La app **sube el brillo de la pantalla automáticamente** al mostrar el pedido y **agranda el código de barras con mayor contraste**. Revisar o reemplazar el lector | Identificaciones `manual` < 10 % (en A: 5 %); tramo de identificación < 8 s | `identification_completed.identification_method` e `identification_duration_ms` |
| 2 | Cuando no se puede leer, el código `SC-XXXXXX` es difícil de tipear sin errores | Agregar en caja una **búsqueda de pedidos abiertos por apellido o legajo** del estudiante, en vez de tipear el código | `order_not_found` ≈ 0 e `invalid_format` en baja | `identification_failed` por `error_reason` |
| 3 | El efectivo agrega pasos y los estudiantes llegan sin el importe | **Impulsar el pago anticipado con billetera** y dejar el efectivo para excepciones: beneficio por pagar con billetera o fila rápida "solo pedidos pagados", y aviso en la app al elegir efectivo (hay que llevar el importe) con acceso directo a cargar saldo | Mix de billetera > 60 % (en A: 84 %); `no_cash` < 1 % de las atenciones | `payment_completed.payment_method` y `service_cancelled` por motivo |
| 4 | Los estudiantes muestran pedidos vencidos o ya usados | En la app, **mostrar primero el pedido vigente**, marcar claramente los vencidos y retirados, y **avisar cuando el pedido vence** (hasta las 23:59 del día) | `order_expired` + `order_already_redeemed` casi nulos (en A: 11 en 600) | `identification_failed` por `error_reason` |

**Proceso de decisión:**
1. **Día 0:** se dispara la alerta (promedio > 30 s durante 2 días). Con `v_service_outcomes` y `v_error_reasons` se aísla la causa, y se priorizan las acciones 1 (mayor peso: 38 % de identificaciones manuales) y 4 (bajo esfuerzo, solo la app) y luego la 3, que ataca el tramo de pago.
2. **Semana 1:** se implementan las acciones 1 y 4 y se compara la semana siguiente contra esta línea base (43,5 s; 88,2 % de completadas). La acción 2 entra si `order_not_found` persiste.
3. **Criterio de éxito:** promedio < 30 s **y** completadas ≥ 95 %. Si el promedio baja pero las completadas no suben, la mejora es falsa (se están cancelando las atenciones lentas) y se revisa.
4. **Si no mejora:** se escala la acción 3 y se evalúa sumar una segunda caja en la franja de 12:30 a 13:30, donde se concentra el pico.

**Validación con los datos de A:** el escenario A representa el estado al que apuntan estas acciones: código de barras que se lee (5 % manual), 84 % de pedidos pagados con billetera, pocos pedidos vencidos o ya usados y un promedio de 6,7 s. Esto respalda que las causas identificadas en B son las que explican la diferencia.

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
