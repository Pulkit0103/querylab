/** Progress a new account makes towards a useful workspace. */
export interface OnboardingProgress {
  connections: number;
  executions: number;
  savedQueries: number;
  /** Members across the user's team workspaces, excluding the user. */
  teammates: number;
}

export type OnboardingStepId = "connect" | "query" | "save" | "invite";

export interface OnboardingStep {
  id: OnboardingStepId;
  title: string;
  description: string;
  done: boolean;
}

export function onboardingSteps(p: OnboardingProgress): OnboardingStep[] {
  return [
    {
      id: "connect",
      title: "Add a database",
      description: "Paste a connection string and test it. Credentials are encrypted at rest.",
      done: p.connections > 0,
    },
    {
      id: "query",
      title: "Run your first query",
      description: "Open the SQL editor and press Ctrl + Enter.",
      done: p.executions > 0,
    },
    {
      id: "save",
      title: "Save a query",
      description: "Press Ctrl + S to keep a query in your library.",
      done: p.savedQueries > 0,
    },
    {
      id: "invite",
      title: "Invite a teammate",
      description: "Create a team workspace and share connections without sharing passwords.",
      done: p.teammates > 0,
    },
  ];
}

/** Fraction of steps done, 0–1. */
export function onboardingProgress(steps: OnboardingStep[]): number {
  return steps.length === 0 ? 1 : steps.filter((s) => s.done).length / steps.length;
}
