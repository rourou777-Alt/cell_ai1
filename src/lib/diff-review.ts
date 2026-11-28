import { z } from "zod";

/** Taille maximale d'un diff envoyé au modèle (caractères). */
export const MAX_DIFF_CHARS = 120_000;
export const MAX_NOTES_CHARS = 4_000;

export const diffReviewInputSchema = z.object({
  diff: z
    .string()
    .trim()
    .min(1, "Le diff est vide.")
    .max(MAX_DIFF_CHARS, `Le diff dépasse ${MAX_DIFF_CHARS} caractères : découpe-le.`)
    .refine(looksLikeDiff, "Ce texte ne ressemble pas à un diff (format unifié attendu : ---, +++, @@)."),
  notes: z.string().trim().max(MAX_NOTES_CHARS).optional(),
});

export type DiffReviewInput = z.infer<typeof diffReviewInputSchema>;

export const severities = ["bloquant", "important", "mineur"] as const;
export type Severity = (typeof severities)[number];

export const findingKinds = ["régression", "incompatibilité", "risque"] as const;

export type DiffFinding = {
  severity: Severity;
  kind: (typeof findingKinds)[number];
  file: string;
  line: string;
  title: string;
  explanation: string;
  suggestion: string;
};

export type DiffReviewResult =
  | { ok: true; summary: string; verdict: "ok" | "à corriger" | "à refuser"; findings: DiffFinding[]; stats: DiffStats }
  | { ok: false; error: string };

export type DiffStats = { files: string[]; added: number; removed: number };

/** Un diff unifié (git diff, diff -u) ou un hunk isolé. */
export function looksLikeDiff(text: string): boolean {
  return /^(diff --git |--- |\+\+\+ |@@ )/m.test(text);
}

/** Fichiers touchés et lignes ajoutées / retirées, sans compter les en-têtes. */
export function diffStats(diff: string): DiffStats {
  const files = new Set<string>();
  let added = 0;
  let removed = 0;
  for (const line of diff.split("\n")) {
    const header = /^\+\+\+ (?:b\/)?(.+)$/.exec(line);
    if (header) {
      const name = header[1]?.trim() ?? "";
      if (name && name !== "/dev/null") files.add(name);
      continue;
    }
    if (line.startsWith("--- ")) continue;
    if (line.startsWith("+")) added++;
    else if (line.startsWith("-")) removed++;
  }
  return { files: [...files], added, removed };
}

const order: Record<Severity, number> = { bloquant: 0, important: 1, mineur: 2 };

/** Trie par gravité ; le verdict ne peut pas être « ok » s'il reste un point bloquant. */
export function normalizeReview(
  verdict: "ok" | "à corriger" | "à refuser",
  findings: DiffFinding[],
): { verdict: "ok" | "à corriger" | "à refuser"; findings: DiffFinding[] } {
  const sorted = [...findings].sort((a, b) => order[a.severity] - order[b.severity]);
  const hasBlocking = sorted.some((f) => f.severity === "bloquant");
  const fixed = hasBlocking && verdict === "ok" ? "à corriger" : verdict;
  return { verdict: fixed, findings: sorted };
}
