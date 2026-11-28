import http from "node:http";
import { spawn } from "node:child_process";
import { readFile, writeFile, access } from "node:fs/promises";
import { existsSync } from "node:fs";
import path from "node:path";

const PORT = 3001;
const FORGE_DIR = path.resolve("forge");
const MEMOIRE_DIR = path.resolve(".forge");

function cors(res) {
  res.setHeader("Access-Control-Allow-Origin", "*");
  res.setHeader("Access-Control-Allow-Methods", "GET, POST, OPTIONS");
  res.setHeader("Access-Control-Allow-Headers", "Content-Type");
}

function json(res, code, data) {
  cors(res);
  res.writeHead(code, { "Content-Type": "application/json" });
  res.end(JSON.stringify(data));
}

function readBody(req) {
  return new Promise((resolve) => {
    let body = "";
    req.on("data", (chunk) => (body += chunk));
    req.on("end", () => {
      try {
        resolve(body ? JSON.parse(body) : {});
      } catch {
        resolve({});
      }
    });
  });
}

function runForge(args) {
  return new Promise((resolve) => {
    const cmd = "cargo";
    const fullArgs = ["run", "--manifest-path", "forge/Cargo.toml", "--", ...args];
    const child = spawn(cmd, fullArgs, {
      cwd: process.cwd(),
      env: { ...process.env, CARGO_TARGET_DIR: path.resolve("target") },
    });
    let stdout = "";
    let stderr = "";
    child.stdout.on("data", (d) => (stdout += d.toString()));
    child.stderr.on("data", (d) => (stderr += d.toString()));
    child.on("close", (code) => {
      resolve({ code, stdout, stderr });
    });
    child.on("error", (err) => {
      resolve({ code: 1, stdout, stderr: err.message });
    });
  });
}

function buildForgeArgs(opts) {
  const args = [opts.description];
  args.push("--sortie", opts.sortie || "template_bevy");
  if (opts.modele) args.push("--modele", opts.modele);
  if (opts.web) args.push("--web");
  if (opts.lancer) args.push("--lancer");
  if (opts.validerAvecGodot) {
    args.push("--valider-avec-godot");
    args.push("--sortie-godot", opts.sortieGodot || "jeu_godot");
    if (opts.godotBin) args.push("--godot-bin", opts.godotBin);
  }
  if (opts.memoire) args.push("--memoire", opts.memoire);
  return args;
}

async function readMemoire() {
  const file = path.join(MEMOIRE_DIR, "memoire.json");
  if (!existsSync(file)) return null;
  try {
    const raw = await readFile(file, "utf-8");
    return JSON.parse(raw);
  } catch {
    return null;
  }
}

const server = http.createServer(async (req, res) => {
  if (req.method === "OPTIONS") {
    cors(res);
    res.writeHead(204);
    res.end();
    return;
  }

  const url = new URL(req.url, `http://localhost:${PORT}`);

  if (url.pathname === "/api/generate" && req.method === "POST") {
    const body = await readBody(req);
    if (!body.description || !body.description.trim()) {
      json(res, 400, { success: false, output: "", error: "Description vide", duration: 0 });
      return;
    }
    const args = buildForgeArgs(body);
    const start = Date.now();
    const result = await runForge(args);
    const duration = Math.round((Date.now() - start) / 1000);
    const success = result.code === 0;
    const output = (result.stdout + (result.stderr ? "\n" + result.stderr : "")).trim();
    json(res, 200, {
      success,
      output: success ? output : "",
      error: success ? "" : output,
      duration,
    });
    return;
  }

  if (url.pathname === "/api/diagnose" && req.method === "POST") {
    const body = await readBody(req);
    if (!body.logs || !body.logs.trim()) {
      json(res, 400, { success: false, diagnostic: "", error: "Journaux vides" });
      return;
    }
    const tmpFile = path.join(process.cwd(), ".forge-erreurs-tmp.txt");
    await writeFile(tmpFile, body.logs, "utf-8");
    const args = ["--erreurs", tmpFile];
    const result = await runForge(args);
    const output = (result.stdout + (result.stderr ? "\n" + result.stderr : "")).trim();
    json(res, 200, {
      success: result.code === 0,
      diagnostic: result.code === 0 ? output : "",
      error: result.code === 0 ? "" : output,
    });
    return;
  }

  if (url.pathname === "/api/memory" && req.method === "GET") {
    const memoire = await readMemoire();
    if (!memoire) {
      json(res, 200, {
        success: false,
        error: "Aucune mémoire trouvée. Lance une première génération.",
        stats: null,
      });
      return;
    }
    const s = memoire.statistiques || {};
    json(res, 200, {
      success: true,
      stats: {
        jeuxGeneres: s.jeux_generes || 0,
        jeuxReussis: s.jeux_reussis || 0,
        correctionsAcceptees: s.corrections_acceptees || 0,
        correctionsRefusees: s.corrections_refusees || 0,
        reparationsAutomatiques: s.reparations_automatiques || 0,
        recherchesWeb: s.recherches_web || 0,
        mediasTelecharges: s.medias_telecharges || 0,
        dureeTotaleSecondes: s.duree_totale_secondes || 0,
        leconsCount: (memoire.lecons || []).length,
        historiqueMedias: (memoire.historique_medias || []).map((e) => ({
          descriptionJeu: e.description_jeu || "",
          imageUrl: (e.image || {}).url_page || "",
          audioUrl: (e.audio || {}).url_page || "",
          date: e.date || "",
        })),
      },
    });
    return;
  }

  json(res, 404, { error: "Route inconnue" });
});

server.listen(PORT, () => {
  console.log(`Serveur API Forge sur http://localhost:${PORT}`);
});
