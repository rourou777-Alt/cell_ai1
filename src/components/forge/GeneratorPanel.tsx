import { useState } from "react";
import { forgeUrl } from "./forge-server";
import type { GenerationOptions, GenerationResult } from "./types";

interface Props {
  options: GenerationOptions;
  setOptions: (opts: GenerationOptions) => void;
}

export default function GeneratorPanel({ options, setOptions }: Props) {
  const [result, setResult] = useState<GenerationResult | null>(null);
  const [loading, setLoading] = useState(false);

  const update = (key: keyof GenerationOptions, value: string | boolean) => {
    setOptions({ ...options, [key]: value });
  };

  const handleGenerate = async () => {
    if (!options.description.trim()) return;
    setLoading(true);
    setResult(null);
    try {
      const res = await fetch(forgeUrl("/api/generate"), {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(options),
      });
      const data: GenerationResult = await res.json();
      setResult(data);
    } catch (err) {
      setResult({
        success: false,
        output: "",
        error: err instanceof Error ? err.message : "Erreur de connexion",
        duration: 0,
      });
    } finally {
      setLoading(false);
    }
  };

  return (
    <div className="panel">
      <section className="panel-section">
        <h2 className="section-title">Décris ton jeu</h2>
        <textarea
          className="textarea"
          placeholder="Ex : Un vaisseau évite des astéroïdes dans l'espace, collecte des cristaux et atteint l'arrivée"
          value={options.description}
          onChange={(e) => update("description", e.target.value)}
          rows={4}
          maxLength={4000}
        />
        <div className="char-count">
          {options.description.length} / 4000 caractères
        </div>
      </section>

      <section className="panel-section">
        <h2 className="section-title">Options</h2>
        <div className="options-grid">
          <label className="field">
            <span className="field-label">Dossier de sortie</span>
            <input
              className="input"
              type="text"
              value={options.sortie}
              onChange={(e) => update("sortie", e.target.value)}
            />
          </label>
          <label className="field">
            <span className="field-label">Modèle local (optionnel)</span>
            <input
              className="input"
              type="text"
              placeholder="qwen2.5-coder:7b"
              value={options.modele}
              onChange={(e) => update("modele", e.target.value)}
            />
          </label>
          <label className="field">
            <span className="field-label">Dossier mémoire</span>
            <input
              className="input"
              type="text"
              value={options.memoire}
              onChange={(e) => update("memoire", e.target.value)}
            />
          </label>
        </div>

        <div className="checkbox-group">
          <label className="checkbox">
            <input
              type="checkbox"
              checked={options.web}
              onChange={(e) => update("web", e.target.checked)}
            />
            <span>Recherche web (DuckDuckGo + docs Bevy)</span>
          </label>
          <label className="checkbox">
            <input
              type="checkbox"
              checked={options.lancer}
              onChange={(e) => update("lancer", e.target.checked)}
            />
            <span>Lancer le jeu après génération</span>
          </label>
          <label className="checkbox">
            <input
              type="checkbox"
              checked={options.validerAvecGodot}
              onChange={(e) => update("validerAvecGodot", e.target.checked)}
            />
            <span>Portage Godot + validation headless</span>
          </label>
        </div>
      </section>

      {options.validerAvecGodot && (
        <section className="panel-section panel-section-collapsible">
          <h2 className="section-title">Options Godot</h2>
          <div className="options-grid">
            <label className="field">
              <span className="field-label">Dossier Godot</span>
              <input
                className="input"
                type="text"
                value={options.sortieGodot}
                onChange={(e) => update("sortieGodot", e.target.value)}
              />
            </label>
            <label className="field">
              <span className="field-label">Exécutable Godot (optionnel)</span>
              <input
                className="input"
                type="text"
                placeholder="godot"
                value={options.godotBin}
                onChange={(e) => update("godotBin", e.target.value)}
              />
            </label>
          </div>
        </section>
      )}

      <div className="action-bar">
        <button
          className="btn btn-primary"
          onClick={handleGenerate}
          disabled={loading || !options.description.trim()}
        >
          {loading ? "Génération en cours..." : "Forger le jeu"}
        </button>
      </div>

      {loading && (
        <div className="progress">
          <div className="progress-bar" />
        </div>
      )}

      {result && (
        <section className="result-section">
          <div className={`result-status ${result.success ? "result-success" : "result-error"}`}>
            {result.success ? "Génération réussie" : "Échec de la génération"}
            {result.duration > 0 && <span className="result-duration">{result.duration}s</span>}
          </div>
          {result.output && (
            <pre className="result-output">
              <code>{result.output}</code>
            </pre>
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
