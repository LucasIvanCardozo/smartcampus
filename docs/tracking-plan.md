# Tracking plan — SmartCampus

## Métrica seleccionada (TP Métricas I)

**Leading indicator:** Tiempo promedio de identificación y pago por estudiante.

**Definición:** tiempo que transcurre desde que el operador inicia la identificación del estudiante hasta que el pago se completa correctamente.

```
duration_ms      = payment_completed_at - identification_started_at
average_duration = SUM(duration_ms de operaciones válidas y completadas)
                   / COUNT(operaciones válidas y completadas)
```

**Operación válida y completada:** un `service_id` que tiene un `identification_started` y un `payment_completed` posterior a ese inicio. Las atenciones canceladas o sin pago no entran en el promedio, pero se miden aparte (embudo y errores) para que una mejora del promedio no esconda abandonos.

**Por qué es leading:** si baja el tiempo de cada atención, debería bajar la espera en la fila durante las horas pico, que es el valor central del producto. Este indicador se mueve antes que los resultados (lagging) como la satisfacción o la cantidad de viandas vendidas por franja.

## Dónde se generan los eventos

Todos los eventos los emite el **core Rust de la app del cajero** (`cashier/src-tauri`), que es donde pasa la atención. La app del alumno no emite eventos de esta métrica.

| Concepto | Valor |
|---|---|
| Unidad de análisis | Atención (`service_id`, UUID que se genera al presionar "Iniciar atención") |
| Reloj | Timestamp del core del cajero en UTC. Todas las duraciones se calculan con el mismo reloj |
| Almacenamiento | Tabla `analytics_events` en PostgreSQL. Las propiedades específicas de cada evento van en `properties` (JSONB) |
| `data_source` | `cashier_app` (uso real) o `simulator` (datos simulados para los escenarios) |
| Entrega | Asincrónica (cola en memoria + tarea en background). Ver [architecture.md](architecture.md) |

## Eventos

Propiedades comunes a todos los eventos: `event_id` (UUID v4, garantiza que no se duplique), `service_id`, `timestamp` (columna `occurred_at`) y `data_source`.

### 1. `identification_started`
**Disparador:** el operador presiona **"Iniciar atención"**, antes de identificar al estudiante.

| Propiedad | Tipo | Ejemplo |
|---|---|---|
| event_id | uuid | `9b1d…` |
| service_id | uuid | `c3f0…` |
| timestamp | timestamptz | `2026-11-16T12:03:11.402Z` |
| payment_method | `cash` \| `wallet` | `wallet` |
| operator_id | text | `caja-1` |
| data_source | `cashier_app` \| `simulator` | `cashier_app` |

### 2. `identification_completed`
**Disparador:** el sistema identifica correctamente al estudiante: DNI válido, estudiante existente y activo.

| Propiedad | Tipo | Ejemplo |
|---|---|---|
| event_id, service_id, timestamp, data_source | — | — |
| identification_duration_ms | int | `3120` (= identificación − inicio) |
| identification_method | `scan` \| `manual` | `scan` |

### 3. `identification_failed` *(agregado)*
**Disparador:** un intento de identificación falla. La atención sigue abierta para reintentar.
**Por qué se agregó:** sin este evento, un error de identificación (por ejemplo, un DNI mal leído) y un error de pago (por ejemplo, saldo insuficiente) quedan mezclados, y en el escenario B no se podría saber cuál de los dos tramos genera la demora.

| Propiedad | Tipo | Ejemplo |
|---|---|---|
| event_id, service_id, timestamp, data_source | — | — |
| identification_method | `scan` \| `manual` | `scan` |
| error_reason | `invalid_format` \| `student_not_found` \| `student_inactive` | `invalid_format` |

### 4. `payment_completed`
**Disparador:** se genera **exclusivamente** después de que la transacción de cobro se confirma (commit) en la base de datos.

| Propiedad | Tipo | Ejemplo |
|---|---|---|
| event_id, service_id, timestamp, data_source | — | — |
| transaction_id | uuid | id de `operations` |
| payment_method | `cash` \| `wallet` | `wallet` |
| amount | decimal (ARS) | `4500.00` |
| currency | text | `ARS` |
| total_duration_ms | int | `11850` (= pago − inicio) → **valor de la métrica** |
| payment_duration_ms | int | `8730` (= pago − identificación) |

### 5. `payment_failed`
**Disparador:** falla un intento de cobro. No se descuenta saldo.

| Propiedad | Tipo | Ejemplo |
|---|---|---|
| event_id, service_id, timestamp, data_source | — | — |
| payment_method | `cash` \| `wallet` | `wallet` |
| error_reason | `insufficient_balance` \| `duplicate_charge` \| `possible_duplicate` \| `student_not_identified` \| `db_error` | `insufficient_balance` |

### 6. `service_cancelled`
**Disparador:** una atención iniciada termina sin completarse.

| Propiedad | Tipo | Ejemplo |
|---|---|---|
| event_id, service_id, timestamp, data_source | — | — |
| cancellation_reason | `operator_cancelled` \| `insufficient_balance` \| `identification_failed` \| `student_left` | `insufficient_balance` |

## Flujo de eventos de una atención

```
identification_started ──► identification_failed* ──► identification_completed ──► payment_failed* ──► payment_completed
          │                                                                                              (métrica)
          └──────────────────────────────── service_cancelled (en cualquier punto) ──────────────────────────
```

## Consultas de la métrica (vistas en `db/init/03_metrics.sql`)

| Vista | Uso |
|---|---|
| `v_service_durations` | `duration_ms` de cada atención válida y completada |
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
- `payment_completed` se emite solo después del commit. Un cobro rechazado nunca cuenta como completado.
- `service_id UNIQUE` en `operations`, así que no puede haber dos cobros para la misma atención.
- Los datos simulados se separan con `data_source = 'simulator'` y llevan `properties.scenario` (`A`/`B`).
- Riesgo aceptado: como la entrega es asincrónica, si la app se cierra de golpe se pueden perder los eventos que todavía estaban en la cola. Esto afecta a la analítica, no al cobro.
