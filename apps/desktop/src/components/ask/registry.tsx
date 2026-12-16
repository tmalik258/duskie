"use client";
import { useEffect, useRef, useState } from "react";
import { invoke, isTauri } from "@/lib/bridge/invoke";
import "./registry.css";

const explorer = String.raw`HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced`;
const theme = String.raw`HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize`;
const settings = [
  ["File extensions", explorer, "HideFileExt"],
  ["Hidden files", explorer, "Hidden"],
  ["Taskbar seconds", explorer, "ShowSecondsInSystemClock"],
  ["App theme", theme, "AppsUseLightTheme"],
  ["System theme", theme, "SystemUsesLightTheme"],
  ["Menu delay", "HKCU\\Control Panel\\Desktop", "MenuShowDelay"],
  ["TCP hop limit", "HKLM\\SYSTEM\\CurrentControlSet\\Services\\Tcpip\\Parameters", "DefaultTTL"],
  ["DNS cache lifetime", "HKLM\\SYSTEM\\CurrentControlSet\\Services\\Dnscache\\Parameters", "MaxCacheTtl"],
  [
    "Time polling",
    "HKLM\\SYSTEM\\CurrentControlSet\\Services\\W32Time\\TimeProviders\\NtpClient",
    "SpecialPollInterval",
  ],
];
const actions = {
  inspect: "Inspect value",
  set: "Create or edit value",
  remove: "Delete value",
  create: "Create key",
  move: "Move or rename key",
  delete: "Delete branch",
};
type Backup = { id: string; created: number; pinned: boolean; status: string; action: string };
type Review = {
  token?: string;
  action?: string;
  target?: string;
  name?: string | null;
  system?: boolean;
  advanced?: boolean;
  current?: string;
  proposed?: string;
  effect?: string;
  conflicts?: string[];
  overwrite?: boolean;
  message?: string;
  history?: Backup[];
};
function send(requestData: Record<string, unknown>) {
  return invoke<Review>("registry_request", { requestData });
}
export function Registry({ close, draft }: { close: () => void; draft?: { setting: string; value: number } }) {
  const preset = draft && settings.slice(0, 5).find(([, , name]) => name === draft.setting);
  const [form, setForm] = useState({
    op: preset ? "set" : "inspect",
    path: preset?.[1] ?? explorer,
    name: preset?.[2] ?? "HideFileExt",
    kind: 4,
    data: preset ? String(draft?.value) : "",
    to: "",
  });
  const [result, setResult] = useState<Review>({});
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [backup, setBackup] = useState("");
  const [confirm, setConfirm] = useState("");
  const [deleting, setDeleting] = useState("");
  const scroll = useRef<HTMLDivElement>(null);
  const pending = useRef("");
  useEffect(
    () => () => {
      if (pending.current) void send({ op: "cancel", token: pending.current }).catch(() => {});
    },
    [],
  );
  function reset() {
    if (pending.current) void send({ op: "cancel", token: pending.current }).catch(() => {});
    pending.current = "";
    setResult({});
    setConfirm("");
    setError("");
    setDeleting("");
  }
  function change(patch: Partial<typeof form>) {
    reset();
    setForm((f) => ({ ...f, ...patch }));
  }
  async function run(data: Record<string, unknown>) {
    if (busy) return;
    setBusy(true);
    setError("");
    setConfirm("");
    setDeleting("");
    try {
      if (!isTauri()) throw new Error("Open Duskie on Windows to use Registry assistance.");
      const r = await send(data);
      pending.current = r.token ?? "";
      setResult(r);
      if (data.op === "restore") setBackup(String(data.id));
      if (scroll.current) scroll.current.scrollTop = 0;
    } catch (e) {
      reset();
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  }
  const required = [result.advanced ? "CHANGE" : "", result.overwrite ? "REPLACE" : ""].filter(Boolean).join(" ");
  const reviewing = result.proposed !== undefined;
  const key = ["create", "move", "delete"].includes(form.op);
  const selected = settings.findIndex(([, p, n]) => p === form.path && n === form.name);
  return (
    <div className="registry" aria-busy={busy}>
      <div className="reg-head">
        <strong>Windows Registry</strong>
        <span>Local only</span>
        <button
          type="button"
          disabled={busy}
          onClick={() => {
            reset();
            close();
          }}
        >
          Back to Ask
        </button>
      </div>
      <div ref={scroll} className="ak-scroll reg-scroll">
        <fieldset disabled={busy}>
          {result.history ? (
            <>
              <div className="reg-head">
                <strong>Recovery history</strong>
                <button type="button" onClick={reset}>
                  New review
                </button>
              </div>
              <p>
                Encrypted backups expire after 30 days unless pinned. Unpinning an older backup removes it immediately.
              </p>
              {result.history.length === 0 && <p>No Registry backups yet.</p>}
              {result.history.map((b) => (
                <div className="reg-card" key={b.id}>
                  <strong>
                    {b.action} · {b.status}
                  </strong>
                  <p>
                    {new Date(b.created * 1000).toLocaleString()} ·{" "}
                    {b.pinned
                      ? "Pinned"
                      : b.status === "expired"
                        ? "Expired"
                        : "Expires " + new Date((b.created + 2592000) * 1000).toLocaleDateString()}
                  </p>
                  {deleting === b.id ? (
                    <div className="reg-actions">
                      <button type="button" onClick={() => setDeleting("")}>
                        Cancel
                      </button>
                      <button type="button" onClick={() => void run({ op: "forget", id: b.id, confirm: "DELETE" })}>
                        Permanently delete backup
                      </button>
                    </div>
                  ) : (
                    <div className="reg-actions">
                      {b.status === "verified" && (
                        <button type="button" onClick={() => void run({ op: "restore", id: b.id })}>
                          Review undo
                        </button>
                      )}
                      {b.status !== "expired" && (
                        <button type="button" onClick={() => void run({ op: b.pinned ? "unpin" : "pin", id: b.id })}>
                          {b.pinned ? "Unpin" : "Pin"}
                        </button>
                      )}
                      <button type="button" onClick={() => setDeleting(b.id)}>
                        Delete
                      </button>
                    </div>
                  )}
                </div>
              ))}
            </>
          ) : reviewing ? (
            <>
              <strong>
                {result.action === "restore" ? "Review recovery" : "Review change"} ·{" "}
                {result.system ? "Everyone on this PC" : "Only you"}
              </strong>
              <p>
                {result.target} {result.name !== null && " · " + (result.name || "(Default)")}
              </p>
              <p>{result.effect}</p>
              <div className="reg-card">
                Current<pre>{result.current}</pre>
              </div>
              <div className="reg-card">
                Proposed<pre>{result.proposed}</pre>
              </div>
              {!!result.conflicts?.length && (
                <div className="reg-card">
                  <strong>{result.overwrite ? "Review replacements" : "Newer changes preserved"}</strong>
                  {result.conflicts.map((c) => (
                    <pre key={c}>{c}</pre>
                  ))}
                  <button
                    type="button"
                    onClick={() => void run({ op: "restore", id: backup, conflicts: !result.overwrite })}
                  >
                    {result.overwrite ? "Keep newer changes" : "Review conflicting values separately"}
                  </button>
                </div>
              )}
              {result.token ? (
                <>
                  <p>
                    Duskie will verify a backup before applying this change.{" "}
                    {result.system && "Windows may request administrator approval."} Review expires in two minutes.
                  </p>
                  {required && (
                    <label>
                      Type {required} to confirm
                      <input autoComplete="off" value={confirm} onChange={(e) => setConfirm(e.target.value)} />
                    </label>
                  )}
                </>
              ) : (
                <p>No eligible changes.</p>
              )}
              <div className="reg-actions">
                <button type="button" onClick={reset}>
                  Cancel
                </button>
                {result.token && (
                  <button
                    type="button"
                    className="reg-primary"
                    disabled={confirm !== required}
                    onClick={() => void run({ op: "apply", token: result.token, confirm })}
                  >
                    {result.action === "restore" ? "Approve restore" : "Approve change"}
                  </button>
                )}
              </div>
            </>
          ) : (
            <>
              {result.message && <p role="status">{result.message}</p>}
              <div className="reg-grid">
                <label>
                  Preference
                  <select
                    value={selected}
                    onChange={(e) => {
                      const entry = settings[Number(e.target.value)];
                      if (entry)
                        change({
                          path: entry[1],
                          name: entry[2],
                          kind: entry[2] === "MenuShowDelay" ? 1 : 4,
                          data: "",
                          op: "inspect",
                        });
                      else change({ path: "", name: "", data: "", op: "inspect" });
                    }}
                  >
                    <option value={-1}>Custom path</option>
                    {settings.map(([title], i) => (
                      <option key={title} value={i}>
                        {title}
                      </option>
                    ))}
                  </select>
                </label>
                <label>
                  Operation
                  <select value={form.op} onChange={(e) => change({ op: e.target.value })}>
                    {Object.entries(actions).map(([id, title]) => (
                      <option key={id} value={id}>
                        {title}
                      </option>
                    ))}
                  </select>
                </label>
              </div>
              <label>
                Key path
                <input
                  spellCheck={false}
                  value={form.path}
                  placeholder="HKCU\Software\Vendor\App"
                  onChange={(e) => change({ path: e.target.value })}
                />
              </label>
              {!key && (
                <label>
                  Value name
                  <input value={form.name} placeholder="(Default)" onChange={(e) => change({ name: e.target.value })} />
                </label>
              )}
              {form.op === "move" && (
                <label>
                  Full destination path
                  <input value={form.to} onChange={(e) => change({ to: e.target.value })} />
                </label>
              )}
              {form.op === "set" && (
                <>
                  <label>
                    Type
                    <select value={form.kind} onChange={(e) => change({ kind: Number(e.target.value) })}>
                      {[
                        [4, "DWORD"],
                        [11, "QWORD"],
                        [1, "String"],
                        [2, "Expandable string"],
                        [7, "Multi-string"],
                        [3, "Binary"],
                      ].map(([v, t]) => (
                        <option key={v} value={v}>
                          {t}
                        </option>
                      ))}
                    </select>
                  </label>
                  <label>
                    {form.kind === 7
                      ? "One entry per line"
                      : form.kind === 3
                        ? "Hexadecimal bytes"
                        : [4, 11].includes(form.kind)
                          ? "Decimal value"
                          : "Data"}
                    <textarea value={form.data} rows={2} onChange={(e) => change({ data: e.target.value })} />
                  </label>
                </>
              )}
              <div className="reg-actions">
                <button type="button" className="reg-primary" disabled={!form.path} onClick={() => void run(form)}>
                  {form.op === "inspect" ? "Inspect" : "Preview change"}
                </button>
                <button type="button" onClick={() => void run({ op: "history" })}>
                  Recovery history
                </button>
              </div>
              {result.current && (
                <div className="reg-card">
                  <pre>{result.current}</pre>
                  <p>{result.effect}</p>
                </div>
              )}
            </>
          )}
          {busy && <p role="status">Checking with Windows…</p>}
          {error && <p role="alert">{error}</p>}
        </fieldset>
      </div>
    </div>
  );
}
