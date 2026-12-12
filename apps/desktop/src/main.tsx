import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import { MiniPanel } from "./components/MiniPanel";
import "./styles.css";

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    {window.location.hash === "#mini" ? <MiniPanel /> : <App />}
  </StrictMode>,
);
