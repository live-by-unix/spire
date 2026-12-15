import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import Dashboard from "./Dashboard";
import type { ListMeta, Status, ActivityEvent } from "../types";

const apiGet = vi.fn();
vi.mock("../api", () => ({
  apiGet: (...args: unknown[]) => apiGet(...args),
}));

const status: Status = {
  protection_enabled: true,
  dns_running: true,
  dns_listen: "127.0.0.1:53",
  version: "1.0.0",
  lists: 2,
  rules: 10,
};

const lists: ListMeta[] = [
  {
    id: "l1",
    name: "Ads",
    description: "",
    author: "",
    version: "1",
    homepage: null,
    license: null,
    source_url: null,
    builtin: true,
    essential: false,
    enabled: true,
    rule_count: 8,
    created_at: "2025-01-01T00:00:00Z",
    updated_at: "2025-01-01T00:00:00Z",
    last_update_check: null,
    content_hash: null,
  },
  {
    id: "l2",
    name: "Off list",
    description: "",
    author: "",
    version: "1",
    homepage: null,
    license: null,
    source_url: null,
    builtin: false,
    essential: false,
    enabled: false,
    rule_count: 2,
    created_at: "2025-01-01T00:00:00Z",
    updated_at: "2025-01-01T00:00:00Z",
    last_update_check: null,
    content_hash: null,
  },
];

const activity: ActivityEvent[] = [
  {
    id: 1,
    domain: "ads.example.com",
    query_type: "A",
    action: "block",
    rule_id: "r1",
    rule_value: "example.com",
    list_id: "l1",
    list_name: "Ads",
    timestamp: "2025-01-01T12:00:00Z",
  },
];

describe("Dashboard", () => {
  beforeEach(() => {
    apiGet.mockReset();
    apiGet.mockImplementation((path: string) => {
      if (path.startsWith("/v1/lists")) return Promise.resolve(lists);
      if (path.startsWith("/v1/activity")) return Promise.resolve(activity);
      return Promise.resolve({});
    });
  });

  it("shows protected status and stats", async () => {
    render(<Dashboard status={status} refresh={vi.fn()} />);
    await waitFor(() => expect(screen.getByText("You are protected")).toBeTruthy());
    expect(screen.getByText("Protection lists")).toBeTruthy();
    // 2 lists, 1 active, 10 total rules.
    expect(screen.getByText("Active lists")).toBeTruthy();
    expect(screen.getByText("ads.example.com")).toBeTruthy();
    expect(screen.getByText("Blocked")).toBeTruthy();
  });

  it("shows protection-off state", async () => {
    render(<Dashboard status={{ ...status, protection_enabled: false }} refresh={vi.fn()} />);
    await waitFor(() => expect(screen.getByText("Protection is off")).toBeTruthy());
  });

  it("shows empty state when no activity", async () => {
    apiGet.mockImplementation((path: string) => {
      if (path.startsWith("/v1/lists")) return Promise.resolve([]);
      if (path.startsWith("/v1/activity")) return Promise.resolve([]);
      return Promise.resolve({});
    });
    render(<Dashboard status={status} refresh={vi.fn()} />);
    await waitFor(() => expect(screen.getByText("No activity yet")).toBeTruthy());
  });
});
