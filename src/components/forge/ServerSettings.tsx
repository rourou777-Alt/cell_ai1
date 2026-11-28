import { useEffect, useState } from "react";
import { getForgeServer, setForgeServer } from "./forge-server";

export default function ServerSettings() {
  const [url, setUrl] = useState("");
  const [saved, setSaved] = useState(false);

  useEffect(() => {
    setUrl(getForgeServer());
  }, []);

  return (
    <div className="server-settings">
      <label className="field">
        <span className="field-label">Adresse du serveur Forge local</span>
        <div className="server-settings-row">
          <input
            className="input"
            type="url"
            value={url}
            onChange={(e) => {
              setUrl(e.target.value);
              setSaved(false);
            }}
          />
          <button
            className="btn btn-secondary"
            onClick={() => {
              setForgeServer(url);
              setSaved(true);
            }}
          >
            {saved ? "Enregistré" : "Enregistrer"}
          </button>
        </div>
      </label>
      <p className="muted server-settings-hint">
        Lance <code>npm run server</code> dans le dossier <code>engine</code> sur ta machine
        (cargo requis), puis utilise cette interface.
      </p>
    </div>
  );
}
