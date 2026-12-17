import { OverlayWindow } from "./windows/OverlayWindow";
import { SettingsWindow } from "./windows/SettingsWindow";

export function App() {
  const params = new URLSearchParams(window.location.search);
  const mode = params.get("window");

  if (mode === "settings") {
    return <SettingsWindow />;
  }
  return <OverlayWindow />;
}
