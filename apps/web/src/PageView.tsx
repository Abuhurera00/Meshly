import { FormEvent, useEffect, useMemo, useRef, useState } from "react";
import type { Display, FrameToShell, Page, Say, ShellToFrame } from "@meshly/protocol";
import { MAX_MESSAGE_CHARS } from "@meshly/protocol";
import bridgeSource from "@meshly/bridge/bridge.js?raw";
import { ArrowLeft, ArrowUp, Check, Loader2, MessagesSquare, X } from "lucide-react";
import type { Api } from "./api";
import type { Activity, Conn } from "./Shell";
import { LogoMark } from "./Logo";
import { ConnDot } from "./ScreenMenu";
import { ago } from "./time";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/utils";

/** Build the frame document: the agent's HTML with the bridge injected first. */
function buildDocument(page: Page, display: Display | null): string {
  const init = JSON.stringify({
    page: { id: page.id, title: page.title, version: page.version },
    display: display ? { id: display.id, name: display.name } : null,
    state: page.state,
  }).replace(/</g, "\\u003c");
  const bridge = bridgeSource.replace(/<\/script/gi, "<\\/script");
  let inject = `<script>window.__MESHLY_INIT__=${init};</script><script>${bridge}</script>`;
  const html = page.html || "";
  if (!/<meta[^>]+name=["']?viewport/i.test(html)) {
    inject = `<meta name="viewport" content="width=device-width, initial-scale=1">` + inject;
  }
  const head = html.match(/<head[^>]*>/i);
  if (head) return html.replace(head[0], () => head[0] + inject);
  const root = html.match(/<html[^>]*>/i);
  if (root) return html.replace(root[0], () => `${root[0]}<head>${inject}</head>`);
  return `<!doctype html><html><head><meta charset="utf-8">${inject}</head><body>${html}</body></html>`;
}

function hash(s: string): number {
  let h = 0;
  for (let i = 0; i < s.length; i++) h = (Math.imul(31, h) + s.charCodeAt(i)) | 0;
  return h;
}

type ThreadItem =
  | { kind: "say"; id: string; at: number; text: string }
  | { kind: "you"; id: string; at: number; activity: Activity };

function DeliveryBadge({ status }: { status: Activity["status"] }) {
  return status === "received" ? (
    <span className="text-success inline-flex shrink-0 items-center gap-1 text-xs whitespace-nowrap">
      <Check className="size-3.5" /> Agent received
    </span>
  ) : (
    <span className="text-muted-foreground inline-flex shrink-0 items-center gap-1 text-xs whitespace-nowrap">
      <Loader2 className="size-3 animate-spin" /> Waiting for agent
    </span>
  );
}

function Thread(props: { items: ThreadItem[]; onClose: () => void; className?: string }) {
  const end = useRef<HTMLDivElement>(null);
  useEffect(() => end.current?.scrollIntoView({ block: "end" }), [props.items.length]);
  return (
    <aside className={cn("bg-sidebar flex min-h-0 flex-col", props.className)} aria-label="Conversation with the agent">
      <div className="flex h-12 shrink-0 items-center justify-between border-b px-4">
        <span className="text-sm font-medium">Conversation</span>
        <Button variant="ghost" size="icon" className="size-8" onClick={props.onClose} aria-label="Close conversation">
          <X className="size-4" />
        </Button>
      </div>
      <div className="min-h-0 flex-1 space-y-3 overflow-y-auto p-4">
        {props.items.length === 0 && (
          <p className="text-muted-foreground text-sm">Messages from the agent and what you send appear here.</p>
        )}
        {props.items.map((it) =>
          it.kind === "say" ? (
            <div key={it.id} className="flex gap-2.5">
              <LogoMark className="mt-0.5 size-5 shrink-0" />
              <div className="min-w-0">
                <div className="text-sm leading-relaxed whitespace-pre-wrap">{it.text}</div>
                <div className="text-muted-foreground mt-0.5 text-xs">Agent · {ago(it.at)}</div>
              </div>
            </div>
          ) : (
            <div key={it.id} className="flex flex-col items-end">
              <div className="bg-primary/12 text-foreground max-w-[85%] rounded-lg rounded-br-sm px-3 py-2 text-sm">
                {it.activity.label}
              </div>
              <div className="mt-1">
                <DeliveryBadge status={it.activity.status} />
              </div>
            </div>
          ),
        )}
        <div ref={end} />
      </div>
    </aside>
  );
}

export function PageView(props: {
  page: Page | undefined;
  says: Say[];
  activity: Activity[];
  display: Display | null;
  conn: Conn;
  client: Api;
  wide: boolean;
  onBack: () => void;
  onError: (e: unknown) => void;
}) {
  const { page, client } = props;
  const frame = useRef<HTMLIFrameElement>(null);
  const [text, setText] = useState("");
  const [sending, setSending] = useState(false);
  const [threadOpen, setThreadOpen] = useState(false);
  const [dismissedSay, setDismissedSay] = useState<string | null>(null);
  const stateRef = useRef(page?.state);
  stateRef.current = page?.state;

  // Reload the frame only when the document (HTML/title) changes; state is pushed live.
  const docKey = page ? `${page.id}:${page.title}:${page.html.length}:${hash(page.html)}` : "";
  const srcDoc = useMemo(
    () => (page ? buildDocument(page, props.display) : ""),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [docKey, props.display?.id],
  );

  const post = (msg: ShellToFrame) => frame.current?.contentWindow?.postMessage(msg, "*");

  useEffect(() => {
    if (page) post({ __meshly: 1, type: "state", state: page.state, version: page.version });
  }, [page?.version]); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    if (!page) return;
    const id = page.id;
    const onMessage = (e: MessageEvent) => {
      if (!frame.current || e.source !== frame.current.contentWindow) return;
      const d = e.data as FrameToShell;
      if (!d || d.__meshly !== 1) return;
      if (d.type === "ready") {
        post({ __meshly: 1, type: "state", state: stateRef.current ?? {}, version: 0 });
      } else if (d.type === "upload") {
        client
          .upload(id, d.name, d.mime, d.data)
          .then((file) => post({ __meshly: 1, type: "ack", ref: d.ref, id: file.id, file }))
          .catch((err) => {
            post({ __meshly: 1, type: "error", ref: d.ref, error: String(err?.message ?? err) });
            props.onError(err);
          });
      } else if (d.type === "action" || d.type === "message") {
        const req = d.type === "action" ? client.action(id, d.name, d.payload) : client.message(id, d.text);
        req
          .then((a) => post({ __meshly: 1, type: "ack", ref: d.ref, id: a.id }))
          .catch((err) => {
            post({ __meshly: 1, type: "error", ref: d.ref, error: String(err?.message ?? err) });
            props.onError(err);
          });
      }
    };
    window.addEventListener("message", onMessage);
    return () => window.removeEventListener("message", onMessage);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [page?.id, client]);

  useEffect(() => {
    if (page) document.title = `${page.title} · Meshly`;
    return () => {
      document.title = "Meshly";
    };
  }, [page?.title]); // eslint-disable-line react-hooks/exhaustive-deps

  async function sendMessage(e: FormEvent) {
    e.preventDefault();
    const t = text.trim();
    if (!t || !page) return;
    setSending(true);
    try {
      await client.message(page.id, t);
      setText("");
      requestAnimationFrame(() => window.scrollTo(0, 0));
    } catch (err) {
      props.onError(err);
    } finally {
      setSending(false);
    }
  }

  const thread: ThreadItem[] = useMemo(
    () =>
      [
        ...props.says.map((s) => ({ kind: "say" as const, id: s.id, at: s.created_at, text: s.text })),
        ...props.activity.map((a) => ({ kind: "you" as const, id: a.id, at: a.at, activity: a })),
      ].sort((a, b) => a.at - b.at),
    [props.says, props.activity],
  );

  const latestSay = props.says[props.says.length - 1];
  const showSay =
    !threadOpen && latestSay && latestSay.id !== dismissedSay && Date.now() - latestSay.created_at < 10 * 60_000;
  const lastMine = props.activity[props.activity.length - 1];

  return (
    <div className="flex h-full min-w-0 flex-col">
      <header className="flex h-12 shrink-0 items-center gap-1 border-b px-2 pt-[env(safe-area-inset-top)] md:px-3">
        {!props.wide && (
          <Button variant="ghost" size="icon" className="size-10" onClick={props.onBack} aria-label="All pages">
            <ArrowLeft className="size-5" />
          </Button>
        )}
        <div className="min-w-0 flex-1 px-1">
          <div className="truncate text-sm font-medium" title={page?.title}>
            {page?.title ?? "Loading…"}
          </div>
        </div>
        {page && <span className="text-muted-foreground hidden text-xs sm:inline">Updated {ago(page.updated_at)}</span>}
        {!props.wide && <ConnDot conn={props.conn} className="mx-2" />}
        <Button
          variant={threadOpen ? "secondary" : "ghost"}
          size="sm"
          className="ml-1 h-8"
          onClick={() => setThreadOpen((v) => !v)}
          aria-pressed={threadOpen}
          aria-label="Conversation with the agent"
        >
          <MessagesSquare />
          {thread.length > 0 && <span className="tabular-nums">{thread.length}</span>}
        </Button>
      </header>

      <div className="relative flex min-h-0 flex-1">
        <div className="bg-background relative min-w-0 flex-1">
          {page ? (
            <iframe
              ref={frame}
              className="absolute inset-0 h-full w-full border-0"
              title={page.title}
              srcDoc={srcDoc}
              sandbox="allow-scripts allow-forms allow-modals allow-popups allow-popups-to-escape-sandbox allow-downloads"
              allow="clipboard-write; fullscreen; microphone; camera"
            />
          ) : (
            <div className="bg-background text-muted-foreground absolute inset-0 grid place-items-center">
              <Loader2 className="size-5 animate-spin" />
            </div>
          )}
        </div>
        {threadOpen &&
          (props.wide ? (
            <Thread items={thread} onClose={() => setThreadOpen(false)} className="w-80 shrink-0 border-l" />
          ) : (
            <Thread
              items={thread}
              onClose={() => setThreadOpen(false)}
              className="animate-in slide-in-from-bottom-4 fade-in absolute inset-x-0 bottom-0 h-[70%] rounded-t-xl border-t shadow-2xl"
            />
          ))}
      </div>

      <div className="bg-sidebar shrink-0 border-t pb-[env(safe-area-inset-bottom)]">
        {showSay && (
          <button
            onClick={() => setThreadOpen(true)}
            className="animate-in fade-in slide-in-from-bottom-1 hover:bg-accent/50 flex w-full items-start gap-2.5 border-b px-4 py-2.5 text-left"
          >
            <LogoMark className="mt-0.5 size-4 shrink-0" />
            <span className="min-w-0 flex-1 text-sm leading-snug">{latestSay.text}</span>
            <span
              role="button"
              tabIndex={0}
              aria-label="Dismiss"
              onClick={(e) => {
                e.stopPropagation();
                setDismissedSay(latestSay.id);
              }}
              className="text-muted-foreground hover:text-foreground -m-1 p-1"
            >
              <X className="size-3.5" />
            </span>
          </button>
        )}
        <form className="flex items-center gap-2 px-3 py-2.5" onSubmit={sendMessage}>
          <div className="min-w-0 flex-1">
            <input
              value={text}
              onChange={(e) => setText(e.target.value)}
              placeholder="Message the agent about this page"
              maxLength={MAX_MESSAGE_CHARS}
              aria-label="Message the agent"
              className="bg-background placeholder:text-muted-foreground focus-visible:border-ring focus-visible:ring-ring/40 h-10 w-full rounded-md border px-3 text-[15px] outline-none focus-visible:ring-[3px] md:text-sm"
            />
          </div>
          <Button size="icon" className="size-10 shrink-0" disabled={sending || !text.trim()} aria-label="Send">
            {sending ? <Loader2 className="animate-spin" /> : <ArrowUp className="size-5" />}
          </Button>
        </form>
        {lastMine && (
          <div className="text-muted-foreground flex items-center justify-between gap-3 px-4 pb-2 text-xs">
            <span className="truncate">You · {lastMine.label}</span>
            <DeliveryBadge status={lastMine.status} />
          </div>
        )}
      </div>
    </div>
  );
}
