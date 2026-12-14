import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "../bridge";
import { DEFAULT_SETTINGS, SHORTCUT_ACTIONS } from "../types";
import { onAiDone } from "./answer-events";
import { deleteChats, updateSettings } from "./ask-actions";
import { addAskFile, useAskFiles } from "./ask-files";
import type { AskState } from "./ask-types";
import { newChat } from "./chat-turns";
import { pendingSaves } from "./done-pill";
import { useDuskie } from "./duskie-state";
import { dropEarly, sendChat, startEarly } from "./send-chat";
import { liveIds } from "./waiting";

const ask: AskState = {
  view: "ask",
  seq: 1,
  panelGen: 1,
  prompt: "",
  localOnly: true,
  attachWindow: false,
  attachClip: false,
  context: { app: null, title: null, clipboardKind: null, clipboardPreview: null, clipboardSecret: false },
};

function finish(id: string) {
  onAiDone({ id, provider: "local", error: null, handoff: null }, true);
}

describe("Ask privacy and persistence", () => {
  beforeEach(() => {
    useDuskie.setState(useDuskie.getInitialState(), true);
    const { settings } = useDuskie.getState();
    useDuskie.setState({
      settings: {
        ...settings,
        ai: { ...settings.ai, localOnly: true },
        voice: { ...settings.voice, liveHistory: false },
      },
    });
    vi.spyOn(api, "aiChat").mockResolvedValue(undefined);
    vi.spyOn(api, "chatSave").mockResolvedValue(undefined);
    vi.spyOn(api, "chatsDelete").mockResolvedValue(undefined);
    vi.spyOn(api, "aiCancel").mockResolvedValue(undefined);
    vi.spyOn(api, "voiceStop").mockResolvedValue(undefined);
  });

  afterEach(async () => {
    await Promise.all(pendingSaves.values());
    dropEarly();
    liveIds.clear();
    useAskFiles.setState({ items: [] });
    vi.restoreAllMocks();
  });

  it("lists only shortcuts supported by the standalone build", () => {
    expect(SHORTCUT_ACTIONS.map(({ id }) => id).sort()).toEqual(Object.keys(DEFAULT_SETTINGS.shortcuts).sort());
  });

  it("keeps a closed-panel voice request local and never persists it on a later typed save", async () => {
    sendChat("Private question", { voice: true });
    expect(vi.mocked(api.aiChat).mock.calls[0][3]).toBe(true);
    const id = useDuskie.getState().chatId!;
    liveIds.add(id);
    useDuskie.setState({ ask });
    finish(id);
    expect(liveIds.has(id)).toBe(false);
    expect(api.chatSave).not.toHaveBeenCalled();
    sendChat("Typed question");
    finish(useDuskie.getState().chatId!);
    await Promise.all(pendingSaves.values());
    const [, title, turns] = vi.mocked(api.chatSave).mock.calls[0];
    expect(title).toBe("Typed question");
    expect(turns).toHaveLength(2);
    expect(JSON.stringify(turns)).not.toContain("Private question");
  });

  it("detaches the active chat before a late answer can recreate it", async () => {
    useDuskie.setState({ ask });
    sendChat("First question");
    const { conversation, chatId } = useDuskie.getState();
    const deleting = deleteChats([conversation]);
    finish(chatId!);
    await deleting;
    expect(api.chatsDelete).toHaveBeenCalledWith([conversation]);
    expect(api.chatSave).not.toHaveBeenCalled();
    expect(useDuskie.getState().conversation).not.toBe(conversation);
  });

  it("leaves a hidden attachment out of voice and clears it on new chat", () => {
    addAskFile({ name: "draft.txt", path: "draft.txt", folder: false });
    sendChat("Voice question", { voice: true });
    expect(vi.mocked(api.aiChat).mock.calls[0][2].files).toEqual([]);
    expect(useAskFiles.getState().items).toHaveLength(1);
    newChat();
    expect(useAskFiles.getState().items).toHaveLength(0);
  });

  it("restarts a speculative answer when a file arrives", () => {
    useDuskie.setState({ ask });
    startEarly("Describe the file", false);
    addAskFile({ name: "draft.txt", path: "draft.txt", folder: false });
    sendChat("Describe the file", { voice: true });
    expect(api.aiCancel).toHaveBeenCalledOnce();
    expect(vi.mocked(api.aiChat).mock.calls[1][2].files).toEqual(["draft.txt"]);
  });

  it("rolls back a failed save before applying the next one", async () => {
    const previous = useDuskie.getState().settings;
    vi.spyOn(api, "settingsSet")
      .mockRejectedValueOnce(new Error("Unavailable"))
      .mockImplementation(async (s) => s);
    const rejected = updateSettings({ paletteHotkey: "Rejected" });
    const accepted = updateSettings({ muted: !previous.muted });
    await expect(rejected).rejects.toThrow("Unavailable");
    await accepted;
    expect(useDuskie.getState().settings.paletteHotkey).toBe(previous.paletteHotkey);
    expect(useDuskie.getState().settings.muted).toBe(!previous.muted);
  });
});
