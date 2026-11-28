import { useState } from "react";
import { forgeUrl } from "./forge-server";
import type { DiagnosticResult } from "./types";

export default function DiagnosticPanel() {
  const [logs, setLogs] = useState("");
  const [result, setResult] = useState<DiagnosticResult | null>(null);
  const [loading, setLoading] = useState(false);

  const handleDiagnose = async () => {
    if (!logs.trim()) return;
    setLoading(true);
    setResult(null);
    try {
      const res = await fetch(forgeUrl("/api/diagnose"), {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ logs }),
      });
      const data: DiagnosticResult = await res.json();
      setResult(data);
    } catch (err) {
      setResult({
        success: false,
        diagnostic: "",
        error: err instanceof Error ? err.message : "Erreur de connexion",
      });
    } finally {
      setLoading(false);
    }
  };

  return (
    <div className="panel">
      <section className="panel-section">
        <h2 className="section-title">Journaux d'erreur Forge</h2>
        <p className="section-desc">
          Colle les journaux d'erreur de Forge. L'analyseur identifiera la cause et proposera un correctif concret.
        </p>
        <textarea
          className="textarea textarea-tall"
          placeholder="Colle ici les journaux d'erreur de cargo check, cargo build, ou l'exécution de Forge..."
          value={logs}
          onChange={(e) => setLogs(e.target.value)}
          rows={12}
        />
      </section>

      <div className="action-bar">
        <button
          className="btn btn-primary"
          onClick={handleDiagnose}
          disabled={loading || !logs.trim()}
        >
          {loading ? "Analyse en cours..." : "Diagnostiquer"}
        </button>
      </div>

      {result && (
        <section className="result-section">
          <div className={`result-status ${result.success ? "result-success" : "result-error"}`}>
            {result.success ? "Diagnostic terminé" : "Échec du diagnostic"}
          </div>
          {result.diagnostic && (
            <div className="diagnostic-output">
              <pre className="result-output">
                <code>{result.diagnostic}</code>
              </pre>
            </div>
          )}
          {result.error && (
            <pre className="result-output result-output-error">
              <code>{result.error}</code>
            </pre>
          )}
        </section>
      )}
    </div>
  );
}
