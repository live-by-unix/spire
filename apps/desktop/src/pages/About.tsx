import { useEffect, useState } from "react";
import { appVersion, data_dir_path } from "../api";
import { Card, CardHeader } from "../components/ui";
import logoUrl from "../assets/logo.png";

export default function About() {
  const [version, setVersion] = useState("");
  const [dir, setDir] = useState("");

  useEffect(() => {
    appVersion().then(setVersion);
    data_dir_path().then(setDir);
  }, []);

  return (
    <div className="space-y-4 max-w-3xl">
      <Card className="p-6 flex items-center gap-5">
        <img src={logoUrl} alt="Spire logo" className="h-20 w-20 rounded-2xl" />
        <div>
          <h1 className="text-2xl font-bold">Spire</h1>
          <p className="text-sm text-zinc-500">Your internet. Your rules.</p>
          <p className="text-xs text-zinc-400 mt-1">Version {version || "…"} · BSD-3-Clause · © live-by-unix</p>
        </div>
      </Card>

      <Card>
        <CardHeader title="What Spire is" />
        <div className="px-5 pb-4 text-sm text-zinc-600 dark:text-zinc-400 space-y-2">
          <p>Spire is a lightweight, user-controlled DNS protection application. It lets you decide which websites, domains, subdomains, and domain extensions your computer can reach — using customizable blocklists, custom rules, and transparent local control.</p>
          <p>Spire is <b>not</b> an antivirus replacement. It performs domain-level filtering only: it cannot inspect page content, cannot stop IP-literal traffic, and does not replace endpoint security.</p>
        </div>
      </Card>

      <Card>
        <CardHeader title="Privacy" />
        <div className="px-5 pb-4 text-sm text-zinc-600 dark:text-zinc-400 space-y-2">
          <p>No accounts. No telemetry. No ads. All configuration and activity history live in a local SQLite database at:</p>
          <code className="block rounded bg-zinc-100 dark:bg-zinc-800 px-2 py-1 text-xs">{dir || "…"}</code>
          <p>DNS queries are forwarded to your chosen upstream resolver. DNS-over-HTTPS/TLS encrypts the path to that resolver but does not make DNS anonymous — the resolver still sees which domains you look up.</p>
        </div>
      </Card>

      <Card>
        <CardHeader title="Browser protection pages" />
        <div className="px-5 pb-4 text-sm text-zinc-600 dark:text-zinc-400">
          <p>DNS alone cannot display a branded HTTPS block page. Spire's companion browser extensions (Chromium and Firefox) detect blocked navigations and show the "Spire Protected You" page with rule details and a deliberate unsafe-continue option. DNS filtering works with or without an extension.</p>
        </div>
      </Card>
    </div>
  );
}
