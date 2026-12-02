import { create } from "zustand";

export type AskTab = "ask" | "history";

export const useAskTab = create<{ tab: AskTab }>(() => ({ tab: "ask" }));

export function setTab(tab: AskTab) {
  useAskTab.setState({ tab });
}
