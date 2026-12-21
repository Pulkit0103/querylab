"use client";

import { useDeferredValue, useState, type ReactNode } from "react";
import { Ban, Search, ShieldCheck, ShieldHalf, Undo2 } from "lucide-react";
import { toast } from "sonner";

import { EmptyState } from "@/components/common/empty-state";
import { PageContainer } from "@/components/common/page-container";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { useMe } from "@/hooks/use-auth";
import {
  PAGE_SIZE,
  useAdminOverview,
  useAdminUsers,
  useAdminWorkspaces,
  useSetSuspended,
  type AdminUser,
} from "@/hooks/use-admin";
import { formatNumber, formatRelativeTime } from "@/lib/format";

function Tile({ label, value, hint }: { label: string; value: number; hint?: ReactNode }) {
  return (
    <div className="rounded-lg border bg-card px-4 py-3">
      <p className="text-xs text-muted-foreground">{label}</p>
      <p className="mt-1 text-xl font-semibold tracking-tight tabular-nums">{formatNumber(value)}</p>
      {hint && <p className="mt-0.5 text-[11px] text-muted-foreground">{hint}</p>}
    </div>
  );
}

function OverviewTab() {
  const o = useAdminOverview();
  if (o.isPending) return <Skeleton className="h-48" />;
  if (o.error) return <p className="text-sm text-destructive">{o.error.message}</p>;
  const d = o.data;
  return (
    <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
      <Tile label="Users" value={d.users} hint={`${formatNumber(d.users_new_7d)} new in 7 days`} />
      <Tile label="Active users, 7 days" value={d.active_users_7d} hint={`${formatNumber(d.active_users_30d)} in 30 days`} />
      <Tile label="Suspended" value={d.suspended_users} />
      <Tile label="Workspaces" value={d.workspaces} hint={`${formatNumber(d.team_workspaces)} team`} />
      <Tile label="Connections" value={d.connections} />
      <Tile label="Queries, 24 hours" value={d.queries_24h} hint={`${formatNumber(d.queries_7d)} in 7 days`} />
      <Tile label="Failed queries, 7 days" value={d.failed_queries_7d} />
      <Tile label="Saved queries" value={d.saved_queries} />
      <Tile label="Dashboards" value={d.dashboards} />
      <Tile label="Active schedules" value={d.schedules} />
      <Tile label="Active share links" value={d.active_share_links} />
      <Tile label="Active API tokens" value={d.api_tokens} />
    </div>
  );
}

function SearchBox({ value, onChange, label }: { value: string; onChange: (v: string) => void; label: string }) {
  return (
    <div className="relative mb-3 max-w-sm">
      <Search className="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-muted-foreground" />
      <Input value={value} onChange={(e) => onChange(e.target.value)} placeholder={label} aria-label={label} className="pl-8" />
    </div>
  );
}

function Pager({ offset, total, onChange }: { offset: number; total: number; onChange: (o: number) => void }) {
  if (total <= PAGE_SIZE) return null;
  return (
    <div className="mt-3 flex items-center justify-end gap-2 text-xs text-muted-foreground">
      <span>
        {offset + 1}–{Math.min(offset + PAGE_SIZE, total)} of {formatNumber(total)}
      </span>
      <Button size="xs" variant="outline" disabled={offset === 0} onClick={() => onChange(Math.max(0, offset - PAGE_SIZE))}>
        Previous
      </Button>
      <Button size="xs" variant="outline" disabled={offset + PAGE_SIZE >= total} onClick={() => onChange(offset + PAGE_SIZE)}>
        Next
      </Button>
    </div>
  );
}

function UserRow({ user, self }: { user: AdminUser; self: boolean }) {
  const setSuspended = useSetSuspended();
  const suspend = () => {
    const reason = window.prompt(`Suspend ${user.email}? They are signed out at once and cannot sign in.\n\nReason (optional):`);
    if (reason === null) return;
    setSuspended.mutate(
      { id: user.id, suspend: true, reason },
      { onSuccess: () => toast.success(`${user.email} suspended`), onError: (e) => toast.error(e.message) },
    );
  };
  return (
    <li className="flex flex-wrap items-center gap-x-3 gap-y-1 px-4 py-2.5">
      <div className="min-w-0 flex-1">
        <p className="flex flex-wrap items-center gap-1.5 text-sm">
          <span className="truncate">{user.email}</span>
          {user.display_name && <span className="text-muted-foreground">· {user.display_name}</span>}
          {user.is_platform_admin && <Badge variant="outline" className="gap-1 text-[10px]"><ShieldHalf className="size-3" /> admin</Badge>}
          {user.is_demo && <Badge variant="outline" className="text-[10px]">demo</Badge>}
          {user.two_factor && <Badge variant="outline" className="gap-1 text-[10px]"><ShieldCheck className="size-3" /> 2FA</Badge>}
          {user.suspended_at && <Badge variant="destructive" className="text-[10px]">suspended</Badge>}
        </p>
        <p className="text-[11px] text-muted-foreground">
          joined {formatRelativeTime(user.created_at)} · {user.last_active_at ? `active ${formatRelativeTime(user.last_active_at)}` : "no active session"} ·{" "}
          {formatNumber(user.workspaces)} workspaces · {formatNumber(user.queries_30d)} queries in 30 days
          {user.suspended_reason ? ` · reason: ${user.suspended_reason}` : ""}
        </p>
      </div>
      {user.suspended_at ? (
        <Button
          size="xs"
          variant="outline"
          className="gap-1"
          disabled={setSuspended.isPending}
          onClick={() =>
            setSuspended.mutate(
              { id: user.id, suspend: false },
              { onSuccess: () => toast.success(`${user.email} reinstated`), onError: (e) => toast.error(e.message) },
            )
          }
        >
          <Undo2 className="size-3" /> Reinstate
        </Button>
      ) : (
        !self &&
        !user.is_platform_admin && (
          <Button size="xs" variant="ghost" className="gap-1 hover:text-destructive" disabled={setSuspended.isPending} onClick={suspend}>
            <Ban className="size-3" /> Suspend
          </Button>
        )
      )}
    </li>
  );
}

