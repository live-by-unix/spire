import { useEffect, useState } from "react";
import { apiGet } from "../api";
import type { ActivityEvent, ListMeta, Status } from "../types";
import { Badge, Card, CardHeader, EmptyState, Spinner } from "../components/ui";
import { ShieldCheck, ListChecks, ScrollText, Server, ArrowRight } from "lucide-react";

export default function Dashboard({ status, refresh }: { status: Status | null; refresh: () => void }) {
  const [lists, setLists] = useState<ListMeta[]>([]);
  const [recent, setRecent] = useState<ActivityEvent[]>([]);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    (async () => {
      try {
        const [l, a] = await Promise.all([
          apiGet<ListMeta[]>("/v1/lists"),
          apiGet<ActivityEvent[]>("/v1/activity?limit=8"),
        ]);
        setLists(l);
        setRecent(a);
      } finally {
        setLoading(false);
      }
    })();
    refresh();
  }, [refresh]);

  if (loading && !status) {
    return <div className="flex justify-center py-20"><Spinner className="h-8 w-8" /></div>;
  }

  const activeLists = lists.filter((l) => l.enabled);
  const totalRules = lists.reduce((n, l) => n + l.rule_count, 0);

  return (
    <div className="space-y-5 max-w-5xl">
      {/* Status hero */}
      <Card className="overflow-hidden">
        <div className="flex items-center gap-6 p-6">
          <div
            className={
              "flex h-20 w-20 items-center justify-center rounded-2xl " +
              (status?.protection_enabled
                ? "bg-emerald-100 dark:bg-emerald-900/40 text-emerald-600 dark:text-emerald-400"
                : "bg-zinc-100 dark:bg-zinc-800 text-zinc-400")
            }
          >
            <ShieldCheck size={44} />
          </div>
          <div className="flex-1">
            <h1 className="text-2xl font-bold">
              {status?.protection_enabled ? "You are protected" : "Protection is off"}
            </h1>
            <p className="text-sm text-zinc-500 mt-1">
              {status?.protection_enabled
                ? `Filtering DNS through ${status.dns_listen ?? "local resolver"} with ${totalRules} active rules.`
                : "Turn protection on to filter DNS and block unwanted domains."}
            </p>
          </div>
          <div className="text-right text-xs text-zinc-500 space-y-1">
            <div className="flex items-center gap-1.5 justify-end"><Server size={12} /> {status?.dns_running ? "Service healthy" : "Service stopped"}</div>
            <div>v{status?.version ?? "—"}</div>
          </div>
        </div>
      </Card>

      {/* Stat cards */}
      <div className="grid grid-cols-1 sm:grid-cols-3 gap-4">
        <Card className="p-5">
          <div className="flex items-center gap-3">
            <div className="rounded-lg bg-red-100 dark:bg-red-900/40 p-2 text-red-600 dark:text-red-400"><ArrowRight size={18} className="rotate-180" /></div>
            <div>
              <div className="text-2xl font-bold">{lists.length}</div>
              <div className="text-xs text-zinc-500">Protection lists</div>
            </div>
          </div>
        </Card>
        <Card className="p-5">
          <div className="flex items-center gap-3">
            <div className="rounded-lg bg-spire-100 dark:bg-spire-900/40 p-2 text-spire-600 dark:text-spire-400"><ListChecks size={18} /></div>
            <div>
              <div className="text-2xl font-bold">{activeLists.length}</div>
              <div className="text-xs text-zinc-500">Active lists</div>
            </div>
          </div>
        </Card>
        <Card className="p-5">
          <div className="flex items-center gap-3">
            <div className="rounded-lg bg-emerald-100 dark:bg-emerald-900/40 p-2 text-emerald-600 dark:text-emerald-400"><ScrollText size={18} /></div>
            <div>
              <div className="text-2xl font-bold">{totalRules}</div>
              <div className="text-xs text-zinc-500">Total rules</div>
            </div>
          </div>
        </Card>
      </div>

      {/* Recent activity */}
      <Card>
        <CardHeader title="Recent activity" subtitle="Latest DNS queries handled by Spire" />
        <div className="px-5 pb-4">
          {recent.length === 0 ? (
            <EmptyState title="No activity yet" hint="DNS queries will appear here once protection is enabled and traffic flows." />
          ) : (
            <table className="w-full text-sm">
              <thead>
                <tr className="text-left text-xs text-zinc-500 border-b border-zinc-200 dark:border-zinc-800">
                  <th className="py-2 font-medium">Domain</th>
                  <th className="py-2 font-medium">Result</th>
                  <th className="py-2 font-medium">Type</th>
                  <th className="py-2 font-medium">List</th>
                  <th className="py-2 font-medium text-right">Time</th>
                </tr>
              </thead>
              <tbody>
                {recent.map((e) => (
                  <tr key={e.id} className="border-b border-zinc-100 dark:border-zinc-800/60 last:border-0">
                    <td className="py-2 font-mono text-xs">{e.domain}</td>
                    <td className="py-2">
                      <Badge tone={e.action === "block" ? "red" : "green"}>{e.action === "block" ? "Blocked" : "Allowed"}</Badge>
                    </td>
                    <td className="py-2 text-xs text-zinc-500">{e.query_type}</td>
                    <td className="py-2 text-xs text-zinc-500">{e.list_name ?? "—"}</td>
                    <td className="py-2 text-xs text-zinc-500 text-right">{new Date(e.timestamp).toLocaleTimeString()}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </div>
      </Card>
    </div>
  );
}
