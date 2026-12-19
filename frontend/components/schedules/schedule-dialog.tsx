"use client";

import { useState, type FormEvent } from "react";
import { Loader2 } from "lucide-react";

import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { useSavedQueries } from "@/hooks/use-library";
import { useCreateSchedule, useUpdateSchedule } from "@/hooks/use-schedules";
import { CONDITIONS, describeTiming, destinationProblem, FREQUENCIES, needsThreshold, WEEKDAYS } from "@/lib/schedules";
import type { Condition, Destination, Frequency, Schedule, ScheduleInput } from "@/types/schedules";

const DESTINATIONS: { value: Destination; label: string }[] = [
  { value: "slack", label: "Slack" },
  { value: "webhook", label: "Webhook (JSON)" },
];
const HOURS = Array.from({ length: 24 }, (_, h) => ({ value: h, label: `${String(h).padStart(2, "0")}:00 UTC` }));
const MINUTES = [0, 5, 10, 15, 20, 30, 45].map((m) => ({ value: m, label: `:${String(m).padStart(2, "0")}` }));

function Field({ id, label, children, hint }: { id: string; label: string; children: React.ReactNode; hint?: React.ReactNode }) {
  return (
    <div className="space-y-1.5">
      <Label htmlFor={id}>{label}</Label>
      {children}
      {hint && <p className="text-xs text-muted-foreground">{hint}</p>}
    </div>
  );
}

