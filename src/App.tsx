import { Component, type ErrorInfo, type ReactNode } from "react";
import { OverlayWindow } from "./windows/OverlayWindow";
import { SettingsWindow } from "./windows/SettingsWindow";

class OverlayErrorBoundary extends Component<
  { children: ReactNode },
  { error: string | null }
> {
  state: { error: string | null } = { error: null };

  static getDerivedStateFromError(err: Error) {
    return { error: err?.message || "Overlay render error" };
  }

  componentDidCatch(err: Error, info: ErrorInfo) {
    console.error("OverlayWindow crashed:", err, info);
  }

  render() {
    if (this.state.error) {
      return (
        <div className="p-2">
          <div className="rounded-[5px] border border-[#7a363c] bg-[#140e10]/96 px-3.5 py-2.5 text-xs text-[#f29191] shadow-2xl">
            <div className="font-semibold text-[#f7b2b2]">Overlay UI error</div>
            <div className="mt-1 break-words opacity-90">{this.state.error}</div>
            <button
              type="button"
              onClick={() => window.location.reload()}
              className="mt-2 rounded border border-[#5e3438] bg-[#241316] px-2 py-0.5 text-[11px] text-[#f5d0d2] hover:bg-[#331a1e]"
            >
              Reload overlay
            </button>
          </div>
        </div>
      );
    }
    return this.props.children;
  }
}

export function App() {
  const params = new URLSearchParams(window.location.search);
  const mode = params.get("window");

  if (mode === "settings") {
    return <SettingsWindow />;
  }
  return (
    <OverlayErrorBoundary>
      <OverlayWindow />
    </OverlayErrorBoundary>
  );
}
