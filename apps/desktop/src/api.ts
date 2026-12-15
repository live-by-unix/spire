import { invoke } from "@tauri-apps/api/core";
import type { InvokeArgs } from "@tauri-apps/api/core";

// Thin typed wrapper over the Tauri commands that proxy the Spire service API.

export async function apiGet<T = unknown>(path: string): Promise<T> {
  return (await invoke("api_get", { path })) as T;
}

export async function apiPost<T = unknown>(path: string, body?: unknown): Promise<T> {
  return (await invoke("api_post", { path, body: (body ?? null) as InvokeArgs })) as T;
}

export async function apiPut<T = unknown>(path: string, body: unknown): Promise<T> {
  return (await invoke("api_put", { path, body: body as InvokeArgs })) as T;
}

export async function apiDelete(path: string): Promise<unknown> {
  return invoke("api_delete", { path });
}

export async function ensureService(): Promise<boolean> {
  return invoke("ensure_service");
}

export async function appVersion(): Promise<string> {
  return invoke("app_version");
}

export async function data_dir_path(): Promise<string> {
  return invoke("data_dir_path");
}
