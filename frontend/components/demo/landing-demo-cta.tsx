"use client";

import { DemoButton } from "@/components/demo/demo-button";
import { useAuthOptions } from "@/hooks/use-account";

/** The landing page's demo button, shown when the server offers a demo. */
export function LandingDemoCta({ className }: { className?: string }) {
  const options = useAuthOptions();
  if (!options.data?.demo) return null;
  return <DemoButton size="lg" variant="outline" className={className} />;
}
