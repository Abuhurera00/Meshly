import { cn } from "@/lib/utils";

/** The Meshly mark: three connected nodes. */
export function LogoMark({ className }: { className?: string }) {
  return (
    <svg viewBox="0 0 64 64" aria-hidden="true" className={cn("size-6", className)}>
      <rect width="64" height="64" rx="14" className="fill-primary" />
      <g stroke="#fff" strokeWidth="4" strokeLinecap="round" fill="none">
        <path d="M18 44 32 20 46 44Z" />
      </g>
      <g fill="#fff">
        <circle cx="32" cy="20" r="6" />
        <circle cx="18" cy="44" r="6" />
        <circle cx="46" cy="44" r="6" />
      </g>
    </svg>
  );
}

export function Wordmark({ className }: { className?: string }) {
  return (
    <span className={cn("flex items-center gap-2 text-[15px] font-semibold tracking-tight", className)}>
      <LogoMark className="size-5" />
      Meshly
    </span>
  );
}
