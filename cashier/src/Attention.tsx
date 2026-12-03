import { useEffect, useRef, useState } from "react";
import {
  AppError,
  Identification,
  Operation,
  PaymentMethod,
  cancelService,
  confirmPayment,
  errorText,
  formatMoney,
  identifyStudent,
  registerDelivery,
  startService,
} from "./api";

// Seed students (db/init/02_seed.sql) used by the "Simular escaneo" buttons.
const SEED = [
  { dni: "40111222", last: "GOMEZ", first: "ANA" },
  { dni: "41222333", last: "PEREZ", first: "BRUNO" },
  { dni: "42333444", last: "DIAZ", first: "CARLA" },
  { dni: "43444555", last: "ROMERO", first: "DIEGO" },
  { dni: "44555666", last: "SOSA", first: "ELENA" },
];

/** Realistic PDF417 string of the new DNI format: tramite@APELLIDO@NOMBRE@SEXO@DNI@EJEMPLAR@NACIMIENTO@EMISION */
const pdf417 = (dni: string, last: string, first: string) =>
  `0${dni}123@${last}@${first}@F@${dni}@A@01/01/2000@01/01/2020@231`;

const CANCEL_REASONS: [string, string][] = [
  ["operator_cancelled", "Cancelado por el operador"],
  ["student_left", "El estudiante se fue"],
  ["insufficient_balance", "Saldo insuficiente"],
  ["identification_failed", "No se pudo identificar"],
];

type Phase = "idle" | "identify" | "confirm" | "done";

