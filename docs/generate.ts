import { transformFileSync, type PluginItem } from "@babel/core";
import plugin, { type Rule } from "@stylexjs/babel-plugin";
import * as stylex from "@stylexjs/stylex";
import type * as Sheet from "./styles";

const result = transformFileSync("styles.ts", {
  plugins: [[plugin, { dev: false, runtimeInjection: false }] as unknown as PluginItem],
});
if (!result?.code) throw new Error("StyleX compilation failed");
const { stylex: rules } = result.metadata as { stylex?: Rule[] };
if (!rules?.length) throw new Error("StyleX produced no rules");
const modulePath = "./.site/styles.js";
await Bun.write(modulePath, result.code);
await Bun.write(".site/style.css", plugin.processStylexRules(rules));
const { styles, marker }: typeof Sheet = await import(modulePath);

const template = await Bun.file("template.html").text();
const html = new HTMLRewriter()
  .on("[class]", {
    element(el) {
      const names = el.getAttribute("class")!;
      const classes = names.split(" ").map((name) => {
        if (!Object.hasOwn(styles, name)) throw new Error("Unknown style: " + name);
        return styles[name as keyof typeof styles];
      });
      const props = stylex.props(...classes, el.tagName === "details" && marker);
      el.setAttribute("class", names + " " + (props.className ?? ""));
    },
  })
  .transform(template);
await Bun.write("index.html", html);
