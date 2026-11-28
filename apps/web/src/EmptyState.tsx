import { MonitorSmartphone } from "lucide-react";
import { Button } from "@/components/ui/button";

/** Shown when no agent has made a page yet. */
export function NoPages(props: { onAddScreen: () => void }) {
  return (
    <div className="mx-auto flex h-full w-full max-w-xl flex-col justify-center gap-8 px-6 py-12">
      <div className="space-y-2">
        <h1 className="text-2xl font-semibold tracking-tight">Ready for your agent</h1>
        <p className="text-muted-foreground">
          This screen is paired. When an agent creates a page, it opens here, and whatever you tap goes straight back to it.
        </p>
      </div>

      <div className="space-y-2">
        <div className="text-muted-foreground text-xs font-medium tracking-wide uppercase">Ask your agent</div>
        <div className="bg-card rounded-lg border px-4 py-3 text-sm">
          “Use Meshly to show me a checklist for this release.”
        </div>
      </div>

      <div className="space-y-2">
        <div className="text-muted-foreground text-xs font-medium tracking-wide uppercase">Or try it from a terminal</div>
        <pre className="bg-card overflow-x-auto rounded-lg border px-4 py-3 font-mono text-[13px] leading-6">
          <span className="text-muted-foreground select-none">$ </span>meshly demo{"\n"}
          <span className="text-muted-foreground select-none">$ </span>meshly integrate claude-code
        </pre>
      </div>

      <div className="flex items-center gap-3">
        <Button variant="outline" onClick={props.onAddScreen}>
          <MonitorSmartphone /> Add a phone or tablet
        </Button>
      </div>
    </div>
  );
}

/** Desktop: pages exist but none is open. */
export function NoSelection(props: { count: number }) {
  return (
    <div className="text-muted-foreground flex h-full items-center justify-center px-6 text-sm">
      {props.count === 1 ? "Select the page on the left." : `Select one of ${props.count} pages on the left.`}
    </div>
  );
}
