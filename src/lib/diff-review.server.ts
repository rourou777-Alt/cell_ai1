import { generateResponse, GatewayError } from "@lovable.dev/ai-gateway";
import { diffStats, normalizeReview, type DiffFinding, type DiffReviewInput, type DiffReviewResult } from "./diff-review";

const MODEL = "openai/gpt-6-astra";

/** Résumé compact du projet Forge : sert de référence pour repérer les incompatibilités. */
const PROJECT_CONTEXT = `Projet Forge (générateur de jeux 2D).
- engine/forge (Rust 2021, crate binaire « forge ») : main.rs (CLI clap : description, --sortie, --modele, --fournisseur kaggle|ollama, --web, --lancer, --valider-avec-godot, --sortie-godot, --godot-bin, --memoire, --erreurs).
- Chaîne : recherche web (search.rs, DuckDuckGo HTML + cache) → réflexion (plan avant code) → génération Bevy 0.19 (bevy_builder.rs) → vérifications (bevy_verify.rs : médias, gameplay, API, cargo check, test runtime) → correction (max 2 tours, erreurs résumées, documentation docs.rs) → mémoire (memoire.rs, .forge/memoire.json : statistiques, lecons, historique_medias) → portage Godot 4 headless (godot.rs).
- llm.rs : enum Fournisseur { Kaggle { url, jeton }, Ollama { url } } ; Kaggle = API compatible OpenAI /v1/chat/completions en SSE (vLLM) ; variables FORGE_FOURNISSEUR, FORGE_KAGGLE_URL, FORGE_KAGGLE_JETON, FORGE_OLLAMA_URL ; cache disque des réponses à température <= 0.3 ; demander_avec, demander_avec_recherche, demander_json, extraire_code, extraire_json.
- natif.rs + natif/forge_natif.cpp (C++17, option cargo « natif » par défaut, repli Rust) : extern "C" forge_resumer_erreurs(entree, longueur, sortie, capacite, max_blocs) -> taille ; forge_similarite(a, la, b, lb) -> f64. Les deux implémentations doivent rester identiques (testées l'une contre l'autre). Aucune exception ne doit traverser la FFI.
- util.rs : destination_sortie refuse « .. », chemins absolus, « \\ » et « : », liens symboliques ; ecrire_atomique ; empreinte FNV-1a (clé de cache stable).
- Serveur local (HTTP, port 3001) : POST /api/generate {description, sortie, modele, web, lancer, validerAvecGodot, sortieGodot, godotBin, memoire} -> {success, output, error, duration} ; POST /api/diagnose {logs} -> {success, diagnostic, error} ; GET /api/memory -> {success, stats{jeuxGeneres, jeuxReussis, correctionsAcceptees, correctionsRefusees, reparationsAutomatiques, recherchesWeb, mediasTelecharges, dureeTotaleSecondes, leconsCount, historiqueMedias[]}}. CORS ouvert.
- Interface web (React, TanStack Start) : appelle ce serveur à l'adresse enregistrée dans le navigateur ; classes CSS Forge, variables CSS préfixées --f-.
- Conventions : identifiants et messages en français, anyhow::Result, pas de unwrap hors tests, constantes nommées plutôt que nombres magiques.`;

const INSTRUCTIONS = `Tu es un relecteur de code senior pour le projet décrit ci-dessous. On te donne un diff unifié.
Repère UNIQUEMENT ce que le diff introduit :
- régression : comportement existant cassé ou supprimé (tests retirés, cas limites perdus, sécurité affaiblie, performances dégradées) ;
- incompatibilité : contrat du projet non respecté (signatures, routes et formats JSON du serveur, FFI C++/Rust, option cargo natif, variables d'environnement, API Bevy 0.19 / Godot 4, conventions) ;
- risque : bug probable ou cas non géré.
Ne commente pas le style sans impact. Si rien n'est à signaler, renvoie une liste vide et le verdict « ok ».
Cite le fichier et la ligne (ou le hunk) du diff. Réponds en français.

CONTEXTE DU PROJET :
${PROJECT_CONTEXT}`;

const findingSchema = {
  type: "object",
  additionalProperties: false,
  required: ["severity", "kind", "file", "line", "title", "explanation", "suggestion"],
  properties: {
    severity: { type: "string", enum: ["bloquant", "important", "mineur"] },
    kind: { type: "string", enum: ["régression", "incompatibilité", "risque"] },
    file: { type: "string" },
    line: { type: "string" },
    title: { type: "string" },
    explanation: { type: "string" },
    suggestion: { type: "string" },
  },
} as const;

const reviewSchema = {
  type: "object",
  additionalProperties: false,
  required: ["summary", "verdict", "findings"],
  properties: {
    summary: { type: "string" },
    verdict: { type: "string", enum: ["ok", "à corriger", "à refuser"] },
    findings: { type: "array", items: findingSchema },
  },
} as const;

type RawReview = { summary: string; verdict: "ok" | "à corriger" | "à refuser"; findings: DiffFinding[] };

export async function reviewDiff(input: DiffReviewInput): Promise<DiffReviewResult> {
  const stats = diffStats(input.diff);
  const userText = [
    input.notes ? `NOTES DU DÉVELOPPEUR :\n${input.notes}\n` : "",
    `DIFF (${stats.files.length} fichier(s), +${stats.added} / -${stats.removed}) :\n${input.diff}`,
  ].join("\n");

  try {
    const response = await generateResponse({
      model: MODEL,
      instructions: INSTRUCTIONS,
      input: [{ role: "user", content: userText }],
      text: { format: { type: "json_schema", name: "revue_diff", schema: reviewSchema, strict: true } },
    });
    const text = extractText(response.output);
    if (!text) return { ok: false, error: "Le modèle n'a pas renvoyé d'analyse. Réessaie." };
    const raw = JSON.parse(text) as RawReview;
    const { verdict, findings } = normalizeReview(raw.verdict, raw.findings);
    return { ok: true, summary: raw.summary, verdict, findings, stats };
  } catch (err) {
    if (err instanceof GatewayError) {
      console.error("diff review gateway error", err.code, err.httpStatus, err.ids);
      if (err.code === "payment_required" || err.httpStatus === 402)
        return { ok: false, error: "Crédits IA épuisés : recharge-les pour relancer l'analyse." };
      if (err.httpStatus === 429) return { ok: false, error: "Trop de demandes en même temps. Patiente un instant." };
      return { ok: false, error: "Le service d'analyse IA est indisponible pour le moment." };
    }
    console.error("diff review failed", err);
    return { ok: false, error: "Réponse d'analyse illisible. Réessaie." };
  }
}

function extractText(output: unknown): string {
  if (!Array.isArray(output)) return "";
  let text = "";
  for (const item of output as Array<{ type?: string; content?: Array<{ type?: string; text?: string }> }>) {
    if (item.type !== "message" || !Array.isArray(item.content)) continue;
    for (const part of item.content) if (part.type === "output_text" && part.text) text += part.text;
  }
  return text;
}
