import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "./design/tokens/fonts.css";
import "./design/tokens/colors.css";
import "./design/tokens/typography.css";
import "./design/tokens/spacing.css";
import "./design/tokens/radius.css";
import "./design/tokens/elevation.css";
import "./design/tokens/motion.css";
import "./design/tokens/base.css";
import "./app.css";
import { App } from "./App";

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
