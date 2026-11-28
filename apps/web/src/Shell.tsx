import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { Display, Json, Page, PageSummary, Say, ServerEvent } from "@meshly/protocol";
import { api, AuthError, socketUrl } from "./api";
import { Home } from "./Home";
import { PageView } from "./PageView";
import { toast as sonner } from "sonner";
import { Toaster } from "@/components/ui/sonner";

export type Conn = "connecting" | "online" | "offline";

function routeFromHash(): string | null {
  const m = location.hash.match(/^#\/p\/([\w-]+)/);
  return m ? m[1] : null;
}

export function Shell(props: { token: string; display: Display | null; onUnpaired: () => void }) {
  const client = useMemo(() => api(props.token), [props.token]);
  const [display, setDisplay] = useState<Display | null>(props.display);
  const [pages, setPages] = useState<PageSummary[]>([]);
  const [full, setFull] = useState<Record<string, Page>>({});
  const [says, setSays] = useState<Record<string, Say[]>>({});
  const [conn, setConn] = useState<Conn>("connecting");
  const [current, setCurrent] = useState<string | null>(routeFromHash);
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
  }, []);
  navRef.current = navigate;

  useEffect(() => {
    const onHash = () => setCurrent(routeFromHash());
    window.addEventListener("hashchange", onHash);
    return () => window.removeEventListener("hashchange", onHash);
  }, []);

  const refresh = useCallback(async () => {
    try {
      const me = await client.me();
      if (me.display) setDisplay(me.display);
      setPages(await client.pages());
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

  // Live connection with automatic reconnect.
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
          const { html: _h, state: _s, ...summary } = p;
          return [summary, ...list.filter((x) => x.id !== p.id)];
        });
        break;
      }
      case "page_state":
        setFull((f) => {
          const p = f[ev.id];
          return p ? { ...f, [ev.id]: { ...p, state: ev.state as Json, version: ev.version } } : f;
        });
        setPages((list) => list.map((x) => (x.id === ev.id ? { ...x, version: ev.version, updated_at: Date.now() } : x)));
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
        if (current !== ev.say.page_id) toast(ev.say.text, ev.say.page_id);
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
        // Check whether we were unpaired before retrying.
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

  const page = current ? full[current] : undefined;

  return (
    <div className="h-full">
      {current ? (
        <PageView
          key={current}
          page={page}
          says={says[current] ?? []}
          display={display}
          conn={conn}
          client={client}
          onBack={() => navigate(null)}
          onError={(e) => {
            handleError(e);
            toast((e as Error).message || "Could not reach Meshly");
          }}
        />
      ) : (
        <Home
          pages={pages}
          display={display}
          conn={conn}
          onOpen={(id) => navigate(id)}
          onUnpair={props.onUnpaired}
          client={client}
        />
      )}
      <Toaster position="bottom-right" />
    </div>
  );
}
