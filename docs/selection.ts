import * as Effect from "effect/Effect";
import * as Ref from "effect/Ref";

type Selection = {
  readonly selected: ReadonlySet<string>;
  readonly cleared: boolean;
};

export function createSelection(ids: readonly string[]) {
  const state = Effect.runSync(
    Ref.make<Selection>({
      selected: new Set(ids),
      cleared: false,
    }),
  );

  return {
    read: Ref.get(state),
    select: (keys: readonly string[], checked: boolean) =>
      Ref.updateAndGet(state, (current) => {
        if (current.cleared) return current;
        const selected = new Set(current.selected);
        for (const key of keys) {
          if (checked) selected.add(key);
          else selected.delete(key);
        }
        return { selected, cleared: false };
      }),
    toggleCleanup: Ref.updateAndGet(state, (current) =>
      current.selected.size === 0
        ? current
        : { ...current, cleared: !current.cleared },
    ),
  };
}
