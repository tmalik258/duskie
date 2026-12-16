// Top-level call controls only. No meeting URL, participant, audio or page text.
(() => {
  if (chrome.extension?.inIncognitoContext || window.top !== window) return;
  const host = location.hostname;
  const labels =
    host === "discord.com"
      ? ["disconnect", "disconnect from voice"]
      : host === "app.slack.com"
        ? ["leave huddle"]
        : host === "web.whatsapp.com"
          ? ["end call", "hang up"]
          : host.endsWith("zoom.us")
            ? ["leave meeting", "end meeting"]
            : ["leave call", "hang up", "end call"];
  const selector = labels.flatMap((label) => ['[aria-label="' + label + '" i]', '[title="' + label + '" i]']);
  if (host.startsWith("teams.")) selector.push('[data-tid="call-hangup"]');
  let active = false;
  function report(joined) {
    if (!joined && !active) return;
    active = joined;
    chrome.runtime.sendMessage({ type: "duskie-call", joined }).catch(() => {});
  }
  function sample() {
    const joined = Array.from(document.querySelectorAll(selector.join(","))).some(
      (el) =>
        el.matches('button,[role="button"]') &&
        !el.closest('[hidden],[aria-hidden="true"],[disabled],[aria-disabled="true"]') &&
        el.getClientRects().length &&
        getComputedStyle(el).visibility === "visible",
    );
    report(joined);
  }
  sample();
  setInterval(sample, 4000);
  window.addEventListener("pagehide", () => report(false));
})();
