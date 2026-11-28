import { useEffect, useState } from "react";
import { Bell, ChevronRight, LayoutGrid, Plus, Sparkles, Unlink } from "lucide-react";
import type { Display, PageSummary } from "@meshly/protocol";
import type { Conn } from "./Shell";
import { ConnBadge } from "./ConnBadge";
import { AddScreen } from "./AddScreen";
import type { Api } from "./api";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  DialogTrigger,
} from "@/components/ui/dialog";
import { Label } from "@/components/ui/label";
import { Switch } from "@/components/ui/switch";

function ago(ms: number): string {
  const s = Math.max(0, Math.round((Date.now() - ms) / 1000));
  if (s < 60) return "just now";
  const m = Math.round(s / 60);
  if (m < 60) return `${m} min ago`;
  const h = Math.round(m / 60);
  if (h < 24) return `${h} h ago`;
  return new Date(ms).toLocaleDateString();
}

function useWakeLock(enabled: boolean) {
  useEffect(() => {
    if (!enabled || !("wakeLock" in navigator)) return;
    let lock: any = null;
    const acquire = async () => {
      try {
        lock = await (navigator as any).wakeLock.request("screen");
      } catch {
        /* needs a secure context and a visible page */
      }
    };
    const onVisible = () => document.visibilityState === "visible" && acquire();
    void acquire();
    document.addEventListener("visibilitychange", onVisible);
    return () => {
      document.removeEventListener("visibilitychange", onVisible);
      lock?.release?.();
    };
  }, [enabled]);
}

export function Home(props: {
  pages: PageSummary[];
  display: Display | null;
  conn: Conn;
  onOpen: (id: string) => void;
  onUnpair: () => void;
  client: Api;
}) {
  const [adding, setAdding] = useState(() => location.hash === "#/add");
  useEffect(() => {
    const onHash = () => setAdding(location.hash === "#/add");
    window.addEventListener("hashchange", onHash);
    return () => window.removeEventListener("hashchange", onHash);
  }, []);
  const [keepAwake, setKeepAwake] = useState(() => {
    try {
      return localStorage.getItem("meshly.keepAwake") === "1";
    } catch {
      return false;
    }
  });
  const [, tick] = useState(0);
  useWakeLock(keepAwake);
  useEffect(() => {
    const t = setInterval(() => tick((n) => n + 1), 30000);
    return () => clearInterval(t);
  }, []);

  const canNotify = "Notification" in window && Notification.permission === "default";

  return (
    <div className="mx-auto flex min-h-full max-w-3xl flex-col gap-6 px-4 pt-[max(1rem,env(safe-area-inset-top))] pb-8">
      <header className="flex items-center justify-between gap-3">
        <div className="flex items-center gap-2.5 text-lg font-bold tracking-tight">
          <img src="/favicon.svg" alt="" className="size-7" />
          meshly
        </div>
        <div className="flex items-center gap-2">
          <Button variant="outline" size="sm" onClick={() => (location.hash = "#/add")}>
            <Plus /> Add a screen
          </Button>
          <ConnBadge conn={props.conn} label={props.display?.name ?? "This screen"} />
        </div>
      </header>
      <AddScreen
        open={adding}
        client={props.client}
        onOpenChange={(open) => {
          if (!open) history.replaceState(null, "", "#/");
          setAdding(open);
        }}
      />

      {props.pages.length === 0 ? (
        <Card className="border-dashed text-center">
          <CardHeader className="justify-items-center">
            <div className="bg-primary/10 text-primary mb-1 grid size-12 place-items-center rounded-xl">
              <Sparkles className="size-6" />
            </div>
            <CardTitle className="text-lg">No pages yet</CardTitle>
            <CardDescription>Ask your agent to show you something here, for example:</CardDescription>
          </CardHeader>
          <CardContent className="grid gap-3">
            <p className="italic">“Use Meshly to show me a checklist for this release.”</p>
            <p className="text-muted-foreground text-sm">
              Or run <code>meshly demo</code> on the computer running Meshly.
            </p>
          </CardContent>
        </Card>
      ) : (
        <section className="grid gap-3">
          <h2 className="text-muted-foreground flex items-center gap-2 text-sm font-medium">
            <LayoutGrid className="size-4" /> Pages
          </h2>
          <ul className="grid gap-2.5">
            {props.pages.map((p) => (
              <li key={p.id}>
                <button
                  onClick={() => props.onOpen(p.id)}
                  className="bg-card hover:border-primary/60 hover:bg-accent/40 focus-visible:ring-ring/50 group flex min-h-16 w-full items-center gap-3 rounded-xl border px-4 py-3 text-left shadow-xs transition-colors outline-none focus-visible:ring-[3px]"
                >
                  <div className="min-w-0 flex-1">
                    <div className="truncate font-semibold">{p.title}</div>
                    <div className="text-muted-foreground text-xs">Updated {ago(p.updated_at)}</div>
                  </div>
                  <ChevronRight className="text-muted-foreground size-5 transition-transform group-hover:translate-x-0.5" />
                </button>
              </li>
            ))}
          </ul>
        </section>
      )}

      <footer className="text-muted-foreground mt-auto flex flex-wrap items-center justify-center gap-x-5 gap-y-2 text-sm">
        <div className="flex items-center gap-2">
          <Switch
            id="keep-awake"
            checked={keepAwake}
            onCheckedChange={(v) => {
              setKeepAwake(v);
              try {
                localStorage.setItem("meshly.keepAwake", v ? "1" : "0");
              } catch {
                /* ignore */
              }
            }}
          />
          <Label htmlFor="keep-awake" className="font-normal">
            Keep screen on
          </Label>
        </div>
        {canNotify && (
          <Button
            variant="ghost"
            size="sm"
            onClick={() => Notification.requestPermission().then(() => tick((n) => n + 1))}
          >
            <Bell /> Enable notifications
          </Button>
        )}
        <Dialog>
          <DialogTrigger asChild>
            <Button variant="ghost" size="sm" className="hover:text-destructive">
              <Unlink /> Unpair
            </Button>
          </DialogTrigger>
          <DialogContent>
            <DialogHeader>
              <DialogTitle>Unpair this screen?</DialogTitle>
              <DialogDescription>
                It will stop showing pages from your agents. You will need a new code from <code>meshly pair</code> to
                pair it again.
              </DialogDescription>
            </DialogHeader>
            <DialogFooter>
              <DialogClose asChild>
                <Button variant="outline">Cancel</Button>
              </DialogClose>
              <Button variant="destructive" onClick={props.onUnpair}>
                Unpair
              </Button>
            </DialogFooter>
          </DialogContent>
        </Dialog>
      </footer>
    </div>
  );
}
