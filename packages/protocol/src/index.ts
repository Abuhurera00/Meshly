/**
 * Meshly wire protocol (TypeScript mirror of `crates/meshly-protocol`).
 * Keep both in sync.
 */

export const PROTOCOL_VERSION = 1;
export const DEFAULT_PORT = 4750;
export const MAX_MESSAGE_CHARS = 4000;
export const MAX_SAY_CHARS = 1000;

export type Json = null | boolean | number | string | Json[] | { [key: string]: Json };

export interface Page {
  id: string;
  title: string;
  html: string;
  state: Json;
  version: number;
  owner: string | null;
  wake?: Wake | null;
  created_at: number;
  updated_at: number;
}

export interface Wake {
  agent: string;
  session: string;
  cwd?: string | null;
}

export interface FileMeta {
  id: string;
  page_id: string | null;
  name: string;
  mime: string;
  size: number;
  origin: "upload" | "asset";
  url: string;
  created_at: number;
}

export const MAX_FILE_BYTES = 32 * 1024 * 1024;

export type PageSummary = Omit<Page, "html" | "state" | "wake">;

export interface CreatePage {
  title: string;
  html: string;
  state?: Json;
  owner?: string;
  /** "all", or a display id or name. */
  show?: string;
}

export interface UpdatePage {
  title?: string;
  html?: string;
  /** Replace the whole state. */
  state?: Json;
  /** RFC 7386 merge patch applied to the state. */
  patch?: Json;
  show?: string;
}

export type ActionKind = "event" | "message";

export interface Action {
  id: string;
  seq: number;
  page_id: string;
  kind: ActionKind;
  name: string;
  payload: Json;
  display_id: string | null;
  created_at: number;
  delivered_at: number | null;
}

export interface Display {
  id: string;
  name: string;
  created_at: number;
  last_seen: number | null;
  online: boolean;
}

export interface Say {
  id: string;
  page_id: string;
  text: string;
  created_at: number;
}

export interface PairCode {
  code: string;
  expires_at: number;
  url: string;
}

export interface PairResponse {
  token: string;
  display: Display;
}

export interface Status {
  version: string;
  protocol: number;
  url: string;
  urls: string[];
  network: string;
  pages: number;
  displays: number;
  displays_online: number;
  pending_actions: number;
  https?: boolean;
  autowake?: boolean;
}

export type ServerEvent =
  | { type: "hello"; display: Display }
  | { type: "page_upserted"; page: Page }
  | { type: "page_state"; id: string; state: Json; version: number }
  | { type: "page_deleted"; id: string }
  | { type: "say"; say: Say }
  | { type: "show"; page_id: string; display_id: string | null }
  | { type: "notify"; text: string; page_id: string | null; display_id: string | null }
  | { type: "action_recorded"; action: Action }
  | { type: "actions_delivered"; ids: string[] }
  | { type: "resync" };

/** Messages between a page frame and the display shell (postMessage). */
export type FrameToShell =
  | { __meshly: 1; type: "ready" }
  | { __meshly: 1; type: "action"; ref: number; name: string; payload: Json }
  | { __meshly: 1; type: "message"; ref: number; text: string }
  | { __meshly: 1; type: "upload"; ref: number; name: string; mime: string; data: ArrayBuffer };

export type ShellToFrame =
  | { __meshly: 1; type: "state"; state: Json; version: number }
  | { __meshly: 1; type: "ack"; ref: number; id: string; file?: FileMeta }
  | { __meshly: 1; type: "error"; ref: number; error: string };

/** Apply an RFC 7386 JSON merge patch, returning a new value. */
export function mergePatch(target: Json, patch: Json): Json {
  if (patch === null || typeof patch !== "object" || Array.isArray(patch)) return patch;
  const base: { [k: string]: Json } =
    target !== null && typeof target === "object" && !Array.isArray(target) ? { ...target } : {};
  for (const [key, value] of Object.entries(patch)) {
    if (value === null) delete base[key];
    else base[key] = mergePatch(base[key] ?? null, value);
  }
  return base;
}
