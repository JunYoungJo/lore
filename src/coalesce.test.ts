import { describe, expect, it } from "vitest";

import { coalesce } from "@/coalesce";

interface Pending<T> {
  resolve: (value: T) => void;
  reject: (error: unknown) => void;
}

function controlled<T>() {
  const pending: Pending<T>[] = [];
  const run = () => new Promise<T>((resolve, reject) => pending.push({ resolve, reject }));
  return { run, pending };
}

const settle = () => new Promise<void>((resolve) => setTimeout(resolve, 0));

describe("coalesce", () => {
  it("runs once when nothing else asks while it runs", async () => {
    const { run, pending } = controlled<string>();
    const load = coalesce(run);
    const first = load();
    expect(pending).toHaveLength(1);
    pending[0].resolve("a");
    await expect(first).resolves.toBe("a");
    await settle();
    expect(pending).toHaveLength(1);
  });

  it("never runs two at once and runs once more for any number of calls made meanwhile", async () => {
    const { run, pending } = controlled<string>();
    const load = coalesce(run);
    const first = load();
    const second = load();
    const third = load();
    expect(pending).toHaveLength(1);
    pending[0].resolve("old");
    await settle();
    expect(pending).toHaveLength(2);
    pending[1].resolve("new");
    await expect(Promise.all([first, second, third])).resolves.toEqual(["new", "new", "new"]);
    await settle();
    expect(pending).toHaveLength(2);
  });

  it("starts again for a call made after the last run is done", async () => {
    const { run, pending } = controlled<string>();
    const load = coalesce(run);
    const first = load();
    pending[0].resolve("a");
    await expect(first).resolves.toBe("a");
    const later = load();
    expect(pending).toHaveLength(2);
    pending[1].resolve("b");
    await expect(later).resolves.toBe("b");
  });

  it("gives the failure of the last run, and a later call starts again", async () => {
    const { run, pending } = controlled<string>();
    const load = coalesce(run);
    const first = load();
    pending[0].reject(new Error("broken"));
    await expect(first).rejects.toThrow("broken");
    const later = load();
    pending[1].resolve("fine");
    await expect(later).resolves.toBe("fine");
  });

  it("passes over a failed run that a newer call already replaced", async () => {
    const { run, pending } = controlled<string>();
    const load = coalesce(run);
    const first = load();
    const second = load();
    pending[0].reject(new Error("stale"));
    await settle();
    pending[1].resolve("fresh");
    await expect(Promise.all([first, second])).resolves.toEqual(["fresh", "fresh"]);
  });

  it("runs once more for a call made while the extra run is going", async () => {
    const { run, pending } = controlled<number>();
    const load = coalesce(run);
    const first = load();
    load();
    pending[0].resolve(1);
    await settle();
    expect(pending).toHaveLength(2);
    const third = load();
    pending[1].resolve(2);
    await settle();
    expect(pending).toHaveLength(3);
    pending[2].resolve(3);
    await expect(Promise.all([first, third])).resolves.toEqual([3, 3]);
  });
});