export default function Attention({ operatorId, onChanged }: { operatorId: string; onChanged: () => void }) {
  const [method, setMethod] = useState<PaymentMethod>("cash");
  const [phase, setPhase] = useState<Phase>("idle");
  const [serviceId, setServiceId] = useState("");
  const [dni, setDni] = useState("");
  const [ident, setIdent] = useState<Identification | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [askRepeat, setAskRepeat] = useState(false);
  const [op, setOp] = useState<Operation | null>(null);
  const [delivered, setDelivered] = useState(false);
  const [cancelReason, setCancelReason] = useState("operator_cancelled");
  const inputRef = useRef<HTMLInputElement>(null);

  // Keep the DNI field focused so the scanner (keyboard wedge) can type into it.
  useEffect(() => {
    if (phase === "identify") inputRef.current?.focus();
  }, [phase, error]);

  /** Runs an action with the busy flag set (disables buttons while in flight). */
  async function run(action: () => Promise<void>) {
    if (busy) return;
    setBusy(true);
    try {
      await action();
    } catch (e) {
      const err = e as AppError;
      setError(errorText(err));
      if (err.code === "insufficient_balance") setCancelReason("insufficient_balance");
      if (["invalid_format", "student_not_found", "student_inactive"].includes(err.code)) setCancelReason("identification_failed");
    } finally {
      setBusy(false);
    }
  }

  const start = () =>
    run(async () => {
      setServiceId(await startService(operatorId, method));
      setPhase("identify");
      setError(null);
      setDni("");
      setIdent(null);
      setOp(null);
      setDelivered(false);
      setAskRepeat(false);
      setCancelReason("operator_cancelled");
      onChanged();
    });

  const identify = (raw: string, how: "scan" | "manual") =>
    run(async () => {
      setError(null);
      setDni("");
      setIdent(await identifyStudent(serviceId, raw, how));
      setPhase("confirm");
    });

  const confirm = (allowRepeat: boolean) =>
    run(async () => {
      setError(null);
      try {
        setOp(await confirmPayment(serviceId, allowRepeat));
        setAskRepeat(false);
        setPhase("done");
        onChanged();
      } catch (e) {
        if ((e as AppError).code === "possible_duplicate") {
          setAskRepeat(true);
          return;
        }
        throw e;
      }
    });

  const cancel = () =>
    run(async () => {
      await cancelService(serviceId, cancelReason);
      setPhase("idle");
      setError(null);
      setAskRepeat(false);
      onChanged();
    });

  const deliver = () =>
    run(async () => {
      await registerDelivery(op!.id);
      setDelivered(true);
      onChanged();
    });

  return (
    <section className="panel">
      <h2>Atención</h2>

      {phase === "idle" && (
        <>
          <div className="row">
            <span>Forma de pago:</span>
            <label>
              <input type="radio" checked={method === "cash"} onChange={() => setMethod("cash")} /> Efectivo
            </label>
            <label>
              <input type="radio" checked={method === "wallet"} onChange={() => setMethod("wallet")} /> Billetera
            </label>
          </div>
          <button className="big primary" onClick={start} disabled={busy}>
            Iniciar atención
          </button>
          {error && <p className="error">{error}</p>}
        </>
      )}

      {phase === "identify" && (
        <>
          <form
            className="row"
            onSubmit={(e) => {
              e.preventDefault();
              if (dni.trim()) identify(dni, dni.includes("@") ? "scan" : "manual");
            }}
          >
            <input
              ref={inputRef}
              className="dni-input"
              value={dni}
              onChange={(e) => setDni(e.target.value)}
              placeholder="Escaneá el DNI o escribí el número y presioná Enter"
              autoFocus
            />
            <button type="submit" disabled={busy || !dni.trim()}>
              Identificar
            </button>
          </form>
          {error && <p className="error">{error}</p>}
          <div className="row wrap">
            <span>Simular escaneo:</span>
            {SEED.map((s) => (
              <button key={s.dni} disabled={busy} onClick={() => identify(pdf417(s.dni, s.last, s.first), "scan")}>
                {s.first[0] + s.first.slice(1).toLowerCase()}
              </button>
            ))}
            <button disabled={busy} onClick={() => identify("%&/(lectura dañada)", "scan")}>
              Lectura inválida
            </button>
            <button disabled={busy} onClick={() => identify(pdf417("70000000", "NADIE", "NADIE"), "scan")}>
              DNI inexistente
            </button>
          </div>
        </>
      )}

      {phase === "confirm" && ident && (
        <div>
          <h3>{ident.student.full_name}</h3>
          <dl className="details">
            <dt>DNI</dt>
            <dd>{ident.student.dni}</dd>
            <dt>Legajo</dt>
            <dd>{ident.student.legajo}</dd>
            <dt>Saldo</dt>
            <dd>{formatMoney(ident.balance_cents)}</dd>
            <dt>Importe a cobrar</dt>
            <dd className="amount">{formatMoney(ident.amount_cents)}</dd>
            <dt>Forma de pago</dt>
            <dd>{method === "cash" ? "Efectivo" : "Billetera"}</dd>
          </dl>
          <p>
            <span className={ident.sufficient_balance ? "badge ok" : "badge bad"}>
              {ident.sufficient_balance ? "Saldo suficiente" : "Saldo insuficiente"}
            </span>
          </p>
          {ident.recent_purchase_seconds_ago !== null && (
            <p className="warning">Atención: este estudiante compró hace {ident.recent_purchase_seconds_ago} s.</p>
          )}
          {error && <p className="error">{error}</p>}
          {askRepeat ? (
            <div className="warning box">
              <p>Este estudiante ya tiene una compra reciente (menos de 2 minutos). ¿Cobrar otra vianda de todos modos?</p>
              <button className="primary" onClick={() => confirm(true)} disabled={busy}>
                Sí, cobrar de nuevo
              </button>{" "}
              <button onClick={() => setAskRepeat(false)} disabled={busy}>
                Volver
              </button>
            </div>
          ) : (
            <button className="big primary" onClick={() => confirm(false)} disabled={busy}>
              {busy ? "Procesando…" : "Confirmar cobro"}
            </button>
          )}
        </div>
      )}

      {phase === "done" && op && (
        <div className="success">
          <h3>✔ Cobro registrado</h3>
          <p>
            {formatMoney(op.amount_cents)} — {op.payment_method === "cash" ? "Efectivo" : "Billetera"}
            {op.balance_after_cents !== null && <> — saldo restante {formatMoney(op.balance_after_cents)}</>}
          </p>
          <p className="muted">Transacción: {op.id}</p>
          {error && <p className="error">{error}</p>}
          <button className="big primary" onClick={deliver} disabled={busy || delivered}>
            {delivered ? "Vianda entregada ✔" : "Registrar entrega de vianda"}
          </button>{" "}
          <button className="big" onClick={() => setPhase("idle")}>
            Nueva atención
          </button>
        </div>
      )}

      {(phase === "identify" || phase === "confirm") && (
        <div className="row cancel">
          <select value={cancelReason} onChange={(e) => setCancelReason(e.target.value)} disabled={busy}>
            {CANCEL_REASONS.map(([code, label]) => (
              <option key={code} value={code}>
                {label}
              </option>
            ))}
          </select>
          <button onClick={cancel} disabled={busy}>
            Cancelar atención
          </button>
        </div>
      )}
    </section>
  );
}
