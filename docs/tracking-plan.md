# Tracking plan — SmartCampus

## Métrica seleccionada (TP Métricas I)

**Leading indicator:** Tiempo promedio de identificación y pago por estudiante.

**Definición:** tiempo que transcurre desde que el operador inicia la identificación del estudiante hasta que el pago se completa correctamente. En la implementación, la identificación **empieza con el primer intento de escaneo** del estudiante (el lector está siempre activo y no hay botón de inicio); ver el cambio documentado en el evento 1.

```
duration_ms      = payment_completed_at - identification_started_at
average_duration = SUM(duration_ms de operaciones válidas y completadas)
                   / COUNT(operaciones válidas y completadas)
```

**Operación válida y completada:** un `service_id` que tiene un `identification_started` y un `payment_completed` posterior a ese inicio. En el flujo por pedidos, `payment_completed` se genera cuando se canjea el pedido en caja: automáticamente tras un escaneo válido (billetera) o cuando el operador confirma (efectivo) (ver evento 4). Las atenciones canceladas o sin pago no entran en el promedio, pero se miden aparte (embudo y errores) para que una mejora del promedio no esconda abandonos.

**Por qué es leading:** si baja el tiempo de cada atención, debería bajar la espera en la fila durante las horas pico, que es el valor central del producto. Este indicador se mueve antes que los resultados (lagging) como la satisfacción o la cantidad de viandas vendidas por franja.

## Dónde se generan los eventos

Todos los eventos los emite el **core Rust de la app del cajero** (`cashier/src-tauri`), que es donde pasa la atención. La app del alumno no emite eventos de esta métrica.

| Concepto | Valor |
|---|---|
| Unidad de análisis | Atención (`service_id`, UUID que se genera con el primer intento de escaneo; el core mantiene una atención abierta por operador). Una atención identifica y entrega **un pedido** (una vianda) |
| Reloj | Timestamp del core del cajero en UTC. Todas las duraciones se calculan con el mismo reloj |
| Almacenamiento | Tabla `analytics_events` en PostgreSQL. Las propiedades específicas de cada evento van en `properties` (JSONB) |
| `data_source` | `cashier_app` (uso real) o `simulator` (datos simulados para los escenarios) |
| Entrega | Asincrónica (cola en memoria + tarea en background). Ver [architecture.md](architecture.md) |

## Eventos

Propiedades comunes a todos los eventos: `event_id` (UUID v4, garantiza que no se duplique), `service_id`, `timestamp` (columna `occurred_at`) y `data_source`.

### 1. `identification_started`
**Disparador:** el **primer intento de escaneo** de una atención, válido o no, antes de identificar al estudiante. El lector de código de barras está siempre activo: cuando no hay una atención abierta del operador, el primer código que llega (leído por el lector o tipeado) la abre y emite este evento con el timestamp de ese intento. Los intentos siguientes (reintentos, tipeo manual) son parte de la misma atención. El estudiante se identifica escaneando el código de barras de su pedido.

| Propiedad | Tipo | Ejemplo |
|---|---|---|
| event_id | uuid | `9b1d…` |
| service_id | uuid | `c3f0…` |
| timestamp | timestamptz | `2026-11-16T12:03:11.402Z` |
| payment_method | `pending` | `pending` |
| operator_id | text | `caja-1` |
| data_source | `cashier_app` \| `simulator` | `cashier_app` |

> **Cambio respecto del plan de la cátedra (disparador):** la consigna dice "cuando el operador presiona *Iniciar atención*". Ese botón ya no existe: como el lector está siempre activo, el evento se genera con el primer escaneo. **La métrica conserva su significado:** sigue midiendo cuánto tarda la atención desde que empieza la identificación hasta que el pago se completa; lo único que cambia es que "empieza" ya no es una acción del operador sino el primer escaneo del estudiante. Ahora mide desde el primer escaneo hasta la entrega, así que lo que captura son las lecturas fallidas, el tipeo manual (con sus errores) y la espera del cobro en efectivo; no incluye el tiempo previo al primer escaneo ni el paso de "Iniciar atención", que desaparece. Si el estudiante se va y no hay un escaneo válido durante 60 s desde su último intento, la atención se cierra con `service_cancelled` (`identification_failed`) y no entra en el promedio.

> **Cambio respecto del plan de la cátedra (propiedad):** la consigna lista `payment_method` en este evento. Acá vale siempre `pending`, porque el medio de pago lo eligió el estudiante al hacer el pedido en su app y la caja recién lo conoce cuando escanea el código. Mantenemos la propiedad para no cambiar el esquema del evento. El medio real viaja en `identification_completed` y en `payment_completed`. La métrica no se ve afectada, porque usa solo los timestamps; para segmentar por medio de pago se usa `payment_completed.payment_method`.

### 2. `identification_completed`
**Disparador:** el sistema identifica correctamente al estudiante: el código corresponde a un pedido existente, abierto (pagado en billetera o pendiente de cobro en efectivo) y vigente.

