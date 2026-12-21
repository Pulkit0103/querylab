"use client";

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { api, ApiError } from "@/lib/api-client";

export interface Overview {
  users: number;
  users_new_7d: number;
  active_users_7d: number;
  active_users_30d: number;
  suspended_users: number;
  workspaces: number;
  team_workspaces: number;
  connections: number;
  queries_24h: number;
  queries_7d: number;
  failed_queries_7d: number;
  saved_queries: number;
  dashboards: number;
  schedules: number;
  active_share_links: number;
  api_tokens: number;
}

export interface AdminUser {
  id: string;
  email: string;
  display_name: string | null;
  created_at: string;
  last_active_at: string | null;
  two_factor: boolean;
  is_demo: boolean;
  is_platform_admin: boolean;
  suspended_at: string | null;
  suspended_reason: string | null;
  workspaces: number;
  queries_30d: number;
}

export interface AdminWorkspace {
  id: string;
  name: string;
  personal: boolean;
  created_at: string;
  owner_email: string | null;
  members: number;
  connections: number;
  dashboards: number;
}

export interface Page<T> {
  items: T[];
  total: number;
}

export const PAGE_SIZE = 50;

const keys = {
  overview: ["admin", "overview"] as const,
  users: (q: string, offset: number) => ["admin", "users", q, offset] as const,
  workspaces: (q: string, offset: number) => ["admin", "workspaces", q, offset] as const,
};

export function useAdminOverview() {
  return useQuery<Overview, ApiError>({
    queryKey: keys.overview,
    queryFn: ({ signal }) => api.get<Overview>("/api/admin/overview", { signal }),
    retry: false,
  });
}

export function useAdminUsers(q: string, offset: number) {
  return useQuery<Page<AdminUser>, ApiError>({
    queryKey: keys.users(q, offset),
    queryFn: ({ signal }) => api.get<Page<AdminUser>>("/api/admin/users", { signal, query: { q: q || undefined, offset } }),
    placeholderData: (prev) => prev,
  });
}

export function useAdminWorkspaces(q: string, offset: number) {
  return useQuery<Page<AdminWorkspace>, ApiError>({
    queryKey: keys.workspaces(q, offset),
    queryFn: ({ signal }) =>
      api.get<Page<AdminWorkspace>>("/api/admin/workspaces", { signal, query: { q: q || undefined, offset } }),
    placeholderData: (prev) => prev,
  });
}

export function useSetSuspended() {
  const qc = useQueryClient();
  return useMutation<void, ApiError, { id: string; suspend: boolean; reason?: string }>({
    mutationFn: ({ id, suspend, reason }) =>
      suspend
        ? api.post<void>(`/api/admin/users/${id}/suspend`, { reason: reason || null })
        : api.post<void>(`/api/admin/users/${id}/reinstate`),
    onSuccess: () => void qc.invalidateQueries({ queryKey: ["admin"] }),
  });
}
