chrome.runtime.sendMessage({ type: "health" }, (h) => {
  const t = document.getElementById("t");
  const rows = Object.entries(h || {});
  if (!rows.length) { const tr = t.insertRow(); tr.insertCell().textContent = "עדיין לא נצפה אתר מאושר"; return; }
  for (const [host, v] of rows) {
    const tr = t.insertRow();
    const ok = v.health === "ok" && v.native === "ok";
    tr.insertCell().textContent = host;
    const st = tr.insertCell();
    st.className = ok ? "ok" : "bad";
    st.textContent = `${v.health === "ok" ? "איסוף תקין" : "כשל איסוף (selector)"} / ${v.native === "ok" ? "מחובר לאפליקציה" : "האפליקציה לא זמינה"}`;
  }
});
