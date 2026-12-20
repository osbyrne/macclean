import { expect, test } from "bun:test";
import * as Effect from "effect/Effect";
import { createSelection } from "./selection";

test("cleanup locks a partial selection and reset preserves it", () => {
  const state = createSelection(["a", "b"]);
  const partial = Effect.runSync(state.select(["b"], false));
  expect(partial.selected).toEqual(new Set(["a"]));
  const cleared = Effect.runSync(state.toggleCleanup);
  expect(cleared.cleared).toBe(true);
  expect(Effect.runSync(state.select(["a"], false))).toEqual(cleared);
  expect(Effect.runSync(state.toggleCleanup)).toEqual(partial);
});

test("empty selection cannot be cleaned and can be reselected", () => {
  const ids = ["a", "b"];
  const state = createSelection(ids);
  Effect.runSync(state.select(ids, false));
  expect(Effect.runSync(state.toggleCleanup).cleared).toBe(false);
  expect(Effect.runSync(state.select(ids, true)).selected).toEqual(
    new Set(ids),
  );
});
