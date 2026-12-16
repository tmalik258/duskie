import { expect, it } from "vitest";
import { onSuggestionLater } from "@/lib/store/core-events";
import { useDuskie } from "@/lib/store/duskie-state";
import { TAKE_A_ASK } from "./island-layout";
import { shellGeom } from "./use-island-shell";

it("centers the original idle size without reducing the hit area or scaling panels", () => {
  const opts = { contentHeight: 400, reduced: false, settled: true };
  const { geom } = shellGeom({ ...opts, id: "idle" });
  expect(geom.mascotScale * geom.mascotSize).toBe(34);
  expect(geom).toMatchObject({ width: 36, height: 36, mascotX: 1, mascotY: 1, bare: true });
  for (const id of ["ask", "settings"] as const)
    expect(shellGeom({ ...opts, id }).geom).toMatchObject({ bare: false, mascotScale: TAKE_A_ASK.scale });
});
it("keeps missed and saved items out of the badge and summary", () => {
  onSuggestionLater({ total: 2, held: 0, summary: null });
  expect(useDuskie.getState()).toMatchObject({ heldCount: 0, waitingSummary: null });
  onSuggestionLater({ total: 3, held: 1, summary: null });
  expect(useDuskie.getState()).toMatchObject({ later: 3, heldCount: 1, waitingSummary: null });
  onSuggestionLater({ total: 4, held: 2, summary: null });
  onSuggestionLater({ total: 4, held: 0, summary: "2 updates · 2 messages" });
  expect(useDuskie.getState()).toMatchObject({ later: 4, heldCount: 0, waitingSummary: "2 updates · 2 messages" });
  onSuggestionLater({ total: 0, held: 0, summary: null });
});
