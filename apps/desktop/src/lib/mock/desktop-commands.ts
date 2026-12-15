import type { Settings } from "../types";
import {
  activitySnapshot,
  emit,
  library,
  mockDnd,
  mockUpdateProgress,
  previewFlag,
  settings,
  suggestion,
} from "./handler";
import { mockChat } from "./mock-chat";
import { go, later, mockInstallUpdate } from "./mock-install-update";

export const desktopCommands: Record<string, (args: Record<string, unknown>) => unknown> = {
  activity_reconcile: () => {
    go("idle");
    return true;
  },
  activity_check: ({ id }) => {
    const snapshot = activitySnapshot();
    if (previewFlag("activityrecover")) {
      const activity = snapshot.activities.find((a) => a.id === id);
      if (activity) {
        activity.transferred = (activity.transferred ?? 0) + 1_000_000;
        activity.lastProgressAt = Date.now();
        activity.phase = "downloading";
        activity.dismissed = false;
        snapshot.revision++;
        emit("activity://changed", structuredClone(snapshot));
      }
    }
    return structuredClone(snapshot);
  },
  activity_dismiss: ({ id }) => {
    const snapshot = activitySnapshot();
    const activity = snapshot.activities.find((a) => a.id === id);
    if (activity) {
      activity.dismissed = true;
      snapshot.revision++;
      emit("activity://changed", structuredClone(snapshot));
    }
  },
  update_progress: () => mockUpdateProgress.v,
  // The preview pretends a release is out, so the update UI can be seen.
  update_check: () => {
    const update = {
      version: "0.2.0",
      current: "0.1.0",
      url: "https://github.com/tmalik258/duskie/releases",
      summary: "Settings, Ask and desktop activities",
    };
    emit("update://available", update);
    return update;
  },
  update_install: mockInstallUpdate,
  net_check: () => !previewFlag("offline") && (typeof navigator === "undefined" || navigator.onLine),
  suggestion_current: () => suggestion.v,
  suggestion_choose: (a) => {
    const index = a.index as number;
    const updating = suggestion.v?.actions[index] === "install_update";
    suggestion.v = null;
    emit("suggestion://clear", a.id);
    if (updating) return mockInstallUpdate();
    go("working");
    later(1400, () => {
      emit("action://result", {
        ok: index !== 2,
        message: index === 2 ? "Simulated failure" : "Opened in Zen",
        path: null,
        auto: false,
      });
      go(index === 2 ? "error" : "success");
    });
  },
  suggestion_dismiss: (a) => {
    suggestion.v = null;
    emit("suggestion://clear", a.id);
    go("idle");
  },
  events_recent: () => [],
  library_review: () =>
    library.v.some((l) => l.name === "pdf")
      ? []
      : [
          {
            name: "pdf",
            description: "Read and fill PDF forms.",
            origin: "claude",
            dir: "~/.claude/skills/pdf",
            hash: "a1",
            files: ["SKILL.md"],
            hasScripts: false,
          },
        ],
  ai_chat: (a) => mockChat(a),
  ai_run_proposal: () => ({
    ok: true,
    message: "Moved invoice-sept.pdf to Invoices",
    undoId: 1,
    path: "C:/Users/you/Documents/Invoices/invoice-sept.pdf",
  }),
  ai_cancel: () => undefined,
  ai_release: () => undefined,
  // Kept for the speed check (scripts/speed.mjs).
  timing_record: (a) => {
    const w = window as unknown as { __timings?: { name: string; ms: number }[] };
    w.__timings = [...(w.__timings ?? []), { name: a.name as string, ms: a.ms as number }];
  },
  timings_recent: () => [],
  routines_today: () => [
    { kind: "app", key: "code.exe", label: "Visual Studio Code", target: "", browser: "", days: 5 },
    { kind: "site", key: "github.com", label: "github.com", target: "https://github.com/", browser: "Chrome", days: 4 },
    { kind: "app", key: "slack.exe", label: "Slack", target: "", browser: "", days: 3 },
  ],
  routines_forget: () => 12,
  routines_remove: () => 1,
  ai_open_link: (a) => `Opened ${String(a.target)}`,
  codex_add_notify: () => "C:\\Users\\you\\.codex\\config.toml.sidekick-backup-20261002",
  codex_add_mcp: () => null,
  guide_keys: () => null,
  dnd_get: () => mockDnd.v,
  dnd_set: (a) => {
    mockDnd.v = Boolean(a.on);
    return `Done. Do Not Disturb is ${mockDnd.v ? "on" : "off"}`;
  },
  recipe_save: (args) => {
    const r = args.recipe as Settings["recipes"][number];
    const recipe = { ...r, id: r.id || `r${Date.now()}`, name: r.name || r.prompt.split(" ").slice(0, 6).join(" ") };
    settings.v = { ...settings.v, recipes: [...settings.v.recipes.filter((x) => x.id !== recipe.id), recipe] };
    emit("settings://changed", settings.v);
    return `Saved recipe ${recipe.name}`;
  },
  recipe_delete: (args) => {
    settings.v = { ...settings.v, recipes: settings.v.recipes.filter((x) => x.id !== args.id) };
    emit("settings://changed", settings.v);
    return "Deleted";
  },
  recipe_run: () => "Running",
  know_how_clear: () => null,
  attention_lessons: () =>
    Object.entries(settings.v.notifications.lessons.entries).map(([key, l]) => ({
      key,
      shift: Math.max(-45, Math.min(20, Math.round(l.acted * 6 - l.showLess * 14))),
      updated: l.updated,
    })),
  attention_acted: () => null,
  attention_show_less: () => null,
  attention_undo_show_less: () => null,
  attention_set_level: () => null,
  attention_reset: (args) => {
    const entries = { ...settings.v.notifications.lessons.entries };
    const scope = String(args.scope);
    for (const k of Object.keys(entries)) {
      if (scope === "all" || k === scope || (scope.startsWith("group:") && k.startsWith(scope.slice(6))))
        delete entries[k];
    }
    settings.v = { ...settings.v, notifications: { ...settings.v.notifications, lessons: { entries } } };
    return null;
  },
};
