"use client";
import { useEffect, useState } from "react";
import { activityLabel, latestActivity, useActivities } from "@/lib/activities";
import { useAskTab } from "@/lib/ask-tab";
import { useNow } from "@/lib/hooks";
import { useDuskie } from "@/lib/store";
import { updateBusy, updateLabel } from "@/lib/updates";

export type IslandStore = ReturnType<typeof useIslandStore>;

export function useIslandStore() {
  const { mascot, settings, suggestion, hovered: rawHover, visible, ready } = useDuskie();
  const asking = useDuskie((s) => s.ask !== null);
  const askTab = useAskTab((s) => s.tab);
  const view = useDuskie((s) => s.ask?.view);
  // The Ask panel itself (not Settings or the welcome shown in its place).
  const askPanel = asking && view !== "welcome";
  const chatting = useDuskie((s) => s.chatId !== null);
  const voiceStatus = useDuskie((s) => s.voiceStatus);
  const online = useDuskie((s) => s.online);
  const laterCount = useDuskie((s) => s.later);
  // A newly held suggestion shows as a short notice, then the island rests.
  const storeReady = useDuskie((s) => s.ready);
  const [laterSeen, setLaterSeen] = useState<number | null>(null);
  const [laterFresh, setLaterFresh] = useState(false);
  if (storeReady && laterSeen === null) setLaterSeen(laterCount);
  else if (laterSeen !== null && laterCount !== laterSeen) {
    setLaterSeen(laterCount);
    setLaterFresh(laterCount > laterSeen);
  }
  useEffect(() => {
    if (!laterFresh) return;
    const t = setTimeout(() => setLaterFresh(false), 8000);
    return () => clearTimeout(t);
  }, [laterFresh]);
  const later = laterFresh ? laterCount : 0;
  // Design: losing the connection only changes the pill; the card opens on a click.
  const [netOpen, setNetOpen] = useState(false);
  if (netOpen && online) setNetOpen(false);
  const netShown = netOpen;
  const updateProgress = useDuskie((s) => s.updateProgress);
  const updateActivity = useActivities((s) => latestActivity(s.activities, "update"));
  const updateSuppressed = updateActivity?.dismissed;
  const updateNow = useNow(1000);
  const updateWorking =
    updateProgress && !updateSuppressed && updateBusy(updateProgress)
      ? updateActivity
        ? activityLabel(updateActivity, updateNow)
        : updateLabel(updateProgress)
      : null;
  const waiting = useDuskie((s) => (s.ask ? null : s.waiting));
  const justDone = useDuskie((s) => s.justDone);
  // A task still running after Ask closed: its current step, small.
  const chatWorking = useDuskie((s) => {
    const last = s.turns[s.turns.length - 1];
    if (!s.chatId || !last?.streaming) return null;
    return last.tool ? `${last.tool}...` : "Working...";
  });
  const out0 = { askPanel, askTab, asking, chatWorking };
  const out1 = { chatting, justDone, later, mascot };
  const out2 = { netShown, online, rawHover, ready, setNetOpen, settings };
  const out3 = { suggestion, updateActivity, updateNow, updateProgress, updateWorking, view, visible, voiceStatus };
  const out4 = { waiting };
  return { ...out0, ...out1, ...out2, ...out3, ...out4 };
}
