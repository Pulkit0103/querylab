"use client";

import { useState, type FormEvent } from "react";
import { Check, Copy, KeyRound, Loader2, Plus, Trash2 } from "lucide-react";
import { toast } from "sonner";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Skeleton } from "@/components/ui/skeleton";
import { useMe } from "@/hooks/use-auth";
import { useApiTokens, useCreateApiToken, useRevokeApiToken, type CreatedToken, type TokenScope } from "@/hooks/use-api-tokens";
import { formatRelativeTime } from "@/lib/format";

export const SCOPES: { value: TokenScope; label: string; description: string }[] = [
  { value: "read", label: "Read", description: "Read connections, schemas, saved queries, history and dashboards." },
  { value: "query", label: "Query", description: "Read, and run, explain, cancel and export queries." },
  { value: "write", label: "Write", description: "Everything you can do, except account security, tokens and access management." },
];
const EXPIRY = [
  { value: 30, label: "30 days" },
  { value: 90, label: "90 days" },
  { value: 365, label: "1 year" },
  { value: 0, label: "Never" },
];

function CopyField({ value, label }: { value: string; label: string }) {
  const [copied, setCopied] = useState(false);
  return (
    <div className="flex items-center gap-2">
      <Input readOnly value={value} aria-label={label} className="font-mono text-xs" onFocus={(e) => e.currentTarget.select()} />
      <Button
        type="button"
        size="sm"
        variant="outline"
        className="gap-1.5"
        onClick={async () => {
          try {
            await navigator.clipboard.writeText(value);
            setCopied(true);
            setTimeout(() => setCopied(false), 2000);
          } catch {
            toast.error("Copy failed; select it and copy manually.");
          }
        }}
      >
        {copied ? <Check className="size-3.5 text-success" /> : <Copy className="size-3.5" />} {copied ? "Copied" : "Copy"}
      </Button>
    </div>
  );
}

