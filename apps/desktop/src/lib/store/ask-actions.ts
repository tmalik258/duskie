// Ask actions: open a chat, start a skill, listen, overlays and settings updates.

import { api } from "../bridge";
import type { HitRect, Settings } from "../types";
import { clearAskFiles } from "./ask-files";
import { cancelChat, confirmSettings, newChat } from "./chat-turns";
import { pendingSaves } from "./done-pill";
import { useDuskie } from "./duskie-state";
import { sendChat } from "./send-chat";
import { liveIds } from "./waiting";

let openRevision = 0;

export async function deleteChats(ids: string[]) {
  ++openRevision;
  if (ids.includes(useDuskie.getState().conversation)) newChat();
  await Promise.all(ids.map((id) => pendingSaves.get(id)));
  await api.chatsDelete(ids);
}

/** Picks up a saved conversation. */
export async function openChat(id: string) {
  cancelChat();
  const revision = ++openRevision;
  const previous = useDuskie.getState().conversation;
  await pendingSaves.get(id);
  const turns = await api.chatGet(id);
  if (revision !== openRevision || useDuskie.getState().conversation !== previous) return;
  clearAskFiles();
  // The chat keeps the This PC only it was last asked with, whatever the setting says now.
  const last = turns.findLast((t) => t.role === "user");
  const { ask, settings } = useDuskie.getState();
  const localOnly = last?.localOnly ?? settings.ai.localOnly;
  useDuskie.setState({
    turns,
    chatId: null,
    chatPage: null,
    chatSkill: false,
    conversation: id,
    closedLocalOnly: localOnly,
    ask: ask && { ...ask, localOnly },
  });
}

/** Starts a conversation in which AI drafts a new skill. */
export function startSkill(description: string) {
  newChat();
  useDuskie.setState({ chatSkill: true });
  sendChat(`Write a skill: ${description}`);
}

/** Push to talk: listen now, no wake word needed. */
export function startListening() {
  useDuskie.setState({ hearing: "" });
  api.voiceListen().catch((e) => {
    const { turns } = useDuskie.getState();
    useDuskie.setState({ hearing: null, turns: [...turns, { role: "assistant", content: "", error: String(e) }] });
  });
}

/** Stops a Live answer: speech, the model and the caption. */
export function stopLive() {
  const { chatId } = useDuskie.getState();
  if (chatId && liveIds.has(chatId)) void api.aiCancel(chatId);
  void api.voiceStop();
  useDuskie.setState({ live: null });
}

/** Grow the clickable area around a floating menu so it is not click-through. */
export const setOverlayHit = (overlayHit: HitRect | null) => {
  const prev = useDuskie.getState().overlayHit;
  if (prev === overlayHit) return;
  if (
    prev &&
    overlayHit &&
    prev.x === overlayHit.x &&
    prev.y === overlayHit.y &&
    prev.width === overlayHit.width &&
    prev.height === overlayHit.height
  ) {
    return;
  }
  useDuskie.setState({ overlayHit });
};

// Reapply only fields the user changed, so a later slider change cannot
// reintroduce a rejected shortcut or overwrite another completed save.
function changedFields(before: unknown, next: unknown, current: unknown): unknown {
  if (Object.is(before, next)) return current;
  if (
    !before ||
    !next ||
    !current ||
    typeof before !== "object" ||
    typeof next !== "object" ||
    typeof current !== "object" ||
    Array.isArray(next)
  )
    return next;
  const old = before as Record<string, unknown>;
  const result: Record<string, unknown> = { ...current };
  for (const key of Object.keys(old)) if (!(key in next)) delete result[key];
  for (const [key, value] of Object.entries(next)) {
    result[key] = changedFields(old[key], value, result[key]);
  }
  return result;
}

let settingsQueue = Promise.resolve();

export function updateSettings(patch: Partial<Settings>): Promise<Settings> {
  const before = useDuskie.getState().settings;
  const desired = { ...before, ...patch };
  const save = settingsQueue.then(async () => {
    const previous = useDuskie.getState().settings;
    const next = changedFields(before, desired, previous) as Settings;
    useDuskie.setState({ settings: next });
    try {
      const settings = await api.settingsSet(next);
      confirmSettings(settings);
      return settings;
    } catch (error) {
      if (useDuskie.getState().settings === next) confirmSettings(previous);
      throw error;
    }
  });
  settingsQueue = save.then(
    () => undefined,
    () => undefined,
  );
  return save;
}
