import { describe, expect, it } from "vitest";

import { onboardingProgress, onboardingSteps } from "@/lib/onboarding";

describe("onboarding", () => {
  it("starts with nothing done", () => {
    const steps = onboardingSteps({ connections: 0, executions: 0, savedQueries: 0, teammates: 0 });
    expect(steps.map((s) => s.id)).toEqual(["connect", "query", "save", "invite"]);
    expect(steps.every((s) => !s.done)).toBe(true);
    expect(onboardingProgress(steps)).toBe(0);
  });

  it("marks each step from the account's activity", () => {
    const steps = onboardingSteps({ connections: 2, executions: 5, savedQueries: 0, teammates: 0 });
    expect(steps.filter((s) => s.done).map((s) => s.id)).toEqual(["connect", "query"]);
    expect(onboardingProgress(steps)).toBe(0.5);
    const all = onboardingSteps({ connections: 1, executions: 1, savedQueries: 1, teammates: 1 });
    expect(onboardingProgress(all)).toBe(1);
  });
});
