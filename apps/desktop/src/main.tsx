import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import { MiniPanel } from "./components/MiniPanel";
import { TimersPopup } from "./components/ConversationTimers";
import "./fonts.css";
import "./tokens.css";
import "./styles.css";
import "./biz.css";
import "./project.css";
import { startAppearance } from "./appearance";

startAppearance();

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    {window.location.hash === "#mini" ? <MiniPanel /> : window.location.hash === "#timers" ? <TimersPopup /> : <App />}
  </StrictMode>,
);
