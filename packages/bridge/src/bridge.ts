/*
 * Meshly page bridge.
 *
 * Injected at the top of every page. Runs inside a sandboxed frame with an
 * opaque origin: it has no access to the display's token, cookies or storage.
 * It talks to the display shell only through postMessage, and the shell
 * forwards events to the runtime.
 *
 * This file is compiled as a classic script (no imports/exports).
 */

interface MeshlyInit {
  page: { id: string; title: string; version: number };
  display: { id: string; name: string } | null;
  state: unknown;
}

type StateListener = (state: any, previous: any) => void;

(function () {
  const w = window as any;
  if (w.meshly) return;

  const init: MeshlyInit = w.__MESHLY_INIT__ || {
    page: { id: "", title: "", version: 0 },
    display: null,
    state: {},
  };
  let state: any = init.state ?? {};
  const listeners = new Set<StateListener>();
  const pending = new Map<number, { resolve: (v: any) => void; reject: (e: Error) => void; el?: Element }>();
  let nextRef = 1;

  function post(msg: Record<string, unknown>) {
    window.parent.postMessage({ __meshly: 1, ...msg }, "*");
  }

  function get(obj: any, path: string): any {
    if (path === "." || path === "") return obj;
    let cur = obj;
    for (const key of path.split(".")) {
      if (cur == null) return undefined;
      cur = cur[key];
    }
    return cur;
  }

  function send(name: string, payload?: unknown, el?: Element): Promise<{ id: string }> {
    const ref = nextRef++;
    if (el) el.setAttribute("data-meshly-pending", "");
    return new Promise((resolve, reject) => {
      pending.set(ref, { resolve, reject, el });
      post({ type: "action", ref, name: String(name), payload: payload === undefined ? null : payload });
    });
  }

  interface FileRef {
    id: string;
    name: string;
    mime: string;
    size: number;
    url: string;
  }

  function upload(file: Blob, name?: string): Promise<FileRef> {
    const ref = nextRef++;
    const fileName = name || (file as File).name || "file";
    return file.arrayBuffer().then(
      (data) =>
        new Promise<FileRef>((resolve, reject) => {
          pending.set(ref, {
            resolve: (r: any) => {
              const f = r.file;
              resolve({ id: f.id, name: f.name, mime: f.mime, size: f.size, url: f.url });
            },
            reject,
          });
          window.parent.postMessage(
            { __meshly: 1, type: "upload", ref, name: fileName, mime: file.type || "", data },
            "*",
            [data],
          );
        }),
    );
  }

  function message(text: string): Promise<{ id: string }> {
    const ref = nextRef++;
    return new Promise((resolve, reject) => {
      pending.set(ref, { resolve, reject });
      post({ type: "message", ref, text: String(text) });
    });
  }

  // ---------------------------------------------------------------- binding

  function toText(v: unknown): string {
    if (v == null) return "";
    if (typeof v === "object") return JSON.stringify(v);
    return String(v);
  }

  function bindScope(root: ParentNode, scope: any, isItem = false) {
    // Each element belongs to the nearest repeated item, or to the document.
    const owned = (el: Element) => {
      const item = el.closest("[data-each-item]");
      return isItem ? item === root : item === null;
    };
    const all = (sel: string) =>
      Array.from(root.querySelectorAll<HTMLElement>(sel)).filter(owned);

    all("[data-bind]").forEach((el) => {
      const v = get(scope, el.dataset.bind || ".");
      if (el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement || el instanceof HTMLSelectElement) {
        if (el instanceof HTMLInputElement && el.type === "checkbox") el.checked = !!v;
        else if (document.activeElement !== el) el.value = toText(v);
      } else {
        el.textContent = toText(v);
      }
    });
    all("[data-show]").forEach((el) => {
      el.hidden = !get(scope, el.dataset.show || "");
    });
    all("[data-hide]").forEach((el) => {
      el.hidden = !!get(scope, el.dataset.hide || "");
    });
    all("[data-class]").forEach((el) => {
      // data-class="active:path, done:other.path"
      for (const pair of (el.dataset.class || "").split(",")) {
        const [cls, path] = pair.split(":").map((s) => s.trim());
        if (cls && path) el.classList.toggle(cls, !!get(scope, path));
      }
    });
  }

  function render() {
    // Repeated blocks first: <ul data-each="items"><template><li data-bind=".">…</li></template></ul>
    document.querySelectorAll<HTMLElement>("[data-each]").forEach((host) => {
      const tpl = host.querySelector(":scope > template") as HTMLTemplateElement | null;
      if (!tpl) return;
      const items = get(state, host.dataset.each || "");
      host.querySelectorAll(":scope > [data-each-item]").forEach((n) => n.remove());
      if (!Array.isArray(items)) return;
      items.forEach((item, index) => {
        const frag = tpl.content.cloneNode(true) as DocumentFragment;
        const wrapper = document.createElement(tpl.dataset.tag || "div");
        wrapper.setAttribute("data-each-item", String(index));
        wrapper.style.display = "contents";
        wrapper.appendChild(frag);
        (wrapper as any).__meshlyItem = { item, index };
        bindScope(wrapper, typeof item === "object" && item !== null ? { ...item, $index: index, $item: item } : item, true);
        host.appendChild(wrapper);
      });
    });
    bindScope(document, state);
  }

  function setState(next: any) {
    const prev = state;
    state = next;
    render();
    listeners.forEach((fn) => {
      try {
        fn(state, prev);
      } catch (e) {
        console.error("[meshly] state listener failed", e);
      }
    });
    document.dispatchEvent(new CustomEvent("meshly:state", { detail: { state, previous: prev } }));
  }

  // ----------------------------------------------------------------- events

  function payloadFor(el: HTMLElement): unknown {
    let payload: unknown = null;
    const raw = el.dataset.payload;
    if (raw !== undefined) {
      try {
        payload = JSON.parse(raw);
      } catch {
        payload = raw;
      }
    }
    const itemEl = el.closest("[data-each-item]") as any;
    if (itemEl && itemEl.__meshlyItem) {
      const ctx = itemEl.__meshlyItem;
      if (payload === null) payload = { index: ctx.index, item: ctx.item };
      else if (typeof payload === "object" && !Array.isArray(payload)) payload = { index: ctx.index, ...(payload as object) };
    }
    return payload;
  }

  async function formData(form: HTMLFormElement): Promise<Record<string, unknown>> {
    const out: Record<string, unknown> = {};
    const fd = new FormData(form);
    const entries: [string, unknown][] = [];
    for (const [key, value] of fd.entries()) {
      if (typeof value === "string") entries.push([key, value]);
      else if (value.size > 0) entries.push([key, await upload(value)]);
    }
    entries.forEach(([key, v]) => {
      if (key in out) {
        const cur = out[key];
        out[key] = Array.isArray(cur) ? [...cur, v] : [cur, v];
      } else {
        out[key] = v;
      }
    });
    form.querySelectorAll<HTMLInputElement>('input[type="checkbox"][name]').forEach((cb) => {
      if (!(cb.name in out)) out[cb.name] = false;
      else if (out[cb.name] === "on") out[cb.name] = true;
    });
    return out;
  }

  document.addEventListener("click", (e) => {
    const el = (e.target as Element)?.closest?.("[data-action]") as HTMLElement | null;
    if (!el || el instanceof HTMLFormElement) return;
    if (el instanceof HTMLInputElement || el instanceof HTMLSelectElement || el instanceof HTMLTextAreaElement) return;
    if (el.closest("form[data-action]") && (el as HTMLButtonElement).type === "submit") return;
    e.preventDefault();
    send(el.dataset.action!, payloadFor(el), el).catch(() => {});
  });

  document.addEventListener("change", (e) => {
    const el = e.target as HTMLElement;
    if (!el.dataset || !el.dataset.action || el.closest("form[data-action]") === el) return;
    if (el instanceof HTMLInputElement && el.type === "file") {
      const files = Array.from(el.files || []);
      if (!files.length) return;
      el.setAttribute("data-meshly-pending", "");
      Promise.all(files.map((f) => upload(f)))
        .then((refs) => {
          const extra = payloadFor(el);
          const payload = extra && typeof extra === "object" ? { ...(extra as object), files: refs } : { files: refs };
          return send(el.dataset.action!, payload, el);
        })
        .catch(() => el.setAttribute("data-meshly-failed", ""));
      return;
    }
    if (el instanceof HTMLInputElement || el instanceof HTMLSelectElement || el instanceof HTMLTextAreaElement) {
      const value = el instanceof HTMLInputElement && el.type === "checkbox" ? el.checked : el.value;
      const extra = payloadFor(el);
      const payload = extra && typeof extra === "object" ? { ...(extra as object), value } : { value };
      send(el.dataset.action, payload, el).catch(() => {});
    }
  });

  document.addEventListener("submit", (e) => {
    const form = e.target as HTMLFormElement;
    if (!form.dataset.action) return;
    e.preventDefault();
    const submitter = (e as SubmitEvent).submitter as HTMLButtonElement | null;
    const action = form.dataset.action;
    form.setAttribute("data-meshly-pending", "");
    formData(form)
      .then((data) => {
        if (submitter && submitter.name) data[submitter.name] = submitter.value;
        return send(action, data, form);
      })
      .then(() => {
        if (form.hasAttribute("data-reset")) form.reset();
      })
      .catch(() => {
        form.removeAttribute("data-meshly-pending");
        form.setAttribute("data-meshly-failed", "");
      });
  });

  window.addEventListener("message", (e) => {
    if (e.source !== window.parent) return;
    const d = e.data;
    if (!d || d.__meshly !== 1) return;
    if (d.type === "state") {
      setState(d.state);
    } else if (d.type === "ack" || d.type === "error") {
      const p = pending.get(d.ref);
      if (!p) return;
      pending.delete(d.ref);
      if (p.el) {
        p.el.removeAttribute("data-meshly-pending");
        p.el.setAttribute(d.type === "ack" ? "data-meshly-sent" : "data-meshly-failed", "");
        setTimeout(() => p.el && p.el.removeAttribute("data-meshly-sent"), 1200);
      }
      if (d.type === "ack") p.resolve({ id: d.id, file: d.file });
      else p.reject(new Error(d.error || "failed"));
    }
  });

  w.meshly = {
    get state() {
      return state;
    },
    page: init.page,
    display: init.display,
    send: (name: string, payload?: unknown) => send(name, payload),
    message,
    upload,
    onState(fn: StateListener) {
      listeners.add(fn);
      try {
        fn(state, undefined);
      } catch (e) {
        console.error(e);
      }
      return () => listeners.delete(fn);
    },
    get: (path: string) => get(state, path),
    render,
  };

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", render);
  } else {
    render();
  }
  post({ type: "ready" });
})();
