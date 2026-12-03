import { useEffect, useState } from "react";
import { RecentOperation, formatMoney, recentOperations } from "./api";

export default function RecentOperations({ refreshKey }: { refreshKey: number }) {
  const [ops, setOps] = useState<RecentOperation[]>([]);

  useEffect(() => {
    recentOperations(15).then(setOps).catch(() => setOps([]));
  }, [refreshKey]);

  return (
    <section className="panel">
      <h2>Operaciones recientes</h2>
      {ops.length === 0 ? (
        <p className="muted">Todavía no hay pedidos entregados.</p>
      ) : (
        <table>
          <thead>
            <tr>
              <th>Hora</th>
              <th>Pedido</th>
              <th>Estudiante</th>
              <th>Pago</th>
              <th>Importe</th>
            </tr>
          </thead>
          <tbody>
            {ops.map((o) => (
              <tr key={o.order_id}>
                <td>{new Date(o.redeemed_at).toLocaleTimeString("es-AR")}</td>
                <td>{o.code}</td>
                <td>{o.student_name}</td>
                <td>{o.payment_method === "cash" ? "Efectivo" : "Billetera"}</td>
                <td>{formatMoney(o.amount_cents)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </section>
  );
}
