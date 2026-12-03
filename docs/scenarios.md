# Escenarios y toma de decisiones de producto

## Cómo se recopilaron los datos

Los datos salen del **simulador** (`cashier/src-tauri/src/bin/simulate.rs`). El simulador usa **el mismo core del cajero** que la app: inicia atenciones, identifica, cobra y cancela, y por lo tanto emite los mismos eventos con el mismo emisor asincrónico. Lo único simulado es el reloj (franja pico de 12:00 a 14:30, hora de Argentina) y el comportamiento de las personas: errores de lectura, saldo insuficiente, abandonos. Los eventos quedan con `data_source = 'simulator'` y `properties.scenario = 'A' | 'B'`, separados del uso real (`cashier_app`).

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
| Atenciones iniciadas | 600 | 625 |
| Completadas | 588 (**98,0 %**) | 531 (**85,0 %**) |
| Canceladas | 12 | 94 |
| **Tiempo promedio identificación + pago** | **11,7 s** | **50,5 s** |
| Rango diario del promedio | 11,1 – 12,3 s | 48,4 – 54,2 s |
| p90 diario | 18,0 – 21,1 s | 71,3 – 81,7 s |
| Tramo identificación (promedio) | 4,2 s | 23,9 s |
| Tramo pago (promedio) | 7,5 s | 26,0 s |
| `identification_failed` | 25 eventos en 25 atenciones (4,2 %) | 288 eventos en 259 atenciones (41,4 %) |
| `payment_failed` | 0 | 48 (todos `insufficient_balance`) |
| Mix de pago (completadas) | 85 % billetera / 15 % efectivo | 30 % billetera / 70 % efectivo |

Detalle diario (`SELECT * FROM v_metric_daily WHERE data_source = 'simulator'`):

| Día | Escenario | Completadas | Promedio | p50 | p90 |
|---|---|---|---|---|---|
| 2026-11-16 | A | 117 | 12,3 s | 10,5 s | 20,2 s |
| 2026-11-17 | A | 118 | 11,7 s | 9,9 s | 21,1 s |
| 2026-11-18 | A | 118 | 12,0 s | 10,4 s | 19,9 s |
| 2026-11-19 | A | 117 | 11,1 s | 10,0 s | 18,0 s |
| 2026-11-20 | A | 118 | 11,5 s | 10,1 s | 18,2 s |
| 2026-11-23 | B | 108 | 54,2 s | 52,2 s | 81,7 s |
| 2026-11-24 | B | 108 | 48,4 s | 45,9 s | 71,3 s |
| 2026-11-25 | B | 102 | 50,7 s | 47,9 s | 75,7 s |
| 2026-11-26 | B | 101 | 48,7 s | 44,8 s | 72,6 s |
| 2026-11-27 | B | 112 | 50,5 s | 48,0 s | 74,6 s |

---

## Escenario A — Los valores van bien

**Lectura:**
- El promedio (11,7 s) está muy por debajo del objetivo de 30 s y es estable día a día.
- El p90 (≈ 20 s) muestra que tampoco hay una cola larga de atenciones lentas.
- El guardrail se cumple: el 98 % de las atenciones se completa, así que el buen promedio **no** se explica por abandonos.
- El 85 % paga con billetera y el escaneo funciona: 575 de 600 identificaciones fueron por `scan`, con 4,0 s de promedio.

**Decisiones de producto:**
1. **Mantener el flujo actual de caja** y no invertir en optimizarlo más. Pasar de 11,7 s a 9 s no le cambia la experiencia al estudiante.
2. **Validar el impacto con el lagging indicator.** El leading mejoró; ahora hay que confirmar que baja el tiempo de espera en la fila y que suben las viandas vendidas por franja. Se propone medir 2 semanas con muestreo manual de la fila.
3. **Escalar la adopción:** campaña para que el 15 % que todavía paga en efectivo cargue la billetera. En este escenario efectivo y billetera tardan casi lo mismo (11,0 s vs 11,8 s), así que el beneficio es operativo (menos manejo de efectivo y cierre de caja más rápido), no de tiempo.
4. **Ajustar la meta:** bajar el objetivo a ≤ 15 s para detectar regresiones antes, ya que 30 s quedó demasiado holgado.
5. Seguir mirando los 25 `invalid_format` en el escaneo (4 %). Hoy son bajos, pero son el primer síntoma que dispara el escenario B.

