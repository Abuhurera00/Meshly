import { Component, type ErrorInfo, type ReactNode } from "react";

/** Shows what broke instead of a blank screen. */
export class ErrorBoundary extends Component<{ children: ReactNode }, { error: Error | null }> {
  state = { error: null as Error | null };

  static getDerivedStateFromError(error: Error) {
    return { error };
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    console.error("[meshly] display crashed", error, info.componentStack);
  }

  render() {
    if (!this.state.error) return this.props.children;
    return (
      <div className="flex h-full flex-col items-start justify-center gap-4 overflow-y-auto px-6 py-10">
        <h1 className="text-xl font-semibold">Meshly hit a problem on this screen</h1>
        <p className="text-muted-foreground text-sm">Reloading usually fixes it. If it keeps happening, the message below says what broke.</p>
        <pre className="bg-card w-full overflow-x-auto rounded-md border p-3 font-mono text-xs whitespace-pre-wrap">
          {String(this.state.error?.stack || this.state.error)}
        </pre>
        <button
          className="bg-primary text-primary-foreground h-10 rounded-md px-4 text-sm font-medium"
          onClick={() => location.reload()}
        >
          Reload
        </button>
      </div>
    );
  }
}
