import { FormEvent, useEffect, useRef, useState } from "react";
import { Loader2, MonitorSmartphone } from "lucide-react";
import type { Display } from "@meshly/protocol";
import { pair } from "./api";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";

function guessName(): string {
  const ua = navigator.userAgent;
  if (/iPad/.test(ua)) return "iPad";
  if (/iPhone/.test(ua)) return "iPhone";
  if (/Android/.test(ua)) return /Mobile/.test(ua) ? "Android phone" : "Android tablet";
  if (/Mac/.test(ua)) return "Mac";
  if (/Windows/.test(ua)) return "Windows PC";
  if (/Linux/.test(ua)) return "Linux";
  return "Screen";
}

export function PairScreen(props: { initialCode: string; onPaired: (token: string, display: Display) => void }) {
  const [code, setCode] = useState(props.initialCode);
  const [name, setName] = useState(guessName);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const autoTried = useRef(false);
  const digits = code.replace(/\D/g, "");

  async function submit(e?: FormEvent) {
    e?.preventDefault();
    setBusy(true);
    setError(null);
    try {
      const res = await pair(code.replace(/\D/g, ""), name);
      props.onPaired(res.token, res.display);
    } catch (err) {
      setError((err as Error).message);
    } finally {
      setBusy(false);
    }
  }

  // A pairing link carries the code: pair in one step.
  useEffect(() => {
    if (props.initialCode && !autoTried.current) {
      autoTried.current = true;
      void submit();
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  return (
    <div className="grid min-h-full place-items-center px-4 py-8">
      <Card className="w-full max-w-sm">
        <CardHeader>
          <div className="bg-primary/10 text-primary mb-2 grid size-12 place-items-center rounded-xl">
            <MonitorSmartphone className="size-6" />
          </div>
          <CardTitle className="text-xl">Pair this screen</CardTitle>
          <CardDescription>
            On the computer running Meshly, run <code>meshly pair</code>, then enter the code it shows or scan its QR
            code.
          </CardDescription>
        </CardHeader>
        <CardContent>
          <form className="grid gap-5" onSubmit={submit}>
            <div className="grid gap-2">
              <Label htmlFor="code">Code</Label>
              <Input
                id="code"
                inputMode="numeric"
                autoComplete="one-time-code"
                maxLength={7}
                placeholder="123456"
                value={code}
                onChange={(e) => setCode(e.target.value)}
                autoFocus={!props.initialCode}
                className="h-14 text-center font-mono text-2xl tracking-[0.4em] md:text-2xl"
                aria-invalid={!!error}
              />
            </div>
            <div className="grid gap-2">
              <Label htmlFor="name">Name for this screen</Label>
              <Input id="name" value={name} onChange={(e) => setName(e.target.value)} maxLength={60} />
            </div>
            {error && <p className="text-destructive text-sm">{error}</p>}
            <Button size="lg" disabled={busy || digits.length !== 6}>
              {busy && <Loader2 className="animate-spin" />}
              {busy ? "Pairing…" : "Pair"}
            </Button>
          </form>
        </CardContent>
      </Card>
    </div>
  );
}
