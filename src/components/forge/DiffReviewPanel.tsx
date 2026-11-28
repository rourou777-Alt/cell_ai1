import { useState } from "react";
import { useMutation } from "@tanstack/react-query";
import { useServerFn } from "@tanstack/react-start";
import { reviewDiffFn } from "@/lib/diff-review.functions";
import { diffReviewInputSchema, diffStats, MAX_DIFF_CHARS, type DiffReviewResult } from "@/lib/diff-review";

const verdictLabel = { ok: "Aucune régression repérée", "à corriger": "À corriger avant fusion", "à refuser": "À refuser" } as const;

export default function DiffReviewPanel() {
  const [diff, setDiff] = useState("");
  const [notes, setNotes] = useState("");
  const [inputError, setInputError] = useState<string | null>(null);
  const review = useServerFn(reviewDiffFn);
  const mutation = useMutation<DiffReviewResult, Error, { diff: string; notes?: string }>({
    mutationFn: (data) => review({ data }),
  });
  const stats = diff.trim() ? diffStats(diff) : null;

  const submit = () => {
    const payload = notes.trim() ? { diff, notes } : { diff };
    const parsed = diffReviewInputSchema.safeParse(payload);
    if (!parsed.success) {
      setInputError(parsed.error.issues[0]?.message ?? "Diff invalide.");
      return;
    }
    setInputError(null);
    mutation.mutate(payload);
  };

  const result = mutation.data;

  return (
    <div className="panel">
      <section className="panel-section">
        <h2 className="section-title">Revue de diff par IA</h2>
        <p className="section-desc">
          Colle un diff (git diff). Le modèle le compare aux contrats du projet Forge et signale les régressions et
          incompatibilités.
        </p>
        <label className="field-label" htmlFor="diff-input">Diff</label>
        <textarea
          id="diff-input"
          className="textarea textarea-tall"
          placeholder={"diff --git a/engine/forge/src/llm.rs b/engine/forge/src/llm.rs\n--- a/...\n+++ b/...\n@@ ..."}
          value={diff}
          onChange={(e) => setDiff(e.target.value)}
          rows={14}
          spellCheck={false}
        />
        <div className="char-count">
          {stats ? `${stats.files.length} fichier(s) · +${stats.added} / -${stats.removed} · ` : ""}
          {diff.length.toLocaleString("fr-FR")} / {MAX_DIFF_CHARS.toLocaleString("fr-FR")}
        </div>
        <label className="field-label" htmlFor="diff-notes">Contexte (facultatif)</label>
        <textarea
          id="diff-notes"
          className="textarea"
          placeholder="But du changement, points à surveiller…"
          value={notes}
          onChange={(e) => setNotes(e.target.value)}
          rows={3}
        />
      </section>

      <div className="action-bar">
        <button className="btn btn-primary" onClick={submit} disabled={mutation.isPending || !diff.trim()}>
          {mutation.isPending ? "Analyse en cours..." : "Analyser le diff"}
        </button>
      </div>

      {(inputError || mutation.error) && (
        <pre className="result-output result-output-error"><code>{inputError ?? "L'analyse n'a pas pu être lancée. Réessaie."}</code></pre>
      )}

      {result && !result.ok && (
        <section className="result-section">
          <div className="result-status result-error">Échec de l'analyse</div>
          <pre className="result-output result-output-error"><code>{result.error}</code></pre>
        </section>
      )}

      {result && result.ok && (
        <section className="result-section">
          <div className={`result-status ${result.verdict === "ok" ? "result-success" : "result-error"}`}>
            {verdictLabel[result.verdict]} · {result.findings.length} point(s)
          </div>
          <p className="section-desc">{result.summary}</p>
          <ul className="review-list">
            {result.findings.map((f, i) => (
              <li key={i} className={`review-item review-${f.severity}`}>
                <div className="review-head">
                  <span className="badge">{f.severity}</span>
                  <span className="badge badge-alt">{f.kind}</span>
                  <code className="review-loc">{f.file}{f.line ? `:${f.line}` : ""}</code>
                </div>
                <strong className="review-title">{f.title}</strong>
                <p className="review-text">{f.explanation}</p>
                {f.suggestion && <p className="review-text review-fix">→ {f.suggestion}</p>}
              </li>
            ))}
          </ul>
        </section>
      )}
    </div>
  );
}
