import { useCallback, useEffect, useRef, useState } from "react";
import { AppError, OpenOrder, ScanOutcome, cancelService, confirmService, errorText, expireStale, formatMoney, openOrdersToday, scan } from "./api";

type Awaiting = Extract<ScanOutcome, { status: "awaiting_cash" }>;
type Notice = { kind: "ok" | "error"; text: string };

const CANCEL_REASONS: [string, string][] = [
  ["no_cash", "Sin efectivo"],
  ["operator_cancelled", "Cancelado por el operador"],
  ["student_left", "El estudiante se fue"],
];

/** A barcode scanner (keyboard wedge) types the whole code within this time; a person does not. */
const SCAN_MAX_MS = 100;
/** How long a result notice stays on screen. */
const NOTICE_MS = 4000;
/** How often abandoned attentions (no valid scan for 60 s) are closed even without a new scan. */
const EXPIRE_EVERY_MS = 10_000;
/** What the "Simular lectura fallida" button sends: the scanner read noise instead of the barcode. */
const UNREADABLE_CODE = "?#&%";

const methodLabel = (m: string) => (m === "cash" ? "Efectivo" : "Billetera");

export default function Attention({ operatorId, onChanged }: { operatorId: string; onChanged: () => void }) {
  const [code, setCode] = useState("");
  const [awaiting, setAwaiting] = useState<Awaiting | null>(null);
  const [notice, setNotice] = useState<Notice | null>(null);
  const [openOrders, setOpenOrders] = useState<OpenOrder[]>([]);
  const [busy, setBusy] = useState(false);
  const [cancelReason, setCancelReason] = useState("no_cash");
  const inputRef = useRef<HTMLInputElement>(null);
  const firstKeyAt = useRef(0);
  const noticeTimer = useRef<number | undefined>(undefined);

  const focusInput = useCallback(() => inputRef.current?.focus(), []);

  /** Shows a notice that disappears by itself. */
  const show = useCallback((n: Notice | null) => {
    window.clearTimeout(noticeTimer.current);
    setNotice(n);
    if (n) noticeTimer.current = window.setTimeout(() => setNotice(null), NOTICE_MS);
  }, []);

  useEffect(() => {
    focusInput();
    return () => window.clearTimeout(noticeTimer.current);
  }, [focusInput]);

  // Open orders for the "Simular escaneo" demo list; refreshed after every result.
  useEffect(() => {
    openOrdersToday().then(setOpenOrders).catch(() => setOpenOrders([]));
  }, [notice, awaiting]);

  // Abandoned attentions are closed by the core; the UI only asks it to check from time to time.
  useEffect(() => {
    const id = window.setInterval(() => {
      expireStale()
        .then((closed) => closed > 0 && onChanged())
        .catch(() => undefined);
    }, EXPIRE_EVERY_MS);
    return () => window.clearInterval(id);
  }, [onChanged]);

  /** Sends a code through the scan path (real scanner, typing, or the simulation buttons). */
  async function submit(raw: string, how: "scan" | "manual") {
    setCode("");
    setAwaiting(null); // a new scan leaves a waiting cash order behind (the core cancels it)
    show(null);
    try {
      const out = await scan(operatorId, raw, how);
      if (out.status === "delivered") {
        show({
          kind: "ok",
          text: `✔ Pedido ${out.code} entregado — ${out.student_name} (Legajo ${out.legajo}) · ${methodLabel(out.payment_method)} ${formatMoney(out.amount_cents)}`,
        });
      } else {
        setAwaiting(out);
      }
    } catch (e) {
      show({ kind: "error", text: errorText(e as AppError) });
    } finally {
      onChanged();
      focusInput();
    }
  }

  /** Runs a cash-card action (confirm / cancel) with the busy flag set. */
  async function act(action: () => Promise<void>) {
    if (busy) return;
    setBusy(true);
    try {
      await action();
    } catch (e) {
      const err = e as AppError;
      // The order cannot be redeemed anymore (redeemed elsewhere, cancelled, expired): drop the card.
      if (["order_already_redeemed", "order_cancelled", "order_expired", "service_not_found"].includes(err.code)) {
        setAwaiting(null);
      }
      show({ kind: "error", text: errorText(err) });
    } finally {
      setBusy(false);
      onChanged();
      focusInput();
    }
  }

  const confirm = () =>
    act(async () => {
      if (!awaiting) return;
      const done = await confirmService(awaiting.service_id);
      show({
        kind: "ok",
        text: `✔ Pedido ${done.code} entregado — ${awaiting.student_name} (Legajo ${awaiting.legajo}) · ${methodLabel(done.payment_method)} ${formatMoney(done.amount_cents)}`,
      });
      setAwaiting(null);
    });

  const cancel = () =>
    act(async () => {
      if (!awaiting) return;
      await cancelService(awaiting.service_id, cancelReason);
      setAwaiting(null);
      show(null);
    });

  const onCodeChange = (v: string) => {
    if (code === "") firstKeyAt.current = performance.now();
    setCode(v);
  };

  /** Enter in the field: sends the typed/scanned code; with the field empty it confirms the waiting cash order. */
  const onEnter = () => {
    if (!code.trim()) {
      if (awaiting) confirm();
      return;
    }
    const elapsed = performance.now() - firstKeyAt.current;
    submit(code, elapsed < SCAN_MAX_MS ? "scan" : "manual");
  };

  return (
    <section className="panel">
      <h2>Atención</h2>

      <form
        className="row"
        onSubmit={(e) => {
          e.preventDefault();
          onEnter();
        }}
      >
        <input
          ref={inputRef}
          className="dni-input"
          value={code}
          onChange={(e) => onCodeChange(e.target.value)}
          // The scanner is always on: take the focus back unless the operator moves to the cancel reason.
          onBlur={(e) => {
            if (!(e.relatedTarget instanceof HTMLSelectElement)) window.setTimeout(focusInput, 0);
          }}
          placeholder="Escaneá el código del pedido (o escribilo, SC-XXXXXX, y Enter)"
          autoFocus
        />
      </form>

      {notice && <p className={notice.kind === "ok" ? "notice success" : "notice error-notice"}>{notice.text}</p>}

      {awaiting ? (
        <div className="cash-card">
          <h3>
            COBRAR EN EFECTIVO: {formatMoney(awaiting.amount_cents)} — {awaiting.student_name}
          </h3>
          <p>
            Legajo {awaiting.legajo} · Pedido {awaiting.code}
          </p>
          <div className="row">
            <button className="big primary" onClick={confirm} disabled={busy}>
              {busy ? "Procesando…" : "Confirmar (Enter)"}
            </button>
            <select value={cancelReason} onChange={(e) => setCancelReason(e.target.value)} disabled={busy}>
              {CANCEL_REASONS.map(([c, label]) => (
                <option key={c} value={c}>
                  {label}
                </option>
              ))}
            </select>
            <button onClick={cancel} disabled={busy}>
              Cancelar
            </button>
          </div>
        </div>
      ) : (
        !notice && <p className="idle">Escaneá el código del pedido</p>
      )}

      <div className="row wrap">
        <span>Simular escaneo:</span>
        {openOrders.length === 0 && <span className="muted">No hay pedidos abiertos (crealos desde la app del estudiante).</span>}
        {openOrders.map((o) => (
          <button key={o.code} onClick={() => submit(o.code, "scan")}>
            {o.code} · {o.student_name} ({methodLabel(o.payment_method)})
          </button>
        ))}
        <button onClick={() => submit(UNREADABLE_CODE, "scan")}>Simular lectura fallida</button>
      </div>
    </section>
  );
}
