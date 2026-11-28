import { useState } from "react";
import type { Display } from "@meshly/protocol";
import { clearSession, loadDisplay, loadToken, saveSession } from "./api";
import { PairScreen } from "./PairScreen";
import { Shell } from "./Shell";

function pairCodeFromHash(): string | null {
  const m = location.hash.match(/pair=(\d{6})/);
  return m ? m[1] : null;
}

export function App() {
  const [session, setSession] = useState<{ token: string; display: Display | null } | null>(() => {
    const token = loadToken();
    return token ? { token, display: loadDisplay() } : null;
  });
  const [initialCode] = useState(pairCodeFromHash);

  if (!session) {
    return (
      <PairScreen
        initialCode={initialCode ?? ""}
        onPaired={(token, display) => {
          saveSession(token, display);
          history.replaceState(null, "", "#/");
          setSession({ token, display });
        }}
      />
    );
  }

  return (
    <Shell
      token={session.token}
      display={session.display}
      onUnpaired={() => {
        clearSession();
        setSession(null);
      }}
    />
  );
}
