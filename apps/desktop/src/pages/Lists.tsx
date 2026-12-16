import { useEffect, useRef, useState } from "react";
import { apiDelete, apiGet, apiPost, apiPut } from "../api";
import type { ImportPreview, ListMeta, ProtectionList } from "../types";
import { Badge, Button, Card, ConfirmDialog, EmptyState, ErrorBanner, Input, Modal, Spinner, Textarea, Toggle } from "../components/ui";
import { ListChecks, Plus, Upload, Download, RefreshCw, Trash2, Pencil, GitMerge } from "lucide-react";

export default function Lists() {
  const [lists, setLists] = useState<ListMeta[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [detail, setDetail] = useState<ProtectionList | null>(null);
  const [createOpen, setCreateOpen] = useState(false);
  const [importOpen, setImportOpen] = useState(false);
  const [mergeOpen, setMergeOpen] = useState<ListMeta | null>(null);
  const [pendingDelete, setPendingDelete] = useState<ListMeta | null>(null);
  const [deleting, setDeleting] = useState(false);

  const load = async () => {
    try {
      setLists(await apiGet<ListMeta[]>("/v1/lists"));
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

  const openDetail = async (id: string) => {
    setDetail(await apiGet<ProtectionList>(`/v1/lists/${id}`));
  };

  const toggle = async (l: ListMeta) => {
    await apiPost(`/v1/lists/${l.id}/${l.enabled ? "disable" : "enable"}`);
    load();
  };

  const remove = async (l: ListMeta) => {
    setDeleting(true);
    try {
      await apiDelete(`/v1/lists/${l.id}`);
      setPendingDelete(null);
      await load();
    } catch (e) {
      setError(String(e));
    } finally {
      setDeleting(false);
    }
  };

  const updateRemote = async (l: ListMeta) => {
    try {
      await apiPost(`/v1/lists/${l.id}/update`);
      load();
    } catch (e) {
      setError(String(e));
    }
  };

  const exportList = async (l: ListMeta) => {
    // Fetch via API and trigger a download.
    const text = await apiGet<string>(`/v1/lists/${l.id}/export`).catch(() => null);
    // The export endpoint returns a file response; use direct fetch through Tauri http is complex.
    // Fallback: fetch through api_get returns parsed JSON — instead open the URL via shell.
    void text;
    const { open } = await import("@tauri-apps/plugin-shell");
    // Can't attach auth header via open; use a data URL instead.
    const res = await fetchExport(l.id);
    if (res) {
      const blob = new Blob([res], { type: "application/json" });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = `${l.name.replace(/[^a-z0-9-_]+/gi, "_")}.spirelist`;
      a.click();
      URL.revokeObjectURL(url);
    }
    void open;
  };

  if (loading) return <div className="flex justify-center py-20"><Spinner className="h-8 w-8" /></div>;

  return (
    <div className="space-y-4 max-w-6xl">
      <div className="flex items-center justify-between">
        <div>
          <h1 className="text-xl font-bold">Protection Lists</h1>
          <p className="text-sm text-zinc-500">Manage domain blocklists and protection sources.</p>
        </div>
        <div className="flex gap-2">
          <Button variant="outline" onClick={() => setImportOpen(true)}><Upload size={15} /> Import</Button>
          <Button onClick={() => setCreateOpen(true)}><Plus size={15} /> New List</Button>
        </div>
      </div>

      {error && <ErrorBanner message={error} onDismiss={() => setError(null)} />}

      {lists.length === 0 ? (
        <Card><EmptyState icon={<ListChecks size={40} />} title="No protection lists" hint="Create a list or import a .spirelist file to start blocking domains." /></Card>
      ) : (
        <div className="grid grid-cols-1 md:grid-cols-2 xl:grid-cols-3 gap-4">
          {lists.map((l) => (
            <Card key={l.id} className="p-4 flex flex-col">
              <div className="flex items-start justify-between gap-2">
                <div className="min-w-0">
                  <div className="flex items-center gap-2">
                    <h3 className="font-semibold truncate">{l.name}</h3>
                    {l.builtin && <Badge tone="blue">built-in</Badge>}
                    {l.essential && <Badge tone="amber">essential</Badge>}
                  </div>
                  <p className="text-xs text-zinc-500 mt-1 line-clamp-2">{l.description || "No description"}</p>
                </div>
                <Toggle checked={l.enabled} onChange={() => toggle(l)} />
              </div>
              <div className="mt-3 flex items-center gap-3 text-xs text-zinc-500">
                <span>{l.rule_count} rules</span>
                <span>·</span>
                <span>v{l.version}</span>
                <span>·</span>
                <span>updated {new Date(l.updated_at).toLocaleDateString()}</span>
              </div>
              <div className="mt-4 flex flex-wrap gap-1.5">
                <Button size="sm" variant="outline" onClick={() => openDetail(l.id)}>View</Button>
                {l.source_url && (
                  <Button size="sm" variant="outline" onClick={() => updateRemote(l)} title="Update from source">
                    <RefreshCw size={13} /> Update
                  </Button>
                )}
                <Button size="sm" variant="outline" onClick={() => exportList(l)} title="Export"><Download size={13} /></Button>
                <Button size="sm" variant="outline" onClick={() => setMergeOpen(l)} title="Merge import into this list"><GitMerge size={13} /></Button>
                {!l.essential && (
                  <Button size="sm" variant="ghost" className="text-red-500" onClick={() => setPendingDelete(l)}><Trash2 size={13} /></Button>
                )}
              </div>
            </Card>
          ))}
        </div>
      )}

      {/* Detail modal */}
      <Modal open={!!detail} onClose={() => setDetail(null)} title={detail?.meta.name ?? ""} wide>
        {detail && (
          <div>
            <div className="text-xs text-zinc-500 mb-3 space-x-3">
              <span>{detail.meta.rule_count} rules</span>
              <span>author: {detail.meta.author || "—"}</span>
              {detail.meta.license && <span>license: {detail.meta.license}</span>}
              {detail.meta.homepage && <a className="text-spire-600 underline" href={detail.meta.homepage} target="_blank" rel="noreferrer">homepage</a>}
            </div>
            <div className="max-h-96 overflow-y-auto rounded-lg border border-zinc-200 dark:border-zinc-800">
              <table className="w-full text-xs">
                <tbody>
                  {detail.rules.slice(0, 500).map((r) => (
                    <tr key={r.id} className="border-b border-zinc-100 dark:border-zinc-800/60 last:border-0">
                      <td className="px-3 py-1.5">
                        <Badge tone={r.action === "block" ? "red" : "green"}>{r.action}</Badge>
                      </td>
                      <td className="px-3 py-1.5 font-mono">{ruleValue(r)}</td>
                      <td className="px-3 py-1.5 text-zinc-500">{r.kind.type}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
              {detail.rules.length > 500 && <p className="p-2 text-xs text-zinc-500">…and {detail.rules.length - 500} more</p>}
            </div>
          </div>
        )}
      </Modal>

      <ConfirmDialog
        open={!!pendingDelete}
        onClose={() => setPendingDelete(null)}
        onConfirm={() => pendingDelete && remove(pendingDelete)}
        title={`Delete "${pendingDelete?.name ?? ""}"?`}
        confirmLabel="Delete list"
        busy={deleting}
      >
        This permanently deletes the list and all {pendingDelete?.rule_count ?? 0} of its rules.
        This cannot be undone.
      </ConfirmDialog>

      <CreateListModal open={createOpen} onClose={() => setCreateOpen(false)} onDone={() => { setCreateOpen(false); load(); }} />
      <ImportModal open={importOpen} onClose={() => setImportOpen(false)} onDone={() => { setImportOpen(false); load(); }} lists={lists} />
      {mergeOpen && <ImportModal open mergeTarget={mergeOpen} onClose={() => setMergeOpen(null)} onDone={() => { setMergeOpen(null); load(); }} lists={lists} />}
    </div>
  );
}

function ruleValue(r: ProtectionList["rules"][number]) {
  return "value" in r.kind ? r.kind.value : "";
}

// Fetch raw export text via the Tauri API by requesting the endpoint through
// a small helper command path: api_get returns JSON; for file downloads we
// instead re-serialize client-side.
async function fetchExport(id: string): Promise<string | null> {
  try {
    const list = await apiGet<ProtectionList>(`/v1/lists/${id}`);
    const file = {
      format: "spirelist",
      version: 1,
      name: list.meta.name,
      description: list.meta.description,
      author: list.meta.author,
      homepage: list.meta.homepage,
      license: list.meta.license,
      source_url: list.meta.source_url,
      rules: list.rules.map((r) => ({
        type: r.kind.type,
        value: ruleValue(r),
        action: r.action,
      })),
    };
    return JSON.stringify(file, null, 2);
  } catch {
    return null;
  }
}

function CreateListModal({ open, onClose, onDone }: { open: boolean; onClose: () => void; onDone: () => void }) {
  const [name, setName] = useState("");
  const [desc, setDesc] = useState("");
  const [rules, setRules] = useState("");
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);

  const submit = async () => {
    setBusy(true);
    setErr(null);
    try {
      const ruleInputs = rules
        .split("\n")
        .map((l) => l.trim())
        .filter(Boolean)
        .map((l) => {
          const [action, ...rest] = l.split(/\s+/);
          const value = rest.join(" ");
          const kind = value.startsWith("*.") ? "wildcard" : value.startsWith(".") || !value.includes(".") ? "tld" : "domain";
          return { type: kind, value: value.replace(/^\./, ""), action: action === "allow" ? "allow" : "block" };
        });
      await apiPost("/v1/lists", { name, description: desc, rules: ruleInputs });
      onDone();
    } catch (e) {
      setErr(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Modal open={open} onClose={onClose} title="New Protection List">
      <div className="space-y-3">
        <div>
          <label className="text-xs font-medium text-zinc-500">Name</label>
          <Input value={name} onChange={(e) => setName(e.target.value)} placeholder="My blocklist" className="mt-1" />
        </div>
        <div>
          <label className="text-xs font-medium text-zinc-500">Description</label>
          <Input value={desc} onChange={(e) => setDesc(e.target.value)} className="mt-1" />
        </div>
        <div>
          <label className="text-xs font-medium text-zinc-500">Rules (one per line: <code>block example.com</code> or <code>allow example.com</code>; prefixes *. for wildcard, . for TLD)</label>
          <Textarea rows={8} value={rules} onChange={(e) => setRules(e.target.value)} placeholder={"block ads.example.com\nblock *.tracker.example\nblock .xyz"} className="mt-1" />
        </div>
        {err && <ErrorBanner message={err} />}
        <div className="flex justify-end gap-2">
          <Button variant="outline" onClick={onClose}>Cancel</Button>
          <Button onClick={submit} disabled={busy || !name.trim()}>{busy ? "Creating…" : "Create"}</Button>
        </div>
      </div>
    </Modal>
  );
}

function ImportModal({ open, onClose, onDone, lists, mergeTarget }: { open: boolean; onClose: () => void; onDone: () => void; lists: ListMeta[]; mergeTarget?: ListMeta }) {
  const [content, setContent] = useState("");
  const [filename, setFilename] = useState("");
  const [mode, setMode] = useState<"new" | "merge" | "replace">(mergeTarget ? "merge" : "new");
  const [target, setTarget] = useState(mergeTarget?.id ?? "");
  const [preview, setPreview] = useState<ImportPreview | null>(null);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const fileRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    setMode(mergeTarget ? "merge" : "new");
    setTarget(mergeTarget?.id ?? "");
  }, [mergeTarget, open]);

  const pickFile = async (f: File) => {
    setFilename(f.name);
    const text = await f.text();
    setContent(text);
    setPreview(null);
  };

  const doPreview = async () => {
    setBusy(true);
    setErr(null);
    try {
      const p = await apiPost<ImportPreview>("/v1/import/preview", { content, filename });
      setPreview(p);
    } catch (e) {
      setErr(String(e));
    } finally {
      setBusy(false);
    }
  };

  const doImport = async () => {
    setBusy(true);
    setErr(null);
    try {
      await apiPost("/v1/import", {
        content,
        filename,
        mode,
        target_list_id: mode === "new" ? null : target,
      });
      onDone();
    } catch (e) {
      setErr(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Modal open={open} onClose={onClose} title={mergeTarget ? `Import into “${mergeTarget.name}”` : "Import List"} wide>
      <div className="space-y-4">
        <div className="flex items-center gap-3">
          <input ref={fileRef} type="file" accept=".spirelist,.txt,.hosts,.json" className="hidden" onChange={(e) => e.target.files?.[0] && pickFile(e.target.files[0])} />
          <Button variant="outline" onClick={() => fileRef.current?.click()}><Upload size={14} /> Choose file</Button>
          {filename && <span className="text-xs text-zinc-500">{filename}</span>}
        </div>
        <div>
          <label className="text-xs font-medium text-zinc-500">Or paste content (.spirelist JSON or hosts file)</label>
          <Textarea rows={8} value={content} onChange={(e) => { setContent(e.target.value); setPreview(null); }} className="mt-1" />
        </div>

        <div className="flex items-center gap-3">
          <label className="text-xs font-medium text-zinc-500">Mode</label>
          <select value={mode} onChange={(e) => setMode(e.target.value as typeof mode)} className="h-9 rounded-lg border border-zinc-300 dark:border-zinc-700 bg-white dark:bg-zinc-900 px-3 text-sm">
            <option value="new">Add as new list</option>
            <option value="merge" disabled={lists.length === 0}>Merge into existing</option>
            <option value="replace" disabled={lists.length === 0}>Replace existing</option>
          </select>
          {mode !== "new" && (
            <select value={target} onChange={(e) => setTarget(e.target.value)} className="h-9 rounded-lg border border-zinc-300 dark:border-zinc-700 bg-white dark:bg-zinc-900 px-3 text-sm">
              {lists.map((l) => <option key={l.id} value={l.id}>{l.name} ({l.rule_count})</option>)}
            </select>
          )}
        </div>

        {preview && (
          <div className="rounded-lg border border-zinc-200 dark:border-zinc-800 p-3 text-sm space-y-1">
            <div><b>{preview.name}</b> — {preview.rule_count} rules{preview.duplicates_skipped > 0 && `, ${preview.duplicates_skipped} duplicates skipped`}</div>
            {preview.description && <div className="text-xs text-zinc-500">{preview.description}</div>}
            {preview.sample_rules.length > 0 && (
              <div className="text-xs font-mono text-zinc-500">{preview.sample_rules.slice(0, 5).join("\n")}</div>
            )}
            {preview.errors.length > 0 && (
              <div className="text-xs text-amber-600">{preview.errors.length} parse errors (first: {preview.errors[0]})</div>
            )}
          </div>
        )}

        {err && <ErrorBanner message={err} />}
        <div className="flex justify-end gap-2">
          <Button variant="outline" onClick={onClose}>Cancel</Button>
          <Button variant="outline" onClick={doPreview} disabled={busy || !content.trim()}>Preview</Button>
          <Button onClick={doImport} disabled={busy || !content.trim()}>{busy ? "Working…" : "Import"}</Button>
        </div>
      </div>
    </Modal>
  );
}
