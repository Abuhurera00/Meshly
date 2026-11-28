# @meshly/sdk

TypeScript client for the [Meshly](../../README.md) runtime.

```ts
import { Meshly } from "@meshly/sdk";

const meshly = await Meshly.local(); // reads ~/.meshly
const page = await meshly.createPage({
  title: "Pick a color",
  html: `<button data-action="pick" data-payload='"red"'>Red</button>
         <button data-action="pick" data-payload='"blue"'>Blue</button>
         <p data-bind="picked"></p>`,
  show: "all",
});

for await (const action of meshly.actions({ pageId: page.id })) {
  await meshly.patchState(page.id, { picked: `You picked ${action.payload}` });
}
```
