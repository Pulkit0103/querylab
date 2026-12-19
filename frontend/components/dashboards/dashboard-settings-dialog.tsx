"use client";

import { useState, type FormEvent } from "react";
import { Loader2 } from "lucide-react";

import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Textarea } from "@/components/ui/textarea";
import type { ApiError } from "@/lib/api-client";
import type { DashboardInput } from "@/types/dashboards";

export const REFRESH_OPTIONS = [
  { value: 0, label: "Off" },
  { value: 60, label: "Every minute" },
  { value: 300, label: "Every 5 minutes" },
  { value: 900, label: "Every 15 minutes" },
  { value: 3600, label: "Every hour" },
];

function SettingsForm({
  initial,
  submitLabel,
  pending,
  error,
  onSubmit,
}: {
  initial: DashboardInput;
  submitLabel: string;
  pending: boolean;
  error: ApiError | null;
  onSubmit: (input: DashboardInput) => void;
}) {
  const [name, setName] = useState(initial.name);
  const [description, setDescription] = useState(initial.description ?? "");
  const [refresh, setRefresh] = useState(initial.refresh_seconds ?? 0);

  const submit = (e: FormEvent) => {
    e.preventDefault();
    onSubmit({ name: name.trim(), description: description.trim() || null, refresh_seconds: refresh || null });
  };

  return (
    <form onSubmit={submit} className="space-y-4">
      <div className="space-y-1.5">
        <Label htmlFor="dashboard-name">Name</Label>
        <Input id="dashboard-name" value={name} onChange={(e) => setName(e.target.value)} maxLength={200} autoFocus />
      </div>
      <div className="space-y-1.5">
        <Label htmlFor="dashboard-description">Description</Label>
        <Textarea
          id="dashboard-description"
          value={description}
          onChange={(e) => setDescription(e.target.value)}
          rows={2}
          maxLength={2000}
          placeholder="What does this dashboard track?"
        />
      </div>
      <div className="space-y-1.5">
        <Label htmlFor="dashboard-refresh">Auto-refresh</Label>
        <Select items={REFRESH_OPTIONS} value={refresh} onValueChange={(v) => typeof v === "number" && setRefresh(v)}>
          <SelectTrigger id="dashboard-refresh" className="w-full">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            {REFRESH_OPTIONS.map((o) => (
              <SelectItem key={o.value} value={o.value}>
                {o.label}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
        <p className="text-xs text-muted-foreground">The default for everyone who opens it; viewers can change it for themselves.</p>
      </div>
      {error && <p className="text-sm text-destructive">{error.message}</p>}
      <DialogFooter>
        <Button type="submit" disabled={pending || !name.trim()} className="gap-1.5 bg-brand text-brand-foreground hover:bg-brand/85">
          {pending && <Loader2 className="size-3.5 animate-spin" />} {submitLabel}
        </Button>
      </DialogFooter>
    </form>
  );
}

export function DashboardSettingsDialog(props: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  title: string;
  submitLabel: string;
  initial: DashboardInput;
  pending: boolean;
  error: ApiError | null;
  onSubmit: (input: DashboardInput) => void;
}) {
  return (
    <Dialog open={props.open} onOpenChange={props.onOpenChange}>
      <DialogContent className="sm:max-w-md">
        <DialogHeader>
          <DialogTitle>{props.title}</DialogTitle>
          <DialogDescription>Dashboards are shared with everyone in the workspace.</DialogDescription>
        </DialogHeader>
        {props.open && (
          <SettingsForm
            initial={props.initial}
            submitLabel={props.submitLabel}
            pending={props.pending}
            error={props.error}
            onSubmit={props.onSubmit}
          />
        )}
      </DialogContent>
    </Dialog>
  );
}
