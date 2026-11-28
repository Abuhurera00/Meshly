import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { Action, Display, Json, Page, PageSummary, Say, ServerEvent } from "@meshly/protocol";
import { toast as sonner } from "sonner";
import { api, AuthError, socketUrl } from "./api";
import { AddScreen } from "./AddScreen";
import { NoPages, NoSelection } from "./EmptyState";
import { Wordmark } from "./Logo";
import { PageList } from "./PageList";
import { PageView } from "./PageView";
import { ScreenMenu } from "./ScreenMenu";
import { Toaster } from "@/components/ui/sonner";

export type Conn = "connecting" | "online" | "offline";

/** Something this screen sent to the agent, and whether the agent has it yet. */
export interface Activity {
  id: string;
  pageId: string;
  label: string;
  at: number;
  status: "sent" | "received";
}

function routeFromHash(): string | null {
  const m = location.hash.match(/^#\/p\/([\w-]+)/);
  return m ? m[1] : null;
}

function useWide() {
  const query = "(min-width: 900px)";
  const [wide, setWide] = useState(() => window.matchMedia(query).matches);
  useEffect(() => {
    const mq = window.matchMedia(query);
    const on = () => setWide(mq.matches);
    mq.addEventListener("change", on);
    return () => mq.removeEventListener("change", on);
  }, []);
  return wide;
}

function short(v: unknown, max = 48): string {
  const s = typeof v === "string" ? v : JSON.stringify(v);
  return s.length > max ? s.slice(0, max - 1) + "…" : s;
}

/** Human label for an action: "Approve · plan B", "photo.png", or the typed text. */
function labelFor(a: Action): string {
  if (a.kind === "message") {
    const t = (a.payload as { text?: string } | null)?.text ?? "";
    return `“${short(t, 80)}”`;
  }
  const name = a.name.replace(/[-_]/g, " ");
  const p = a.payload;
  if (p === null || p === undefined) return name;
  if (typeof p !== "object" || Array.isArray(p)) return `${name} · ${short(p)}`;
  const parts: string[] = [];
  for (const [k, v] of Object.entries(p)) {
    if (v && typeof v === "object" && "name" in (v as object) && "url" in (v as object)) {
      parts.push(String((v as { name: string }).name));
    } else if (v !== null && typeof v !== "object") {
      parts.push(`${k} ${short(v, 24)}`);
    }
    if (parts.length === 2) break;
  }
  return parts.length ? `${name} · ${parts.join(", ")}` : name;
}

export function Shell(props: { token: string; display: Display | null; onUnpaired: () => void }) {
  const client = useMemo(() => api(props.token), [props.token]);
  const wide = useWide();
  const [display, setDisplay] = useState<Display | null>(props.display);
  const [pages, setPages] = useState<PageSummary[]>([]);
  const [loaded, setLoaded] = useState(false);
  const [full, setFull] = useState<Record<string, Page>>({});
  const [says, setSays] = useState<Record<string, Say[]>>({});
  const [activity, setActivity] = useState<Activity[]>([]);
  const [unread, setUnread] = useState<Set<string>>(new Set());
  const [conn, setConn] = useState<Conn>("connecting");
  const [current, setCurrent] = useState<string | null>(routeFromHash);
  const [adding, setAdding] = useState(() => location.hash === "#/add");
  const { onUnpaired } = props;

  const handleError = useCallback(
    (e: unknown) => {
      if (e instanceof AuthError) onUnpaired();
      else console.warn("[meshly]", e);
    },
    [onUnpaired],
  );

  const navRef = useRef<(id: string | null) => void>(() => {});
  const toast = useCallback((text: string, pageId: string | null = null) => {
    sonner(text, pageId ? { action: { label: "Open", onClick: () => navRef.current(pageId) } } : undefined);
  }, []);

  const navigate = useCallback((id: string | null) => {
    const hash = id ? `#/p/${id}` : "#/";
    if (location.hash !== hash) location.hash = hash;
    setCurrent(id);
    if (id)
      setUnread((u) => {
        if (!u.has(id)) return u;
        const n = new Set(u);
        n.delete(id);
        return n;
      });
  }, []);
  navRef.current = navigate;

  useEffect(() => {
    const onHash = () => {
      setCurrent(routeFromHash());
      setAdding(location.hash === "#/add");
    };
    window.addEventListener("hashchange", onHash);
    return () => window.removeEventListener("hashchange", onHash);
  }, []);

  const markUnread = useCallback((id: string) => {
    setUnread((u) => (u.has(id) ? u : new Set(u).add(id)));
  }, []);

  const refresh = useCallback(async () => {
    try {
      const me = await client.me();
      if (me.display) setDisplay(me.display);
      setPages(await client.pages());
      setLoaded(true);
    } catch (e) {
      handleError(e);
    }
  }, [client, handleError]);

  const loadPage = useCallback(
    async (id: string) => {
      try {
        const [page, pageSays] = await Promise.all([client.page(id), client.says(id)]);
        setFull((f) => ({ ...f, [id]: page }));
        setSays((s) => ({ ...s, [id]: pageSays }));
      } catch (e) {
        handleError(e);
        if (!(e instanceof AuthError)) {
          toast("That page no longer exists.");
          navigate(null);
        }
      }
    },
    [client, handleError, navigate, toast],
  );

  useEffect(() => {
    if (current && !full[current]) void loadPage(current);
  }, [current, full, loadPage]);

  // Live events.
  const onEvent = useRef<(ev: ServerEvent) => void>(() => {});
  onEvent.current = (ev: ServerEvent) => {
    switch (ev.type) {
      case "hello":
        setDisplay(ev.display);
        break;
      case "page_upserted": {
        const p = ev.page;
        setFull((f) => (f[p.id] || current === p.id ? { ...f, [p.id]: p } : f));
        setPages((list) => {
          const { html: _h, state: _s, wake: _w, ...summary } = p;
          return [summary, ...list.filter((x) => x.id !== p.id)];
        });
        if (current !== p.id) markUnread(p.id);
        break;
      }
      case "page_state":
        setFull((f) => {
          const p = f[ev.id];
          return p ? { ...f, [ev.id]: { ...p, state: ev.state as Json, version: ev.version, updated_at: Date.now() } } : f;
        });
        setPages((list) => list.map((x) => (x.id === ev.id ? { ...x, version: ev.version, updated_at: Date.now() } : x)));
        if (current !== ev.id) markUnread(ev.id);
        break;
      case "page_deleted":
        setPages((list) => list.filter((x) => x.id !== ev.id));
        setFull((f) => {
          const { [ev.id]: _gone, ...rest } = f;
          return rest;
        });
        if (current === ev.id) {
          toast("The agent closed this page.");
          navigate(null);
        }
        break;
      case "say":
        setSays((s) => ({ ...s, [ev.say.page_id]: [...(s[ev.say.page_id] ?? []), ev.say].slice(-50) }));
        if (current !== ev.say.page_id) {
          markUnread(ev.say.page_id);
          toast(ev.say.text, ev.say.page_id);
        }
        break;
      case "show":
        navigate(ev.page_id);
        break;
      case "notify":
        toast(ev.text, ev.page_id);
        if (document.hidden && "Notification" in window && Notification.permission === "granted") {
          try {
            new Notification("Meshly", { body: ev.text });
          } catch {
            /* some mobile browsers only allow service-worker notifications */
          }
        }
        navigator.vibrate?.(80);
        break;
      case "action_recorded":
        if (display && ev.action.display_id === display.id) {
          const a = ev.action;
          setActivity((list) =>
            list.some((x) => x.id === a.id)
              ? list
              : [
                  ...list.slice(-199),
                  {
                    id: a.id,
                    pageId: a.page_id,
                    label: labelFor(a),
                    at: a.created_at,
                    status: a.delivered_at ? "received" : "sent",
                  },
                ],
          );
        }
        break;
      case "actions_delivered": {
        const ids = new Set(ev.ids);
        setActivity((list) => list.map((x) => (ids.has(x.id) ? { ...x, status: "received" } : x)));
        break;
      }
      case "resync":
        void refresh();
        if (current) void loadPage(current);
        break;
      default:
        break;
    }
  };

  useEffect(() => {
    let ws: WebSocket | null = null;
    let closed = false;
    let retry = 0;
    let timer: ReturnType<typeof setTimeout> | undefined;

    const connect = () => {
      setConn("connecting");
      ws = new WebSocket(socketUrl(props.token));
      ws.onopen = () => {
        retry = 0;
        setConn("online");
        void refresh();
        const id = routeFromHash();
        if (id) void loadPage(id);
      };
      ws.onmessage = (m) => {
        try {
          onEvent.current(JSON.parse(m.data));
        } catch (e) {
          console.warn("[meshly] bad event", e);
        }
      };
      ws.onclose = () => {
        setConn("offline");
        if (closed) return;
        client.me().catch(handleError);
        const delay = Math.min(1000 * 2 ** retry++, 15000);
        timer = setTimeout(connect, delay);
      };
    };
    connect();
    const ping = setInterval(() => {
      if (ws?.readyState === WebSocket.OPEN) ws.send("ping");
    }, 25000);
    return () => {
      closed = true;
      clearTimeout(timer);
      clearInterval(ping);
      ws?.close();
    };
  }, [props.token, client, refresh, loadPage, handleError]);

  // Relative times stay fresh.
  const [, tick] = useState(0);
  useEffect(() => {
    const t = setInterval(() => tick((n) => n + 1), 30000);
    return () => clearInterval(t);
  }, []);

  const pending = useMemo(() => {
    const out: Record<string, number> = {};
    for (const a of activity) if (a.status === "sent") out[a.pageId] = (out[a.pageId] ?? 0) + 1;
    return out;
  }, [activity]);

  const openAdd = () => (location.hash = "#/add");
  const addDialog = (
    <AddScreen
      open={adding}
      client={client}
      onOpenChange={(open) => {
        if (!open) history.replaceState(null, "", current ? `#/p/${current}` : "#/");
        setAdding(open);
      }}
    />
  );

  const pageView = current ? (
    <PageView
      key={current}
      page={full[current]}
      says={says[current] ?? []}
      activity={activity.filter((a) => a.pageId === current)}
      display={display}
      conn={conn}
      client={client}
      wide={wide}
      onBack={() => navigate(null)}
      onError={(e) => {
        handleError(e);
        toast((e as Error).message || "Could not reach Meshly");
      }}
    />
  ) : null;

  if (wide) {
    return (
      <div className="flex h-full">
        <aside className="bg-sidebar flex w-64 shrink-0 flex-col border-r">
          <div className="flex h-12 shrink-0 items-center border-b px-4">
            <Wordmark />
          </div>
          <nav className="min-h-0 flex-1 overflow-y-auto p-2" aria-label="Pages">
            <div className="text-muted-foreground px-2.5 pt-2 pb-1.5 text-xs font-medium">Pages</div>
            {pages.length > 0 ? (
              <PageList pages={pages} current={current} unread={unread} pending={pending} onOpen={navigate} dense />
            ) : (
              <p className="text-muted-foreground px-2.5 py-1 text-sm">{loaded ? "None yet" : "Loading…"}</p>
            )}
          </nav>
          <div className="border-t p-2">
            <ScreenMenu display={display} conn={conn} onAddScreen={openAdd} onUnpair={props.onUnpaired} />
          </div>
        </aside>
        <main className="min-w-0 flex-1 overflow-y-auto">
          {pageView ?? (pages.length === 0 && loaded ? <NoPages onAddScreen={openAdd} /> : <NoSelection count={pages.length} />)}
        </main>
        {addDialog}
        <Toaster position="bottom-right" />
      </div>
    );
  }

  return (
    <div className="h-full">
      {pageView ?? (
        <div className="flex h-full flex-col">
          <header className="flex h-14 shrink-0 items-center justify-between border-b px-4 pt-[env(safe-area-inset-top)]">
            <Wordmark />
            <ScreenMenu
              display={display}
              conn={conn}
              onAddScreen={openAdd}
              onUnpair={props.onUnpaired}
              align="end"
              compact
            />
          </header>
          <main className="min-h-0 flex-1 overflow-y-auto">
            {pages.length === 0 && loaded ? (
              <NoPages onAddScreen={openAdd} />
            ) : (
              <div className="p-2">
                <div className="text-muted-foreground px-3 pt-3 pb-2 text-xs font-medium">
                  {display?.name ?? "This screen"} · {pages.length} {pages.length === 1 ? "page" : "pages"}
                </div>
                <PageList pages={pages} current={null} unread={unread} pending={pending} onOpen={navigate} />
              </div>
            )}
          </main>
        </div>
      )}
      {addDialog}
      <Toaster position="top-center" />
    </div>
  );
}
