"use client";

// Shared Ask / Agents / Git chrome: one .ak wrapper and one tab row that stay
// mounted across tab switches so the selected pill can slide.

import type { ReactNode } from "react";
import { type PanelTab, PanelTabs } from "./panel-tabs";

export function PanelShell({
  children,
  current,
  onPick,
  alt = false,
  chat = false,
}: {
  children: ReactNode;
  current: PanelTab;
  onPick: (tab: PanelTab) => void;
  alt?: boolean;
  /** Ask chat layout (`data-chat`). */
  chat?: boolean;
}) {
  return (
    <div className="ak" data-chat={chat || undefined}>
      <div className="ak-tabs-enter">
        <PanelTabs current={current} onPick={onPick} alt={alt} />
      </div>
      {children}
    </div>
  );
}
