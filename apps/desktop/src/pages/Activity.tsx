import { useEffect, useState } from "react";
import { apiDelete, apiGet } from "../api";
import type { ActivityEvent, Bypass } from "../types";
import { Badge, Button, Card, ConfirmDialog, EmptyState, ErrorBanner, Input, Spinner } from "../components/ui";
import { Activity as ActivityIcon, ShieldOff, Trash2, Search } from "lucide-react";

export default function ActivityPage() {
  const [events, setEvents] = useState<ActivityEvent[]>([]);
  const [bypasses, setBypasses] = useState<Bypass[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [search, setSearch] = useState("");
  const [filter, setFilter] = useState<"all" | "block" | "allow">("all");
  const [confirmClear, setConfirmClear] = useState(false);
  const [clearing, setClearing] = useState(false);
  const [pendingRevoke, setPendingRevoke] = useState<Bypass | null>(null);
  const [revoking, setRevoking] = useState(false);

  const loadBypasses = async () => {
    try {
      setBypasses(await apiGet<Bypass[]>("/v1/bypasses"));
    } catch {
      // Bypasses endpoint unavailable — non-fatal.
    }
  };

  const load = async () => {
    try {
      const params = new URLSearchParams({ limit: "500" });
      if (filter !== "all") params.set("action", filter);
      if (search) params.set("search", search);
      setEvents(await apiGet<ActivityEvent[]>(`/v1/activity?${params}`));
      setError(null);
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
    void loadBypasses();
  };

  useEffect(() => {
    const t = setTimeout(load, 250);
    return () => clearTimeout(t);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [search, filter]);

  const clear = async () => {
    setClearing(true);
    try {
      await apiDelete("/v1/activity");
      setConfirmClear(false);
      await load();
    } catch (e) {
      setError(String(e));
    } finally {
      setClearing(false);
    }
  };

  const revoke = async (b: Bypass) => {
    setRevoking(true);
    try {
      await apiDelete(`/v1/bypasses/${b.id}`);
      setPendingRevoke(null);
      await loadBypasses();
    } catch (e) {
      setError(String(e));
    } finally {
      setRevoking(false);
    }
  };

  if (loading) return <div className="flex justify-center py-20"><Spinner className="h-8 w-8" /></div>;

  return (
    <div className="space-y-4 max-w-6xl">
      <div className="flex items-center justify-between">
        <div>
          <h1 className="text-xl font-bold">Activity</h1>
          <p className="text-sm text-zinc-500">DNS queries processed by Spire.</p>
        </div>
        <Button variant="outline" onClick={() => setConfirmClear(true)}><Trash2 size={14} /> Clear history</Button>
      </div>

      {error && <ErrorBanner message={error} onDismiss={() => setError(null)} />}

      {bypasses.length > 0 && (
        <Card className="p-4">
          <div className="flex items-center gap-2 mb-3">
            <ShieldOff size={16} className="text-amber-500" />
            <h2 className="font-semibold text-sm">Active bypasses</h2>
            <span className="text-xs text-zinc-500">— domains temporarily allowed past protection (from the browser block page or added manually)</span>
          </div>
          <div className="divide-y divide-zinc-100 dark:divide-zinc-800/60">
            {bypasses.map((b) => (
              <div key={b.id} className="flex items-center gap-3 py-2.5">
                <div className="flex-1 min-w-0">
                  <div className="font-mono text-sm">{b.domain}</div>
                  <div className="text-xs text-zinc-500">
                    created {new Date(b.created_at).toLocaleString()} ·{" "}
                    {b.expires_at
                      ? `expires ${new Date(b.expires_at).toLocaleString()}`
                      : "no expiry (persistent)"}
                    {b.created_by ? ` · via ${b.created_by}` : ""}
                  </div>
                </div>
                <Button size="sm" variant="outline" className="text-red-500 border-red-200 dark:border-red-900/50" onClick={() => setPendingRevoke(b)}>
                  Revoke
                </Button>
              </div>
            ))}
          </div>
        </Card>
      )}

      <Card className="p-3 flex flex-wrap items-center gap-3">
        <div className="relative flex-1 min-w-[200px]">
          <Search size={15} className="absolute left-3 top-1/2 -translate-y-1/2 text-zinc-400" />
          <Input value={search} onChange={(e) => setSearch(e.target.value)} placeholder="Search domains…" className="pl-9" />
        </div>
        <select value={filter} onChange={(e) => setFilter(e.target.value as typeof filter)} className="h-9 rounded-lg border border-zinc-300 dark:border-zinc-700 bg-white dark:bg-zinc-900 px-3 text-sm">
          <option value="all">All</option>
          <option value="block">Blocked</option>
          <option value="allow">Allowed</option>
        </select>
      </Card>

      <Card>
        {events.length === 0 ? (
          <EmptyState icon={<ActivityIcon size={40} />} title="No activity" hint="Queries appear here when protection is enabled. Activity logging can be disabled in Settings." />
        ) : (
          <div className="overflow-x-auto">
            <table className="w-full text-sm">
              <thead>
                <tr className="text-left text-xs text-zinc-500 border-b border-zinc-200 dark:border-zinc-800">
                  <th className="px-4 py-2 font-medium">Domain</th>
                  <th className="px-4 py-2 font-medium">Result</th>
                  <th className="px-4 py-2 font-medium">Type</th>
                  <th className="px-4 py-2 font-medium">Rule</th>
                  <th className="px-4 py-2 font-medium">List</th>
                  <th className="px-4 py-2 font-medium text-right">Timestamp</th>
                </tr>
              </thead>
              <tbody>
                {events.map((e) => (
                  <tr key={e.id} className="border-b border-zinc-100 dark:border-zinc-800/60 last:border-0">
                    <td className="px-4 py-2 font-mono text-xs">{e.domain}</td>
                    <td className="px-4 py-2"><Badge tone={e.action === "block" ? "red" : "green"}>{e.action === "block" ? "Blocked" : "Allowed"}</Badge></td>
                    <td className="px-4 py-2 text-xs text-zinc-500">{e.query_type}</td>
                    <td className="px-4 py-2 font-mono text-xs text-zinc-500">{e.rule_value ?? "—"}</td>
                    <td className="px-4 py-2 text-xs text-zinc-500">{e.list_name ?? "—"}</td>
                    <td className="px-4 py-2 text-xs text-zinc-500 text-right">{new Date(e.timestamp).toLocaleString()}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </Card>

      <ConfirmDialog
        open={confirmClear}
        onClose={() => setConfirmClear(false)}
        onConfirm={clear}
        title="Clear activity history?"
        confirmLabel="Clear history"
        busy={clearing}
      >
        This permanently deletes all recorded DNS activity. This cannot be undone.
      </ConfirmDialog>

      <ConfirmDialog
        open={!!pendingRevoke}
        onClose={() => setPendingRevoke(null)}
        onConfirm={() => pendingRevoke && revoke(pendingRevoke)}
        title={`Revoke bypass for ${pendingRevoke?.domain ?? ""}?`}
        confirmLabel="Revoke bypass"
        busy={revoking}
      >
        {pendingRevoke?.expires_at
          ? "This domain will be blocked again immediately if it matches a protection rule."
          : "This persistent bypass will be removed and the domain will be filtered normally again."}
      </ConfirmDialog>
    </div>
  );
}
