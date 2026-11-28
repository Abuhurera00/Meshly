import { useEffect, useState } from "react";
import { Bell, ChevronsUpDown, MonitorSmartphone, Unlink } from "lucide-react";
import type { Display } from "@meshly/protocol";
import type { Conn } from "./Shell";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import {
  DropdownMenu,
  DropdownMenuCheckboxItem,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { cn } from "@/lib/utils";

const connText: Record<Conn, string> = { online: "Connected", connecting: "Connecting…", offline: "Offline" };
const connDot: Record<Conn, string> = {
  online: "bg-success",
  connecting: "bg-warning animate-pulse",
  offline: "bg-destructive",
};

export function ConnDot({ conn, className }: { conn: Conn; className?: string }) {
  return (
    <span className={cn("inline-block size-2 shrink-0 rounded-full", connDot[conn], className)} title={connText[conn]}>
      <span className="sr-only">{connText[conn]}</span>
    </span>
  );
}

function useStoredFlag(key: string): [boolean, (v: boolean) => void] {
  const [v, setV] = useState(() => {
    try {
      return localStorage.getItem(key) === "1";
    } catch {
      return false;
    }
  });
  return [
    v,
    (next) => {
      setV(next);
      try {
        localStorage.setItem(key, next ? "1" : "0");
      } catch {
        /* ignore */
      }
    },
  ];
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

/** This screen: name, connection, and its settings. */
export function ScreenMenu(props: {
  display: Display | null;
  conn: Conn;
  onAddScreen: () => void;
  onUnpair: () => void;
  align?: "start" | "end";
  compact?: boolean;
}) {
  const [keepAwake, setKeepAwake] = useStoredFlag("meshly.keepAwake");
  const [confirm, setConfirm] = useState(false);
  const [, rerender] = useState(0);
  useWakeLock(keepAwake);
  const canNotify = "Notification" in window;
  const notifyGranted = canNotify && Notification.permission === "granted";

  return (
    <>
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <button
            className={cn(
              "hover:bg-accent/60 focus-visible:ring-ring/50 flex items-center gap-2.5 rounded-md text-left outline-none focus-visible:ring-[3px]",
              props.compact ? "h-9 px-2" : "h-11 w-full px-2.5",
            )}
          >
            <ConnDot conn={props.conn} />
            {!props.compact && (
              <span className="min-w-0 flex-1">
                <span className="block truncate text-sm font-medium">{props.display?.name ?? "This screen"}</span>
                <span className="text-muted-foreground block text-xs">{connText[props.conn]}</span>
              </span>
            )}
            <ChevronsUpDown className="text-muted-foreground size-4" />
            <span className="sr-only">Screen settings</span>
          </button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align={props.align ?? "start"} className="w-60">
          <DropdownMenuLabel>{props.display?.name ?? "This screen"}</DropdownMenuLabel>
          <DropdownMenuItem onSelect={props.onAddScreen}>
            <MonitorSmartphone /> Add a screen…
          </DropdownMenuItem>
          <DropdownMenuSeparator />
          <DropdownMenuCheckboxItem checked={keepAwake} onCheckedChange={(v) => setKeepAwake(!!v)}>
            Keep screen on
          </DropdownMenuCheckboxItem>
          {canNotify && !notifyGranted && (
            <DropdownMenuItem onSelect={() => void Notification.requestPermission().then(() => rerender((n) => n + 1))}>
              <Bell /> Allow notifications
            </DropdownMenuItem>
          )}
          <DropdownMenuSeparator />
          <DropdownMenuItem variant="destructive" onSelect={() => setConfirm(true)}>
            <Unlink /> Unpair this screen
          </DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>

      <Dialog open={confirm} onOpenChange={setConfirm}>
        <DialogContent className="sm:max-w-md">
          <DialogHeader>
            <DialogTitle>Unpair this screen?</DialogTitle>
            <DialogDescription>
              It stops showing pages from your agents. To use it again, pair it with a new code.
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
    </>
  );
}
