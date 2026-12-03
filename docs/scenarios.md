# Escenarios y toma de decisiones de producto

## Cómo se recopilaron los datos

Los datos salen del **simulador** (`cashier/src-tauri/src/bin/simulate.rs`). El simulador hace lo que haría la app del alumno (crea pedidos de billetera, con su débito y su movimiento, y pedidos en efectivo) y después usa **el mismo core del cajero** que la app: inicia atenciones, identifica el pedido por su código, confirma (canjea) y cancela, y por lo tanto emite los mismos eventos con el mismo emisor asincrónico. Lo único simulado es el reloj (franja pico de 12:00 a 14:30, hora de Argentina) y el comportamiento de las personas: códigos de barras que no se leen, errores de tipeo, pedidos vencidos o ya usados, abandonos, falta de efectivo. Los eventos quedan con `data_source = 'simulator'` y `properties.scenario = 'A' | 'B'`, separados del uso real (`cashier_app`).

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
| Completadas | 591 (**98,5 %**) | 520 (**86,7 %**) |
| Canceladas | 9 | 80 |
| **Tiempo promedio identificación + pago** | **8,9 s** | **47,3 s** |
| Rango diario del promedio | 8,5 – 9,4 s | 43,5 – 49,3 s |
| p90 diario | 17,8 – 19,7 s | 66,9 – 81,0 s |
| Tramo identificación (promedio) | 4,0 s | 20,2 s |
| Tramo pago / confirmación (promedio) | 4,9 s | 27,2 s |
| `identification_failed` | 9 eventos en 9 atenciones (1,5 %) | 97 eventos en 83 atenciones (13,8 %) |
| `payment_failed` | 0 | 0 |
| Mix de pago (completadas) | 85 % billetera (504) / 15 % efectivo (87) | 32 % billetera (168) / 68 % efectivo (352) |
| Identificaciones `manual` | 43 de 600 (7 %) | 248 de 591 (42 %) |

Los tramos se promedian sobre eventos distintos (todas las identificaciones y solo los pagos completados), por eso la suma puede diferir en una décima del total.

Detalle diario (`SELECT * FROM v_metric_daily WHERE data_source = 'simulator'`):

| Día | Escenario | Completadas | Promedio | p50 | p90 |
|---|---|---|---|---|---|
| 2026-11-16 | A | 119 | 8,5 s | 5,3 s | 19,7 s |
| 2026-11-17 | A | 118 | 9,4 s | 5,7 s | 19,6 s |
| 2026-11-18 | A | 117 | 8,9 s | 5,5 s | 18,1 s |
| 2026-11-19 | A | 119 | 8,8 s | 5,6 s | 17,8 s |
| 2026-11-20 | A | 118 | 8,9 s | 5,1 s | 19,0 s |
| 2026-11-23 | B | 101 | 47,0 s | 41,6 s | 76,2 s |
| 2026-11-24 | B | 101 | 49,1 s | 46,4 s | 80,3 s |
| 2026-11-25 | B | 108 | 43,5 s | 42,0 s | 66,9 s |
| 2026-11-26 | B | 103 | 47,7 s | 44,6 s | 73,6 s |
| 2026-11-27 | B | 107 | 49,3 s | 44,5 s | 81,0 s |

Por medio de pago (atenciones completadas; el medio sale de `payment_completed`, porque `identification_started` siempre dice `pending`):

| Escenario | Medio | Completadas | Tiempo total promedio | Tramo de pago promedio |
|---|---|---|---|---|
| A | Efectivo | 87 | 20,1 s | 16,5 s |
| A | Billetera | 504 | 7,0 s | 2,9 s |
| B | Efectivo | 352 | 56,8 s | 36,4 s |
| B | Billetera | 168 | 27,3 s | 8,0 s |

Por método de identificación (`identification_completed`):

| Escenario | Método | Identificaciones | Duración promedio |
|---|---|---|---|
| A | `manual` | 43 | 15,9 s |
| A | `scan` | 557 | 3,0 s |
| B | `manual` | 248 | 38,5 s |
| B | `scan` | 343 | 6,9 s |

