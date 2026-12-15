import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";
import { expect, it } from "vitest";

const script = readFileSync(new URL("../../../extension/call-state.js", import.meta.url), "utf8");
it.each([
  ["meet.google.com", "leave call"],
  ["teams.microsoft.com", "call-hangup"],
  ["teams.live.com", "hang up"],
  ["teams.cloud.microsoft", "call-hangup"],
  ["us02web.zoom.us", "leave meeting"],
  ["discord.com", "disconnect"],
  ["app.slack.com", "leave huddle"],
  ["web.whatsapp.com", "end call"],
])("requires live controls on %s and reports only call state", (hostname, label) => {
  let state = "lobby";
  let sample = () => {};
  let leave = () => {};
  const events: unknown[] = [];
  const win = {
    top: null as unknown,
    addEventListener: (name: string, fn: () => void) => {
      if (name === "pagehide") leave = fn;
    },
  };
  win.top = win;
  runInNewContext(script, {
    window: win,
    location: { hostname },
    setInterval: (fn: () => void) => {
      sample = fn;
    },
    chrome: { runtime: { sendMessage: async (event: unknown) => events.push(event) } },
    document: {
      hidden: true,
      querySelectorAll: (query: string) =>
        query.includes('"' + label + '"') && state !== "lobby"
          ? [
              {
                matches: () => true,
                closest: () => state === "disabled",
                getClientRects: () => (state === "hidden" ? [] : [{}]),
              },
            ]
          : [],
    },
    getComputedStyle: () => ({ visibility: "visible" }),
  });
  for (state of ["hidden", "disabled", "lobby"]) sample();
  expect(events).toEqual([]);
  state = "joined";
  sample();
  sample();
  state = "lobby";
  sample();
  sample();
  state = "joined";
  sample();
  leave();
  expect(events).toEqual([true, true, false, true, false].map((joined) => ({ type: "duskie-call", joined })));
});
