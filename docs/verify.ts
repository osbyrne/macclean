import { Buffer } from "node:buffer";

const site = "https://macclean.osbyrne.workers.dev";
const files = new Bun.Glob("**/*").scanSync({ cwd: "dist", onlyFiles: true });

for (const path of files) {
  const url = new URL(path === "index.html" ? "/" : path, site);
  const expected = await Bun.file(`dist/${path}`).bytes();
  for (let attempt = 1; attempt <= 8; attempt++) {
    try {
      const response = await fetch(url, { signal: AbortSignal.timeout(10000) });
      if (
        !response.ok ||
        !Buffer.from(await response.arrayBuffer()).equals(expected)
      ) {
        throw new Error(
          `Deployment mismatch at ${url} (HTTP ${response.status})`,
        );
      }
      console.log(`Verified ${url}`);
      break;
    } catch (error) {
      if (attempt === 8) throw error;
      await Bun.sleep(5000);
    }
  }
}
