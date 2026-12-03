import { useState } from "react";
import Attention from "./Attention";
import Metrics from "./Metrics";
import RecentOperations from "./RecentOperations";

export default function App() {
  const [tab, setTab] = useState<"cashier" | "metrics">("cashier");
  const [operatorId, setOperatorId] = useState(() => localStorage.getItem("operator_id") ?? "caja-1");
  const [refreshKey, setRefreshKey] = useState(0);

  const changeOperator = (v: string) => {
    setOperatorId(v);
    localStorage.setItem("operator_id", v);
  };

  return (
    <div className="app">
      <header>
        <h1>SmartCampus · Caja</h1>
        <label>
          Operador:{" "}
          <input value={operatorId} onChange={(e) => changeOperator(e.target.value)} size={12} />
        </label>
      </header>
      <nav>
        <button className={tab === "cashier" ? "tab active" : "tab"} onClick={() => setTab("cashier")}>
          Caja
        </button>
        <button className={tab === "metrics" ? "tab active" : "tab"} onClick={() => setTab("metrics")}>
          Métricas
        </button>
      </nav>
      {tab === "cashier" ? (
        <>
          <Attention operatorId={operatorId.trim() || "caja-1"} onChanged={() => setRefreshKey((k) => k + 1)} />
          <RecentOperations refreshKey={refreshKey} />
        </>
      ) : (
        <Metrics />
      )}
    </div>
  );
}
