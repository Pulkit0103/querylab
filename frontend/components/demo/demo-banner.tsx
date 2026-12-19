"use client";

import { useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { useRouter } from "next/navigation";
import { Sparkles } from "lucide-react";

import { useMe } from "@/hooks/use-auth";
import { api } from "@/lib/api-client";

/**
 * Shown across the app in the shared demo account: what is turned off, that
 * it resets daily, and the way to an account of one's own.
 */
export function DemoBanner() {
  const { data: me } = useMe();
  const qc = useQueryClient();
  const router = useRouter();
  const [leaving, setLeaving] = useState(false);
  if (!me?.demo) return null;

  // Sign out of the demo first, so registering starts a fresh session.
  const signUp = async () => {
    setLeaving(true);
    try {
      await api.post<void>("/api/auth/logout");
    } catch {
      // The session may already be gone; registering works either way.
    }
    qc.clear();
    router.replace("/register");
  };

  return (
    <div
      role="status"
      className="flex shrink-0 flex-wrap items-center gap-x-2 gap-y-1 border-b border-brand/30 bg-brand/10 px-4 py-1.5 text-xs"
    >
      <Sparkles className="size-3.5 shrink-0 text-brand" aria-hidden />
      <span className="min-w-0">
        <strong className="font-semibold">Live demo.</strong> Explore and run read-only queries on a sample company
        database. Shared with other visitors and reset daily; account and connection settings are turned off.
      </span>
      <button
        type="button"
        onClick={signUp}
        disabled={leaving}
        className="ml-auto shrink-0 font-medium text-brand hover:underline disabled:opacity-60"
      >
        Create your free account →
      </button>
    </div>
  );
}
