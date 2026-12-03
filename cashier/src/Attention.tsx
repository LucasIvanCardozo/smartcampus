import { useEffect, useRef, useState } from "react";
import {
  AppError,
  Identified,
  OpenOrder,
  Redeemed,
  cancelService,
  confirmService,
  errorText,
  formatMoney,
  identifyOrder,
  openOrdersToday,
  startService,
} from "./api";

const CANCEL_REASONS: [string, string][] = [
  ["operator_cancelled", "Cancelado por el operador"],
  ["student_left", "El estudiante se fue"],
  ["no_cash", "Sin efectivo"],
  ["identification_failed", "No se pudo identificar"],
];

/** A barcode scanner (keyboard wedge) types the whole code within this time; a person does not. */
const SCAN_MAX_MS = 100;

const methodLabel = (m: string) => (m === "cash" ? "Efectivo" : "Billetera");

type Phase = "idle" | "identify" | "confirm" | "done";

export default function Attention({ operatorId, onChanged }: { operatorId: string; onChanged: () => void }) {
  const [phase, setPhase] = useState<Phase>("idle");
  const [serviceId, setServiceId] = useState("");
  const [code, setCode] = useState("");
  const [ident, setIdent] = useState<Identified | null>(null);
  const [done, setDone] = useState<Redeemed | null>(null);
  const [openOrders, setOpenOrders] = useState<OpenOrder[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [cancelReason, setCancelReason] = useState("operator_cancelled");
  const inputRef = useRef<HTMLInputElement>(null);
  const firstKeyAt = useRef(0);

  // Keep the code field focused so the scanner can type into it.
  useEffect(() => {
    if (phase === "identify") inputRef.current?.focus();
  }, [phase, error]);

  // Open orders for the "Simular escaneo" demo list.
  useEffect(() => {
    if (phase === "identify") openOrdersToday().then(setOpenOrders).catch(() => setOpenOrders([]));
  }, [phase, error]);

  /** Runs an action with the busy flag set (disables buttons while in flight). */
  async function run(action: () => Promise<void>) {
    if (busy) return;
    setBusy(true);
    try {
      await action();
    } catch (e) {
      setError(errorText(e as AppError));
    } finally {
      setBusy(false);
    }
  }

  const start = () =>
    run(async () => {
      setServiceId(await startService(operatorId));
      setPhase("identify");
      setError(null);
      setCode("");
      setIdent(null);
      setDone(null);
      setCancelReason("operator_cancelled");
      onChanged();
    });

  /** Redeems the identified order (meal delivered). */
  async function redeem() {
    try {
      setDone(await confirmService(serviceId));
      setPhase("done");
      onChanged();
    } catch (e) {
      // The order cannot be redeemed anymore (redeemed elsewhere, cancelled, expired): scan another one.
      if (["order_already_redeemed", "order_cancelled", "order_expired"].includes((e as AppError).code)) {
        setIdent(null);
        setPhase("identify");
      }
      throw e;
    }
  }

  const identify = (raw: string, how: "scan" | "manual") =>
    run(async () => {
      setError(null);
      setCode("");
      const order = await identifyOrder(serviceId, raw, how);
      setIdent(order);
      // Prepaid wallet orders need no operator decision: a valid scan redeems them right away.
      // Cash orders stop at the confirm step so the operator can collect the money first.
      if (order.payment_method === "wallet") {
        await redeem();
      } else {
        setPhase("confirm");
      }
    });

  const confirm = () =>
    run(async () => {
      setError(null);
      await redeem();
    });

  const cancel = () =>
    run(async () => {
      await cancelService(serviceId, cancelReason);
      setPhase("idle");
      setError(null);
      onChanged();
    });

  const onCodeChange = (v: string) => {
    if (code === "") firstKeyAt.current = performance.now();
    setCode(v);
  };

  const submitCode = () => {
    if (!code.trim()) return;
    const elapsed = performance.now() - firstKeyAt.current;
    identify(code, elapsed < SCAN_MAX_MS ? "scan" : "manual");
  };

  return (
    <section className="panel">
      <h2>Atención</h2>

      {phase === "idle" && (
        <>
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
              submitCode();
            }}
          >
            <input
              ref={inputRef}
              className="dni-input"
              value={code}
              onChange={(e) => onCodeChange(e.target.value)}
              placeholder="Escaneá el código de barras del pedido o escribí el código (SC-XXXXXX) y presioná Enter"
              autoFocus
            />
            <button type="submit" disabled={busy || !code.trim()}>
              Identificar
            </button>
          </form>
          {error && <p className="error">{error}</p>}
          <div className="row wrap">
            <span>Simular escaneo:</span>
            {openOrders.length === 0 && <span className="muted">No hay pedidos abiertos (crealos desde la app del estudiante).</span>}
            {openOrders.map((o) => (
              <button key={o.code} disabled={busy} onClick={() => identify(o.code, "scan")}>
                {o.code} · {o.student_name} ({methodLabel(o.payment_method)})
              </button>
            ))}
          </div>
        </>
      )}

      {phase === "confirm" && ident && (
        <div>
          <h3>{ident.student_name}</h3>
          <dl className="details">
            <dt>Legajo</dt>
            <dd>{ident.legajo}</dd>
            <dt>Pedido</dt>
            <dd>{ident.code}</dd>
            <dt>Forma de pago</dt>
            <dd>{methodLabel(ident.payment_method)}</dd>
          </dl>
          <p>
            {ident.payment_method === "wallet" ? (
              <span className="badge ok big-badge">PAGADO CON BILLETERA — entregar vianda</span>
            ) : (
              <span className="badge cash big-badge">COBRAR EN EFECTIVO: {formatMoney(ident.amount_cents)}</span>
            )}
          </p>
          {error && <p className="error">{error}</p>}
          <button className="big primary" onClick={confirm} disabled={busy}>
            {busy ? "Procesando…" : "Confirmar"}
          </button>
        </div>
      )}

      {phase === "done" && done && (
        <div className="success">
          <h3>✔ Pedido {done.code} entregado</h3>
          <p>
            {formatMoney(done.amount_cents)} — {methodLabel(done.payment_method)}
          </p>
          <button className="big" onClick={() => setPhase("idle")}>
            Nueva atención
          </button>
        </div>
      )}

      {(phase === "identify" || phase === "confirm") && (
        <div className="row cancel">
          <select value={cancelReason} onChange={(e) => setCancelReason(e.target.value)} disabled={busy}>
            {CANCEL_REASONS.map(([c, label]) => (
              <option key={c} value={c}>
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
