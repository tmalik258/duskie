"use client";

// The history list under Ask: saved chats and Live runs.

import { useState } from "react";
import { setTab } from "@/lib/ask-tab";
import { openChat } from "@/lib/store";
import type { ChatSummary } from "@/lib/types";
import { Ic } from "../icon";
import { ago, scrollIfActive } from "./parts";

export type HistoryKind = "all" | "live";

interface HistoryRow {
  id: string;
  group: string;
  title: string;
  meta: string;
  open: () => void;
  remove?: () => void;
}

/** Past chats, newest first, under Today / Yesterday / Earlier. */
export function historyRows(
  chats: ChatSummary[],
  kind: HistoryKind,
  q: string,
  removeChat: (id: string) => void,
): HistoryRow[] {
  const day = (ms: number) => {
    const d = new Date(ms);
    const today = new Date();
    const start = new Date(today.getFullYear(), today.getMonth(), today.getDate()).getTime();
    return ms >= start ? "Today" : ms >= start - 86_400_000 ? "Yesterday" : d.toLocaleDateString();
  };
  const all: (HistoryRow & { at: number })[] = [];
  for (const c of kind === "live" ? chats.filter((c) => c.live) : chats) {
    const at = Date.parse(c.updated) || 0;
    all.push({
      id: c.id,
      group: day(at),
      title: c.title,
      meta: ago(c.updated),
      at,
      open: () => {
        setTab("ask");
        void openChat(c.id);
      },
      remove: () => removeChat(c.id),
    });
  }
  return all
    .filter((r) => !q || r.title.toLowerCase().includes(q))
    .sort((a, b) => b.at - a.at)
    .map(({ at: _, ...r }) => r);
}

export function HistoryList({
  rows,
  active,
  onHover,
  onClear,
}: {
  rows: HistoryRow[];
  active: number;
  onHover: (i: number) => void;
  onClear?: () => void;
}) {
  const [confirming, setConfirming] = useState<string | null>(null);
  const selection = JSON.stringify(rows.map((row) => row.id));
  if (rows.length === 0) return <p className="ak-group py-2">Nothing here yet.</p>;
  return (
    <ul className="ak-list" aria-label="History">
      {rows.map((r, i) => (
        <li key={r.id} ref={scrollIfActive(i === active)}>
          {(i === 0 || rows[i - 1].group !== r.group) && <p className="ak-group">{r.group}</p>}
          <div className="flex items-center gap-1">
            <button
              type="button"
              data-sel={i === active}
              onMouseMove={() => onHover(i)}
              onClick={r.open}
              className="ak-row min-w-0 flex-1"
            >
              <span className="ak-ico">
                <Ic name="spark" size={12} />
              </span>
              <span className="min-w-0 flex-1 truncate">{r.title}</span>
              <span className="ak-hint">{r.meta}</span>
            </button>
            {r.remove && (
              <button type="button" aria-label={`Delete ${r.title}`} className="chip ak-del" onClick={r.remove}>
                <Ic name="x" size={12} />
              </button>
            )}
          </div>
        </li>
      ))}
      {onClear && rows.some((r) => r.remove) && (
        <li className="flex justify-end pt-1">
          {confirming === selection ? (
            <>
              <button type="button" className="chip" onClick={() => setConfirming(null)}>
                Cancel
              </button>
              <button
                type="button"
                className="chip"
                onClick={() => {
                  setConfirming(null);
                  onClear();
                }}
              >
                Delete {rows.length} shown {rows.length === 1 ? "chat" : "chats"} permanently
              </button>
            </>
          ) : (
            <button type="button" className="chip" onClick={() => setConfirming(selection)}>
              Clear shown chats
            </button>
          )}
        </li>
      )}
    </ul>
  );
}
