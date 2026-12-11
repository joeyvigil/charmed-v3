import "@fontsource-variable/figtree";
import "@fontsource/gabarito/800.css";
import "./styles.css";
import { Component, type ReactNode, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { createBrowserRouter, RouterProvider } from "react-router";
import { App } from "./App";
import { LiveProvider } from "./live";
import { SessionProvider } from "./session";

/** If a page crashes, says so instead of going blank. */
class Crash extends Component<{ children: ReactNode }, { crashed: boolean }> {
  state = { crashed: false };
  static getDerivedStateFromError = () => ({ crashed: true });
  render() {
    if (!this.state.crashed) return this.props.children;
    return (
      <main className="notice">
        <h1>Something broke on this page</h1>
        <p>It's our fault, not yours.</p>
        <a className="primary" href="/">Start over</a>
      </main>
    );
  }
}

// The routes are in App. This kind of router can also stop you from leaving a page with unsaved changes.
const router = createBrowserRouter([
  {
    path: "*",
    element: (
      <Crash>
        <SessionProvider>
          <LiveProvider>
            <App />
          </LiveProvider>
        </SessionProvider>
      </Crash>
    ),
  },
]);

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <RouterProvider router={router} />
  </StrictMode>,
);
