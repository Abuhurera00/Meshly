import type { PageSummary } from "@meshly/protocol";
import { ago } from "./time";
import { cn } from "@/lib/utils";

export function PageList(props: {
  pages: PageSummary[];
  current: string | null;
  unread: Set<string>;
  pending: Record<string, number>;
  onOpen: (id: string) => void;
  dense?: boolean;
}) {
  return (
    <ul className="grid gap-px" aria-label="Pages">
      {props.pages.map((p) => {
        const active = p.id === props.current;
        const unread = props.unread.has(p.id);
        const waiting = props.pending[p.id] ?? 0;
        return (
          <li key={p.id}>
            <button
              onClick={() => props.onOpen(p.id)}
              aria-current={active ? "page" : undefined}
              className={cn(
                "group flex w-full items-center gap-3 rounded-md px-2.5 text-left transition-colors outline-none",
                "focus-visible:ring-ring/50 focus-visible:ring-[3px]",
                props.dense ? "h-9" : "h-14 px-3",
                active ? "bg-accent text-accent-foreground" : "hover:bg-accent/60",
              )}
            >
              <span
                className={cn(
                  "size-1.5 shrink-0 rounded-full",
                  unread ? "bg-primary" : "bg-transparent",
                )}
                aria-hidden="true"
              />
              <span className="min-w-0 flex-1">
                <span className={cn("block truncate text-sm", unread || active ? "font-medium" : "text-foreground/85")}>
                  {p.title}
                </span>
                {!props.dense && waiting > 0 && (
                  <span className="text-muted-foreground block text-xs">Waiting for the agent</span>
                )}
              </span>
              {waiting > 0 && (
                <span
                  className="bg-warning/15 text-warning rounded px-1.5 font-mono text-[11px] leading-5 tabular-nums"
                  title={`${waiting} not yet received by the agent`}
                >
                  {waiting}
                </span>
              )}
              <span className="text-muted-foreground shrink-0 text-xs tabular-nums">{ago(p.updated_at)}</span>
              {unread && <span className="sr-only">(new)</span>}
            </button>
          </li>
        );
      })}
    </ul>
  );
}
