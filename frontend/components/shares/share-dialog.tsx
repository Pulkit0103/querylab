"use client";

import { useState, type FormEvent } from "react";
import { Check, Copy, Link2, Loader2, ShieldCheck } from "lucide-react";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { useCreateShare } from "@/hooks/use-shares";
import type { CreatedShare, ShareKind } from "@/types/shares";

export const EXPIRY_OPTIONS = [
  { value: 1, label: "1 day" },
  { value: 7, label: "7 days" },
  { value: 30, label: "30 days" },
  { value: 90, label: "90 days" },
  { value: 0, label: "Never" },
];

function CreatedLink({ share }: { share: CreatedShare }) {
  const [copied, setCopied] = useState(false);
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(share.url);
      setCopied(true);
      setTimeout(() => setCopied(false), 2000);
    } catch {
      toast.error("Copy failed; select the link and copy it manually.");
    }
  };
  return (
    <div className="space-y-3">
      <div className="flex items-center gap-2">
        <Input readOnly value={share.url} aria-label="Share link" className="font-mono text-xs" onFocus={(e) => e.currentTarget.select()} />
        <Button type="button" variant="outline" size="sm" className="gap-1.5" onClick={copy}>
          {copied ? <Check className="size-3.5 text-success" /> : <Copy className="size-3.5" />} {copied ? "Copied" : "Copy"}
        </Button>
      </div>
      <p className="text-xs text-warning">Copy it now: for safety the link is not shown again. You can revoke it in Settings.</p>
      <p className="flex gap-1.5 text-xs text-muted-foreground">
        <ShieldCheck className="mt-0.5 size-3.5 shrink-0" />
        People with the link see a snapshot taken just now{share.include_sql ? ", with the SQL" : ""}. They cannot run anything on your
        database.
      </p>
    </div>
  );
}

function ShareForm({ kind, targetId, defaultTitle, onCreated }: { kind: ShareKind; targetId: string; defaultTitle: string; onCreated: (s: CreatedShare) => void }) {
  const create = useCreateShare();
  const [title, setTitle] = useState(defaultTitle);
  const [expires, setExpires] = useState(7);
  const [includeSql, setIncludeSql] = useState(false);

  const submit = (e: FormEvent) => {
    e.preventDefault();
    create.mutate(
      {
        kind,
        target_id: targetId,
        title: title.trim() || undefined,
        include_sql: includeSql,
        expires_in_days: expires || null,
      },
      { onSuccess: onCreated },
    );
  };

  return (
    <form onSubmit={submit} className="space-y-4">
      <div className="space-y-1.5">
        <Label htmlFor="share-title">Title</Label>
        <Input id="share-title" value={title} onChange={(e) => setTitle(e.target.value)} maxLength={200} />
      </div>
      <div className="grid grid-cols-2 gap-3">
        <div className="space-y-1.5">
          <Label htmlFor="share-expires">Link expires after</Label>
          <Select items={EXPIRY_OPTIONS} value={expires} onValueChange={(v) => typeof v === "number" && setExpires(v)}>
            <SelectTrigger id="share-expires" className="w-full">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {EXPIRY_OPTIONS.map((o) => (
                <SelectItem key={o.value} value={o.value}>
                  {o.label}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </div>
        <label className="flex items-end gap-2 pb-2 text-sm">
          <Checkbox checked={includeSql} onCheckedChange={(v) => setIncludeSql(v === true)} aria-label="Include the SQL" />
          Include the SQL
        </label>
      </div>
      <p className="text-xs text-muted-foreground">
        The {kind === "dashboard" ? "charts are" : "result is"} captured now (read-only, up to 1,000 rows each). Refresh the
        snapshot later from Settings → Share links.
      </p>
      {create.error && <p className="text-sm text-destructive">{create.error.message}</p>}
      <DialogFooter>
        <Button type="submit" disabled={create.isPending} className="gap-1.5 bg-brand text-brand-foreground hover:bg-brand/85">
          {create.isPending ? <Loader2 className="size-3.5 animate-spin" /> : <Link2 className="size-3.5" />} Create link
        </Button>
      </DialogFooter>
    </form>
  );
}

/** Creates a read-only snapshot link to a saved query or dashboard. */
export function ShareDialog(props: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  kind: ShareKind;
  targetId: string;
  defaultTitle: string;
}) {
  const [created, setCreated] = useState<CreatedShare | null>(null);
  const onOpenChange = (open: boolean) => {
    if (!open) setCreated(null);
    props.onOpenChange(open);
  };
  return (
    <Dialog open={props.open} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>{created ? "Link created" : `Share ${props.kind === "dashboard" ? "dashboard" : "query result"}`}</DialogTitle>
          <DialogDescription>Anyone with the link can view it, without an account.</DialogDescription>
        </DialogHeader>
        {props.open &&
          (created ? (
            <CreatedLink share={created} />
          ) : (
            <ShareForm kind={props.kind} targetId={props.targetId} defaultTitle={props.defaultTitle} onCreated={setCreated} />
          ))}
      </DialogContent>
    </Dialog>
  );
}
