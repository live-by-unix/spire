import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  LayoutDashboard,
  ListChecks,
  ScrollText,
  Activity,
  BarChart3,
  Settings as SettingsIcon,
  Info,
  Shield,
  ShieldOff,
} from "lucide-react";
import { apiGet, apiPost, ensureService } from "./api";
import logoUrl from "./assets/logo.png";
import type { Status } from "./types";
import { cn } from "./components/ui";
import Dashboard from "./pages/Dashboard";
import Lists from "./pages/Lists";
import Rules from "./pages/Rules";
import ActivityPage from "./pages/Activity";
import Stats from "./pages/Stats";
import Settings from "./pages/Settings";
import About from "./pages/About";

export type Page = "dashboard" | "lists" | "rules" | "activity" | "stats" | "settings" | "about";

const NAV: { id: Page; label: string; icon: React.ReactNode }[] = [
  { id: "dashboard", label: "Dashboard", icon: <LayoutDashboard size={18} /> },
  { id: "lists", label: "Protection Lists", icon: <ListChecks size={18} /> },
  { id: "rules", label: "Rules", icon: <ScrollText size={18} /> },
  { id: "activity", label: "Activity", icon: <Activity size={18} /> },
  { id: "stats", label: "Statistics", icon: <BarChart3 size={18} /> },
  { id: "settings", label: "Settings", icon: <SettingsIcon size={18} /> },
  { id: "about", label: "About", icon: <Info size={18} /> },
];

export default function App() {
  const [page, setPage] = useState<Page>("dashboard");
  const [status, setStatus] = useState<Status | null>(null);
  const [serviceError, setServiceError] = useState<string | null>(null);
  const [dark, setDark] = useState<boolean>(() => {
    const stored = localStorage.getItem("spire-theme");
    if (stored === "dark") return true;
    if (stored === "light") return false;
    return window.matchMedia("(prefers-color-scheme: dark)").matches;
  });

  const refresh = useCallback(async () => {
    try {
      const s = await apiGet<Status>("/v1/status");
      setStatus(s);
      setServiceError(null);
    } catch (e) {
      setServiceError(String(e));
    }
  }, []);

  useEffect(() => {
    document.documentElement.classList.toggle("dark", dark);
    localStorage.setItem("spire-theme", dark ? "dark" : "light");
  }, [dark]);

  useEffect(() => {
    ensureService().then((ok) => {
      if (!ok) setServiceError("Spire service is not running. Protection is inactive.");
    });
    refresh();
    const t = setInterval(refresh, 5000);
    const unlisten = listen<string>("navigate", (e) => {
      const p = e.payload as Page;
      if (NAV.some((n) => n.id === p)) setPage(p);
    });
    const unlisten2 = listen<boolean>("protection-changed", () => refresh());
    return () => {
      clearInterval(t);
      unlisten.then((f) => f());
      unlisten2.then((f) => f());
    };
  }, [refresh]);

  const toggleProtection = async () => {
    if (!status) return;
    await apiPost("/v1/protection", { enabled: !status.protection_enabled });
    refresh();
  };

  return (
    <div className="flex h-full bg-zinc-50 dark:bg-zinc-950 text-zinc-900 dark:text-zinc-100">
      {/* Sidebar */}
      <aside className="w-56 shrink-0 border-r border-zinc-200 dark:border-zinc-800 bg-white dark:bg-zinc-900 flex flex-col">
        <div className="flex items-center gap-2.5 px-5 h-16 border-b border-zinc-200 dark:border-zinc-800">
          <img src={logoUrl} alt="Spire" className="h-9 w-9 rounded-xl shadow-sm" />
          <div>
            <div className="font-bold text-lg leading-none">Spire</div>
            <div className="text-[10px] text-zinc-500 uppercase tracking-wider">Your internet. Your rules.</div>
          </div>
        </div>
        <nav className="flex-1 py-3 px-3 space-y-0.5">
          {NAV.map((n) => (
            <button
              key={n.id}
              onClick={() => setPage(n.id)}
              className={cn(
                "w-full flex items-center gap-3 rounded-lg px-3 py-2 text-sm font-medium transition-colors",
                page === n.id
                  ? "bg-spire-50 text-spire-700 dark:bg-spire-950/60 dark:text-spire-300"
                  : "text-zinc-600 dark:text-zinc-400 hover:bg-zinc-100 dark:hover:bg-zinc-800"
              )}
            >
              {n.icon}
              {n.label}
            </button>
          ))}
        </nav>
        <div className="p-3 border-t border-zinc-200 dark:border-zinc-800">
          <button
            onClick={() => setDark(!dark)}
            className="w-full text-left text-xs text-zinc-500 hover:text-zinc-800 dark:hover:text-zinc-200 px-2 py-1"
          >
            {dark ? "☀ Light mode" : "☾ Dark mode"}
          </button>
        </div>
      </aside>

      {/* Main */}
      <main className="flex-1 flex flex-col min-w-0">
        <header className="h-16 shrink-0 border-b border-zinc-200 dark:border-zinc-800 bg-white/80 dark:bg-zinc-900/80 backdrop-blur flex items-center justify-between px-6">
          <div className="flex items-center gap-3">
            {status?.protection_enabled ? (
              <span className="inline-flex items-center gap-1.5 rounded-full bg-emerald-100 dark:bg-emerald-900/40 text-emerald-700 dark:text-emerald-300 px-3 py-1 text-xs font-semibold">
                <Shield size={13} /> PROTECTED
              </span>
            ) : (
              <span className="inline-flex items-center gap-1.5 rounded-full bg-zinc-200 dark:bg-zinc-800 text-zinc-600 dark:text-zinc-400 px-3 py-1 text-xs font-semibold">
                <ShieldOff size={13} /> PROTECTION OFF
              </span>
            )}
            {serviceError && (
              <span className="text-xs text-amber-600 dark:text-amber-400">{serviceError}</span>
            )}
          </div>
          <button
            onClick={toggleProtection}
            className={cn(
              "rounded-lg px-4 py-1.5 text-sm font-semibold transition-colors",
              status?.protection_enabled
                ? "bg-zinc-200 dark:bg-zinc-800 hover:bg-zinc-300 dark:hover:bg-zinc-700"
                : "bg-spire-600 hover:bg-spire-700 text-white"
            )}
          >
            {status?.protection_enabled ? "Turn Protection Off" : "Turn Protection On"}
          </button>
        </header>
        <div className="flex-1 overflow-y-auto p-6">
          {page === "dashboard" && <Dashboard status={status} refresh={refresh} />}
          {page === "lists" && <Lists />}
          {page === "rules" && <Rules />}
          {page === "activity" && <ActivityPage />}
          {page === "stats" && <Stats />}
          {page === "settings" && <Settings status={status} refresh={refresh} />}
          {page === "about" && <About />}
        </div>
      </main>
    </div>
  );
}
