const KEY = "forge-server-url";
export const DEFAULT_FORGE_SERVER = "http://localhost:3001";

export function getForgeServer(): string {
  if (typeof window === "undefined") return DEFAULT_FORGE_SERVER;
  return window.localStorage.getItem(KEY) || DEFAULT_FORGE_SERVER;
}

export function setForgeServer(url: string): void {
  window.localStorage.setItem(KEY, url.trim().replace(/\/+$/, ""));
}

export function forgeUrl(path: string): string {
  return getForgeServer() + path;
}

const NETWORK_FAIL = /failed to fetch|networkerror|network request failed|load failed|err_connection/i;

export function describeFetchError(err: unknown): string {
  const message = err instanceof Error ? err.message : String(err ?? "");
  if (NETWORK_FAIL.test(message)) {
    return `Serveur Forge local injoignable sur ${getForgeServer()}.\nLance npm run server dans le dossier engine, puis réessaie.`;
  }
  return message || "Erreur de connexion";
}
