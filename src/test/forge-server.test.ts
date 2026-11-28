import { describe, expect, it } from "vitest";

import {
  DEFAULT_FORGE_SERVER,
  describeFetchError,
  forgeUrl,
  setForgeServer,
} from "@/components/forge/forge-server";

describe("Forge local server address", () => {
  it("strips a trailing slash so api paths stay valid", () => {
    setForgeServer("http://localhost:3001/");

    expect(forgeUrl("/api/generate")).toBe("http://localhost:3001/api/generate");
  });

  it("keeps the saved address for the api call", () => {
    setForgeServer("http://192.168.1.20:3001");

    expect(forgeUrl("/api/memory")).toBe("http://192.168.1.20:3001/api/memory");
  });

  it("falls back to the default local address", () => {
    window.localStorage.clear();

    expect(forgeUrl("/api/diagnose")).toBe(DEFAULT_FORGE_SERVER + "/api/diagnose");
  });
});

describe("describeFetchError", () => {
  it("names the server and the command to run when it is unreachable", () => {
    setForgeServer("http://localhost:3001");

    const message = describeFetchError(new TypeError("Failed to fetch"));

    expect(message).toContain("http://localhost:3001");
    expect(message).toContain("npm run server");
    expect(message).not.toContain("Failed to fetch");
  });

  it("keeps a real server error message", () => {
    expect(describeFetchError(new Error("cargo introuvable"))).toBe("cargo introuvable");
  });
});
