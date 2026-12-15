import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, waitFor, fireEvent } from "@testing-library/react";
import Rules from "./Rules";
import type { Rule } from "../types";

const apiGet = vi.fn();
const apiPost = vi.fn();
const apiDelete = vi.fn();
vi.mock("../api", () => ({
  apiGet: (...args: unknown[]) => apiGet(...args),
  apiPost: (...args: unknown[]) => apiPost(...args),
  apiPut: vi.fn(),
  apiDelete: (...args: unknown[]) => apiDelete(...args),
}));

const rules: Rule[] = [
  {
    id: "r1",
    list_id: "l1",
    kind: { type: "domain", value: "example.com" },
    action: "block",
    enabled: true,
    priority: 0,
    created_at: "2025-01-01T00:00:00Z",
    source: { kind: "list", list_id: "l1", list_name: "Ads" },
  },
  {
    id: "r2",
    list_id: null,
    kind: { type: "tld", value: ".xyz" },
    action: "allow",
    enabled: true,
    priority: 0,
    created_at: "2025-01-01T00:00:00Z",
    source: { kind: "manual" },
  },
];

describe("Rules page", () => {
  beforeEach(() => {
    apiGet.mockReset();
    apiPost.mockReset();
    apiDelete.mockReset();
    apiGet.mockImplementation((path: string) =>
      Promise.resolve(path.startsWith("/v1/lists") ? [] : rules),
    );
  });

  it("lists rules with source info", async () => {
    render(<Rules />);
    await waitFor(() => expect(screen.getByText("example.com")).toBeTruthy());
    expect(screen.getByText(".xyz")).toBeTruthy();
    expect(screen.getByText(/Ads/)).toBeTruthy();
  });

  it("filters rules by search", async () => {
    render(<Rules />);
    await waitFor(() => expect(screen.getByText("example.com")).toBeTruthy());
    fireEvent.change(screen.getByPlaceholderText(/search/i), { target: { value: "xyz" } });
    await waitFor(() => {
      expect(screen.queryByText("example.com")).toBeNull();
      expect(screen.getByText(".xyz")).toBeTruthy();
    });
  });
});
