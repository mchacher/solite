// Ported from Sowel ui/src/components/ErrorBoundary.tsx (Sowel commit 5da84dc1), classes unchanged.
// Changes: the texts come from `messages.ts` through the `i18n` object (a class has no hook), and
// the error's text is shown in the same `<pre>`.
import { Component } from "react";
import type { ReactNode, ErrorInfo } from "react";
import i18n from "../i18n";
import { BUTTON_PRIMARY, BUTTON_SECONDARY } from "./ui/Modal";

interface Props {
  children: ReactNode;
  /**
   * When this value changes, a caught error is cleared and the children render again. The home
   * passes the address, so a page that failed does not take the navigation down with it: going to
   * another page recovers.
   */
  resetKey?: unknown;
}

interface State {
  hasError: boolean;
  error: Error | null;
}

export class ErrorBoundary extends Component<Props, State> {
  state: State = { hasError: false, error: null };

  static getDerivedStateFromError(error: Error): State {
    return { hasError: true, error };
  }

  componentDidUpdate(prev: Props) {
    if (this.state.hasError && prev.resetKey !== this.props.resetKey) {
      this.setState({ hasError: false, error: null });
    }
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    console.error("[ErrorBoundary]", error, info.componentStack);
  }

  private handleReload = () => {
    window.location.reload();
  };

  private handleDismiss = () => {
    this.setState({ hasError: false, error: null });
  };

  render() {
    if (this.state.hasError) {
      return (
        <div className="flex items-center justify-center p-6">
          <div className="max-w-md w-full bg-surface rounded-lg p-6 space-y-4 shadow-lg">
            <h1>{i18n.t("errorBoundary.title")}</h1>
            <p className="text-body text-text-secondary">{i18n.t("errorBoundary.message")}</p>
            {this.state.error && (
              <pre className="text-caption text-error bg-error/5 rounded-sm p-3 overflow-auto max-h-32 font-mono">
                {this.state.error.message}
              </pre>
            )}
            <div className="flex gap-3">
              <button type="button" onClick={this.handleDismiss} className={BUTTON_SECONDARY}>
                {i18n.t("errorBoundary.dismiss")}
              </button>
              <button type="button" onClick={this.handleReload} className={BUTTON_PRIMARY}>
                {i18n.t("errorBoundary.reload")}
              </button>
            </div>
          </div>
        </div>
      );
    }

    return this.props.children;
  }
}
