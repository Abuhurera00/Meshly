/**
 * @meshly/sdk — drive Meshly from TypeScript/JavaScript (Node 20+, Bun, Deno,
 * browsers). Wraps the runtime's HTTP API.
 *
 * ```ts
 * import { Meshly } from "@meshly/sdk";
 * const meshly = await Meshly.local();
 * const page = await meshly.createPage({ title: "Hi", html: "<button data-action='hi'>Hi</button>", show: "all" });
 * for await (const action of meshly.actions({ pageId: page.id })) {
 *   await meshly.say(page.id, `You pressed ${action.name}`);
 * }
 * ```
 */

import type {
  Action,
  CreatePage,
  Display,
  Json,
  Page,
  PageSummary,
  PairCode,
  Say,
  Status,
  UpdatePage,
} from "@meshly/protocol";

export * from "@meshly/protocol";

export interface MeshlyOptions {
  /** Runtime URL, e.g. http://127.0.0.1:4750 */
  url: string;
  /** Admin token (from ~/.meshly/admin.token). */
  token: string;
  fetch?: typeof fetch;
}

export class MeshlyError extends Error {
  constructor(message: string, readonly status: number) {
    super(message);
    this.name = "MeshlyError";
  }
}

export interface WaitOptions {
  pageId?: string;
  /** Seconds to long-poll (max 300). Default 60. */
  timeout?: number;
  /** Only actions on pages owned by this session (or unowned). */
  owner?: string;
  /** Acknowledge returned actions. Default true. */
  take?: boolean;
  signal?: AbortSignal;
}

export class Meshly {
  readonly url: string;
  private readonly token: string;
  private readonly fetchImpl: typeof fetch;

  constructor(opts: MeshlyOptions) {
    this.url = opts.url.replace(/\/+$/, "");
    this.token = opts.token;
    this.fetchImpl = opts.fetch ?? globalThis.fetch.bind(globalThis);
  }

  /**
   * Connect to the runtime on this machine using `MESHLY_URL`/`MESHLY_TOKEN`
   * or `~/.meshly` (`MESHLY_HOME`). Node/Bun/Deno only.
   */
  static async local(): Promise<Meshly> {
    const env = (globalThis as any).process?.env ?? {};
    const fs = await import("node:fs/promises");
    const path = await import("node:path");
    const os = await import("node:os");
    const home = env.MESHLY_HOME || path.join(os.homedir(), ".meshly");
    let port = 4750;
    try {
      const cfg = JSON.parse(await fs.readFile(path.join(home, "config.json"), "utf8"));
      if (typeof cfg.port === "number") port = cfg.port;
    } catch {
      /* defaults */
    }
    const url = env.MESHLY_URL || `http://127.0.0.1:${port}`;
    const token =
      env.MESHLY_TOKEN || (await fs.readFile(path.join(home, "admin.token"), "utf8")).trim();
    return new Meshly({ url, token });
  }

  private async request<T>(method: string, path: string, body?: unknown, signal?: AbortSignal): Promise<T> {
    const res = await this.fetchImpl(this.url + path, {
      method,
      headers: {
        authorization: `Bearer ${this.token}`,
        ...(body !== undefined ? { "content-type": "application/json" } : {}),
      },
      body: body !== undefined ? JSON.stringify(body) : undefined,
      signal,
    });
    const text = await res.text();
    const data = text ? JSON.parse(text) : null;
    if (!res.ok) throw new MeshlyError(data?.error ?? res.statusText, res.status);
    return data as T;
  }

  status() {
    return this.request<Status>("GET", "/api/status");
  }

  createPage(input: CreatePage) {
    return this.request<Page>("POST", "/api/pages", input);
  }

  updatePage(id: string, input: UpdatePage) {
    return this.request<Page>("PATCH", `/api/pages/${encodeURIComponent(id)}`, input);
  }

  /** Merge `patch` into the page state; pushed live to every screen. */
  patchState(id: string, patch: Json) {
    return this.updatePage(id, { patch });
  }

  getPage(id: string) {
    return this.request<Page>("GET", `/api/pages/${encodeURIComponent(id)}`);
  }

  listPages() {
    return this.request<PageSummary[]>("GET", "/api/pages");
  }

  deletePage(id: string) {
    return this.request<{ deleted: string }>("DELETE", `/api/pages/${encodeURIComponent(id)}`);
  }

  say(id: string, text: string) {
    return this.request<Say>("POST", `/api/pages/${encodeURIComponent(id)}/says`, { text });
  }

  show(id: string, on?: string) {
    return this.request<unknown>("POST", `/api/pages/${encodeURIComponent(id)}/show`, { on });
  }

  notify(text: string, opts: { pageId?: string; on?: string } = {}) {
    return this.request<unknown>("POST", "/api/notify", { text, page_id: opts.pageId, on: opts.on });
  }

  displays() {
    return this.request<Display[]>("GET", "/api/displays");
  }

  pairCode() {
    return this.request<PairCode>("POST", "/api/pair/code", {});
  }

  ack(ids: string[]) {
    return this.request<{ acknowledged: number }>("POST", "/api/actions/ack", { ids });
  }

  /** Long-poll once for actions. Returns [] on timeout. */
  waitForActions(opts: WaitOptions = {}) {
    const q = new URLSearchParams();
    q.set("wait", String(Math.min(opts.timeout ?? 60, 300)));
    q.set("take", String(opts.take ?? true));
    if (opts.pageId) q.set("page", opts.pageId);
    if (opts.owner) q.set("owner", opts.owner);
    return this.request<Action[]>("GET", `/api/actions?${q}`, undefined, opts.signal);
  }

  /** Async iterator over actions, forever (until `signal` aborts). */
  async *actions(opts: Omit<WaitOptions, "take"> = {}): AsyncGenerator<Action> {
    while (!opts.signal?.aborted) {
      const batch = await this.waitForActions({ ...opts, timeout: opts.timeout ?? 120, take: true });
      for (const a of batch) yield a;
    }
  }
}
