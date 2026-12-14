import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import { MiniPanel } from "./components/MiniPanel";
import "./styles.css";
import { applyAppearance, loadAppearance } from "./appearance";

applyAppearance(loadAppearance());

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    {window.location.hash === "#mini" ? <MiniPanel /> : <App />}
  </StrictMode>,
);
