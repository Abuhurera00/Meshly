import type { Conn } from "./Shell";
import { Badge } from "@/components/ui/badge";
import { cn } from "@/lib/utils";

const dot: Record<Conn, string> = {
  online: "bg-success",
  connecting: "bg-warning animate-pulse",
  offline: "bg-destructive",
};

const text: Record<Conn, string> = {
  online: "Connected",
  connecting: "Connecting…",
  offline: "Offline",
};

export function ConnBadge(props: { conn: Conn; label?: string; compact?: boolean }) {
  return (
    <Badge variant="outline" className="text-muted-foreground h-7 gap-2 px-2.5 font-normal" title={text[props.conn]}>
      <span className={cn("size-2 rounded-full", dot[props.conn])} />
      {!props.compact && (props.label ?? text[props.conn])}
      <span className="sr-only">{text[props.conn]}</span>
    </Badge>
  );
}
