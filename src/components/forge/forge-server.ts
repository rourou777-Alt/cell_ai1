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
