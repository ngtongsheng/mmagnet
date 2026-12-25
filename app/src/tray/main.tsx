import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { TrayPanel } from "./tray-panel.tsx";
import "./tray.css";

const root = document.getElementById("root");
if (!root) throw new Error("tray.html has no #root element");

createRoot(root).render(
  <StrictMode>
    <TrayPanel />
  </StrictMode>,
);