Errores y cancelaciones por motivo (`v_error_reasons`):

| Evento | Motivo | A | B |
|---|---|---|---|
| `identification_failed` | `invalid_format` | 5 | 23 |
| `identification_failed` | `order_not_found` | 0 | 34 |
| `identification_failed` | `order_expired` | 3 | 27 |
| `identification_failed` | `order_already_redeemed` | 1 | 13 |
| `service_cancelled` | `student_left` | 5 | 47 |
| `service_cancelled` | `no_cash` | 4 | 33 |

---

## Escenario A — Los valores van bien

**Lectura:**
- El promedio (8,9 s) está muy por debajo del objetivo de 30 s y es estable día a día (8,5 a 9,4 s).
- El p90 (17,8 a 19,7 s) está por debajo del objetivo de 45 s todos los días: tampoco hay una cola larga de atenciones lentas.
- El guardrail se cumple: el 98,5 % de las atenciones se completa y solo el 1,5 % tiene un error de identificación, así que el buen promedio **no** se explica por abandonos.
- El 85 % de los pedidos es con billetera, ya pagado desde la app: en caja solo se escanea y se confirma (7,0 s en total, 2,9 s en el tramo de pago). El código de barras se lee casi siempre: 557 de 600 identificaciones fueron por `scan`, con 3,0 s de promedio.
- El efectivo es el segmento más lento: 87 atenciones con 20,1 s en total y 16,5 s en el tramo de pago.

**Decisiones de producto:**
1. **Mantener el flujo actual de caja** y no invertir en optimizarlo más. Pasar de 8,9 s a 6 s no le cambia la experiencia al estudiante.
2. **Validar el impacto con el lagging indicator.** El leading mejoró; ahora hay que confirmar que baja el tiempo de espera en la fila y que suben las viandas vendidas por franja. Se propone medir 2 semanas con muestreo manual de la fila.
3. **Ajustar la meta:** bajar el objetivo a ≤ 15 s para detectar regresiones antes, ya que 30 s quedó demasiado holgado.
4. **Monitorear el segmento de efectivo como próxima oportunidad:** 15 % de las atenciones pero 20,1 s contra 7,0 s de billetera. Es el primer lugar donde buscar mejoras si hay que seguir bajando el tiempo (por ejemplo, invitar a pagar por adelantado con billetera).
5. Seguir mirando los 9 errores de identificación (1,5 %) y el 7 % de identificaciones manuales (15,9 s). Hoy son bajos, pero son los primeros síntomas que dispara el escenario B.

---

## Escenario B — Los valores van mal

**Lectura:**
- El promedio (47,3 s) supera el objetivo en un 58 % y está por encima de 30 s todos los días (43,5 a 49,3 s). El p90 (66,9 a 81,0 s) supera la alerta de 60 s todos los días.
- El guardrail también falla: solo el 86,7 % se completa (alerta < 90 %), con 80 cancelaciones. Los errores de identificación (13,8 %) superan el objetivo de 5 %, aunque todavía no llegan a la alerta de 15 %.
- **¿Dónde se pierde el tiempo?** Gracias a separar `identification_failed` y los métodos de identificación, sabemos que el problema está en los dos tramos:

| Tramo | A | B | Causa observada en los eventos |
|---|---|---|---|
| Identificación | 4,0 s | **20,2 s** | El código de barras no se lee y el operador lo tipea: el **42 %** de las identificaciones es `manual` (248 de 591) y tarda **38,5 s** contra 6,9 s por `scan`. Esa minoría concentra cerca del 80 % del tiempo de identificación. El tipeo además produce errores: 34 `order_not_found` (código mal escrito) y 23 `invalid_format` |
| Pago / confirmación | 4,9 s | **27,2 s** | **68 % de efectivo** (352 de 520): el tramo de pago en efectivo tarda **36,4 s** contra 8,0 s en billetera, y concentra cerca del 90 % del tiempo de este tramo. Además, 33 atenciones se cancelan por `no_cash` |

