// The done pill, saving chats and hover.

import { api } from "../bridge";
import type { VoiceStatus } from "../types";
import { DONE_PILL_MS } from "./chat-turns";
import { useDuskie } from "./duskie-state";

let doneTimer: ReturnType<typeof setTimeout> | undefined;

/** Shows a compact done pill for a moment: nothing needs you. */
export function showDone(text: string, undo?: () => void) {
  clearTimeout(doneTimer);
  useDuskie.setState({ donePill: text, doneUndo: undo ?? null, voiceQuestion: null });
  doneTimer = setTimeout(
    () => useDuskie.setState({ donePill: null, doneUndo: null }),
    undo ? DONE_PILL_MS * 2 : DONE_PILL_MS,
  );
}

export function voiceReady(voice: VoiceStatus | null): boolean {
  return voice?.models.some((m) => m.id === "voice" && m.installed) ?? false;
}

export const pendingSaves = new Map<string, Promise<void>>();

/** Saves the conversation so Ask mode can list it later. */
export function saveChat() {
  const { turns, conversation } = useDuskie.getState();
  const saved = turns.filter((t) => !t.transient && !t.streaming);
  const first = saved.find((t) => t.role === "user");
  if (!first) return;
  const title = first.content.length > 60 ? `${first.content.slice(0, 57)}...` : first.content;
  const clean = saved.map(({ streaming: _, tool: __, ...t }) => t);
  const previous = pendingSaves.get(conversation) ?? Promise.resolve();
  const save = previous
    .then(() => api.chatSave(conversation, title, clean))
    .catch((error) => {
      console.error("Could not save chat", error);
    });
  pendingSaves.set(conversation, save);
  void save.then(() => {
    if (pendingSaves.get(conversation) === save) pendingSaves.delete(conversation);
  });
}

export const setHovered = (hovered: boolean) => {
  if (hovered) {
    useDuskie.setState({ hovered });
    return;
  }
  // Leave shiftHeld alone while a suggestion is up, Shift+Alt morph is global
  // and must survive the cursor leaving the island.
  const keepShift = useDuskie.getState().suggestion != null;
  useDuskie.setState(keepShift ? { hovered } : { hovered, shiftHeld: false });
};
