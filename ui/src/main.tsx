import { createRoot } from "react-dom/client";
import "./styles.css";
import { connect } from "./api";
import { App } from "./App";
import { applyTheme } from "./components/SettingsSheet";

applyTheme();
connect();
createRoot(document.getElementById("root")!).render(<App />);
