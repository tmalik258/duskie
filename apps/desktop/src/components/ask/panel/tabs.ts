// Moving between Ask's tabs: Ask, Agents, History, Repos and Settings.

import { type AskTab, setTab } from "@/lib/ask-tab";
import { api } from "@/lib/bridge";
import { setAsk } from "@/lib/store";
import type { PanelTab } from "../../panel-tabs";
import type { AskState } from "./use-ask-state";

export function goTab(s: AskState, next: AskTab) {
  setTab(next);
  s.setPick(0);
  s.setOpenWhere(null);
  if (next === "history") {
    s.setClips(null);
    void api
      .chatsList()
      .then(s.setChats)
      .catch(() => s.setChats([]));
  }
  s.focusAndSelectInput();
}

export function pickTab(s: AskState, next: PanelTab) {
  if (next === "settings") setAsk({ view: "settings" });
  else goTab(s, next);
}
