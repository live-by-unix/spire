// Types mirroring the Spire service API (serde JSON shapes).

export type Action = "block" | "allow";

export interface ListMeta {
  id: string;
  name: string;
  description: string;
  author: string;
  version: string;
  homepage: string | null;
  license: string | null;
  source_url: string | null;
  builtin: boolean;
  essential: boolean;
  enabled: boolean;
  rule_count: number;
  created_at: string;
  updated_at: string;
  last_update_check: string | null;
  content_hash: string | null;
}

export interface Rule {
  id: string;
  list_id: string | null;
  kind:
    | { type: "domain"; value: string }
    | { type: "host"; value: string }
    | { type: "wildcard"; value: string }
    | { type: "tld"; value: string };
  action: Action;
  enabled: boolean;
  priority: number;
  created_at: string;
  source:
    | { kind: "builtin"; list_name: string }
    | { kind: "list"; list_id: string; list_name: string }
    | { kind: "manual" }
    | { kind: "import"; origin: string };
}

export interface ProtectionList {
  meta: ListMeta;
  rules: Rule[];
}

export interface ActivityEvent {
  id: number;
  domain: string;
  query_type: string;
  action: Action;
  rule_id: string | null;
  rule_value: string | null;
  list_id: string | null;
  list_name: string | null;
  timestamp: string;
}

export interface Stats {
  total_blocked: number;
  total_allowed: number;
  top_blocked: [string, number][];
  timeline: { bucket: string; blocked: number; allowed: number }[];
  per_list: { list_id: string; list_name: string; blocked: number }[];
}

export interface Bypass {
  id: string;
  domain: string;
  expires_at: string | null;
  created_at: string;
  created_by: string;
}

export interface Status {
  protection_enabled: boolean;
  dns_running: boolean;
  dns_listen: string | null;
  version: string;
  lists: number;
  rules: number;
}

export interface Settings {
  protection_enabled: boolean;
  upstream_provider_ids: string[];
  custom_providers: {
    id: string;
    name: string;
    endpoint: string;
    protocol: "plain" | "doh" | "dot";
    ipv6: boolean;
    dnssec: boolean;
  }[];
  dns_port: number;
  api_port: number;
  block_strategy: "nxdomain" | "nodata" | "sinkhole_v4" | "sinkhole";
  sinkhole_v4: string;
  cache_ttl_secs: number;
  upstream_timeout_ms: number;
  activity_logging: boolean;
  activity_retention: "disabled" | "hours24" | "days7" | "days30" | "days90";
  theme: "system" | "light" | "dark";
  launch_at_login: boolean;
  list_update_interval_hours: number;
  notify_on_block: boolean;
  browser_integration_enabled: boolean;
}

export interface DnsProvider {
  id: string;
  name: string;
  endpoint: string;
  protocol: "plain" | "doh" | "dot";
  ipv6: boolean;
  dnssec: boolean;
}

export interface ImportPreview {
  name: string;
  description: string;
  rule_count: number;
  errors: string[];
  duplicates_skipped: number;
  sample_rules: string[];
}
