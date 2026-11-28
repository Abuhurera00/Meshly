---
name: meshly
description: Show the user a live, interactive page on their own screens (desktop, phone, tablet) and get back what they click, submit or type. Use when a visual, tappable or multi-device interface beats a wall of text - reviews, approvals, choices, plans, dashboards, forms, boards, games, step-by-step flows.
---

# Meshly

Meshly puts an HTML page you write on screens the user owns and sends what they
do on it back to you. Pages stay live: you can change their state at any time
and every screen updates instantly, without a reload.

## When to use it

Use a page when interaction or layout matters: choosing between options,
approving a plan, reviewing a diff, filling a form, ranking items, watching
progress, a checklist on a phone, a game. For a plain answer, just reply in chat.

## The loop

1. **Create** a page with a complete HTML document.
2. **Wait** for the user to act.
3. **Respond**: patch the state, replace the HTML, or say something.
4. Repeat until done. Delete the page if it was temporary.

With MCP tools:

```
meshly_create_page { title, html, state, show: "all" }  -> { id }
meshly_wait_for_actions { page_id, timeout_seconds: 120 }
meshly_update_page { id, patch: { status: "Done" } }
meshly_say { id, text: "Saved your choices." }
```

With the CLI (any agent that can run shell commands):

```sh
meshly create -t "Pick a plan" -f page.html --state '{"status":"waiting"}' --show all
meshly wait --page <id> --timeout 120          # prints actions as JSON and acknowledges them
meshly update <id> --patch '{"status":"Done"}'  # live, no reload
meshly update <id> -f page.html                 # replace the HTML (reloads the page)
meshly say <id> "Saved your choices."
meshly displays                                 # which screens are paired / online
meshly pair                                     # if no screen is paired yet: give the user the link/QR
```

If `meshly displays` is empty, ask the user to pair a screen (`meshly pair`
prints a link, a QR code and a one-time code).

## Writing pages

A page is one self-contained HTML document. It runs in a sandboxed frame:
scripts and forms work; it cannot read cookies, local storage or the parent
window. Inline your CSS and JS. Loading libraries from a CDN works when the
screen has internet. Design for phones as well as desktops (fluid layout,
44px tap targets). The bar above the page shows its title and lets the user
type to you, so do not add your own chat box.

### Sending events to the agent — no JavaScript needed

```html
<!-- Any element: click sends the event. data-payload is JSON (optional). -->
<button data-action="approve" data-payload='{"plan":"B"}'>Approve plan B</button>

<!-- Forms: submit sends all fields as an object. data-reset clears after sending. -->
<form data-action="feedback" data-reset>
  <input name="rating" type="range" min="1" max="5">
  <textarea name="comment"></textarea>
  <button>Send</button>
</form>

<!-- Inputs and selects with data-action send { value } on change. -->
<select data-action="pick-env"><option>staging</option><option>prod</option></select>
```

While an event is in flight the element has the `data-meshly-pending`
attribute; after it is recorded it briefly gets `data-meshly-sent`. Style them:
`[data-meshly-pending]{opacity:.6}`.

### Showing state — also no JavaScript needed

The page's `state` (any JSON) is pushed live. Bind to it with attributes
(paths use dots, e.g. `build.progress`):

```html
<h1 data-bind="status"></h1>               <!-- textContent (value for inputs) -->
<p data-show="error" data-bind="error"></p> <!-- hidden unless truthy -->
<p data-hide="done">Working…</p>           <!-- hidden when truthy -->
<li data-class="done:task.done">Task</li>  <!-- toggles class -->

<!-- Lists: repeat the template for each array item. Inside, paths are relative
     to the item ("." is the item itself, $index its position). Clicking a
     data-action inside an item adds { index, item } to the payload. -->
<ul data-each="todos">
  <template><li><span data-bind="title"></span>
    <button data-action="toggle">✓</button></li></template>
</ul>
```

`data-each` blocks cannot be nested.

### Files and images

- **From the person:** `<input type="file">` inside a `data-action` form (or with
  its own `data-action`) uploads the file. Your action payload then holds
  `{ id, name, mime, size, url }` instead of the file. Save it with
  `meshly_save_file { file_id, path }` or `meshly save <id> <path>`.
- **From you:** add images, CSS or data to a page with
  `meshly_add_asset { page_id, path }` / `meshly asset <page> <file>`, then use
  the returned `url` (e.g. `<img src="/f/fl_...">`). File URLs are unguessable
  links, so they work inside the page without credentials.

### JavaScript API (optional)

```js
meshly.state                        // current state
meshly.onState((state, prev) => {}) // called now and on every update
meshly.send("name", payload)        // -> Promise<{ id }>
meshly.upload(fileOrBlob)           // -> Promise<{ id, name, mime, size, url }>
meshly.message("text")              // send typed text as if from the page bar
meshly.page                         // { id, title, version }
meshly.display                      // { id, name } of this screen
```

## Actions you receive

```json
{ "id": "act_…", "seq": 12, "page_id": "pg_…", "kind": "event",
  "name": "approve", "payload": { "plan": "B" }, "display_id": "dsp_…" }
```

`kind` is `"event"` for page events and `"message"` for text the user typed in
the page bar (`payload.text`). Treat typed messages as the user talking to you.
Delivery is at least once; `id` is stable, so ignore repeats.

## Good practice

- Acknowledge every action visibly: patch the state (e.g. `status`) or `say`
  something, so the user knows you got it.
- Prefer `patch` over replacing HTML; it keeps scroll position and input.
- Keep `state` small and meaningful; render from it with `data-bind`/`data-each`.
- Use `show` only when the page needs attention now; do not steal the screen
  for background updates.
- Never put secrets in pages. Everything on a page is visible on every paired screen.
- If waiting times out, keep working or wait again; the user may be away.
- You may be resumed later by auto-wake with the person's actions in the prompt.
  Respond on the page (patch/say) just as you would live.
