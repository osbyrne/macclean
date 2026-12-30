import * as Cloudflare from "@alchemy.run/cloudflare";
import * as Alchemy from "alchemy";
import * as Effect from "effect/Effect";

export default Alchemy.Stack(
  "macclean",
  {
    providers: Cloudflare.providers(),
    state: process.env.GITHUB_ACTIONS ? Alchemy.localState() : Cloudflare.state(),
  },
  Effect.gen(function* () {
    const stage = yield* Alchemy.Stage;
    const site = yield* Cloudflare.Worker("Site", {
      name: stage === "prod" ? "macclean" : `macclean-${stage}`,
      workersDev: stage !== "prod",
      routes:
        stage === "prod"
          ? [
              { pattern: "osbyrne.me/macclean", zoneId: "0cb5a43c6c2deaef9350d35778c30df4" },
              { pattern: "osbyrne.me/macclean/*", zoneId: "0cb5a43c6c2deaef9350d35778c30df4" },
            ]
          : [],
      assets: { directory: "./dist" },
    });
    return { url: stage === "prod" ? "https://osbyrne.me/macclean/" : site.url };
  }),
);
