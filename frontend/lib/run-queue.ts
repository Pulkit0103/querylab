import { ApiError } from "@/lib/api-client";

/**
 * Runs async tasks with limited concurrency. Dashboards use it so a board
 * of many widgets stays under the per-user concurrent query limit.
 */
export function createRunQueue(concurrency: number) {
  let active = 0;
  const waiting: (() => void)[] = [];

  const next = () => {
    if (active >= concurrency) return;
    const start = waiting.shift();
    if (start) {
      active += 1;
      start();
    }
  };

  return {
    run<T>(task: () => Promise<T>): Promise<T> {
      return new Promise<T>((resolve, reject) => {
        waiting.push(() => {
          task()
            .then(resolve, reject)
            .finally(() => {
              active -= 1;
              next();
            });
        });
        next();
      });
    },
    get pending() {
      return waiting.length + active;
    },
  };
}

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

/**
 * Retries a request the server rate-limited (429), waiting as long as it
 * asked, at most `attempts` times in all.
 */
export async function withRateLimitRetry<T>(task: () => Promise<T>, attempts = 3, maxWaitMs = 10_000): Promise<T> {
  for (let attempt = 1; ; attempt++) {
    try {
      return await task();
    } catch (err) {
      if (!(err instanceof ApiError) || err.status !== 429 || attempt >= attempts) throw err;
      const secs = (err.details as { retry_after_secs?: number } | undefined)?.retry_after_secs ?? 1;
      await sleep(Math.min(maxWaitMs, Math.max(250, secs * 1000)));
    }
  }
}

/** Shared by every dashboard widget on the page. */
export const widgetQueue = createRunQueue(2);
