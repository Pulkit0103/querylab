// @vitest-environment jsdom
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { DemoBanner } from "@/components/demo/demo-banner";
import type { User } from "@/types/api";

vi.mock("next/navigation", () => ({ useRouter: () => ({ replace: vi.fn(), refresh: vi.fn() }) }));

afterEach(cleanup);

const user = (demo: boolean): User => ({
  id: "u",
  email: demo ? "demo@querylab.dev" : "me@example.com",
  display_name: null,
  created_at: "",
  two_factor_enabled: false,
  demo,
});

function renderAs(me: User) {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false, staleTime: Infinity } } });
  qc.setQueryData(["auth", "me"], me);
  return render(
    <QueryClientProvider client={qc}>
      <DemoBanner />
    </QueryClientProvider>,
  );
}

describe("DemoBanner", () => {
  it("explains the demo account and offers sign-up", () => {
    renderAs(user(true));
    expect(screen.getByRole("status").textContent).toContain("Live demo.");
    expect(screen.getByRole("button", { name: /Create your free account/ })).toBeTruthy();
  });

  it("is hidden for regular accounts", () => {
    renderAs(user(false));
    expect(screen.queryByRole("status")).toBeNull();
  });
});
