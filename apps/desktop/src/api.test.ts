import { describe, it, expect, vi, beforeEach } from "vitest";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invoke(...args),
}));

import { apiGet, apiPost, apiPut, apiDelete, ensureService, appVersion } from "./api";

describe("api wrapper", () => {
  beforeEach(() => invoke.mockReset());

  it("apiGet invokes api_get with the path", async () => {
    invoke.mockResolvedValue({ ok: true });
    const res = await apiGet("/v1/status");
    expect(invoke).toHaveBeenCalledWith("api_get", { path: "/v1/status" });
    expect(res).toEqual({ ok: true });
  });

  it("apiPost serializes body", async () => {
    invoke.mockResolvedValue(null);
    await apiPost("/v1/protection", { enabled: true });
    expect(invoke).toHaveBeenCalledWith("api_post", {
      path: "/v1/protection",
      body: { enabled: true },
    });
  });

  it("apiPost sends null body when omitted", async () => {
    invoke.mockResolvedValue(null);
    await apiPost("/v1/pair/code");
    expect(invoke).toHaveBeenCalledWith("api_post", {
      path: "/v1/pair/code",
      body: null,
    });
  });

  it("apiPut and apiDelete invoke correct commands", async () => {
    invoke.mockResolvedValue({});
    await apiPut("/v1/settings", { theme: "dark" });
    expect(invoke).toHaveBeenCalledWith("api_put", {
      path: "/v1/settings",
      body: { theme: "dark" },
    });
    await apiDelete("/v1/rules/abc");
    expect(invoke).toHaveBeenCalledWith("api_delete", { path: "/v1/rules/abc" });
  });

  it("ensureService and appVersion", async () => {
    invoke.mockResolvedValueOnce(true).mockResolvedValueOnce("1.0.0");
    expect(await ensureService()).toBe(true);
    expect(await appVersion()).toBe("1.0.0");
    expect(invoke).toHaveBeenCalledWith("ensure_service");
    expect(invoke).toHaveBeenCalledWith("app_version");
  });
});
