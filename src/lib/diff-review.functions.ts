import { createServerFn } from "@tanstack/react-start";
import { diffReviewInputSchema } from "./diff-review";
import { reviewDiff } from "./diff-review.server";

export const reviewDiffFn = createServerFn({ method: "POST" })
  .inputValidator((d: unknown) => diffReviewInputSchema.parse(d))
  .handler(async ({ data }) => reviewDiff(data));
