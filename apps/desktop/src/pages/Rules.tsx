import { useEffect, useMemo, useState } from "react";
import { apiDelete, apiGet, apiPost } from "../api";
import type { ListMeta, Rule } from "../types";
import { Badge, Button, Card, ConfirmDialog, EmptyState, ErrorBanner, Input, Modal, Spinner, Toggle } from "../components/ui";
import { Plus, ScrollText, Search, Trash2 } from "lucide-react";

function ruleText(r: Rule): string {
  const v = "value" in r.kind ? r.kind.value : "";
  if (r.kind.type === "wildcard") return `*.${v.replace(/^\*\./, "")}`;
  if (r.kind.type === "tld") return `.${v.replace(/^\./, "")}`;
  return v;
}

function sourceLabel(r: Rule): string {
  switch (r.source.kind) {
    case "builtin": return `built-in: ${r.source.list_name}`;
    case "list": return r.source.list_name;
    case "import": return `import: ${r.source.origin}`;
    default: return "manual";
  }
}

export default function Rules() {
  const [rules, setRules] = useState<Rule[]>([]);
  const [lists, setLists] = useState<ListMeta[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [search, setSearch] = useState("");
  const [filterAction, setFilterAction] = useState<"all" | "block" | "allow">("all");
  const [filterList, setFilterList] = useState<string>("all");
  const [addOpen, setAddOpen] = useState(false);
  const [pendingDelete, setPendingDelete] = useState<Rule | null>(null);
  const [deleting, setDeleting] = useState(false);

  const load = async () => {
    try {
      const [r, l] = await Promise.all([apiGet<Rule[]>("/v1/rules"), apiGet<ListMeta[]>("/v1/lists")]);
      setRules(r);
      setLists(l);
      setError(null);
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    load();
  }, []);

  const filtered = useMemo(() => {
    const q = search.toLowerCase();
    return rules.filter((r) => {
      if (filterAction !== "all" && r.action !== filterAction) return false;
      if (filterList !== "all") {
        const lid = r.list_id ?? "manual";
        if (lid !== filterList) return false;
      }
      if (q && !ruleText(r).toLowerCase().includes(q)) return false;
      return true;
    });
  }, [rules, search, filterAction, filterList]);

  const toggle = async (r: Rule) => {
    await apiPost(`/v1/rules/${r.id}/${r.enabled ? "disable" : "enable"}`);
    load();
  };

  const remove = async (r: Rule) => {
    setDeleting(true);
    try {
      await apiDelete(`/v1/rules/${r.id}`);
      setPendingDelete(null);
      await load();
    } catch (e) {
      setError(String(e));
    } finally {
      setDeleting(false);
    }
  };

  if (loading) return <div className="flex justify-center py-20"><Spinner className="h-8 w-8" /></div>;

  return (
    <div className="space-y-4 max-w-6xl">
      <div className="flex items-center justify-between">
        <div>
          <h1 className="text-xl font-bold">Rules</h1>
          <p className="text-sm text-zinc-500">{rules.length} rules across all lists.</p>
        </div>
        <Button onClick={() => setAddOpen(true)}><Plus size={15} /> Add Rule</Button>
      </div>

      {error && <ErrorBanner message={error} onDismiss={() => setError(null)} />}

      <Card className="p-3 flex flex-wrap items-center gap-3">
        <div className="relative flex-1 min-w-[200px]">
          <Search size={15} className="absolute left-3 top-1/2 -translate-y-1/2 text-zinc-400" />
          <Input value={search} onChange={(e) => setSearch(e.target.value)} placeholder="Search domains…" className="pl-9" />
        </div>
        <select value={filterAction} onChange={(e) => setFilterAction(e.target.value as typeof filterAction)} className="h-9 rounded-lg border border-zinc-300 dark:border-zinc-700 bg-white dark:bg-zinc-900 px-3 text-sm">
          <option value="all">All actions</option>
          <option value="block">Block</option>
          <option value="allow">Allow</option>
        </select>
        <select value={filterList} onChange={(e) => setFilterList(e.target.value)} className="h-9 rounded-lg border border-zinc-300 dark:border-zinc-700 bg-white dark:bg-zinc-900 px-3 text-sm">
          <option value="all">All sources</option>
          <option value="manual">Manual</option>
          {lists.map((l) => <option key={l.id} value={l.id}>{l.name}</option>)}
        </select>
      </Card>

      <Card>
        {filtered.length === 0 ? (
          <EmptyState icon={<ScrollText size={40} />} title="No rules match" hint="Adjust filters or add a rule." />
        ) : (
          <div className="overflow-x-auto">
            <table className="w-full text-sm">
              <thead>
                <tr className="text-left text-xs text-zinc-500 border-b border-zinc-200 dark:border-zinc-800">
                  <th className="px-4 py-2 font-medium">Rule</th>
                  <th className="px-4 py-2 font-medium">Type</th>
                  <th className="px-4 py-2 font-medium">Action</th>
                  <th className="px-4 py-2 font-medium">Source</th>
                  <th className="px-4 py-2 font-medium">Enabled</th>
                  <th className="px-4 py-2 font-medium"></th>
                </tr>
              </thead>
              <tbody>
                {filtered.slice(0, 1000).map((r) => (
                  <tr key={r.id} className="border-b border-zinc-100 dark:border-zinc-800/60 last:border-0 hover:bg-zinc-50 dark:hover:bg-zinc-800/40">
                    <td className="px-4 py-2 font-mono text-xs">{ruleText(r)}</td>
                    <td className="px-4 py-2 text-xs text-zinc-500">{r.kind.type}</td>
                    <td className="px-4 py-2"><Badge tone={r.action === "block" ? "red" : "green"}>{r.action}</Badge></td>
                    <td className="px-4 py-2 text-xs text-zinc-500">{sourceLabel(r)}</td>
                    <td className="px-4 py-2"><Toggle checked={r.enabled} onChange={() => toggle(r)} /></td>
                    <td className="px-4 py-2 text-right">
                      <button onClick={() => setPendingDelete(r)} className="text-zinc-400 hover:text-red-500"><Trash2 size={15} /></button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
            {filtered.length > 1000 && <p className="p-3 text-xs text-zinc-500">Showing first 1000 of {filtered.length} — refine your search.</p>}
          </div>
        )}
      </Card>

      <AddRuleModal open={addOpen} onClose={() => setAddOpen(false)} onDone={() => { setAddOpen(false); load(); }} />

      <ConfirmDialog
        open={!!pendingDelete}
        onClose={() => setPendingDelete(null)}
        onConfirm={() => pendingDelete && remove(pendingDelete)}
        title={`Delete rule ${pendingDelete ? ruleText(pendingDelete) : ""}?`}
        confirmLabel="Delete rule"
        busy={deleting}
      >
        This permanently removes the rule from {pendingDelete ? sourceLabel(pendingDelete) : "its source"}.
        This cannot be undone.
      </ConfirmDialog>
    </div>
  );
}

function AddRuleModal({ open, onClose, onDone }: { open: boolean; onClose: () => void; onDone: () => void }) {
  const [value, setValue] = useState("");
  const [action, setAction] = useState<"block" | "allow">("block");
  const [kind, setKind] = useState<"auto" | "domain" | "host" | "wildcard" | "tld">("auto");
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);

  const submit = async () => {
    setBusy(true);
    setErr(null);
    try {
      const k = kind === "auto"
        ? value.startsWith("*.") ? "wildcard" : value.startsWith(".") ? "tld" : "domain"
        : kind;
      await apiPost("/v1/rules", { type: k, value, action });
      onDone();
    } catch (e) {
      setErr(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Modal open={open} onClose={onClose} title="Add Rule">
      <div className="space-y-3">
        <div>
          <label className="text-xs font-medium text-zinc-500">Domain / pattern</label>
          <Input value={value} onChange={(e) => setValue(e.target.value)} placeholder="example.com, *.example.com, or .xyz" className="mt-1 font-mono" />
        </div>
        <div className="grid grid-cols-2 gap-3">
          <div>
            <label className="text-xs font-medium text-zinc-500">Type</label>
            <select value={kind} onChange={(e) => setKind(e.target.value as typeof kind)} className="mt-1 h-9 w-full rounded-lg border border-zinc-300 dark:border-zinc-700 bg-white dark:bg-zinc-900 px-3 text-sm">
              <option value="auto">Auto-detect</option>
              <option value="domain">Domain (+ subdomains)</option>
              <option value="host">Host only</option>
              <option value="wildcard">Wildcard</option>
              <option value="tld">TLD / suffix</option>
            </select>
          </div>
          <div>
            <label className="text-xs font-medium text-zinc-500">Action</label>
            <select value={action} onChange={(e) => setAction(e.target.value as typeof action)} className="mt-1 h-9 w-full rounded-lg border border-zinc-300 dark:border-zinc-700 bg-white dark:bg-zinc-900 px-3 text-sm">
              <option value="block">Block</option>
              <option value="allow">Allow (exception)</option>
            </select>
          </div>
        </div>
        {err && <ErrorBanner message={err} />}
        <div className="flex justify-end gap-2">
          <Button variant="outline" onClick={onClose}>Cancel</Button>
          <Button onClick={submit} disabled={busy || !value.trim()}>{busy ? "Adding…" : "Add"}</Button>
        </div>
      </div>
    </Modal>
  );
}
