"use client";

import type { AskTab } from "@/lib/ask-tab";
import { KeyHint } from "./ask/parts";
import { Icon } from "./Icon";
import { Tip } from "./Tip";

export type PanelTab = AskTab | "settings";

/** The Ctrl Tab order. */
export function tabOrder(): PanelTab[] {
  return ["ask", "history", "settings"];
}

export function nextTab(current: PanelTab, back: boolean): PanelTab {
  const order = tabOrder();
  const i = Math.max(order.indexOf(current), 0);
  return order[(i + (back ? order.length - 1 : 1)) % order.length];
}

export function PanelTabs({
  current,
  onPick,
  alt = false,
}: {
  current: PanelTab;
  onPick: (tab: PanelTab) => void;
  alt?: boolean;
}) {
  return (
    <div className="ak-tabs" role="tablist">
      <button
        type="button"
        role="tab"
        aria-selected={current === "ask"}
        onClick={() => onPick("ask")}
        className="ak-tab chip"
      >
        <span className="ak-tab-ic" aria-hidden>
          <Icon name="sparkle" size={13} />
        </span>
        Ask
      </button>
      <span className="ak-tabs-end">
        <span className="relative">
          <Tip label="History (Alt H)">
            <button
              type="button"
              role="tab"
              aria-selected={current === "history"}
              aria-label="History"
              onClick={() => onPick("history")}
              className="ak-tab ak-tabi chip"
            >
              <Icon name="history" size={14} />
            </button>
          </Tip>
          <KeyHint show={alt}>Alt H</KeyHint>
        </span>
        <Tip label="Settings">
          <button
            type="button"
            role="tab"
            aria-selected={current === "settings"}
            aria-label="Settings"
            onClick={() => onPick("settings")}
            className="ak-tab ak-tabi chip"
          >
            <Icon name="settings" size={14} />
          </button>
        </Tip>
      </span>
    </div>
  );
}
