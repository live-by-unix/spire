import { useEffect, useState } from "react";
import { apiGet, apiPost, apiPut } from "../api";
import type { DnsProvider, Settings as SettingsT, Status } from "../types";
import { Button, Card, CardHeader, ErrorBanner, Input, Select, Spinner, Toggle } from "../components/ui";
import { Save, Plus, Trash2, Copy } from "lucide-react";

export default function Settings({ status, refresh }: { status: Status | null; refresh: () => void }) {
  const [s, setS] = useState<SettingsT | null>(null);
  const [providers, setProviders] = useState<DnsProvider[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState(false);
  const [pairCode, setPairCode] = useState<string | null>(null);
  const [customForm, setCustomForm] = useState({ name: "", endpoint: "", protocol: "doh" as "plain" | "doh" | "dot" });

  useEffect(() => {
    (async () => {
      try {
        const [settings, provs] = await Promise.all([
          apiGet<SettingsT>("/v1/settings"),
          apiGet<DnsProvider[]>("/v1/providers"),
        ]);
        setS(settings);
        setProviders(provs);
      } catch (e) {
        setError(String(e));
      } finally {
        setLoading(false);
      }
    })();
  }, []);

  const save = async () => {
    if (!s) return;
    try {
      const updated = await apiPut<SettingsT>("/v1/settings", s);
      setS(updated);
      setSaved(true);
      setTimeout(() => setSaved(false), 2000);
      refresh();
    } catch (e) {
      setError(String(e));
    }
  };

  const genPairCode = async () => {
    try {
      // Pairing codes are created via the storage layer; expose through a
      // dedicated endpoint is pending — use rules-free approach: POST to
      // a helper. For now call the pair endpoint shape via api.
      const res = await apiPost<{ code: string }>("/v1/pair/code", {});
      setPairCode(res.code);
    } catch {
      setError("Pairing endpoint unavailable — update the service.");
    }
  };

  if (loading) return <div className="flex justify-center py-20"><Spinner className="h-8 w-8" /></div>;
  if (!s) return <ErrorBanner message={error ?? "Failed to load settings"} />;

  const set = <K extends keyof SettingsT>(k: K, v: SettingsT[K]) => setS({ ...s, [k]: v });

  const moveProvider = (id: string, dir: -1 | 1) => {
    const ids = [...s.upstream_provider_ids];
    const i = ids.indexOf(id);
    const j = i + dir;
    if (i < 0 || j < 0 || j >= ids.length) return;
    [ids[i], ids[j]] = [ids[j], ids[i]];
    set("upstream_provider_ids", ids);
  };

  const addCustom = () => {
    if (!customForm.name || !customForm.endpoint) return;
    const id = `custom-${Date.now()}`;
    setS({
      ...s,
      custom_providers: [
        ...s.custom_providers,
        { id, name: customForm.name, endpoint: customForm.endpoint, protocol: customForm.protocol, ipv6: true, dnssec: false },
      ],
      upstream_provider_ids: [...s.upstream_provider_ids, id],
    });
    setCustomForm({ name: "", endpoint: "", protocol: "doh" });
  };

  return (
    <div className="space-y-4 max-w-4xl">
      <div className="flex items-center justify-between">
        <div>
          <h1 className="text-xl font-bold">Settings</h1>
          <p className="text-sm text-zinc-500">Configure DNS, filtering, privacy, and integrations.</p>
        </div>
        <Button onClick={save}><Save size={15} /> {saved ? "Saved!" : "Save changes"}</Button>
      </div>

      {error && <ErrorBanner message={error} onDismiss={() => setError(null)} />}

      <Card>
        <CardHeader title="DNS upstream" subtitle="Resolvers Spire forwards allowed queries to, in priority order." />
        <div className="px-5 pb-4 space-y-2">
          {s.upstream_provider_ids.map((id, i) => {
            const p = [...providers, ...s.custom_providers].find((x) => x.id === id);
            if (!p) return null;
            return (
              <div key={id} className="flex items-center gap-3 rounded-lg border border-zinc-200 dark:border-zinc-800 px-3 py-2">
                <span className="text-xs text-zinc-400 w-6">{i + 1}.</span>
                <div className="flex-1">
                  <div className="text-sm font-medium">{p.name}</div>
                  <div className="text-xs text-zinc-500 font-mono">{p.endpoint} · {p.protocol.toUpperCase()}</div>
                </div>
                <Button size="sm" variant="ghost" onClick={() => moveProvider(id, -1)} disabled={i === 0}>↑</Button>
                <Button size="sm" variant="ghost" onClick={() => moveProvider(id, 1)} disabled={i === s.upstream_provider_ids.length - 1}>↓</Button>
                <Button size="sm" variant="ghost" className="text-red-500" onClick={() => set("upstream_provider_ids", s.upstream_provider_ids.filter((x) => x !== id))}>
                  <Trash2 size={14} />
                </Button>
              </div>
            );
          })}
          <div className="rounded-lg border border-dashed border-zinc-300 dark:border-zinc-700 p-3">
            <div className="text-xs font-medium text-zinc-500 mb-2">Add custom resolver</div>
            <div className="grid grid-cols-4 gap-2">
              <Input placeholder="Name" value={customForm.name} onChange={(e) => setCustomForm({ ...customForm, name: e.target.value })} />
              <Input placeholder="Endpoint (IP, host, or URL)" value={customForm.endpoint} onChange={(e) => setCustomForm({ ...customForm, endpoint: e.target.value })} className="col-span-2" />
              <Select value={customForm.protocol} onChange={(e) => setCustomForm({ ...customForm, protocol: e.target.value as typeof customForm.protocol })}>
                <option value="plain">Plain DNS</option>
                <option value="doh">DNS-over-HTTPS</option>
                <option value="dot">DNS-over-TLS</option>
              </Select>
            </div>
            <Button size="sm" variant="outline" className="mt-2" onClick={addCustom} disabled={!customForm.name || !customForm.endpoint}>
              <Plus size={13} /> Add resolver
            </Button>
          </div>
        </div>
      </Card>

      <Card>
        <CardHeader title="Filtering" />
        <div className="px-5 pb-4 space-y-4">
          <div className="flex items-center justify-between">
            <div>
              <div className="text-sm font-medium">Block response strategy</div>
              <div className="text-xs text-zinc-500">How blocked domains answer DNS queries.</div>
            </div>
            <Select value={s.block_strategy} onChange={(e) => set("block_strategy", e.target.value as SettingsT["block_strategy"])} className="w-56">
              <option value="nxdomain">NXDOMAIN (domain doesn't exist)</option>
              <option value="nodata">NODATA (empty answer)</option>
              <option value="sinkhole_v4">Sinkhole (return 0.0.0.0 for A)</option>
              <option value="sinkhole">Sinkhole (A + AAAA)</option>
            </Select>
          </div>
          {s.block_strategy.startsWith("sinkhole") && (
            <div className="flex items-center gap-3">
              <span className="text-sm">IPv4 sinkhole address</span>
              <Input value={s.sinkhole_v4} onChange={(e) => set("sinkhole_v4", e.target.value)} className="w-40 font-mono" />
            </div>
          )}
          <div className="grid grid-cols-2 gap-4">
            <div>
              <label className="text-xs font-medium text-zinc-500">DNS listen port</label>
              <Input type="number" value={s.dns_port} onChange={(e) => set("dns_port", Number(e.target.value))} className="mt-1" />
            </div>
            <div>
              <label className="text-xs font-medium text-zinc-500">Cache TTL cap (seconds)</label>
              <Input type="number" value={s.cache_ttl_secs} onChange={(e) => set("cache_ttl_secs", Number(e.target.value))} className="mt-1" />
            </div>
            <div>
              <label className="text-xs font-medium text-zinc-500">Upstream timeout (ms)</label>
              <Input type="number" value={s.upstream_timeout_ms} onChange={(e) => set("upstream_timeout_ms", Number(e.target.value))} className="mt-1" />
            </div>
            <div>
              <label className="text-xs font-medium text-zinc-500">List auto-update (hours, 0=off)</label>
              <Input type="number" value={s.list_update_interval_hours} onChange={(e) => set("list_update_interval_hours", Number(e.target.value))} className="mt-1" />
            </div>
          </div>
        </div>
      </Card>

      <Card>
        <CardHeader title="Privacy & activity" subtitle="Spire is local-first: no accounts, no telemetry." />
        <div className="px-5 pb-4 space-y-4">
          <div className="flex items-center justify-between">
            <div>
              <div className="text-sm font-medium">Activity logging</div>
              <div className="text-xs text-zinc-500">Record DNS queries locally for the Activity page.</div>
            </div>
            <Toggle checked={s.activity_logging} onChange={(v) => set("activity_logging", v)} />
          </div>
          <div className="flex items-center justify-between">
            <div>
              <div className="text-sm font-medium">Retention</div>
              <div className="text-xs text-zinc-500">How long activity records are kept.</div>
            </div>
            <Select value={s.activity_retention} onChange={(e) => set("activity_retention", e.target.value as SettingsT["activity_retention"])} className="w-44">
              <option value="disabled">Disabled</option>
              <option value="hours24">24 hours</option>
              <option value="days7">7 days</option>
              <option value="days30">30 days</option>
              <option value="days90">90 days</option>
            </Select>
          </div>
          <div className="flex items-center justify-between">
            <div>
              <div className="text-sm font-medium">Desktop notifications on block</div>
              <div className="text-xs text-zinc-500">Show a notification when a domain is blocked.</div>
            </div>
            <Toggle checked={s.notify_on_block} onChange={(v) => set("notify_on_block", v)} />
          </div>
        </div>
      </Card>

      <Card>
        <CardHeader title="Browser integration" subtitle="Spire Protected You — branded block pages in supported browsers." />
        <div className="px-5 pb-4 space-y-4">
          <div className="flex items-center justify-between">
            <div>
              <div className="text-sm font-medium">Enable browser integration</div>
              <div className="text-xs text-zinc-500">Allow companion extensions to query block details.</div>
            </div>
            <Toggle checked={s.browser_integration_enabled} onChange={(v) => set("browser_integration_enabled", v)} />
          </div>
          <div className="rounded-lg bg-zinc-50 dark:bg-zinc-800/60 p-3 text-xs text-zinc-600 dark:text-zinc-400 space-y-2">
            <p><b>How it works:</b> DNS blocking works independently of any browser. The optional Spire browser extension detects blocked navigations and shows a branded "Spire Protected You" page with rule details and a deliberate unsafe-continue option.</p>
            <p>To pair an extension: generate a code below, then enter it in the extension's options page.</p>
            <div className="flex items-center gap-2 pt-1">
              <Button size="sm" variant="outline" onClick={genPairCode}><Copy size={13} /> Generate pairing code</Button>
              {pairCode && <code className="font-mono text-sm bg-white dark:bg-zinc-900 border border-zinc-200 dark:border-zinc-700 rounded px-2 py-1">{pairCode}</code>}
            </div>
          </div>
        </div>
      </Card>

      <Card>
        <CardHeader title="Appearance & system" />
        <div className="px-5 pb-4 space-y-4">
          <div className="flex items-center justify-between">
            <div>
              <div className="text-sm font-medium">Launch at login</div>
              <div className="text-xs text-zinc-500">Start the Spire service when you log in.</div>
            </div>
            <Toggle checked={s.launch_at_login} onChange={(v) => set("launch_at_login", v)} />
          </div>
          <div className="text-xs text-zinc-500">
            Theme is controlled from the sidebar. Service status: <b>{status?.dns_running ? "running" : "stopped"}</b>
            {status?.dns_listen && <> · DNS on {status.dns_listen}</>}.
          </div>
        </div>
      </Card>
    </div>
  );
}
