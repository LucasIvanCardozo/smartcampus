import { useEffect, useState } from "react";
import { MetricsSummary, formatSeconds, metricsSummary } from "./api";

const SOURCES: [string, string][] = [
  ["", "Todas"],
  ["cashier_app", "Caja (uso real)"],
  ["simulator", "Simulador"],
];

const EVENT_LABEL: Record<string, string> = {
  identification_failed: "Error de identificación",
  payment_failed: "Error de pago",
  service_cancelled: "Cancelación",
};

const REASON_LABEL: Record<string, string> = {
  invalid_format: "Lectura inválida",
  student_not_found: "Estudiante no encontrado",
  student_inactive: "Estudiante inactivo",
  insufficient_balance: "Saldo insuficiente",
  duplicate_charge: "Cobro duplicado",
  possible_duplicate: "Posible duplicado",
  student_not_identified: "Estudiante sin identificar",
  db_error: "Error de base de datos",
  operator_cancelled: "Cancelado por el operador",
  student_left: "El estudiante se fue",
  identification_failed: "No se pudo identificar",
};

export default function Metrics() {
  const [source, setSource] = useState("");
  const [data, setData] = useState<MetricsSummary | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = () =>
    metricsSummary(source || null)
      .then((d) => {
        setData(d);
        setError(null);
      })
      .catch(() => setError("No se pudieron cargar las métricas."));

  useEffect(() => {
    load();
  }, [source]);

  const today = data?.daily.filter((d) => d.day === data.today) ?? [];

  return (
    <section className="panel">
      <h2>Métricas: tiempo de identificación y pago</h2>
      <div className="row">
        <label>
          Origen de datos:{" "}
          <select value={source} onChange={(e) => setSource(e.target.value)}>
            {SOURCES.map(([v, l]) => (
              <option key={v} value={v}>
                {l}
              </option>
            ))}
          </select>
        </label>
        <button onClick={load}>Actualizar</button>
      </div>
      {error && <p className="error">{error}</p>}
      {data && (
        <>
          <h3>Hoy ({data.today})</h3>
          {today.length === 0 ? (
            <p className="muted">Sin operaciones completadas hoy.</p>
          ) : (
            <div className="cards">
              {today.map((d) => (
                <div className="card" key={d.data_source}>
                  <div className="muted">{d.data_source}</div>
                  <div className="big-number">{formatSeconds(d.avg_duration_ms)}</div>
                  <div>promedio · p50 {formatSeconds(d.p50_duration_ms)} · p90 {formatSeconds(d.p90_duration_ms)}</div>
                  <div>{d.completed_services} cobros completados</div>
                </div>
              ))}
            </div>
          )}

          <h3>Por día</h3>
          <table>
            <thead>
              <tr>
                <th>Día</th>
                <th>Origen</th>
                <th>Completadas</th>
                <th>Promedio</th>
                <th>p50</th>
                <th>p90</th>
              </tr>
            </thead>
            <tbody>
              {data.daily.map((d) => (
                <tr key={d.day + d.data_source}>
                  <td>{d.day}</td>
                  <td>{d.data_source}</td>
                  <td>{d.completed_services}</td>
                  <td>{formatSeconds(d.avg_duration_ms)}</td>
                  <td>{formatSeconds(d.p50_duration_ms)}</td>
                  <td>{formatSeconds(d.p90_duration_ms)}</td>
                </tr>
              ))}
            </tbody>
          </table>

          <h3>Atenciones por día</h3>
          <table>
            <thead>
              <tr>
                <th>Día</th>
                <th>Origen</th>
                <th>Iniciadas</th>
                <th>Completadas</th>
                <th>Canceladas</th>
                <th>Con error de identificación</th>
                <th>Con error de pago</th>
              </tr>
            </thead>
            <tbody>
              {data.outcomes.map((o) => (
                <tr key={o.day + o.data_source}>
                  <td>{o.day}</td>
                  <td>{o.data_source}</td>
                  <td>{o.started}</td>
                  <td>{o.completed}</td>
                  <td>{o.cancelled}</td>
                  <td>{o.with_identification_errors}</td>
                  <td>{o.with_payment_errors}</td>
                </tr>
              ))}
            </tbody>
          </table>

          <h3>Motivos de error y cancelación</h3>
          {data.errors.length === 0 ? (
            <p className="muted">Sin errores registrados.</p>
          ) : (
            <table>
              <thead>
                <tr>
                  <th>Tipo</th>
                  <th>Motivo</th>
                  <th>Cantidad</th>
                </tr>
              </thead>
              <tbody>
                {data.errors.map((e) => (
                  <tr key={e.event_name + e.reason}>
                    <td>{EVENT_LABEL[e.event_name] ?? e.event_name}</td>
                    <td>{REASON_LABEL[e.reason ?? ""] ?? e.reason}</td>
                    <td>{e.occurrences}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </>
      )}
    </section>
  );
}