| Propiedad | Tipo | Ejemplo |
|---|---|---|
| event_id, service_id, timestamp, data_source | — | — |
| identification_duration_ms | int | `3120` (= identificación − primer intento de escaneo) |
| identification_method | `scan` \| `manual` | `scan` |
| order_id *(agregado)* | uuid | id del pedido |
| payment_method *(agregado)* | `cash` \| `wallet` | `wallet` |

`identification_method`: `scan` si el código entró como lo escribe un lector (el lector de código de barras emula un teclado y tipea todo el código en menos de 100 ms, o se usó el botón "Simular escaneo"); `manual` si el operador lo tipeó a mano porque el código de barras no se podía leer.

### 3. `identification_failed` *(agregado)*
**Disparador:** un intento de identificación falla. La atención sigue abierta para reintentar.
**Por qué se agregó:** sin este evento, un error de identificación (por ejemplo, un código mal leído) y un error de pago o de entrega quedan mezclados, y en el escenario B no se podría saber cuál de los dos tramos genera la demora.

| Propiedad | Tipo | Ejemplo |
|---|---|---|
| event_id, service_id, timestamp, data_source | — | — |
| identification_method | `scan` \| `manual` | `manual` |
| error_reason | `invalid_format` \| `order_not_found` \| `order_already_redeemed` \| `order_cancelled` \| `order_expired` | `order_not_found` |

| `error_reason` | Cuándo |
|---|---|
| `invalid_format` | El texto no tiene el formato `SC-` + 6 caracteres válidos (lectura incompleta o tipeo con caracteres inválidos) |
| `order_not_found` | El formato es válido pero no existe un pedido con ese código (típicamente, un error de tipeo) |
| `order_already_redeemed` | El pedido ya fue retirado |
| `order_cancelled` | El estudiante canceló el pedido |
| `order_expired` | El pedido sigue abierto pero pasó su vigencia (hasta las 23:59 de Argentina del día en que se hizo) |

Un error de base de datos al buscar el pedido no genera este evento.

### 4. `payment_completed`
**Disparador:** el canje del pedido se registra correctamente en la base de datos. Quién lo dispara depende del medio de pago:
- **Billetera:** **automático**, justo después de un escaneo válido (`identification_completed`). El cajero no presiona nada.
- **Efectivo:** cuando el operador confirma en caja (Enter o botón "Confirmar"), después de cobrar el importe.

En ambos casos se genera **exclusivamente** después de que el `UPDATE` que pasa el pedido a `redeemed` se confirma; si falla, no se emite. Su timestamp es el momento en que el servidor **terminó de procesar** el pedido (hora de la solicitud + tiempo de procesamiento medido), así que una atención nunca mide 0 ms. En el simulador, la hora es simulada pero el tiempo de procesamiento es el real de la base de datos. El canje significa que se cobró y que se entregó la vianda: no hay un paso aparte de "registrar entrega".

| Propiedad | Tipo | Ejemplo |
|---|---|---|
| event_id, service_id, timestamp, data_source | — | — |
| transaction_id | uuid | id del pedido (`orders.id`) |
| payment_method | `cash` \| `wallet` | `wallet` |
| amount | decimal (ARS) | `4500.00` |
| currency | text | `ARS` |
| total_duration_ms | int | `11850` (= canje − primer intento de escaneo) → **valor de la métrica** |
| payment_duration_ms | int | `8730` (= canje − identificación; ejemplo de efectivo. En billetera es el tiempo que tarda el servidor en procesar el canje, del orden de milisegundos) |

**Qué significa "pago completado" con pedidos:**
- **Efectivo:** el operador cobra el importe en caja y confirma. Es el pago real, igual que antes.
- **Billetera:** el dinero ya se descontó cuando el estudiante hizo el pedido en la app (pago anticipado). En caja no hay paso de confirmación: el escaneo válido canjea el pedido y es el momento en que se entrega la vianda. `identification_completed` y `payment_completed` se emiten uno detrás del otro y `payment_duration_ms` es solo el tiempo que tarda el servidor en procesar el escaneo (milisegundos).

**Por qué la métrica conserva su significado:** la métrica mide cuánto tiempo dura la atención en caja desde que empieza la identificación del estudiante (su primer escaneo) hasta que el pago queda cerrado, es decir, cuando el estudiante ya puede retirarse con su comida. Ese punto final sigue siendo `payment_completed` en los dos medios, y se emite solo si el canje se registró. **La definición de la métrica no cambia** (inicio de la identificación → pago completado; el inicio es el primer escaneo, ver evento 1). Lo que cambia es el contenido de ese tramo: con billetera ya no incluye el descuento del saldo ni un paso manual de confirmación, y eso es justamente la mejora de producto que se busca medir. Como los tiempos de efectivo y billetera ahora son distintos por diseño, la métrica se analiza también segmentada por `payment_method` (ver [scenarios.md](scenarios.md)).

