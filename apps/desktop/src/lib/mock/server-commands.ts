// Mock git branches, MCP servers and limits commands.

import type { DirectServer } from "../types";
import { mailStatus, settings } from "./handler";
import { setServers } from "./mock-install-update";

export const serverCommands: Record<string, (args: Record<string, unknown>) => unknown> = {
  servers_save: (a) => {
    const given = a.server as DirectServer;
    const server: DirectServer = {
      ...given,
      id: given.id || `srv${Date.now()}`,
      confirmed: false,
      writesAllowed: [],
      envNames: Object.keys((a.env as Record<string, string>) ?? {}),
    };
    setServers([...settings.v.directServers.filter((s) => s.id !== server.id), server]);
    return server.id;
  },
  servers_command: (a) => {
    const s = settings.v.directServers.find((x) => x.id === a.id);
    if (!s) throw new Error("That server is gone.");
    return s.kind === "stdio" ? [s.command, ...s.args].join(" ") : s.url;
  },
  servers_confirm: (a) =>
    setServers(settings.v.directServers.map((s) => (s.id === a.id ? { ...s, confirmed: true } : s))),
  servers_test: (a) => {
    const s = settings.v.directServers.find((x) => x.id === a.id);
    if (!s?.confirmed) throw new Error("Confirm the command first.");
    return [
      { name: "list_issues", description: "List issues in a repo", writes: false, allowed: false },
      {
        name: "create_issue",
        description: "Open a new issue",
        writes: true,
        allowed: s.writesAllowed.includes("create_issue"),
      },
    ];
  },
  servers_allow_write: (a) =>
    setServers(
      settings.v.directServers.map((s) =>
        s.id === a.id
          ? {
              ...s,
              writesAllowed: [...s.writesAllowed.filter((t) => t !== a.tool), ...(a.allow ? [String(a.tool)] : [])],
            }
          : s,
      ),
    ),
  servers_sign_in: (a) =>
    setServers(
      settings.v.directServers.map((s) =>
        s.id === a.id ? { ...s, envNames: [...s.envNames.filter((n) => n !== "Authorization"), "Authorization"] } : s,
      ),
    ),
  servers_remove: (a) => setServers(settings.v.directServers.filter((s) => s.id !== a.id)),
  git_message_diff: () => ({ text: "diff --git a/src/app.ts b/src/app.ts", covered: 1, total: 1 }),
  mail_status: () => mailStatus.v,
};
