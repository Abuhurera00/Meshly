import { useEffect, useState } from "react";
import QRCode from "qrcode";
import { Check, Copy, Loader2 } from "lucide-react";
import type { PairCode } from "@meshly/protocol";
import type { Api } from "./api";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog";

/** Pair another screen from this one: QR code, link and one-time code. */
export function AddScreen(props: { open: boolean; onOpenChange: (open: boolean) => void; client: Api }) {
  const [code, setCode] = useState<PairCode | null>(null);
  const [qr, setQr] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    if (!props.open) return;
    let cancelled = false;
    setCode(null);
    setQr(null);
    setError(null);
    props.client
      .pairCode()
      .then(async (c) => {
        if (cancelled) return;
        setCode(c);
        setQr(await QRCode.toDataURL(c.url, { margin: 1, width: 240 }));
      })
      .catch((e) => !cancelled && setError((e as Error).message));
    return () => {
      cancelled = true;
    };
  }, [props.open, props.client]);

  const localOnly = code ? /\/\/(localhost|127\.0\.0\.1)[:/]/.test(code.url) : false;
  const minutes = code ? Math.max(1, Math.round((code.expires_at - Date.now()) / 60000)) : 10;

  return (
    <Dialog open={props.open} onOpenChange={props.onOpenChange}>
      <DialogContent className="sm:max-w-sm">
        <DialogHeader>
          <DialogTitle>Add a screen</DialogTitle>
          <DialogDescription>Scan the code with your phone or tablet, or open the link on it.</DialogDescription>
        </DialogHeader>
        {error && <p className="text-destructive text-sm">{error}</p>}
        {!code && !error && (
          <div className="grid h-60 place-items-center">
            <Loader2 className="text-muted-foreground size-6 animate-spin" />
          </div>
        )}
        {code && (
          <div className="grid justify-items-center gap-4">
            {qr && <img src={qr} alt="Pairing QR code" className="size-60 rounded-lg bg-white p-2" />}
            <div className="w-full space-y-1 text-center">
              <div className="text-muted-foreground text-xs">Or open this address on the phone</div>
              <div className="bg-muted rounded-md px-3 py-2 font-mono text-sm break-all select-all">
                {code.url.split("#")[0]}
              </div>
            </div>
            <div className="text-center">
              <div className="text-muted-foreground text-xs">and enter this code</div>
              <div className="font-mono text-3xl tracking-[0.3em]">{code.code}</div>
              <div className="text-muted-foreground text-xs">Works once, for about {minutes} min</div>
            </div>
            <Button
              variant="outline"
              size="sm"
              onClick={() => {
                void navigator.clipboard?.writeText(code.url).then(() => {
                  setCopied(true);
                  setTimeout(() => setCopied(false), 1500);
                });
              }}
            >
              {copied ? <Check /> : <Copy />} {copied ? "Copied" : "Copy link"}
            </Button>
            {localOnly && (
              <p className="text-muted-foreground text-center text-xs">
                Meshly is only reachable from this computer. To pair a phone, run <code>meshly network lan</code> or{" "}
                <code>meshly network tailscale</code> first.
              </p>
            )}
          </div>
        )}
      </DialogContent>
    </Dialog>
  );
}
