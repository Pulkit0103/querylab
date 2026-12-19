"use client";

import type { ComponentProps } from "react";
import { useRouter } from "next/navigation";
import { Loader2, Sparkles } from "lucide-react";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { useDemoLogin } from "@/hooks/use-auth";

/** Signs the visitor in to the shared demo account and opens the editor. */
export function DemoButton({ label = "Try the live demo", ...props }: { label?: string } & ComponentProps<typeof Button>) {
  const router = useRouter();
  const demo = useDemoLogin();
  return (
    <Button
      type="button"
      {...props}
      disabled={demo.isPending || props.disabled}
      onClick={() =>
        demo.mutate(undefined, {
          onSuccess: () => router.replace("/editor"),
          onError: (e) => toast.error(e.status === 404 ? "The demo is not available right now." : e.message),
        })
      }
    >
      {demo.isPending ? <Loader2 className="size-4 animate-spin" /> : <Sparkles className="size-4" />}
      {label}
    </Button>
  );
}
