import { describe, expect, it } from "vitest";
import { diffReviewInputSchema, diffStats, looksLikeDiff, normalizeReview, type DiffFinding, MAX_DIFF_CHARS } from "@/lib/diff-review";

const DIFF = `diff --git a/engine/forge/src/llm.rs b/engine/forge/src/llm.rs
--- a/engine/forge/src/llm.rs
+++ b/engine/forge/src/llm.rs
@@ -1,3 +1,3 @@
-const A: u32 = 1;
+const A: u32 = 2;
+const B: u32 = 3;
`;

const finding = (severity: DiffFinding["severity"]): DiffFinding => ({
  severity, kind: "risque", file: "a.rs", line: "1", title: "t", explanation: "e", suggestion: "s",
});

describe("diff review rules", () => {
  it("counts files and changed lines without headers", () => {
    expect(diffStats(DIFF)).toEqual({ files: ["engine/forge/src/llm.rs"], added: 2, removed: 1 });
  });
  it("rejects text that is not a diff", () => {
    expect(looksLikeDiff("bonjour")).toBe(false);
    expect(diffReviewInputSchema.safeParse({ diff: "bonjour" }).success).toBe(false);
    expect(diffReviewInputSchema.safeParse({ diff: DIFF }).success).toBe(true);
  });
  it("rejects diffs over the size limit", () => {
    const big = "@@ -1 +1 @@\n" + "+x\n".repeat(MAX_DIFF_CHARS);
    expect(diffReviewInputSchema.safeParse({ diff: big }).success).toBe(false);
  });
  it("never says ok when a blocking issue remains, and sorts by severity", () => {
    const r = normalizeReview("ok", [finding("mineur"), finding("bloquant")]);
    expect(r.verdict).toBe("à corriger");
    expect(r.findings.map((f) => f.severity)).toEqual(["bloquant", "mineur"]);
    expect(normalizeReview("ok", [finding("mineur")]).verdict).toBe("ok");
  });
});
