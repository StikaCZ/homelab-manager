import { Component, type ReactNode } from "react";

/** If a part of the app crashes (e.g. on unexpected server data), show a friendly message there instead of a blank window. */
export class ErrorBoundary extends Component<{ children: ReactNode; onClose?: () => void }, { error: Error | null }> {
  state: { error: Error | null } = { error: null };

  static getDerivedStateFromError(error: Error) {
    return { error };
  }

  componentDidCatch(error: Error) {
    console.error(error);
  }

  render() {
    if (!this.state.error) return this.props.children;
    return (
      <div className="logs-error" role="alert">
        <p><strong>Something went wrong showing this.</strong> Your servers are fine; only this screen had a problem.</p>
        <p className="subtle small">{this.state.error.message}</p>
        <div className="install-row">
          <button className="btn play small" onClick={() => this.setState({ error: null })}>Try again</button>
          {this.props.onClose && <button className="btn ghost small" onClick={this.props.onClose}>Close</button>}
          <button className="btn ghost small" onClick={() => location.reload()}>Reload the app</button>
        </div>
      </div>
    );
  }
}
