import { useState, useEffect } from "react";
import { forgeUrl } from "./forge-server";
import type { MemoireStats } from "./types";

export default function MemoryPanel() {
  const [stats, setStats] = useState<MemoireStats | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");

  const fetchStats = async () => {
    setLoading(true);
    setError("");
    try {
      const res = await fetch(forgeUrl("/api/memory"));
      const data = await res.json();
      if (data.success) {
        setStats(data.stats);
      } else {
        setError(data.error || "Mémoire indisponible");
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : "Erreur de connexion");
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    fetchStats();
  }, []);

  if (loading) {
    return (
      <div className="panel">
        <p className="muted">Chargement de la mémoire...</p>
      </div>
    );
  }

  if (error) {
    return (
      <div className="panel">
        <div className="result-status result-error">Erreur</div>
        <pre className="result-output result-output-error">
          <code>{error}</code>
        </pre>
        <p className="muted">
          La mémoire Forge n'est pas encore disponible. Lance au moins une génération pour la créer.
        </p>
      </div>
    );
  }

  if (!stats) return null;

  const tauxReussite =
    stats.jeuxGeneres > 0
      ? Math.round((stats.jeuxReussis / stats.jeuxGeneres) * 100)
      : 0;

  const statCards = [
    { label: "Jeux générés", value: stats.jeuxGeneres, tone: "default" },
    { label: "Taux de réussite", value: `${tauxReussite}%`, tone: tauxReussite >= 50 ? "success" : "warning" },
    { label: "Corrections acceptées", value: stats.correctionsAcceptees, tone: "success" },
    { label: "Corrections refusées", value: stats.correctionsRefusees, tone: "error" },
    { label: "Recherches web", value: stats.recherchesWeb, tone: "default" },
    { label: "Médias téléchargés", value: stats.mediasTelecharges, tone: "default" },
    { label: "Temps total", value: `${Math.floor(stats.dureeTotaleSecondes / 60)} min`, tone: "default" },
    { label: "Leçons mémorisées", value: stats.leconsCount, tone: "default" },
  ];

  return (
    <div className="panel">
      <section className="panel-section">
        <h2 className="section-title">Statistiques</h2>
        <div className="stats-grid">
          {statCards.map((card) => (
            <div key={card.label} className={`stat-card stat-${card.tone}`}>
              <div className="stat-value">{card.value}</div>
              <div className="stat-label">{card.label}</div>
            </div>
          ))}
        </div>
      </section>

      {stats.historiqueMedias.length > 0 && (
        <section className="panel-section">
          <h2 className="section-title">Historique des médias</h2>
          <p className="section-desc">
            Les médias sont téléchargés temporairement puis supprimés après génération.
            Seuls les liens source sont conservés.
          </p>
          <div className="media-list">
            {stats.historiqueMedias.map((entry, i) => (
              <div key={i} className="media-entry">
                <div className="media-date">{entry.date}</div>
                <div className="media-desc">{entry.descriptionJeu}</div>
                <div className="media-links">
                  <a href={entry.imageUrl} target="_blank" rel="noopener noreferrer" className="media-link">
                    Image source
                  </a>
                  <a href={entry.audioUrl} target="_blank" rel="noopener noreferrer" className="media-link">
                    Audio source
                  </a>
                </div>
              </div>
            ))}
          </div>
        </section>
      )}

      <div className="action-bar">
        <button className="btn btn-secondary" onClick={fetchStats}>
          Rafraîchir
        </button>
      </div>
    </div>
  );
}
