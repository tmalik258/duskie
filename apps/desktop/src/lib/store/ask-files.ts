// Files attached in the Ask box until the next question takes them.

import { create } from "zustand";
import type { ContextItem } from "../../components/attach/context";
import { releasePreview } from "../../components/attach/save-file";
import { api } from "../bridge";
import { isTauri } from "../bridge/invoke";

export const useAskFiles = create<{ items: ContextItem[] }>(() => ({ items: [] }));

export function addAskFile(i: ContextItem) {
  useAskFiles.setState((s) => ({ items: s.items.some((x) => x.path === i.path) ? s.items : [...s.items, i] }));
}

export function discardUpload(path: string) {
  releasePreview(path);
  if (isTauri())
    void api.discardAttachment(path).catch((error) => console.error("Could not discard attachment", error));
}

export function clearAskFiles() {
  for (const item of useAskFiles.getState().items) discardUpload(item.path);
  useAskFiles.setState({ items: [] });
}

export function removeAskFile(i: ContextItem) {
  discardUpload(i.path);
  useAskFiles.setState((s) => ({ items: s.items.filter((x) => x !== i) }));
}

/** The attached paths, emptied for the next question. */
export function takeAskFiles(): string[] {
  const { items } = useAskFiles.getState();
  if (!items.length) return [];
  useAskFiles.setState({ items: [] });
  return items.map((i) => i.path);
}
