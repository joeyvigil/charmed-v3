import { Link, Navigate, NavLink, Outlet, Route, Routes, ScrollRestoration, useLocation, useNavigate } from "react-router";
import { post } from "./api";
import { DEMO, REAL_SITE } from "./demo";
import { useLive } from "./live";
import { Messages } from "./pages/Messages";
import { Account, Goodbye } from "./pages/Account";
import { Admin } from "./pages/Admin";
import { Privacy, Safety, Terms } from "./pages/Legal";
import { Reset } from "./pages/Reset";
import { EditProfile } from "./pages/EditProfile";
import { MyProfile, PersonProfile } from "./pages/ProfilePage";
import { People } from "./pages/People";
import { Verify } from "./pages/Verify";
import { Welcome } from "./pages/Welcome";
import { useSession } from "./session";
import { LEGAL } from "./site";

export function App() {
  const { me } = useSession();
  return (
    <Routes>
      <Route element={<Layout />}>
        <Route path="verify" element={<Verify />} />
        <Route path="reset" element={<Reset />} />
        <Route path="goodbye" element={<Goodbye />} />
        <Route path="terms" element={<Terms />} />
        <Route path="privacy" element={<Privacy />} />
        <Route path="safety" element={<Safety />} />
        {me ? (
          <>
            <Route index element={<People />} />
            <Route path="me" element={<MyProfile />} />
            <Route path="me/edit" element={<EditProfile />} />
            <Route path="account" element={<Account />} />
            <Route path="messages" element={<Messages />} />
            <Route path="messages/:id" element={<Messages />} />
            {me.admin && <Route path="admin" element={<Admin />} />}
            <Route path="people/:id" element={<PersonProfile />} />
            <Route path="login" element={<Navigate to="/" replace />} />
            <Route path="*" element={<NotFound />} />
          </>
        ) : (
          <>
            <Route index element={<Welcome key="signup" mode="signup" />} />
            <Route path="login" element={<Welcome key="login" mode="login" />} />
            {/* Members' pages, and anything else: after logging in, you land on the page you wanted. */}
            <Route path="*" element={<Welcome key="login" mode="login" />} />
          </>
        )}
      </Route>
    </Routes>
  );
}

function Layout() {
  const { me } = useSession();
  const { pathname } = useLocation();
  return (
    <>
      <header className="top">
        <div className="wrap">
          <Link to="/" className="logo" aria-label="Charmed, home">
            <img src="/favicon.svg" alt="" width="30" height="30" />
            <span>Charmed</span>
            {DEMO && <b className="demo">Demo</b>}
          </Link>
          <nav aria-label="Main">
            {me ? (
              <>
                <NavLink to="/" end>People</NavLink>
                <NavLink to="/messages">Messages<Unread /></NavLink>
                <NavLink to="/me" end>Profile</NavLink>
              </>
            ) : DEMO ? (
              <a href={REAL_SITE} className="active">The real site</a>
            ) : pathname === "/" ? (
              <Link to="/login" className="active">Log in</Link>
            ) : (
              <Link to="/" className="active">Create account</Link>
            )}
          </nav>
        </div>
      </header>
      <Outlet />
      {/* Conversations fill the screen on phones, so they go without. */}
      {!pathname.startsWith("/messages") && (
        <footer className="foot">
          <div className="wrap">
            <Link to="/safety">Safety</Link>
            <Link to="/terms">Terms</Link>
            <Link to="/privacy">Privacy</Link>
            <a href={`mailto:${LEGAL.contact}`}>Contact</a>
          </div>
        </footer>
      )}
      {/* A new page starts at the top, and going back returns to where you were. */}
      <ScrollRestoration />
    </>
  );
}

function Unread() {
  const { unread } = useLive();
  return unread ? <span className="badge"><span className="sr">, </span>{unread}<span className="sr"> unread</span></span> : null;
}

export function LogOut({ className = "secondary" }: { className?: string }) {
  const { clear } = useSession();
  const navigate = useNavigate();
  return (
    <button
      type="button"
      className={className}
      onClick={async () => {
        try {
          await post("/auth/logout");
        } catch {
          return; // Still logged in, so don't pretend otherwise.
        }
        clear();
        navigate("/login");
      }}
    >
      Log out
    </button>
  );
}

function NotFound() {
  return (
    <main className="notice">
      <title>Not found | Charmed</title>
      <h1>There's nothing here</h1>
      <p>The page may have moved, or the link has a typo.</p>
      <Link className="primary" to="/">See people</Link>
    </main>
  );
}