---

## Escenario B — Los valores van mal

**Lectura:**
- El promedio (50,5 s) supera el objetivo en un 68 % y el p90 (≈ 75 s) supera la alerta todos los días.
- El guardrail también falla: solo el 85 % se completa, con 94 cancelaciones.
- **¿Dónde se pierde el tiempo?** Gracias a separar `identification_failed` de `payment_failed`, sabemos que el problema está en los dos tramos:

| Tramo | A | B | Causa observada en los eventos |
|---|---|---|---|
| Identificación | 4,2 s | **23,9 s** | 259 `invalid_format` en `scan`: el **41 %** de las atenciones falla al escanear y pasa a carga manual (37,8 s de promedio vs 14,1 s escaneando). También hay 29 `student_not_found` en carga manual (DNI mal tipeado) |
| Pago | 7,5 s | **26,0 s** | 70 % paga en efectivo y 48 atenciones (7,7 %) chocan con `insufficient_balance` y se cancelan |

- Cancelaciones: 48 por saldo insuficiente y 46 porque el estudiante se fue (`student_left`), lo cual es consistente con una fila lenta.
- Efectivo y billetera tardan casi lo mismo en B (51,1 s vs 49,1 s). Esto indica que **el cuello de botella principal no es el medio de pago sino la identificación** y los rebotes por saldo.

**Decisiones de producto (priorizadas por impacto esperado / esfuerzo):**

| # | Hipótesis | Acción | Resultado esperado | Cómo se mide |
|---|---|---|---|---|
| 1 | El lector o los DNI físicos fallan y la carga manual es lenta | **Revisar o reemplazar el lector** y habilitar como alternativa el **QR de la credencial digital** que ya muestra la app del alumno | Tramo de identificación < 8 s; `identification_failed` < 10 % | `identification_completed.identification_duration_ms` y `identification_failed` por `error_reason` |
| 2 | Los estudiantes llegan sin saber que no les alcanza el saldo | **Avisar en la app del alumno** cuando el saldo no cubre una vianda, con un acceso directo a la carga | `payment_failed(insufficient_balance)` < 2 % y menos cancelaciones por saldo | `payment_failed` y `service_cancelled` por motivo |
| 3 | La carga manual de DNI genera errores de tipeo | Agregar búsqueda por legajo o apellido en la carga manual | `student_not_found` ≈ 0 | `identification_failed(student_not_found)` |
| 4 | El efectivo agrega pasos | Campaña de adopción de billetera (beneficio o fila rápida "solo billetera") | Mix de billetera > 60 % | `payment_completed.payment_method` |

**Proceso de decisión:**
1. **Día 0:** se dispara la alerta (promedio > 30 s durante 2 días). Con `v_service_outcomes` y `v_error_reasons` se aísla la causa, y se priorizan la acción 1 (mayor peso: 41 % de fallas de escaneo) y la acción 2 (bajo esfuerzo).
2. **Semana 1:** se implementan las acciones 1 y 2 y se compara la semana siguiente contra esta línea base (50,5 s; 85 % de completadas).
3. **Criterio de éxito:** promedio < 30 s **y** completadas ≥ 95 %. Si el promedio baja pero las completadas no suben, la mejora es falsa (se están cancelando las atenciones lentas) y se revisa.
4. **Si no mejora:** se escala la acción 4 y se evalúa sumar una segunda caja en la franja de 12:30 a 13:30, donde se concentra el pico.

**Validación con los datos de A:** el escenario A representa el estado al que apuntan estas acciones: escaneo con un 4 % de fallas, 85 % de billetera y sin rebotes por saldo, con un promedio de 11,7 s. Esto respalda que las causas identificadas en B son las que explican la diferencia.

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

-- Errores y cancelaciones por motivo
SELECT * FROM v_error_reasons WHERE data_source='simulator';
```
