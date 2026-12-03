import { invoke } from "@tauri-apps/api/core";

export type PaymentMethod = "cash" | "wallet";

export type Student = { id: string; full_name: string; dni: string; legajo: string };
export type Identification = {
  student: Student;
  balance_cents: number;
  amount_cents: number;
  sufficient_balance: boolean;
  recent_purchase_seconds_ago: number | null;
};
export type Operation = { id: string; amount_cents: number; payment_method: PaymentMethod; balance_after_cents: number | null };
export type RecentOperation = {
  id: string;
  student_name: string;
  payment_method: PaymentMethod;
  amount_cents: number;
  created_at: string;
  delivered: boolean;
};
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
  student_not_found: "No se encontró ningún estudiante con ese DNI.",
  invalid_format: "No se pudo leer el DNI. Reintentá el escaneo o ingresalo a mano.",
  student_inactive: "El estudiante está inactivo y no puede ser atendido.",
  insufficient_balance: "Saldo insuficiente en la billetera.",
  duplicate_charge: "Esta atención ya fue cobrada. No se cobró de nuevo.",
  possible_duplicate: "Este estudiante ya tiene una compra reciente.",
  student_not_identified: "Primero hay que identificar al estudiante.",
  service_not_found: "La atención ya no está abierta.",
  already_delivered: "La vianda ya fue registrada como entregada.",
  operation_not_found: "No se encontró la operación.",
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

export const startService = (operator_id: string, payment_method: PaymentMethod) =>
  call<string>("start_service", { operator_id, payment_method });
export const identifyStudent = (service_id: string, raw_input: string, method: "scan" | "manual") =>
  call<Identification>("identify_student", { service_id, raw_input, method });
export const confirmPayment = (service_id: string, allow_repeat: boolean) =>
  call<Operation>("confirm_payment", { service_id, allow_repeat });
export const cancelService = (service_id: string, reason: string) => call<void>("cancel_service", { service_id, reason });
export const registerDelivery = (operation_id: string) => call<void>("register_delivery", { operation_id });
export const recentOperations = (limit: number) => call<RecentOperation[]>("recent_operations", { limit });
export const metricsSummary = (data_source: string | null) => call<MetricsSummary>("metrics_summary", { data_source });

const money = new Intl.NumberFormat("es-AR", { style: "currency", currency: "ARS" });
export const formatMoney = (cents: number) => money.format(cents / 100);
export const formatSeconds = (ms: number) => `${(ms / 1000).toFixed(1).replace(".", ",")} s`;
