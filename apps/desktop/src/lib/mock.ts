// Browser-only stand-in for the Rust core, used when the UI runs outside
// Tauri. It mimics the app loosely; the real rules live in Rust.

import { commands } from "./mock/focus-commands";
import { emit, type Handler, handlers, suggestion } from "./mock/handler";
import { go } from "./mock/mock-install-update";
import { CUES, type Suggestion } from "./types";

export const mock = {
  async invoke<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
    const fn = commands[cmd];
    if (!fn) throw new Error(`mock: unknown command ${cmd}`);
    return fn(args) as T;
  },
  listen(event: string, handler: Handler): () => void {
    let set = handlers.get(event);
    if (!set) {
      set = new Set();
      handlers.set(event, set);
    }
    // Wrapped so each listen is its own entry, like Tauri: the same handler
    // listened twice (Strict Mode) must survive the first unlisten.
    const entry: Handler = (payload) => handler(payload);
    set.add(entry);
    return () => set.delete(entry);
  },
};

// Exposed for console debugging in the browser preview.
if (typeof window !== "undefined") {
  (window as unknown as { duskieMock: unknown }).duskieMock = { go, cues: CUES, invoke: mock.invoke, emit };
}

// Preview only (browser mock, never in the app): lets the parity script put
// the island in any state.
if (typeof window !== "undefined") {
  Object.assign(window, {
    __mockEmit: emit,
    __mockGo: go,
    __mockCall: (name: string, args: Record<string, unknown> = {}) => commands[name]?.(args),
    __mockStore: async (patch: Record<string, unknown>) => {
      const { useDuskie } = await import("./store");
      useDuskie.setState(patch as never);
    },
    __mockWork: async (label: string) => {
      const { beginActivity } = await import("./activities");
      beginActivity(label);
      go("working");
    },
    __mockSuggest: (raw: Suggestion) => {
      // Mock suggestions come from Slack, raised a few minutes back.
      const s = { source: "Slack", at: Date.now() - 4 * 60_000, ...raw };
      suggestion.v = s;
      emit("suggestion://new", s);
    },
  });
}