function UsersTab() {
  const { data: me } = useMe();
  const [q, setQ] = useState("");
  const [offset, setOffset] = useState(0);
  const query = useDeferredValue(q.trim());
  const users = useAdminUsers(query, offset);
  return (
    <div>
      <SearchBox value={q} onChange={(v) => { setQ(v); setOffset(0); }} label="Search by email or name" />
      {users.isPending ? (
        <Skeleton className="h-40" />
      ) : users.error ? (
        <p className="text-sm text-destructive">{users.error.message}</p>
      ) : users.data.items.length === 0 ? (
        <p className="text-sm text-muted-foreground">No users match.</p>
      ) : (
        <>
          <ul className="divide-y rounded-lg border bg-card">
            {users.data.items.map((u) => (
              <UserRow key={u.id} user={u} self={u.id === me?.id} />
            ))}
          </ul>
          <Pager offset={offset} total={users.data.total} onChange={setOffset} />
        </>
      )}
    </div>
  );
}

function WorkspacesTab() {
  const [q, setQ] = useState("");
  const [offset, setOffset] = useState(0);
  const query = useDeferredValue(q.trim());
  const workspaces = useAdminWorkspaces(query, offset);
  return (
    <div>
      <SearchBox value={q} onChange={(v) => { setQ(v); setOffset(0); }} label="Search by name" />
      {workspaces.isPending ? (
        <Skeleton className="h-40" />
      ) : workspaces.error ? (
        <p className="text-sm text-destructive">{workspaces.error.message}</p>
      ) : workspaces.data.items.length === 0 ? (
        <p className="text-sm text-muted-foreground">No workspaces match.</p>
      ) : (
        <>
          <ul className="divide-y rounded-lg border bg-card">
            {workspaces.data.items.map((w) => (
              <li key={w.id} className="flex flex-wrap items-center gap-x-3 gap-y-1 px-4 py-2.5">
                <div className="min-w-0 flex-1">
                  <p className="flex items-center gap-1.5 text-sm">
                    <span className="truncate">{w.name}</span>
                    {w.personal && <Badge variant="outline" className="text-[10px]">personal</Badge>}
                  </p>
                  <p className="text-[11px] text-muted-foreground">
                    {w.owner_email ?? "no owner"} · {formatNumber(w.members)} members · {formatNumber(w.connections)} connections ·{" "}
                    {formatNumber(w.dashboards)} dashboards · created {formatRelativeTime(w.created_at)}
                  </p>
                </div>
              </li>
            ))}
          </ul>
          <Pager offset={offset} total={workspaces.data.total} onChange={setOffset} />
        </>
      )}
    </div>
  );
}

export default function AdminPage() {
  const { data: me, isPending } = useMe();
  if (!isPending && !me?.platform_admin) {
    return (
      <PageContainer title="Admin">
        <EmptyState icon={ShieldHalf} title="Not available" description="This page is for the people who run QueryLab." />
      </PageContainer>
    );
  }
  return (
    <PageContainer title="Admin" description="Usage across QueryLab, and the accounts and workspaces in it.">
      <Tabs defaultValue="overview">
        <TabsList className="mb-4">
          <TabsTrigger value="overview">Overview</TabsTrigger>
          <TabsTrigger value="users">Users</TabsTrigger>
          <TabsTrigger value="workspaces">Workspaces</TabsTrigger>
        </TabsList>
        <TabsContent value="overview">
          <OverviewTab />
        </TabsContent>
        <TabsContent value="users">
          <UsersTab />
        </TabsContent>
        <TabsContent value="workspaces">
          <WorkspacesTab />
        </TabsContent>
      </Tabs>
    </PageContainer>
  );
}
