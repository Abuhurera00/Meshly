import { FormEvent, useEffect, useRef, useState } from "react";
import { Loader2 } from "lucide-react";
import { REGEXP_ONLY_DIGITS } from "input-otp";
import type { Display } from "@meshly/protocol";
import { pair } from "./api";
import { Wordmark } from "./Logo";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { InputOTP, InputOTPGroup, InputOTPSeparator, InputOTPSlot } from "@/components/ui/input-otp";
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
  const [code, setCode] = useState(props.initialCode.replace(/\D/g, "").slice(0, 6));
  const [name, setName] = useState(guessName);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const autoTried = useRef(false);

  async function submit(e?: FormEvent, value = code) {
    e?.preventDefault();
    if (value.length !== 6) return;
    setBusy(true);
    setError(null);
    try {
      const res = await pair(value, name);
      props.onPaired(res.token, res.display);
    } catch (err) {
      setError((err as Error).message);
      setCode("");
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
    <div className="flex h-full flex-col overflow-y-auto">
      <header className="flex h-14 items-center px-5 pt-[env(safe-area-inset-top)]">
        <Wordmark />
      </header>
      <main className="flex flex-1 items-start justify-center px-5 pt-8 pb-16 sm:items-center sm:pt-0">
        <form className="w-full max-w-sm space-y-8" onSubmit={submit}>
          <div className="space-y-2">
            <h1 className="text-2xl font-semibold tracking-tight">Pair this screen</h1>
            <p className="text-muted-foreground text-[15px] leading-relaxed">
              On the computer running Meshly, run <code>meshly pair</code> or choose <b>Add a screen</b>, then enter the
              6-digit code. Scanning the QR code pairs automatically.
            </p>
          </div>

          <div className="space-y-2.5">
            <Label htmlFor="code">Pairing code</Label>
            <InputOTP
              id="code"
              maxLength={6}
              pattern={REGEXP_ONLY_DIGITS}
              inputMode="numeric"
              autoComplete="one-time-code"
              value={code}
              onChange={(v) => {
                setCode(v);
                setError(null);
              }}
              onComplete={(v: string) => void submit(undefined, v)}
              autoFocus={!props.initialCode}
              aria-invalid={!!error}
              disabled={busy}
            >
              <InputOTPGroup>
                <InputOTPSlot index={0} aria-invalid={!!error} />
                <InputOTPSlot index={1} aria-invalid={!!error} />
                <InputOTPSlot index={2} aria-invalid={!!error} />
              </InputOTPGroup>
              <InputOTPSeparator />
              <InputOTPGroup>
                <InputOTPSlot index={3} aria-invalid={!!error} />
                <InputOTPSlot index={4} aria-invalid={!!error} />
                <InputOTPSlot index={5} aria-invalid={!!error} />
              </InputOTPGroup>
            </InputOTP>
            {error && <p className="text-destructive text-sm">{error}</p>}
          </div>

          <div className="space-y-2.5">
            <Label htmlFor="name">Name for this screen</Label>
            <Input id="name" value={name} onChange={(e) => setName(e.target.value)} maxLength={60} className="h-10" />
            <p className="text-muted-foreground text-xs">Agents can send pages to a screen by this name.</p>
          </div>

          <Button size="lg" className="w-full" disabled={busy || code.length !== 6}>
            {busy && <Loader2 className="animate-spin" />}
            {busy ? "Pairing…" : "Pair screen"}
          </Button>
        </form>
      </main>
    </div>
  );
}
