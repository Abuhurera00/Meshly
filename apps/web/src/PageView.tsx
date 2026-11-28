import { FormEvent, useEffect, useMemo, useRef, useState } from "react";
import type { Display, FrameToShell, Page, Say, ShellToFrame } from "@meshly/protocol";
import { MAX_MESSAGE_CHARS } from "@meshly/protocol";
import bridgeSource from "@meshly/bridge/bridge.js?raw";
import { ArrowLeft, Bot, Loader2, MessageSquareText, SendHorizontal } from "lucide-react";
import type { Api } from "./api";
import { ConnBadge } from "./ConnBadge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import type { Conn } from "./Shell";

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

export function PageView(props: {
  page: Page | undefined;
  says: Say[];
  display: Display | null;
  conn: Conn;
  client: Api;
  onBack: () => void;
  onError: (e: unknown) => void;
}) {
  const { page, client } = props;
  const frame = useRef<HTMLIFrameElement>(null);
  const [text, setText] = useState("");
  const [sending, setSending] = useState(false);
  const [showHistory, setShowHistory] = useState(false);
  const [lastSeenSay, setLastSeenSay] = useState<string | null>(null);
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
    } catch (err) {
      props.onError(err);
    } finally {
      setSending(false);
    }
  }

  const latest = props.says[props.says.length - 1];
  const showLatest = latest && latest.id !== lastSeenSay && Date.now() - latest.created_at < 5 * 60_000;

  return (
    <div className="flex h-full flex-col">
      <header className="bg-card flex items-center gap-1 border-b px-2 pt-[max(0.25rem,env(safe-area-inset-top))] pb-1">
        <Button variant="ghost" size="icon" onClick={props.onBack} aria-label="All pages">
          <ArrowLeft className="size-5" />
        </Button>
        <div className="min-w-0 flex-1 truncate font-semibold" title={page?.title}>
          {page?.title ?? "Loading…"}
        </div>
        <ConnBadge conn={props.conn} compact />
        {props.says.length > 0 && (
          <Button
            variant={showHistory ? "secondary" : "ghost"}
            size="icon"
            onClick={() => setShowHistory((v) => !v)}
            aria-label="Agent messages"
            aria-pressed={showHistory}
          >
            <MessageSquareText className="size-5" />
          </Button>
        )}
      </header>

      <form className="bg-card flex gap-2 border-b p-2" onSubmit={sendMessage}>
        <Input
          value={text}
          onChange={(e) => setText(e.target.value)}
          placeholder="Message the agent about this page…"
          maxLength={MAX_MESSAGE_CHARS}
          aria-label="Message the agent"
        />
        <Button size="icon" disabled={sending || !text.trim()} aria-label="Send">
          {sending ? <Loader2 className="size-5 animate-spin" /> : <SendHorizontal className="size-5" />}
        </Button>
      </form>

      {showLatest && !showHistory && (
        <button
          className="bg-primary/10 hover:bg-primary/15 animate-in slide-in-from-top-1 fade-in flex items-start gap-2 border-b px-4 py-2.5 text-left text-sm"
          onClick={() => setLastSeenSay(latest.id)}
        >
          <Bot className="text-primary mt-0.5 size-4 shrink-0" />
          <span>{latest.text}</span>
        </button>
      )}

      {showHistory && (
        <div className="bg-muted/50 max-h-[40vh] space-y-2 overflow-auto border-b px-4 py-3 text-sm">
          {props.says.map((s) => (
            <p key={s.id} className="flex gap-2">
              <span className="text-muted-foreground shrink-0 tabular-nums">
                {new Date(s.created_at).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}
              </span>
              <span>{s.text}</span>
            </p>
          ))}
        </div>
      )}

      {page ? (
        <iframe
          ref={frame}
          className="w-full flex-1 border-0 bg-white"
          title={page.title}
          srcDoc={srcDoc}
          sandbox="allow-scripts allow-forms allow-modals allow-popups allow-popups-to-escape-sandbox allow-downloads"
          allow="clipboard-write; fullscreen; microphone; camera"
        />
      ) : (
        <div className="text-muted-foreground grid flex-1 place-items-center">
          <Loader2 className="size-6 animate-spin" />
        </div>
      )}
    </div>
  );
}

function hash(s: string): number {
  let h = 0;
  for (let i = 0; i < s.length; i++) h = (Math.imul(31, h) + s.charCodeAt(i)) | 0;
  return h;
}
