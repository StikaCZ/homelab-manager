import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import { inWeb } from "./api";
import { WebLogin } from "./WebLogin";
import "./fonts";
import "./styles.css";

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    {inWeb ? <WebLogin><App /></WebLogin> : <App />}
  </StrictMode>,
);
