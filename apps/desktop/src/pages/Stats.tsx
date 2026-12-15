import { useEffect, useState } from "react";
import { apiGet } from "../api";
import type { Stats } from "../types";
import { Card, CardHeader, EmptyState, Spinner } from "../components/ui";
import { BarChart3 } from "lucide-react";

export default function Stats() {
  const [stats, setStats] = useState<Stats | null>(null);
  const [hours, setHours] = useState(24);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    setLoading(true);
    apiGet<Stats>(`/v1/stats?hours=${hours}`).then((s) => {
      setStats(s);
      setLoading(false);
    });
  }, [hours]);

  const maxBlocked = Math.max(1, ...(stats?.top_blocked.map(([, c]) => c) ?? [1]));
  const maxTimeline = Math.max(1, ...(stats?.timeline.map((t) => t.blocked + t.allowed) ?? [1]));

  return (
    <div className="space-y-4 max-w-6xl">
      <div className="flex items-center justify-between">
        <div>
          <h1 className="text-xl font-bold">Statistics</h1>
          <p className="text-sm text-zinc-500">DNS activity aggregates from local history.</p>
        </div>
        <select value={hours} onChange={(e) => setHours(Number(e.target.value))} className="h-9 rounded-lg border border-zinc-300 dark:border-zinc-700 bg-white dark:bg-zinc-900 px-3 text-sm">
          <option value={24}>Last 24 hours</option>
          <option value={72}>Last 3 days</option>
          <option value={168}>Last 7 days</option>
          <option value={720}>Last 30 days</option>
        </select>
      </div>

      {loading ? (
        <div className="flex justify-center py-20"><Spinner className="h-8 w-8" /></div>
      ) : !stats || (stats.total_blocked === 0 && stats.total_allowed === 0) ? (
        <Card><EmptyState icon={<BarChart3 size={40} />} title="No statistics yet" hint="Enable protection and browse — block/allow counts will appear here." /></Card>
      ) : (
        <>
          <div className="grid grid-cols-2 gap-4">
            <Card className="p-5">
              <div className="text-3xl font-bold text-red-600 dark:text-red-400">{stats.total_blocked}</div>
              <div className="text-xs text-zinc-500 mt-1">Blocked requests</div>
            </Card>
            <Card className="p-5">
              <div className="text-3xl font-bold text-emerald-600 dark:text-emerald-400">{stats.total_allowed}</div>
              <div className="text-xs text-zinc-500 mt-1">Allowed requests</div>
            </Card>
          </div>

          <div className="grid grid-cols-1 lg:grid-cols-2 gap-4">
            <Card>
              <CardHeader title="Activity over time" subtitle="Blocked vs allowed per hour" />
              <div className="px-5 pb-4">
                <div className="flex items-end gap-0.5 h-32">
                  {stats.timeline.map((t) => (
                    <div key={t.bucket} className="flex-1 flex flex-col justify-end gap-px" title={`${new Date(t.bucket).toLocaleString()}: ${t.blocked} blocked, ${t.allowed} allowed`}>
                      <div className="bg-emerald-400/70 rounded-t-sm" style={{ height: `${(t.allowed / maxTimeline) * 100}%`, minHeight: t.allowed ? 2 : 0 }} />
                      <div className="bg-red-400/80 rounded-b-sm" style={{ height: `${(t.blocked / maxTimeline) * 100}%`, minHeight: t.blocked ? 2 : 0 }} />
                    </div>
                  ))}
                </div>
                <div className="flex gap-4 mt-2 text-xs text-zinc-500">
                  <span className="flex items-center gap-1"><span className="h-2 w-2 rounded-sm bg-red-400" /> blocked</span>
                  <span className="flex items-center gap-1"><span className="h-2 w-2 rounded-sm bg-emerald-400" /> allowed</span>
                </div>
              </div>
            </Card>

            <Card>
              <CardHeader title="Most blocked domains" />
              <div className="px-5 pb-4 space-y-2">
                {stats.top_blocked.length === 0 && <p className="text-sm text-zinc-500">Nothing blocked in this window.</p>}
                {stats.top_blocked.map(([d, c]) => (
                  <div key={d} className="flex items-center gap-3 text-sm">
                    <span className="font-mono text-xs w-48 truncate">{d}</span>
                    <div className="flex-1 h-2 rounded-full bg-zinc-100 dark:bg-zinc-800 overflow-hidden">
                      <div className="h-full bg-red-400" style={{ width: `${(c / maxBlocked) * 100}%` }} />
                    </div>
                    <span className="text-xs text-zinc-500 w-10 text-right">{c}</span>
                  </div>
                ))}
              </div>
            </Card>
          </div>

          {stats.per_list.length > 0 && (
            <Card>
              <CardHeader title="Blocks by list" />
              <div className="px-5 pb-4">
                <table className="w-full text-sm">
                  <tbody>
                    {stats.per_list.map((l) => (
                      <tr key={l.list_id} className="border-b border-zinc-100 dark:border-zinc-800/60 last:border-0">
                        <td className="py-2">{l.list_name}</td>
                        <td className="py-2 text-right font-mono text-xs">{l.blocked}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </Card>
          )}
        </>
      )}
    </div>
  );
}
