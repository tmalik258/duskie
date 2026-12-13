import type { AppTime, BrowserInfo, ComposioStatus, EditorList, InboxStatus, InstantResults, LearnedLevel, LessonRow, NotifyLevel, SearchHit, Settings } from "../types";
import { invoke } from "./invoke";

export const askApi = {
  askClose: () => invoke<void>("ask_close"),
  browserInfo: () => invoke<BrowserInfo>("browser_info"),
  timeToday: () => invoke<AppTime[]>("time_today"),
  skillInstall: (yaml: string) => invoke<string>("skill_install", { yaml }),
  search: (query: string) => invoke<SearchHit[]>("search", { query }),
  searchStatus: () => invoke<{ items: number; embedded: number; embedError: string | null }>("search_status"),
  searchReindex: () => invoke<void>("search_reindex"),
  openReference: (source: string, reference: string) => invoke<void>("open_reference", { source, reference }),
  actionUndo: (id: number) => invoke<string>("action_undo", { id }),
  clipboardHistory: (limit = 60) => invoke<{ text: string; ts: string }[]>("clipboard_history", { limit }),
  clipboardCopy: (text: string) => invoke<void>("clipboard_copy", { text }),
  editorsList: () => invoke<EditorList>("editors_list"),
  instantFind: (query: string) => invoke<InstantResults>("instant_find", { query }),
  appLaunch: (id: string, opts?: { private?: boolean; browser?: string }) =>
    invoke<void>("app_launch", {
      id,
      private: opts?.private ?? null,
      browser: opts?.browser ?? null,
    }),
  fileOpen: (path: string, how?: "editor" | "reveal" | "default") =>
    invoke<{ opened: boolean }>("file_open", { path, how: how ?? null }),
  aiRunProposal: (id: string) =>
    invoke<{ ok: boolean; message: string; undoId: number | null; path: string | null }>("ai_run_proposal", { id }),
  composioImport: () => invoke<Settings>("composio_import"),
  composioSignIn: () => invoke<string>("composio_sign_in"),
  composioSignOut: () => invoke<void>("composio_sign_out"),
  composioStatus: () => invoke<ComposioStatus>("composio_status"),
  composioConnect: (slug: string) => invoke<void>("composio_connect", { slug }),
  composioUseKey: (key: string) => invoke<string>("composio_use_key", { key }),
  windowsSettingsOpen: (page: string) => invoke<void>("windows_settings_open", { page }),
  pcSwitch: (name: string, on: boolean) => invoke<string>("pc_switch", { name, on }),
  saveAttachment: (name: string, data: number[]) => invoke<string>("save_attachment", { name, data }),
  /** The island steps down from always-on-top while a file picker is open. */
  islandDialog: (open: boolean) => invoke<void>("island_dialog", { open }),
  aiOpenLink: (target: string) => invoke<string>("ai_open_link", { target }),
  codexAddNotify: () => invoke<string | null>("codex_add_notify"),
  codexAddMcp: () => invoke<string | null>("codex_add_mcp"),
  freezeReport: () => invoke<{ what: string; ms: number; at: number }[]>("freeze_report"),
  freezeSummary: () => invoke<{ commands: number; stalls: number; worstMs: number }>("freeze_summary"),
  guideKeys: (buttons: number) => invoke<void>("guide_keys", { buttons }),
  notificationsStatus: () => invoke<InboxStatus>("notifications_status"),
  notificationsSetLevel: (from: string, level: NotifyLevel | "auto") =>
    invoke<string>("notifications_set_level", { from, level }),
  attentionLessons: () => invoke<LessonRow[]>("attention_lessons"),
  attentionActed: (key: string) => invoke<void>("attention_acted", { key }),
  attentionShowLess: (key: string) => invoke<void>("attention_show_less", { key }),
  attentionUndoShowLess: (key: string) => invoke<void>("attention_undo_show_less", { key }),
  attentionSetLevel: (key: string, level: LearnedLevel) => invoke<void>("attention_set_level", { key, level }),
  mcpValidateStdio: (spec: { command: string; args: string[] }) => invoke<void>("mcp_validate_stdio", { spec }),
  attentionReset: (scope: string) => invoke<void>("attention_reset", { scope }),
};