function CreateForm({ onCreated }: { onCreated: (t: CreatedToken) => void }) {
  const create = useCreateApiToken();
  const [name, setName] = useState("");
  const [scope, setScope] = useState<TokenScope>("query");
  const [expiry, setExpiry] = useState(90);
  const submit = (e: FormEvent) => {
    e.preventDefault();
    create.mutate({ name: name.trim(), scope, expires_in_days: expiry || null }, { onSuccess: onCreated });
  };
  return (
    <form onSubmit={submit} className="space-y-4">
      <div className="space-y-1.5">
        <Label htmlFor="token-name">Name</Label>
        <Input id="token-name" value={name} onChange={(e) => setName(e.target.value)} placeholder="Nightly report script" maxLength={100} autoFocus />
      </div>
      <fieldset className="space-y-1.5">
        <legend className="text-sm font-medium">Scope</legend>
        <div className="space-y-1.5" role="radiogroup" aria-label="Scope">
          {SCOPES.map((s) => (
            <label key={s.value} className="flex cursor-pointer items-start gap-2 rounded-md border p-2.5 text-sm has-[:checked]:border-brand/50 has-[:checked]:bg-brand/5">
              <input type="radio" name="scope" value={s.value} checked={scope === s.value} onChange={() => setScope(s.value)} className="mt-1 accent-[var(--brand)]" />
              <span>
                <span className="font-medium">{s.label}</span>
                <span className="block text-xs text-muted-foreground">{s.description}</span>
              </span>
            </label>
          ))}
        </div>
      </fieldset>
      <div className="space-y-1.5">
        <Label htmlFor="token-expiry">Expires after</Label>
        <Select items={EXPIRY} value={expiry} onValueChange={(v) => typeof v === "number" && setExpiry(v)}>
          <SelectTrigger id="token-expiry" className="w-40">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            {EXPIRY.map((x) => (
              <SelectItem key={x.value} value={x.value}>
                {x.label}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      </div>
      {create.error && <p className="text-sm text-destructive">{create.error.message}</p>}
      <DialogFooter>
        <Button type="submit" disabled={create.isPending || !name.trim()} className="gap-1.5 bg-brand text-brand-foreground hover:bg-brand/85">
          {create.isPending && <Loader2 className="size-3.5 animate-spin" />} Create token
        </Button>
      </DialogFooter>
    </form>
  );
}

function Created({ token }: { token: CreatedToken }) {
  const origin = typeof window === "undefined" ? "" : window.location.origin;
  const example = `curl -s ${origin}/api/connections \\\n  -H "Authorization: Bearer ${token.secret}"`;
  return (
    <div className="space-y-3">
      <CopyField value={token.secret} label="API token" />
      <p className="text-xs text-warning">Copy it now: it is not shown again. Treat it like a password.</p>
      <div>
        <p className="mb-1 text-xs text-muted-foreground">Try it:</p>
        <pre className="overflow-x-auto rounded-md border bg-muted/40 p-2.5 font-mono text-[11px]">{example}</pre>
      </div>
    </div>
  );
}

/** Settings → personal API tokens for scripts and integrations. */
export function ApiTokensSection() {
  const { data: me } = useMe();
  const tokens = useApiTokens(!me?.demo);
  const revoke = useRevokeApiToken();
  const [open, setOpen] = useState(false);
  const [created, setCreated] = useState<CreatedToken | null>(null);

  if (me?.demo) return null;
  const close = (o: boolean) => {
    setOpen(o);
    if (!o) setCreated(null);
  };

  return (
    <section id="api-tokens" className="scroll-mt-6 rounded-lg border bg-card">
      <div className="flex items-center justify-between gap-3 border-b px-4 py-3">
        <div>
          <h3 className="text-sm font-medium">API tokens</h3>
          <p className="mt-0.5 text-xs text-muted-foreground">
            For scripts and integrations: send <code className="font-mono">Authorization: Bearer ql_pat_…</code>. See the{" "}
            <a href="/api/openapi.json" target="_blank" rel="noreferrer" className="text-brand hover:underline">
              API reference (OpenAPI)
            </a>
            .
          </p>
        </div>
        <Button size="sm" variant="outline" className="gap-1.5" onClick={() => setOpen(true)}>
          <Plus className="size-3.5" /> New token
        </Button>
      </div>
      {tokens.isPending ? (
        <Skeleton className="m-4 h-10" />
      ) : tokens.error ? (
        <p className="p-4 text-sm text-destructive">{tokens.error.message}</p>
      ) : tokens.data.length === 0 ? (
        <p className="p-4 text-sm text-muted-foreground">No tokens yet.</p>
      ) : (
        <ul className="divide-y">
          {tokens.data.map((t) => {
            const expired = !!t.expires_at && new Date(t.expires_at) <= new Date();
            const live = !t.revoked_at && !expired;
            return (
              <li key={t.id} className="flex flex-wrap items-center gap-x-3 gap-y-1 px-4 py-2.5">
                <KeyRound className="size-4 shrink-0 text-muted-foreground" />
                <div className="min-w-0 flex-1">
                  <p className="flex items-center gap-2 text-sm">
                    <span className="truncate">{t.name}</span>
                    <Badge variant="outline" className="text-[10px]">
                      {t.scope}
                    </Badge>
                    {!live && (
                      <Badge variant="outline" className="text-[10px]">
                        {t.revoked_at ? "revoked" : "expired"}
                      </Badge>
                    )}
                  </p>
                  <p className="text-[11px] text-muted-foreground">
                    <code className="font-mono">{t.prefix}…</code> · created {formatRelativeTime(t.created_at)} ·{" "}
                    {t.last_used_at ? `used ${formatRelativeTime(t.last_used_at)}` : "never used"}
                    {t.expires_at && live ? ` · expires ${formatRelativeTime(t.expires_at)}` : ""}
                  </p>
                </div>
                {live && (
                  <Button
                    size="xs"
                    variant="ghost"
                    className="gap-1 hover:text-destructive"
                    onClick={() => {
                      if (window.confirm(`Revoke “${t.name}”? Scripts using it stop working.`)) {
                        revoke.mutate(t.id, { onError: (e) => toast.error(e.message) });
                      }
                    }}
                  >
                    <Trash2 className="size-3" /> Revoke
                  </Button>
                )}
              </li>
            );
          })}
        </ul>
      )}
      <Dialog open={open} onOpenChange={close}>
        <DialogContent className="sm:max-w-lg">
          <DialogHeader>
            <DialogTitle>{created ? "Token created" : "New API token"}</DialogTitle>
            <DialogDescription>A token acts as you, limited to its scope.</DialogDescription>
          </DialogHeader>
          {open && (created ? <Created token={created} /> : <CreateForm onCreated={setCreated} />)}
        </DialogContent>
      </Dialog>
    </section>
  );
}