function ScheduleForm({ editing, onDone }: { editing: Schedule | null; onDone: () => void }) {
  const saved = useSavedQueries({});
  const create = useCreateSchedule();
  const update = useUpdateSchedule();
  const queries = (saved.data ?? []).filter((q) => q.connection_id);

  const [queryId, setQueryId] = useState(editing?.saved_query_id ?? "");
  const [name, setName] = useState(editing?.name ?? "");
  const [frequency, setFrequency] = useState<Frequency>(editing?.frequency ?? "daily");
  const [hour, setHour] = useState(editing?.hour ?? 9);
  const [minute, setMinute] = useState(editing?.minute ?? 0);
  const [weekday, setWeekday] = useState(editing?.weekday ?? 0);
  const [condition, setCondition] = useState<Condition>(editing?.condition ?? "always");
  const [threshold, setThreshold] = useState(editing?.threshold?.toString() ?? "");
  const [destination, setDestination] = useState<Destination>(editing?.destination ?? "slack");
  const [url, setUrl] = useState("");
  const [enabled, setEnabled] = useState(editing?.enabled ?? true);
  const [touched, setTouched] = useState(false);

  const urlProblem = editing && !url ? null : destinationProblem(url);
  const thresholdValue = threshold.trim() === "" ? null : Number(threshold);
  const thresholdProblem =
    needsThreshold(condition) && (thresholdValue === null || !Number.isFinite(thresholdValue)) ? "Enter a number." : null;
  const mutation = editing ? update : create;
  const error = mutation.error;

  const submit = (e: FormEvent) => {
    e.preventDefault();
    setTouched(true);
    if (!queryId || !name.trim() || urlProblem || thresholdProblem) return;
    const body: ScheduleInput = {
      saved_query_id: queryId,
      name: name.trim(),
      frequency,
      hour,
      minute,
      weekday,
      condition,
      threshold: needsThreshold(condition) ? thresholdValue : null,
      destination,
      enabled,
      ...(url.trim() ? { destination_url: url.trim() } : {}),
    };
    if (editing) update.mutate({ id: editing.id, body }, { onSuccess: onDone });
    else create.mutate(body, { onSuccess: onDone });
  };

  return (
    <form onSubmit={submit} className="space-y-4" noValidate>
      <Field id="schedule-query" label="Saved query">
        <Select
          items={queries.map((q) => ({ value: q.id, label: q.name }))}
          value={queryId || null}
          onValueChange={(v) => {
            if (!v) return;
            setQueryId(String(v));
            if (!name) setName(queries.find((q) => q.id === v)?.name ?? "");
          }}
          disabled={!!editing}
        >
          <SelectTrigger id="schedule-query" className="w-full" aria-invalid={touched && !queryId}>
            <SelectValue placeholder={saved.isPending ? "Loading…" : "Choose a saved query"} />
          </SelectTrigger>
          <SelectContent>
            {queries.map((q) => (
              <SelectItem key={q.id} value={q.id}>
                {q.name}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
        {!saved.isPending && queries.length === 0 && (
          <p className="text-xs text-muted-foreground">Save a query with a connection first.</p>
        )}
      </Field>
      <Field id="schedule-name" label="Name">
        <Input id="schedule-name" value={name} onChange={(e) => setName(e.target.value)} maxLength={200} aria-invalid={touched && !name.trim()} />
      </Field>

      <div className="grid grid-cols-3 gap-3">
        <Field id="schedule-frequency" label="Runs">
          <Select items={FREQUENCIES} value={frequency} onValueChange={(v) => v && setFrequency(v as Frequency)}>
            <SelectTrigger id="schedule-frequency" className="w-full">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {FREQUENCIES.map((f) => (
                <SelectItem key={f.value} value={f.value}>
                  {f.label}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </Field>
        {frequency === "weekly" && (
          <Field id="schedule-weekday" label="On">
            <Select
              items={WEEKDAYS.map((d, i) => ({ value: i, label: d }))}
              value={weekday}
              onValueChange={(v) => typeof v === "number" && setWeekday(v)}
            >
              <SelectTrigger id="schedule-weekday" className="w-full">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {WEEKDAYS.map((d, i) => (
                  <SelectItem key={d} value={i}>
                    {d}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </Field>
        )}
        {frequency !== "hourly" && (
          <Field id="schedule-hour" label="At">
            <Select items={HOURS} value={hour} onValueChange={(v) => typeof v === "number" && setHour(v)}>
              <SelectTrigger id="schedule-hour" className="w-full">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {HOURS.map((h) => (
                  <SelectItem key={h.value} value={h.value}>
                    {h.label}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </Field>
        )}
        <Field id="schedule-minute" label="Minute">
          <Select items={MINUTES} value={minute} onValueChange={(v) => typeof v === "number" && setMinute(v)}>
            <SelectTrigger id="schedule-minute" className="w-full">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {MINUTES.map((m) => (
                <SelectItem key={m.value} value={m.value}>
                  {m.label}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </Field>
      </div>
      <p className="-mt-2 text-xs text-muted-foreground">{describeTiming({ frequency, hour, minute, weekday })}</p>

      <div className="grid grid-cols-[1fr_8rem] gap-3">
        <Field id="schedule-condition" label="Send">
          <Select items={CONDITIONS} value={condition} onValueChange={(v) => v && setCondition(v as Condition)}>
            <SelectTrigger id="schedule-condition" className="w-full">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {CONDITIONS.map((c) => (
                <SelectItem key={c.value} value={c.value}>
                  {c.label}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </Field>
        {needsThreshold(condition) && (
          <Field id="schedule-threshold" label="Threshold">
            <Input
              id="schedule-threshold"
              inputMode="decimal"
              value={threshold}
              onChange={(e) => setThreshold(e.target.value)}
              aria-invalid={touched && !!thresholdProblem}
            />
          </Field>
        )}
      </div>

      <div className="grid grid-cols-[12rem_1fr] gap-3">
        <Field id="schedule-destination" label="Deliver to">
          <Select items={DESTINATIONS} value={destination} onValueChange={(v) => v && setDestination(v as Destination)}>
            <SelectTrigger id="schedule-destination" className="w-full">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {DESTINATIONS.map((d) => (
                <SelectItem key={d.value} value={d.value}>
                  {d.label}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </Field>
        <Field id="schedule-url" label="URL">
          <Input
            id="schedule-url"
            value={url}
            onChange={(e) => setUrl(e.target.value)}
            placeholder={editing ? `Unchanged (${editing.destination_host})` : "https://hooks.slack.com/services/…"}
            autoComplete="off"
            spellCheck={false}
            aria-invalid={touched && !!urlProblem}
          />
        </Field>
      </div>
      <p className="-mt-2 text-xs text-muted-foreground">
        The URL is encrypted and never shown again. The query runs read-only, as you, with your access.
      </p>

      <label className="flex items-center justify-between rounded-lg border px-3 py-2 text-sm">
        Enabled
        <Switch checked={enabled} onCheckedChange={setEnabled} aria-label="Enabled" />
      </label>

      {touched && (urlProblem || thresholdProblem) && (
        <p className="text-sm text-destructive">{urlProblem ?? thresholdProblem}</p>
      )}
      {error && <p className="text-sm text-destructive">{error.message}</p>}
      <DialogFooter>
        <Button type="submit" disabled={mutation.isPending} className="gap-1.5 bg-brand text-brand-foreground hover:bg-brand/85">
          {mutation.isPending && <Loader2 className="size-3.5 animate-spin" />} {editing ? "Save schedule" : "Create schedule"}
        </Button>
      </DialogFooter>
    </form>
  );
}

export function ScheduleDialog({ open, onOpenChange, editing }: { open: boolean; onOpenChange: (o: boolean) => void; editing: Schedule | null }) {
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-xl">
        <DialogHeader>
          <DialogTitle>{editing ? "Edit schedule" : "New schedule"}</DialogTitle>
          <DialogDescription>Run a saved query on a timetable and send the result to Slack or a webhook.</DialogDescription>
        </DialogHeader>
        {open && <ScheduleForm key={editing?.id ?? "new"} editing={editing} onDone={() => onOpenChange(false)} />}
      </DialogContent>
    </Dialog>
  );
}
