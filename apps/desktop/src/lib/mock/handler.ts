// Browser fixture registry and shared preview state.

import type { LibrarySkill, MailStatus } from "../types";
import {
  type ActivitySnapshot,
  DEFAULT_SETTINGS,
  type MascotState,
  type Settings,
  type Suggestion,
  type UpdateProgress,
} from "../types";

export type Handler = (payload: unknown) => void;

export type Commands = Record<string, (args: Record<string, unknown>) => unknown>;

/** Every command, filled in once all groups exist, so one command can run another. */
export const registry: Commands = {};

export function call(name: string, args: Record<string, unknown> = {}) {
  return registry[name]?.(args);
}

export const handlers = new Map<string, Set<Handler>>();

export const settings: { v: Settings } = { v: structuredClone(DEFAULT_SETTINGS) };

export const mailStatus: { v: MailStatus } = {
  v: { state: "disconnected", configured: true, lastOk: null, error: null, provider: null },
};

export const library: { v: LibrarySkill[] } = { v: [] };

/** Preview switches: `?nomodel` has no AI set up, `?offline` no internet. */
export const previewFlag = (name: string) =>
  typeof location !== "undefined" && new URLSearchParams(location.search).has(name);

// `?onboarded` in the preview URL skips the welcome; `?color=smoke` and
// `?theme=onyx` pick the island and mascot colours (for visual checks).
if (typeof location !== "undefined") {
  const q = new URLSearchParams(location.search);
  if (q.has("onboarded")) settings.v.onboarded = true;
  settings.v.islandColor = (q.get("color") as Settings["islandColor"] | null) ?? settings.v.islandColor;
  settings.v.theme = (q.get("theme") as Settings["theme"] | null) ?? settings.v.theme;
  if (q.get("voice") === "full") settings.v.voice.listeningStyle = "full";
  if (q.has("live")) settings.v.voice.live = true;
}

export const mascot: { v: MascotState } = { v: previewFlag("orphan") ? "working" : "idle" };

export const suggestion: { v: Suggestion | null } = { v: null };

export const epoch = { v: 0 };

export const mockDnd = { v: false };

export const mockUpdateProgress: { v: UpdateProgress | null } = { v: null };

const mockActivitySnapshot: { v: ActivitySnapshot | null } = { v: null };

export function activitySnapshot(): ActivitySnapshot {
  if (mockActivitySnapshot.v) return mockActivitySnapshot.v;
  const query = new URLSearchParams(typeof window === "undefined" ? "" : window.location.search);
  const mode = query.get("activity");
  const now = Date.now();
  const activities: ActivitySnapshot["activities"] = mode
    ? [
        {
          id: "preview-download",
          source: mode === "action" ? "action" : "browser",
          parentId: null,
          label: mode === "action" ? "Opening sidekick in Cursor" : "Downloading report.zip in Chrome",
          phase:
            mode === "paused"
              ? "awaitingUser"
              : mode === "failed"
                ? "failed"
                : mode === "action"
                  ? "running"
                  : "downloading",
          startedAt: now - 12_000,
          lastProgressAt: now - (mode === "stale" ? 120_000 : 0),
          transferred: mode === "action" ? null : 18_000_000,
          total: query.has("knownTotal") ? 36_000_000 : null,
          outcome: mode === "failed" ? "NETWORK_FAILED" : null,
          dismissed: false,
          revision: 1,
          destination: null,
        },
      ]
    : [];
  if (mode === "group")
    activities.push({ ...activities[0], id: "second-download", label: "Downloading photo.zip in Chrome" });
  mockActivitySnapshot.v = { revision: 1, activities };
  return mockActivitySnapshot.v;
}

export function emit(event: string, payload: unknown) {
  for (const h of handlers.get(event) ?? []) h(payload);
}
