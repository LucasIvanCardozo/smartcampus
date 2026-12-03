import { invoke } from "@tauri-apps/api/core";

export type PaymentMethod = "cash" | "wallet";

/** Result of a valid scan: wallet orders are delivered at once, cash orders wait for the operator. */
export type ScanOutcome =
  | {
      status: "delivered";
      service_id: string;
      code: string;
      student_name: string;
      legajo: string;
      payment_method: PaymentMethod;
      amount_cents: number;
    }
  | { status: "awaiting_cash"; service_id: string; code: string; student_name: string; legajo: string; amount_cents: number };
export type Redeemed = { order_id: string; code: string; payment_method: PaymentMethod; amount_cents: number };
export type RecentOperation = {
  order_id: string;
  code: string;
  student_name: string;
  payment_method: PaymentMethod;
  amount_cents: number;
  redeemed_at: string;
};
export type OpenOrder = { code: string; student_name: string; payment_method: PaymentMethod };
export type DailyMetric = {
  day: string;
  data_source: string;
  completed_services: number;
  avg_duration_ms: number;
  p50_duration_ms: number;
  p90_duration_ms: number;
};
export type Outcome = {
  day: string;
  data_source: string;
  started: number;
  completed: number;
  cancelled: number;
  with_identification_errors: number;
  with_payment_errors: number;
};
export type ErrorCount = { event_name: string; reason: string | null; occurrences: number };
export type MetricsSummary = { today: string; daily: DailyMetric[]; outcomes: Outcome[]; errors: ErrorCount[] };

export type AppError = { code: string; message: string };

const ERROR_TEXT: Record<string, string> = {
  invalid_format: "Código inválido. Debe ser como SC-7K4P2Q. Reintentá el escaneo o escribilo a mano.",
  order_not_found: "No existe ningún pedido con ese código. Revisá que esté bien escrito.",
  order_already_redeemed: "Este pedido ya fue entregado. No se puede cobrar ni entregar de nuevo.",
  order_cancelled: "Este pedido fue cancelado por el estudiante.",
  order_expired: "Este pedido está vencido (era válido solo hasta el fin del día en que se hizo).",
  order_not_identified: "Primero hay que escanear el pedido.",
  service_not_found: "La atención ya no está abierta.",
  db_error: "Error de base de datos. Reintentá en unos segundos.",
};

export function errorText(e: AppError): string {
  return ERROR_TEXT[e.code] ?? `Error inesperado (${e.message})`;
}

function toAppError(e: unknown): AppError {
  if (typeof e === "object" && e !== null && "code" in e) return e as AppError;
  return { code: "unknown", message: String(e) };
}

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(cmd, args);
  } catch (e) {
    throw toAppError(e);
  }
}

export const scan = (operator_id: string, raw_input: string, method: "scan" | "manual") =>
  call<ScanOutcome>("scan", { operator_id, raw_input, method });
export const expireStale = () => call<number>("expire_stale");
export const confirmService = (service_id: string) => call<Redeemed>("confirm_service", { service_id });
export const cancelService = (service_id: string, reason: string) => call<void>("cancel_service", { service_id, reason });
export const recentOperations = (limit: number) => call<RecentOperation[]>("recent_operations", { limit });
export const openOrdersToday = () => call<OpenOrder[]>("open_orders_today");
export const metricsSummary = (data_source: string | null) => call<MetricsSummary>("metrics_summary", { data_source });

const money = new Intl.NumberFormat("es-AR", { style: "currency", currency: "ARS" });
export const formatMoney = (cents: number) => money.format(cents / 100);
export const formatSeconds = (ms: number) => `${(ms / 1000).toFixed(1).replace(".", ",")} s`;
