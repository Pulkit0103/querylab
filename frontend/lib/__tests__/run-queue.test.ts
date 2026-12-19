import { describe, expect, it, vi } from "vitest";

import { ApiError } from "@/lib/api-client";
import { createRunQueue, withRateLimitRetry } from "@/lib/run-queue";

const deferred = () => {
  let resolve!: () => void;
  const promise = new Promise<void>((r) => (resolve = r));
  return { promise, resolve };
};

describe("createRunQueue", () => {
  it("never runs more tasks at once than allowed, in order", async () => {
    const queue = createRunQueue(2);
    const gates = [deferred(), deferred(), deferred()];
    const started: number[] = [];
    const results = gates.map((g, i) =>
      queue.run(async () => {
        started.push(i);
        await g.promise;
        return i;
      }),
    );
    await Promise.resolve();
    expect(started).toEqual([0, 1]);
    gates[0].resolve();
    await results[0];
    await Promise.resolve();
    expect(started).toEqual([0, 1, 2]);
    gates[1].resolve();
    gates[2].resolve();
    expect(await Promise.all(results)).toEqual([0, 1, 2]);
    expect(queue.pending).toBe(0);
  });

  it("keeps going after a task fails", async () => {
    const queue = createRunQueue(1);
    const failed = queue.run(() => Promise.reject(new Error("boom")));
    const next = queue.run(() => Promise.resolve("ok"));
    await expect(failed).rejects.toThrow("boom");
    await expect(next).resolves.toBe("ok");
  });
});

describe("withRateLimitRetry", () => {
  it("retries rate-limited requests after the advised delay", async () => {
    vi.useFakeTimers();
    const task = vi
      .fn<() => Promise<string>>()
      .mockRejectedValueOnce(new ApiError(429, "rate_limited", "slow down", { retry_after_secs: 1 }))
      .mockResolvedValueOnce("done");
    const result = withRateLimitRetry(task);
    await vi.advanceTimersByTimeAsync(1000);
    await expect(result).resolves.toBe("done");
    expect(task).toHaveBeenCalledTimes(2);
    vi.useRealTimers();
  });

  it("does not retry other errors, and gives up eventually", async () => {
    const other = vi.fn<() => Promise<string>>().mockRejectedValue(new ApiError(400, "sql_error", "bad"));
    await expect(withRateLimitRetry(other)).rejects.toThrow("bad");
    expect(other).toHaveBeenCalledTimes(1);

    vi.useFakeTimers();
    const limited = vi.fn<() => Promise<string>>().mockRejectedValue(new ApiError(429, "rate_limited", "slow", { retry_after_secs: 0 }));
    const result = withRateLimitRetry(limited, 3).catch((e: Error) => e.message);
    await vi.advanceTimersByTimeAsync(2000);
    await expect(result).resolves.toBe("slow");
    expect(limited).toHaveBeenCalledTimes(3);
    vi.useRealTimers();
  });
});
