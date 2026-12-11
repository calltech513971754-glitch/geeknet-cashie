chrome.runtime.sendMessage({ type: "health" }, (h) => {
  const t = document.getElementById("t");
  const rows = Object.entries(h || {});
  if (!rows.length) { t.innerHTML = "<tr><td>עדיין לא נצפה אתר מאושר</td></tr>"; return; }
  for (const [host, v] of rows) {
    const tr = document.createElement("tr");
    const ok = v.health === "ok" && v.native === "ok";
    tr.innerHTML = `<td>${host}</td><td class="${ok ? "ok" : "bad"}">${v.health === "ok" ? "איסוף תקין" : "כשל איסוף (selector)"} / ${v.native === "ok" ? "מחובר לאפליקציה" : "האפליקציה לא זמינה"}</td>`;
    t.appendChild(tr);
  }
});