- Hay pedidos que no sirven: 27 `order_expired` y 13 `order_already_redeemed` (40 de los 97 errores de identificación). El estudiante muestra un pedido vencido o ya usado y hay que buscar otro.
- Cancelaciones: 47 `student_left` y 33 `no_cash`, consistentes con una fila lenta y con el efectivo como punto de fricción.
- Hasta la billetera es más lenta en B (27,3 s contra 7,0 s en A, con 8,0 s de tramo de pago contra 2,9 s): la identificación demorada también la alcanza. Esto indica que, además del efectivo, **la lectura del código es el cuello de botella en los dos medios de pago**.

**Decisiones de producto (priorizadas por impacto esperado / esfuerzo):**

| # | Hipótesis | Acción | Resultado esperado | Cómo se mide |
|---|---|---|---|---|
| 1 | El código de barras no se lee bien en la pantalla del celular (poco brillo, código chico) o el lector no es bueno, y por eso se tipea | La app **sube el brillo de la pantalla automáticamente** al mostrar el pedido y **agranda el código de barras con mayor contraste**. Revisar o reemplazar el lector | Identificaciones `manual` < 10 % (en A: 7 %); tramo de identificación < 8 s | `identification_completed.identification_method` e `identification_duration_ms` |
| 2 | Cuando no se puede leer, el código `SC-XXXXXX` es difícil de tipear sin errores | Agregar en caja una **búsqueda de pedidos abiertos por apellido o legajo** del estudiante, en vez de tipear el código | `order_not_found` ≈ 0 e `invalid_format` en baja | `identification_failed` por `error_reason` |
| 3 | El efectivo agrega pasos y los estudiantes llegan sin el importe | **Impulsar el pago anticipado con billetera** y dejar el efectivo para excepciones: beneficio por pagar con billetera o fila rápida "solo pedidos pagados", y aviso en la app al elegir efectivo (hay que llevar el importe) con acceso directo a cargar saldo | Mix de billetera > 60 % (en A: 85 %); `no_cash` < 1 % de las atenciones | `payment_completed.payment_method` y `service_cancelled` por motivo |
| 4 | Los estudiantes muestran pedidos vencidos o ya usados | En la app, **mostrar primero el pedido vigente**, marcar claramente los vencidos y retirados, y **avisar cuando el pedido vence** (hasta las 23:59 del día) | `order_expired` + `order_already_redeemed` casi nulos (en A: 4 en 600) | `identification_failed` por `error_reason` |

**Proceso de decisión:**
1. **Día 0:** se dispara la alerta (promedio > 30 s durante 2 días). Con `v_service_outcomes` y `v_error_reasons` se aísla la causa, y se priorizan las acciones 1 (mayor peso: 42 % de identificaciones manuales) y 4 (bajo esfuerzo, solo la app) y luego la 3, que ataca el tramo de pago.
2. **Semana 1:** se implementan las acciones 1 y 4 y se compara la semana siguiente contra esta línea base (47,3 s; 86,7 % de completadas). La acción 2 entra si `order_not_found` persiste.
3. **Criterio de éxito:** promedio < 30 s **y** completadas ≥ 95 %. Si el promedio baja pero las completadas no suben, la mejora es falsa (se están cancelando las atenciones lentas) y se revisa.
4. **Si no mejora:** se escala la acción 3 y se evalúa sumar una segunda caja en la franja de 12:30 a 13:30, donde se concentra el pico.

**Validación con los datos de A:** el escenario A representa el estado al que apuntan estas acciones: código de barras que se lee (7 % manual), 85 % de pedidos pagados con billetera, pocos pedidos vencidos o ya usados y un promedio de 8,9 s. Esto respalda que las causas identificadas en B son las que explican la diferencia.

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

-- Errores y cancelaciones por motivo
SELECT * FROM v_error_reasons WHERE data_source='simulator';
```
