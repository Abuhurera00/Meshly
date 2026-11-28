import type { Action, Display, FileMeta, Json, Page, PageSummary, PairCode, PairResponse, Say } from "@meshly/protocol";

const TOKEN_KEY = "meshly.display.token";
const DISPLAY_KEY = "meshly.display";

export class AuthError extends Error {}

export function loadToken(): string | null {
  try {
    return localStorage.getItem(TOKEN_KEY);
  } catch {
    return null;
  }
}

export function loadDisplay(): Display | null {
  try {
    const raw = localStorage.getItem(DISPLAY_KEY);
    return raw ? (JSON.parse(raw) as Display) : null;
  } catch {
    return null;
  }
}

export function saveSession(token: string, display: Display) {
  try {
    localStorage.setItem(TOKEN_KEY, token);
    localStorage.setItem(DISPLAY_KEY, JSON.stringify(display));
  } catch {
    /* private mode: session lasts for this tab only */
  }
}

export function clearSession() {
  try {
    localStorage.removeItem(TOKEN_KEY);
    localStorage.removeItem(DISPLAY_KEY);
  } catch {
    /* ignore */
  }
}

async function request<T>(method: string, path: string, token: string | null, body?: unknown): Promise<T> {
  const res = await fetch(path, {
    method,
    headers: {
      ...(token ? { authorization: `Bearer ${token}` } : {}),
      ...(body !== undefined ? { "content-type": "application/json" } : {}),
    },
    body: body !== undefined ? JSON.stringify(body) : undefined,
  });
  const text = await res.text();
  const data = text ? JSON.parse(text) : null;
  if (res.status === 401 && token) throw new AuthError(data?.error ?? "unauthorized");
  if (!res.ok) throw new Error(data?.error ?? res.statusText);
  return data as T;
}

export const pair = (code: string, name: string) =>
  request<PairResponse>("POST", "/api/pair", null, { code, name });

export function api(token: string) {
  return {
    me: () => request<{ role: string; display?: Display }>("GET", "/api/me", token),
    pages: () => request<PageSummary[]>("GET", "/api/pages", token),
    pairCode: () => request<PairCode>("POST", "/api/pair/code", token, {}),
    page: (id: string) => request<Page>("GET", `/api/pages/${encodeURIComponent(id)}`, token),
    says: (id: string) => request<Say[]>("GET", `/api/pages/${encodeURIComponent(id)}/says`, token),
    action: (id: string, name: string, payload: Json) =>
      request<Action>("POST", `/api/pages/${encodeURIComponent(id)}/actions`, token, { name, payload }),
    upload: async (id: string, name: string, mime: string, data: ArrayBuffer): Promise<FileMeta> => {
      const q = new URLSearchParams({ name, mime });
      const res = await fetch(`/api/pages/${encodeURIComponent(id)}/files?${q}`, {
        method: "POST",
        headers: { authorization: `Bearer ${token}`, "content-type": "application/octet-stream" },
        body: data,
      });
      const body = await res.json().catch(() => null);
      if (res.status === 401) throw new AuthError(body?.error ?? "unauthorized");
      if (!res.ok) throw new Error(body?.error ?? res.statusText);
      return body as FileMeta;
    },
    message: (id: string, text: string) =>
      request<Action>("POST", `/api/pages/${encodeURIComponent(id)}/messages`, token, { text }),
  };
}

export type Api = ReturnType<typeof api>;

export function socketUrl(token: string) {
  const proto = location.protocol === "https:" ? "wss:" : "ws:";
  return `${proto}//${location.host}/api/ws?token=${encodeURIComponent(token)}`;
}
