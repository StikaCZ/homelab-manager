import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import { ErrorBoundary } from "./ErrorBoundary";
import { inWeb } from "./api";
import { WebLogin } from "./WebLogin";
import "./fonts";
import "./styles.css";

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <ErrorBoundary>{inWeb ? <WebLogin><App /></WebLogin> : <App />}</ErrorBoundary>
  </StrictMode>,
);