### 5. `payment_failed`
**Disparador:** falla un intento de canjear el pedido (el canje automático de billetera o la confirmación de efectivo). El pedido no se canjea y la atención sigue abierta.

| Propiedad | Tipo | Ejemplo |
|---|---|---|
| event_id, service_id, timestamp, data_source | — | — |
| payment_method | `cash` \| `wallet` \| `pending` | `cash` |
| error_reason | `order_already_redeemed` \| `order_not_identified` \| `db_error` \| `order_cancelled` \| `order_expired` \| `order_not_found` | `order_already_redeemed` |

| `error_reason` | Cuándo |
|---|---|
| `order_already_redeemed` | Otra atención canjeó el pedido entre el escaneo y la confirmación, o se repitió la confirmación de una atención ya cerrada |
| `order_not_identified` | Se confirmó sin haber identificado un pedido (`payment_method` = `pending`) |
| `db_error` | Error de base de datos al canjear |
| `order_cancelled`, `order_expired`, `order_not_found` | El pedido cambió después de identificarlo (el estudiante lo canceló o venció) |

Ya no existe el saldo insuficiente en caja: el saldo se valida cuando el estudiante hace el pedido en la app.

### 6. `service_cancelled`
**Disparador:** una atención iniciada termina sin completarse. Además de las cancelaciones del operador, la atención se cierra sola en dos casos: **60 s sin un escaneo válido** desde el último intento (`identification_failed`, con el timestamp del último intento + 60 s) y **un escaneo nuevo mientras un pedido en efectivo esperaba confirmación** (`student_left`: el estudiante se fue sin pagar y el siguiente ya está en el lector).

| Propiedad | Tipo | Ejemplo |
|---|---|---|
| event_id, service_id, timestamp, data_source | — | — |
| cancellation_reason | `operator_cancelled` \| `student_left` \| `no_cash` \| `identification_failed` | `no_cash` |

| `cancellation_reason` | Cuándo |
|---|---|
| `no_cash` | El estudiante con un pedido en efectivo no tiene con qué pagar (el operador cancela) |
| `operator_cancelled` | El operador cancela una atención en espera de cobro |
| `student_left` | El operador cancela porque el estudiante se fue, o llegó un escaneo nuevo mientras el cobro en efectivo seguía pendiente |
| `identification_failed` | Pasaron 60 s desde el último intento sin una identificación válida (regla de abandono) |

`no_cash` reemplaza a `insufficient_balance`: es el estudiante con un pedido en efectivo que no tiene con qué pagar.

## Flujo de eventos de una atención

```
identification_started ──► identification_failed* ──► identification_completed ──► payment_failed* ──► payment_completed
 (primer escaneo)           (reintento de escaneo)      (pedido identificado)         (canje falla)    (canje: automático en billetera, "Confirmar" en efectivo)
          │                                                                                              (métrica)
          └──────── service_cancelled (cancelación, o 60 s sin escaneo válido, o escaneo nuevo con cobro pendiente) ────
```

## Consultas de la métrica (vistas en `db/init/03_metrics.sql`)

| Vista | Uso |
|---|---|
| `v_service_durations` | `duration_ms` de cada atención válida y completada. Su columna `payment_method` sale de `payment_completed` (el medio real del pedido), así que sirve para segmentar la métrica por medio de pago |
| `v_metric_daily` | Promedio (la métrica), p50, p90 y volumen por día y `data_source` |
| `v_service_outcomes` | Embudo: atenciones iniciadas, completadas, canceladas, con errores de identificación y con errores de pago |
| `v_error_reasons` | Desglose de errores y cancelaciones por motivo |

```sql
-- Métrica: promedio por día, solo uso real
SELECT day, completed_services, avg_duration_ms / 1000.0 AS avg_seconds
FROM v_metric_daily WHERE data_source = 'cashier_app' ORDER BY day;
```

## Calidad del dato

- `event_id` es la PK, así que un reintento de inserción no duplica eventos.
- `payment_completed` se emite solo después de que el canje se confirma en la base. Una confirmación rechazada nunca cuenta como completada.
- Un pedido se puede canjear una sola vez: el canje es un `UPDATE orders SET status = 'redeemed' … WHERE status IN ('paid', 'pending_cash') AND valid_until > ahora` condicional y atómico (si dos atenciones compiten por el mismo pedido, gana una), y `orders.service_id` es `UNIQUE`, así que tampoco puede haber dos canjes para la misma atención. Por eso no hay dos `payment_completed` para un mismo pedido.
- Los datos simulados se separan con `data_source = 'simulator'` y llevan `properties.scenario` (`A`/`B`).
- Riesgo aceptado: como la entrega es asincrónica, si la app se cierra de golpe se pueden perder los eventos que todavía estaban en la cola. Esto afecta a la analítica, no al canje.
